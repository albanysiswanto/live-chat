//! Plain HTTP calls needed before the websocket can be opened.

use std::time::Duration;

use crate::error::TikTokError;

/// Browser user agent used for every request.
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// Endpoint that hands out a `ttwid` cookie without any login.
const TTWID_URL: &str = "https://ttwid.bytedance.com/ttwid/union/register/";

/// Body required by the `ttwid` registration endpoint.
const TTWID_BODY: &str = r#"{"region":"cn","aid":1768,"needFid":false,"service":"www.ixigua.com","migrate_info":{"ticket":"","source":"node"},"cbUrlProtocol":"https","union":true}"#;

/// Information about a live room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomInfo {
    /// Room identifier used by the websocket.
    pub room_id: String,
    /// Stream title, when the API exposes one.
    pub title: Option<String>,
}

/// Build the HTTP client used by the adapter.
#[must_use]
pub fn build_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

/// Fetch a `ttwid` cookie value.
///
/// TikTok requires the cookie on the websocket handshake. The registration
/// endpoint issues one for anonymous clients, which is exactly what a reader
/// needs: no account, no login.
pub async fn fetch_ttwid(client: &reqwest::Client) -> Result<String, TikTokError> {
    let response = client
        .post(TTWID_URL)
        .header("Content-Type", "application/json")
        .body(TTWID_BODY)
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(TikTokError::Network(format!(
            "ttwid endpoint returned {}",
            response.status()
        )));
    }

    for value in response.headers().get_all("set-cookie") {
        let Ok(value) = value.to_str() else { continue };
        if let Some(rest) = value.strip_prefix("ttwid=") {
            if let Some(token) = rest.split(';').next() {
                if !token.is_empty() {
                    return Ok(token.to_owned());
                }
            }
        }
    }

    Err(TikTokError::Network(
        "ttwid endpoint did not set a cookie".to_owned(),
    ))
}

/// Look up the live room of `username`.
///
/// Returns [`TikTokError::NotLive`] when the account exists but is offline and
/// [`TikTokError::UserNotFound`] when the handle is unknown.
pub async fn lookup_room(
    client: &reqwest::Client,
    username: &str,
) -> Result<RoomInfo, TikTokError> {
    let url = format!(
        "https://www.tiktok.com/api-live/user/room?aid=1988&app_name=tiktok_web\
         &device_platform=web_pc&app_language=en&browser_language=en-US&region=US\
         &user_is_login=false&uniqueId={}&sourceType=54&staleTime=600000",
        urlencoding::encode(username)
    );

    let response = client.get(url).send().await?;
    if !response.status().is_success() {
        return Err(TikTokError::Network(format!(
            "room lookup returned {}",
            response.status()
        )));
    }

    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|err| TikTokError::Protocol(format!("room lookup is not JSON: {err}")))?;

    parse_room_lookup(&body, username)
}

/// Interpret the JSON body of the room lookup endpoint.
///
/// Split out from [`lookup_room`] so it can be unit tested without a network.
pub fn parse_room_lookup(
    body: &serde_json::Value,
    username: &str,
) -> Result<RoomInfo, TikTokError> {
    if body
        .get("statusCode")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|code| code == 19_881_007)
    {
        return Err(TikTokError::UserNotFound(username.to_owned()));
    }

    let user = body.pointer("/data/user");
    let Some(user) = user else {
        return Err(TikTokError::UserNotFound(username.to_owned()));
    };

    let status = user
        .get("status")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(-1);
    let room_id = user
        .get("roomId")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();

    if status != 2 || room_id.is_empty() || room_id == "0" {
        return Err(TikTokError::NotLive(username.to_owned()));
    }

    let title = user
        .get("title")
        .and_then(serde_json::Value::as_str)
        .filter(|title| !title.is_empty())
        .map(str::to_owned);

    Ok(RoomInfo {
        room_id: room_id.to_owned(),
        title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_live_room() {
        let body = json!({
            "data": { "user": { "status": 2, "roomId": "7716529223091620629", "title": "Halo" } }
        });
        let room = parse_room_lookup(&body, "someone").expect("live");
        assert_eq!(room.room_id, "7716529223091620629");
        assert_eq!(room.title.as_deref(), Some("Halo"));
    }

    #[test]
    fn detects_offline_user() {
        let body = json!({ "data": { "user": { "status": 4, "roomId": "123" } } });
        assert!(matches!(
            parse_room_lookup(&body, "someone"),
            Err(TikTokError::NotLive(_))
        ));
    }

    #[test]
    fn detects_missing_room_id() {
        let body = json!({ "data": { "user": { "status": 2, "roomId": "" } } });
        assert!(matches!(
            parse_room_lookup(&body, "someone"),
            Err(TikTokError::NotLive(_))
        ));
    }

    #[test]
    fn detects_unknown_user() {
        let body = json!({ "statusCode": 19_881_007, "data": {} });
        assert!(matches!(
            parse_room_lookup(&body, "ghost"),
            Err(TikTokError::UserNotFound(_))
        ));
    }

    #[test]
    fn missing_data_is_user_not_found() {
        let body = json!({ "data": {} });
        assert!(matches!(
            parse_room_lookup(&body, "ghost"),
            Err(TikTokError::UserNotFound(_))
        ));
    }
}
