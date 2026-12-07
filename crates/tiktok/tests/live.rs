//! Tests that talk to the real TikTok endpoints.
//!
//! They are `#[ignore]`d so CI never depends on TikTok being reachable, on a
//! given account being live, or on the unofficial protocol still working.
//!
//! Run them by hand with:
//!
//! ```text
//! LIVE_CHAT_TEST_USER=some_live_streamer cargo test -p live-chat-tiktok -- --ignored --nocapture
//! ```

use std::time::Duration;

use live_chat_core::model::ConnectionState;
use live_chat_core::source::{ChatSource, SourceEvent};
use live_chat_tiktok::TikTokSource;

fn test_user() -> String {
    std::env::var("LIVE_CHAT_TEST_USER").unwrap_or_else(|_| "tiktok".to_owned())
}

#[tokio::test]
#[ignore = "requires network access to TikTok"]
async fn room_lookup_reports_a_state() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = tokio::spawn(async move {
        Box::new(TikTokSource::with_defaults())
            .run(test_user(), tx)
            .await;
    });

    let mut saw_state = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_secs(5), rx.recv()).await {
            Ok(Some(SourceEvent::Connection(state))) => {
                println!("state: {}", state.label());
                saw_state = true;
                if matches!(
                    state,
                    ConnectionState::Live | ConnectionState::Offline | ConnectionState::Error(_)
                ) {
                    break;
                }
            }
            Ok(Some(other)) => println!("event: {other:?}"),
            Ok(None) | Err(_) => break,
        }
    }

    drop(rx);
    handle.abort();
    assert!(saw_state, "the adapter never reported a connection state");
}

#[tokio::test]
#[ignore = "requires network access to TikTok and a live streamer"]
async fn live_stream_delivers_events() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let handle = tokio::spawn(async move {
        Box::new(TikTokSource::with_defaults())
            .run(test_user(), tx)
            .await;
    });

    let mut events = 0usize;
    let mut offline = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_secs(10), rx.recv()).await {
            Ok(Some(event)) => {
                println!("{event:?}");
                match &event {
                    SourceEvent::Connection(ConnectionState::Offline) => offline = true,
                    SourceEvent::Connection(_) => {}
                    _ => events += 1,
                }
                if events >= 5 {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }

    drop(rx);
    handle.abort();
    assert!(
        events > 0,
        "no live events were received from `{}`; the account was {}",
        test_user(),
        if offline {
            "not live (pick a streamer who is currently streaming)"
        } else {
            "never reached the live state"
        }
    );
}
