//! Decoding of webcast payloads into domain events.
//!
//! Everything in this module is pure: it takes bytes and returns
//! [`SourceEvent`]s. That makes the mapping easy to test with captured
//! fixtures and guarantees a malformed payload can only ever produce `None`,
//! never a panic.

use std::io::Read;

use live_chat_core::model::{GiftEvent, User};
use live_chat_core::source::SourceEvent;
use prost::Message;

use crate::proto::{
    ChatMessage, GiftMessage, LikeMessage, RoomUserSeqMessage, User as ProtoUser, WebcastResponse,
};

/// Decompress a gzip payload, returning the input unchanged when it is not
/// gzip encoded.
#[must_use]
pub fn maybe_gunzip(data: &[u8]) -> Vec<u8> {
    if data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b {
        let mut decoder = flate2::read::GzDecoder::new(data);
        let mut out = Vec::new();
        match decoder.read_to_end(&mut out) {
            Ok(_) => out,
            Err(err) => {
                tracing::debug!(error = %err, "gzip payload could not be decompressed");
                Vec::new()
            }
        }
    } else {
        data.to_vec()
    }
}

/// Decode a `msg` frame payload into a [`WebcastResponse`].
///
/// Returns `None` when the payload is not valid protobuf, which happens when
/// TikTok changes the protocol.
#[must_use]
pub fn decode_response(payload: &[u8]) -> Option<WebcastResponse> {
    let raw = maybe_gunzip(payload);
    WebcastResponse::decode(raw.as_slice()).ok()
}

/// Convert one message of a [`WebcastResponse`] into a domain event.
///
/// Unknown message types and undecodable bodies yield `None`.
#[must_use]
pub fn decode_event(method: &str, payload: &[u8]) -> Option<SourceEvent> {
    match method {
        "WebcastChatMessage" => decode_chat(payload),
        "WebcastGiftMessage" => decode_gift(payload),
        "WebcastLikeMessage" => decode_like(payload),
        "WebcastRoomUserSeqMessage" => decode_room_user_seq(payload),
        _ => None,
    }
}

fn decode_chat(payload: &[u8]) -> Option<SourceEvent> {
    let msg = ChatMessage::decode(payload).ok()?;
    let text = msg.comment.trim().to_owned();
    if text.is_empty() {
        return None;
    }
    Some(SourceEvent::Chat {
        user: convert_user(msg.user.as_ref()),
        text,
    })
}

fn decode_gift(payload: &[u8]) -> Option<SourceEvent> {
    let msg = GiftMessage::decode(payload).ok()?;
    let details = msg.gift_details.as_ref();

    let is_combo = details.is_some_and(|d| d.gift_type == 1 || d.combo);
    let repeat = u32::try_from(msg.repeat_count.max(msg.combo_count).max(1)).unwrap_or(1);
    let diamond_cost = details
        .map(|d| u32::try_from(d.diamond_count.max(0)).unwrap_or(0))
        .unwrap_or(0);

    let gift_name = details
        .map(|d| {
            if d.gift_name.is_empty() {
                d.describe.clone()
            } else {
                d.gift_name.clone()
            }
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("Gift {}", msg.gift_id));

    let gift_id = details
        .map(|d| d.id)
        .filter(|id| *id != 0)
        .unwrap_or(i64::from(msg.gift_id))
        .to_string();

    let streak_id = if msg.group_id != 0 {
        msg.group_id.to_string()
    } else {
        let msg_id = msg.common.as_ref().map(|c| c.msg_id).unwrap_or(0);
        format!("{msg_id}-{gift_id}")
    };

    Some(SourceEvent::Gift(Box::new(GiftEvent {
        streak_id,
        user: convert_user(msg.user.as_ref()),
        gift_id,
        gift_name,
        repeat,
        diamond_cost,
        streak_finished: !is_combo || msg.repeat_end == 1,
    })))
}

fn decode_like(payload: &[u8]) -> Option<SourceEvent> {
    let msg = LikeMessage::decode(payload).ok()?;
    let total = u64::try_from(msg.total_like_count.max(0)).unwrap_or(0);
    Some(SourceEvent::Likes(total))
}

fn decode_room_user_seq(payload: &[u8]) -> Option<SourceEvent> {
    let msg = RoomUserSeqMessage::decode(payload).ok()?;
    let current = u64::try_from(msg.viewer_count.max(0)).unwrap_or(0);
    let cumulative = u64::try_from(msg.total_user.max(0)).unwrap_or(0);
    // The web client usually reports `viewer_count = 0` and puts the live
    // viewer count in `total_user`, so fall back to it.
    let viewers = if current > 0 { current } else { cumulative };
    Some(SourceEvent::Viewers(viewers))
}

fn convert_user(user: Option<&ProtoUser>) -> User {
    let Some(user) = user else {
        return User::default();
    };
    let avatar_url = [&user.avatar_thumb, &user.avatar_medium, &user.avatar_large]
        .into_iter()
        .flatten()
        .find_map(|image| image.url_list.first().cloned())
        .filter(|url| !url.is_empty());

    User::new(
        user.id.to_string(),
        user.nickname.clone(),
        user.unique_id.clone(),
        avatar_url,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chat message captured from a live room and anonymised.
    const CHAT_FIXTURE: &str = "0a2e0a1257656263617374436861744d657373616765108797bdbaf6a3fcee66189596b0ca9ccea78b6b2080f2d6ca061264088797cdb0d38994c55e1a0a416e6f6e5669657765724a3e0a3c68747470733a2f2f7031362d7369676e2e74696b746f6b63646e2e636f6d2f6177656d652f313030783130302f616e6f6e796d697a65642e6a706567b2020b616e6f6e5f7669657765721a1f68616c6f206b616b2c2073756172616e79612062616775732062616e676574";
    /// Combo gift in the middle of a streak.
    const GIFT_FIXTURE: &str = "0a2e0a1257656263617374476966744d65737361676510b79abdbaf6a3fcee66189596b0ca9ccea78b6b2081f2d6ca0610972c280330033a64088797cdb0d38994c55e1a0a416e6f6e5669657765724a3e0a3c68747470733a2f2f7031362d7369676e2e74696b746f6b63646e2e636f6d2f6177656d652f313030783130302f616e6f6e796d697a65642e6a706567b2020b616e6f6e5f766965776572480058d092bdbaf6a3fcee667a620a4a0a4868747470733a2f2f7031362d776562636173742e74696b746f6b63646e2e636f6d2f696d672f616c6973672f776562636173742d73672f7265736f757263652f353635352e706e671204526f736528972c500158016001820104526f7365";
    /// Same streak, now finished.
    const GIFT_END_FIXTURE: &str = "0a2e0a1257656263617374476966744d65737361676510b89abdbaf6a3fcee66189596b0ca9ccea78b6b2082f2d6ca0610972c280730073a64088797cdb0d38994c55e1a0a416e6f6e5669657765724a3e0a3c68747470733a2f2f7031362d7369676e2e74696b746f6b63646e2e636f6d2f6177656d652f313030783130302f616e6f6e796d697a65642e6a706567b2020b616e6f6e5f766965776572480158d092bdbaf6a3fcee667a620a4a0a4868747470733a2f2f7031362d776562636173742e74696b746f6b63646e2e636f6d2f696d672f616c6973672f776562636173742d73672f7265736f757263652f353635352e706e671204526f736528972c500158016001820104526f7365";
    /// Like event.
    const LIKE_FIXTURE: &str = "0a2e0a12576562636173744c696b654d65737361676510a79bbdbaf6a3fcee66189596b0ca9ccea78b6b2083f2d6ca06100c18d5f8022a24088797cdb0d38994c55e1a0a416e6f6e566965776572b2020b616e6f6e5f766965776572";
    /// Viewer statistics.
    const SEQ_FIXTURE: &str = "0a350a1957656263617374526f6f6d557365725365714d65737361676510969cbdbaf6a3fcee66189596b0ca9ccea78b6b2084f2d6ca061880013086a43c388010";
    /// Real capture from a live room: `viewer_count` is 0 and the count lives in
    /// `total_user`.
    const REAL_SEQ_FIXTURE: &str = "0a360a1957656263617374526f6f6d557365725365714d65737361676510819c8eb2cdc3b38b6b189596b0ca9ccea78b6b2097c3d488a5343819";

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("valid hex"))
            .collect()
    }

    #[test]
    fn decodes_chat_message() {
        let event = decode_event("WebcastChatMessage", &hex(CHAT_FIXTURE)).expect("decodes");
        match event {
            SourceEvent::Chat { user, text } => {
                assert_eq!(text, "halo kak, suaranya bagus banget");
                assert_eq!(user.nickname, "AnonViewer");
                assert_eq!(user.unique_id, "anon_viewer");
                assert_eq!(user.id, "6812345678901234567");
                assert!(user.avatar_url.unwrap().starts_with("https://"));
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn decodes_combo_gift_and_marks_streak_open() {
        let event = decode_event("WebcastGiftMessage", &hex(GIFT_FIXTURE)).expect("decodes");
        match event {
            SourceEvent::Gift(gift) => {
                assert_eq!(gift.gift_name, "Rose");
                assert_eq!(gift.gift_id, "5655");
                assert_eq!(gift.repeat, 3);
                assert_eq!(gift.diamond_cost, 1);
                assert!(!gift.streak_finished);
                assert_eq!(gift.streak_id, "7412345678901234000");
                assert_eq!(gift.diamonds(), 3);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn decodes_gift_streak_end() {
        let event = decode_event("WebcastGiftMessage", &hex(GIFT_END_FIXTURE)).expect("decodes");
        match event {
            SourceEvent::Gift(gift) => {
                assert_eq!(gift.repeat, 7);
                assert!(gift.streak_finished);
                assert_eq!(gift.diamonds(), 7);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn decodes_like_message() {
        let event = decode_event("WebcastLikeMessage", &hex(LIKE_FIXTURE)).expect("decodes");
        assert_eq!(event, SourceEvent::Likes(48_213));
    }

    #[test]
    fn decodes_viewer_count() {
        let event = decode_event("WebcastRoomUserSeqMessage", &hex(SEQ_FIXTURE)).expect("decodes");
        assert_eq!(event, SourceEvent::Viewers(128));
    }

    #[test]
    fn real_capture_falls_back_to_total_user() {
        let event =
            decode_event("WebcastRoomUserSeqMessage", &hex(REAL_SEQ_FIXTURE)).expect("decodes");
        assert_eq!(event, SourceEvent::Viewers(25));
    }

    #[test]
    fn unknown_methods_are_ignored() {
        assert!(decode_event("WebcastSomethingNew", &hex(CHAT_FIXTURE)).is_none());
    }

    #[test]
    fn malformed_payloads_do_not_panic() {
        assert!(decode_event("WebcastChatMessage", &[]).is_none());
        assert!(decode_event("WebcastChatMessage", &[0xff, 0xff, 0xff]).is_none());
        assert!(decode_event("WebcastGiftMessage", &[0x0a, 0xff]).is_none());
        assert!(decode_event("WebcastLikeMessage", &[0x00]).is_none());
        assert!(decode_event("WebcastRoomUserSeqMessage", &[0x12]).is_none());
    }

    #[test]
    fn gunzip_passes_through_plain_payloads() {
        let data = b"not gzip".to_vec();
        assert_eq!(maybe_gunzip(&data), data);
    }

    #[test]
    fn gunzip_handles_corrupt_streams() {
        // gzip magic followed by garbage must not panic.
        assert!(maybe_gunzip(&[0x1f, 0x8b, 0x00, 0x01]).is_empty());
    }

    #[test]
    fn decode_response_rejects_garbage() {
        assert!(decode_response(&[0xff, 0xff, 0xff, 0xff]).is_none());
    }
}
