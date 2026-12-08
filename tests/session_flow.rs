//! End-to-end tests that drive a scripted [`ChatSource`] through the real
//! connection controller and assert on the resulting [`SessionState`].
//!
//! These tests never touch the network: the TikTok adapter is replaced by a
//! mock that replays a fixed event script, which is exactly the seam the
//! `ChatSource` trait exists for.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use live_chat_config::{AppConfig, LayoutMode, PanelId, ThemeMode};
use live_chat_core::model::{ConnectionState, FeedItem, GiftEvent, NoticeKind, User};
use live_chat_core::source::{ChatSource, EventSender, SourceEvent};
use live_chat_core::SessionState;
use live_chat_ui::{ConnectionController, SourceFactory};

/// A [`ChatSource`] that emits a fixed script and then goes quiet.
struct ScriptedSource {
    events: Vec<SourceEvent>,
}

#[async_trait]
impl ChatSource for ScriptedSource {
    fn name(&self) -> &'static str {
        "scripted"
    }

    async fn run(self: Box<Self>, _username: String, tx: EventSender) {
        for event in self.events {
            if tx.send(event).is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        // Keep the task alive so the controller still reports "connected".
        tx.closed().await;
    }
}

fn factory(events: Vec<SourceEvent>) -> SourceFactory {
    Arc::new(move || {
        Box::new(ScriptedSource {
            events: events.clone(),
        }) as Box<dyn ChatSource>
    })
}

fn user(id: &str, nickname: &str) -> User {
    User::new(id, nickname, nickname.to_lowercase(), None)
}

fn gift(streak: &str, name: &str, repeat: u32, cost: u32, finished: bool) -> SourceEvent {
    SourceEvent::Gift(Box::new(GiftEvent {
        streak_id: streak.to_owned(),
        user: user("u1", "Alice"),
        gift_id: "5655".to_owned(),
        gift_name: name.to_owned(),
        repeat,
        diamond_cost: cost,
        streak_finished: finished,
    }))
}

/// Drain the controller into `state` until `done` returns `true` or the
/// deadline passes.
fn pump(
    controller: &mut ConnectionController,
    state: &mut SessionState,
    done: impl Fn(&SessionState) -> bool,
) -> bool {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        controller.drain_into(state);
        if done(state) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    controller.drain_into(state);
    done(state)
}

#[test]
fn scripted_session_produces_expected_state() {
    let events = vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Connection(ConnectionState::Live),
        SourceEvent::Viewers(120),
        SourceEvent::Likes(500),
        SourceEvent::Chat {
            user: user("u1", "Alice"),
            text: "hello".to_owned(),
        },
        SourceEvent::Chat {
            user: user("u2", "Bob"),
            text: "hi there".to_owned(),
        },
        SourceEvent::Join {
            user: user("u3", "Cara"),
        },
        SourceEvent::Like {
            user: user("u4", "Dan"),
            count: 7,
        },
        SourceEvent::Share {
            user: user("u5", "Eve"),
        },
        gift("s1", "Rose", 1, 1, false),
        gift("s1", "Rose", 3, 1, false),
        gift("s1", "Rose", 5, 1, true),
        SourceEvent::Viewers(140),
        SourceEvent::Likes(900),
    ];

    let mut controller = ConnectionController::new(factory(events)).expect("runtime");
    let mut state = SessionState::default();
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");

    assert!(pump(&mut controller, &mut state, |s| s.stats().likes == 900));

    let stats = state.stats();
    assert_eq!(stats.viewers, 140);
    assert_eq!(stats.peak_viewers, 140);
    assert_eq!(stats.likes, 900);
    // Only the finished streak is counted: 1 diamond x 5 repeats.
    assert_eq!(stats.diamonds, 5);

    // Two chat lines plus three activity notices, in arrival order.
    assert_eq!(state.feed().len(), 5);
    let texts: Vec<_> = state
        .feed()
        .iter()
        .map(|item| match item {
            FeedItem::Message(message) => message.text.clone(),
            FeedItem::Notice(notice) => notice.kind.verb().to_owned(),
        })
        .collect();
    assert_eq!(texts, ["hello", "hi there", "joined", "liked", "shared"]);

    let notices: Vec<_> = state
        .feed()
        .iter()
        .filter_map(|item| match item {
            FeedItem::Notice(notice) => Some(notice.kind),
            FeedItem::Message(_) => None,
        })
        .collect();
    assert_eq!(
        notices,
        [
            NoticeKind::Join,
            NoticeKind::Like { count: 7 },
            NoticeKind::Share
        ]
    );

    // The three gift events collapse into a single line.
    assert_eq!(state.gifts().len(), 1);
    let line = state.gifts().last().expect("one gift line");
    assert_eq!(line.gift_name, "Rose");
    assert_eq!(line.repeat, 5);
    assert_eq!(line.diamonds(), 5);

    assert!(matches!(state.connection(), ConnectionState::Live));
    assert!(controller.is_connected());
    controller.disconnect();
    assert!(!controller.is_connected());
}

#[test]
fn a_new_connection_resets_the_session() {
    let mut controller = ConnectionController::new(factory(vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Connection(ConnectionState::Live),
        SourceEvent::Viewers(10),
        SourceEvent::Likes(20),
        SourceEvent::Chat {
            user: user("u1", "Alice"),
            text: "first".to_owned(),
        },
    ]))
    .expect("runtime");

    let mut state = SessionState::default();
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");
    assert!(pump(&mut controller, &mut state, |s| s.stats().likes == 20));
    assert_eq!(state.feed().len(), 1);
    controller.disconnect();
    state.apply(SourceEvent::Connection(ConnectionState::Idle));

    // A fresh connection starts from zero.
    let mut controller = ConnectionController::new(factory(vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Connection(ConnectionState::Live),
    ]))
    .expect("runtime");
    controller.connect(&ctx, "someone");
    assert!(pump(&mut controller, &mut state, |s| {
        matches!(s.connection(), ConnectionState::Live)
    }));

    assert_eq!(state.stats().viewers, 0);
    assert_eq!(state.stats().likes, 0);
    assert_eq!(state.stats().diamonds, 0);
    assert!(state.feed().is_empty());
    assert!(state.gifts().is_empty());
}

#[test]
fn reconnecting_keeps_the_accumulated_stats() {
    let mut controller = ConnectionController::new(factory(vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Connection(ConnectionState::Live),
        SourceEvent::Likes(42),
        SourceEvent::Connection(ConnectionState::Reconnecting {
            attempt: 1,
            delay_secs: 2,
        }),
        SourceEvent::Connection(ConnectionState::Live),
    ]))
    .expect("runtime");

    let mut state = SessionState::default();
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");
    assert!(pump(&mut controller, &mut state, |s| {
        matches!(s.connection(), ConnectionState::Live) && s.stats().likes == 42
    }));
    assert_eq!(state.stats().likes, 42);
}

#[test]
fn chat_buffer_stays_bounded_under_a_flood() {
    let mut events = vec![SourceEvent::Connection(ConnectionState::Connecting)];
    for i in 0..2_000 {
        events.push(SourceEvent::Chat {
            user: user("u1", "Alice"),
            text: format!("message {i}"),
        });
    }
    // Sentinel so the test knows the whole script has been consumed.
    events.push(SourceEvent::Likes(7));

    let mut controller = ConnectionController::new(factory(events)).expect("runtime");
    let mut state = SessionState::default();
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");

    assert!(pump(&mut controller, &mut state, |s| s.stats().likes == 7));
    assert_eq!(state.feed().len(), 500);
    assert_eq!(
        state.feed().last().map(|item| match item {
            FeedItem::Message(message) => message.text.as_str(),
            FeedItem::Notice(_) => "<notice>",
        }),
        Some("message 1999")
    );
}

#[test]
fn notice_filter_drops_disabled_kinds() {
    let events = vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Chat {
            user: user("u1", "Alice"),
            text: "hello".to_owned(),
        },
        SourceEvent::Join {
            user: user("u2", "Bob"),
        },
        SourceEvent::Like {
            user: user("u3", "Cara"),
            count: 3,
        },
        SourceEvent::Share {
            user: user("u4", "Dan"),
        },
        SourceEvent::Likes(1),
    ];

    let mut controller = ConnectionController::new(factory(events)).expect("runtime");
    let mut state = SessionState::default();
    state.set_notices(live_chat_core::NoticeFilter {
        join: true,
        like: false,
        share: false,
    });
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");

    assert!(pump(&mut controller, &mut state, |s| s.stats().likes == 1));

    // The chat line plus the single allowed notice.
    assert_eq!(state.feed().len(), 2);
    assert!(matches!(
        state.feed().last(),
        Some(FeedItem::Notice(notice)) if notice.kind == NoticeKind::Join
    ));
}

#[test]
fn disabling_chat_capture_stops_buffering_the_feed() {
    let events = vec![
        SourceEvent::Connection(ConnectionState::Connecting),
        SourceEvent::Chat {
            user: user("u1", "Alice"),
            text: "hello".to_owned(),
        },
        SourceEvent::Join {
            user: user("u2", "Bob"),
        },
        SourceEvent::Likes(1),
    ];

    let mut controller = ConnectionController::new(factory(events)).expect("runtime");
    let mut state = SessionState::default();
    state.set_capture_chat(false);
    let ctx = egui::Context::default();
    controller.connect(&ctx, "someone");

    assert!(pump(&mut controller, &mut state, |s| s.stats().likes == 1));

    // Nothing is buffered, so reading gifts only costs no chat memory.
    assert!(state.feed().is_empty());
}

#[test]
fn config_round_trips_through_disk() {
    let dir = std::env::temp_dir().join(format!("live-chat-it-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("config.toml");

    let mut config = AppConfig::default();
    config.ui.layout.mode = LayoutMode::Vertical;
    config.ui.layout.swap();
    config.ui.layout.set_visible(PanelId::Gifts, false);
    config.ui.theme.mode = ThemeMode::Dark;
    config.ui.font_scale = 1.25;
    config.window.opacity = 0.8;
    config.ui.notices.like = false;
    config.chat.last_username = Some("someone".to_owned());

    live_chat_config::save_to(&path, &config).expect("save");
    let loaded = live_chat_config::load_from(&path).expect("load");

    assert_eq!(loaded.ui.layout.mode, LayoutMode::Vertical);
    assert_eq!(loaded.ui.layout.first(), PanelId::Gifts);
    assert!(!loaded.ui.layout.is_visible(PanelId::Gifts));
    assert_eq!(loaded.ui.theme.mode, ThemeMode::Dark);
    assert!((loaded.ui.font_scale - 1.25).abs() < f32::EPSILON);
    assert!((loaded.window.opacity - 0.8).abs() < f32::EPSILON);
    assert!(loaded.ui.notices.join);
    assert!(!loaded.ui.notices.like);
    assert!(loaded.ui.notices.share);
    assert_eq!(loaded.chat.last_username.as_deref(), Some("someone"));

    std::fs::remove_dir_all(&dir).ok();
}
