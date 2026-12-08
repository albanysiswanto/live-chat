//! The TikTok [`ChatSource`] implementation.
//!
//! The adapter speaks the webcast websocket protocol directly: it looks up the
//! live room over HTTP, obtains an anonymous `ttwid` cookie, opens the
//! websocket, then decodes protobuf frames into [`SourceEvent`]s. Everything is
//! wrapped in a reconnect loop with exponential backoff so a flaky network or a
//! protocol change never takes the application down.

use std::collections::BTreeMap;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use futures_util::{SinkExt as _, StreamExt as _};
use live_chat_core::backoff::Backoff;
use live_chat_core::model::ConnectionState;
use live_chat_core::source::{emit, ChatSource, EventSender, SourceEvent};
use prost::Message;
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::error::TikTokError;
use crate::http::{self, RoomInfo};
use crate::parse;
use crate::proto::{EnterRoom, Heartbeat, WebcastPushFrame};

/// Websocket endpoint used by the TikTok web client.
const WS_URL: &str = "wss://webcast-ws.tiktok.com/webcast/im/ws_proxy/ws_reuse_supplement/?";

/// Tunables of the adapter.
#[derive(Debug, Clone)]
pub struct SourceConfig {
    /// First reconnect delay.
    pub backoff_base: Duration,
    /// Upper bound of the reconnect delay.
    pub backoff_max: Duration,
    /// Give up after this many consecutive failures (`None` retries forever).
    pub max_attempts: Option<u32>,
    /// Reconnect when no frame arrived for this long.
    pub idle_timeout: Duration,
    /// Interval between heartbeat frames.
    pub heartbeat_interval: Duration,
}

impl Default for SourceConfig {
    fn default() -> Self {
        Self {
            backoff_base: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            max_attempts: None,
            idle_timeout: Duration::from_secs(90),
            heartbeat_interval: Duration::from_secs(10),
        }
    }
}

/// TikTok implementation of [`ChatSource`].
#[derive(Debug, Clone, Default)]
pub struct TikTokSource {
    config: SourceConfig,
}

impl TikTokSource {
    /// Create an adapter with the given tunables.
    #[must_use]
    pub fn new(config: SourceConfig) -> Self {
        Self { config }
    }

    /// Create an adapter with default tunables.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self::default()
    }

    /// Run one connection attempt and stream until it fails.
    ///
    /// Returns `Ok(())` when the consumer hung up, which tells the caller to
    /// stop retrying.
    async fn connect_once(
        &self,
        client: &reqwest::Client,
        username: &str,
        tx: &EventSender,
    ) -> Result<(), TikTokError> {
        let room = match http::lookup_room(client, username).await {
            Ok(room) => room,
            Err(TikTokError::NotLive(user)) => {
                emit(tx, SourceEvent::Connection(ConnectionState::Offline));
                return Err(TikTokError::NotLive(user));
            }
            Err(err) => return Err(err),
        };

        let ttwid = http::fetch_ttwid(client).await?;
        let mut socket = open_socket(&room, &ttwid).await?;

        if !emit(tx, SourceEvent::Connection(ConnectionState::Live)) {
            return Ok(());
        }
        tracing::info!(room = %room.room_id, "connected to TikTok live room");

        let room_id: u64 = room.room_id.parse().unwrap_or(0);
        send_frame(&mut socket, "hb", 0, &Heartbeat { room_id }).await?;
        send_frame(
            &mut socket,
            "im_enter_room",
            0,
            &EnterRoom {
                room_id: room.room_id.parse().unwrap_or(0),
                room_tag: String::new(),
                live_region: String::new(),
                live_id: 12,
                identity: "audience".to_owned(),
                cursor: String::new(),
                account_type: 0,
                enter_unique_id: 0,
                filter_welcome_msg: "0".to_owned(),
                is_anchor_continue_keep_msg: false,
            },
        )
        .await?;

        let mut heartbeat = tokio::time::interval(self.config.heartbeat_interval);
        heartbeat.tick().await;
        let mut last_frame = tokio::time::Instant::now();

        loop {
            tokio::select! {
                _ = heartbeat.tick() => {
                    send_frame(&mut socket, "hb", 0, &Heartbeat { room_id }).await?;
                }
                incoming = socket.next() => {
                    let Some(incoming) = incoming else {
                        return Err(TikTokError::Closed("stream ended".to_owned()));
                    };
                    let message = incoming?;
                    last_frame = tokio::time::Instant::now();
                    match message {
                        WsMessage::Binary(data) => {
                            if !self.handle_frame(&data, &mut socket, tx).await? {
                                return Ok(());
                            }
                        }
                        WsMessage::Ping(payload) => {
                            socket.send(WsMessage::Pong(payload)).await?;
                        }
                        WsMessage::Close(frame) => {
                            return Err(TikTokError::Closed(format!("{frame:?}")));
                        }
                        _ => {}
                    }
                }
                _ = tokio::time::sleep_until(last_frame + self.config.idle_timeout) => {
                    return Err(TikTokError::Closed("no frames received".to_owned()));
                }
            }
        }
    }

    /// Decode one websocket frame.
    ///
    /// Returns `Ok(false)` when the consumer hung up.
    async fn handle_frame<S>(
        &self,
        data: &[u8],
        socket: &mut S,
        tx: &EventSender,
    ) -> Result<bool, TikTokError>
    where
        S: futures_util::Sink<WsMessage, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
    {
        let frame = match WebcastPushFrame::decode(data) {
            Ok(frame) => frame,
            Err(err) => {
                tracing::debug!(error = %err, "undecodable websocket frame");
                return Ok(true);
            }
        };

        if frame.payload_type != "msg" {
            return Ok(true);
        }

        let Some(response) = parse::decode_response(&frame.payload) else {
            tracing::debug!("undecodable webcast response");
            return Ok(true);
        };

        if response.needs_ack && !response.internal_ext.is_empty() {
            let ack = WebcastPushFrame {
                seq_id: 0,
                log_id: frame.log_id,
                service: 0,
                method: 0,
                headers: BTreeMap::new(),
                payload_encoding: "pb".to_owned(),
                payload_type: "ack".to_owned(),
                payload: response.internal_ext.as_bytes().to_vec(),
            };
            socket
                .send(WsMessage::Binary(ack.encode_to_vec().into()))
                .await?;
        }

        let mut events = Vec::new();
        for message in &response.messages {
            events.clear();
            parse::decode_events(&message.method, &message.payload, &mut events);
            for event in events.drain(..) {
                if !emit(tx, event) {
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }
}

#[async_trait]
impl ChatSource for TikTokSource {
    fn name(&self) -> &'static str {
        "TikTok"
    }

    async fn run(self: Box<Self>, username: String, tx: EventSender) {
        let client = http::build_client();
        let mut backoff = Backoff::new(self.config.backoff_base, self.config.backoff_max);
        let mut attempt: u32 = 0;
        let mut announced = false;

        loop {
            if !announced {
                if !emit(&tx, SourceEvent::Connection(ConnectionState::Connecting)) {
                    return;
                }
                announced = true;
            }

            match self.connect_once(&client, &username, &tx).await {
                Ok(()) => return,
                Err(TikTokError::UserNotFound(user)) => {
                    emit(
                        &tx,
                        SourceEvent::Connection(ConnectionState::Error(format!(
                            "user not found: {user}"
                        ))),
                    );
                    return;
                }
                Err(TikTokError::NotLive(_)) => {
                    // The streamer is simply not broadcasting. Report it as
                    // offline and keep polling with backoff so the session
                    // resumes by itself once the stream starts.
                    attempt = attempt.saturating_add(1);
                    let delay = backoff.next_delay();
                    tracing::info!(
                        attempt,
                        delay_secs = delay.as_secs(),
                        "streamer is offline, waiting"
                    );
                    if !emit(&tx, SourceEvent::Connection(ConnectionState::Offline)) {
                        return;
                    }
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        () = tx.closed() => return,
                    }
                }
                Err(err) => {
                    attempt = attempt.saturating_add(1);
                    if let Some(max) = self.config.max_attempts {
                        if attempt > max {
                            emit(
                                &tx,
                                SourceEvent::Connection(ConnectionState::Error(format!(
                                    "giving up after {max} attempts: {err}"
                                ))),
                            );
                            return;
                        }
                    }

                    let delay = backoff.next_delay();
                    tracing::warn!(
                        attempt,
                        delay_secs = delay.as_secs(),
                        error = %err,
                        "tiktok connection failed, retrying"
                    );
                    if !emit(
                        &tx,
                        SourceEvent::Connection(ConnectionState::Reconnecting {
                            attempt,
                            delay_secs: delay.as_secs(),
                        }),
                    ) {
                        return;
                    }

                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        () = tx.closed() => return,
                    }
                }
            }
        }
    }
}

async fn send_frame<S>(
    socket: &mut S,
    payload_type: &str,
    log_id: i64,
    payload: &impl Message,
) -> Result<(), TikTokError>
where
    S: futures_util::Sink<WsMessage, Error = tokio_tungstenite::tungstenite::Error> + Unpin,
{
    let frame = WebcastPushFrame {
        seq_id: 0,
        log_id,
        service: 0,
        method: 0,
        headers: BTreeMap::new(),
        payload_encoding: "pb".to_owned(),
        payload_type: payload_type.to_owned(),
        payload: payload.encode_to_vec(),
    };
    socket
        .send(WsMessage::Binary(frame.encode_to_vec().into()))
        .await?;
    Ok(())
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn open_socket(room: &RoomInfo, ttwid: &str) -> Result<Socket, TikTokError> {
    let url = build_ws_url(&room.room_id);
    let key = base64::engine::general_purpose::STANDARD.encode(rand::random::<[u8; 16]>());

    let request = ::http::Request::builder()
        .method("GET")
        .uri(&url)
        .header("Host", "webcast-ws.tiktok.com")
        .header("Upgrade", "websocket")
        .header("Connection", "Upgrade")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", key)
        .header("User-Agent", http::USER_AGENT)
        .header("Referer", "https://www.tiktok.com/")
        .header("Origin", "https://www.tiktok.com")
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Accept-Encoding", "gzip, deflate")
        .header("Cache-Control", "no-cache")
        .header("Cookie", format!("ttwid={ttwid}"))
        .body(())
        .map_err(|err| TikTokError::Protocol(format!("invalid websocket request: {err}")))?;

    let (socket, _response) = tokio_tungstenite::connect_async(request).await?;
    Ok(socket)
}

/// Build the websocket URL for `room_id`.
///
/// Exposed for tests: the query string is part of the protocol contract.
#[must_use]
pub fn build_ws_url(room_id: &str) -> String {
    let params: [(&str, &str); 27] = [
        ("version_code", "180800"),
        ("device_platform", "web"),
        ("cookie_enabled", "true"),
        ("screen_width", "1920"),
        ("screen_height", "1080"),
        ("browser_language", "en-US"),
        ("browser_platform", "Linux x86_64"),
        ("browser_name", "Mozilla"),
        ("browser_version", "5.0 (X11)"),
        ("browser_online", "true"),
        ("tz_name", "Asia/Jakarta"),
        ("app_name", "tiktok_web"),
        ("sup_ws_ds_opt", "1"),
        ("update_version_code", "2.0.0"),
        ("compress", "gzip"),
        ("webcast_language", "en"),
        ("ws_direct", "1"),
        ("aid", "1988"),
        ("live_id", "12"),
        ("app_language", "en"),
        ("client_enter", "1"),
        ("room_id", room_id),
        ("identity", "audience"),
        ("history_comment_count", "6"),
        ("last_rtt", "150.0"),
        ("heartbeat_duration", "10000"),
        ("resp_content_type", "protobuf"),
    ];

    let query = params
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                urlencoding::encode(key),
                urlencoding::encode(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&");

    format!("{WS_URL}{query}&did_rule=3")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws_url_contains_required_parameters() {
        let url = build_ws_url("7716529223091620629");
        assert!(url.starts_with("wss://webcast-ws.tiktok.com/"));
        assert!(url.contains("room_id=7716529223091620629"));
        assert!(url.contains("identity=audience"));
        assert!(url.contains("resp_content_type=protobuf"));
        assert!(url.contains("compress=gzip"));
        assert!(url.contains("did_rule=3"));
    }

    #[test]
    fn ws_url_encodes_room_id() {
        let url = build_ws_url("a b");
        assert!(url.contains("room_id=a%20b"));
    }

    #[test]
    fn default_config_is_reasonable() {
        let config = SourceConfig::default();
        assert!(config.backoff_base < config.backoff_max);
        assert!(config.max_attempts.is_none());
        assert!(config.idle_timeout > config.heartbeat_interval);
    }
}
