//! A steady-state memory guard.
//!
//! The interface is designed to hold a bounded working set: the chat feed keeps
//! only the newest messages, gift streaks are merged instead of appended, the
//! avatar cache evicts, and the overlay only talks to the compositor when its
//! state actually changes. This test fills those buffers and then keeps
//! rendering; the resident set must stop growing.
//!
//! The check reads `/proc/self/statm`, so it only runs on Linux.

#![cfg(target_os = "linux")]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use live_chat_config::AppConfig;
use live_chat_core::model::{ConnectionState, GiftEvent, User};
use live_chat_core::source::{ChatSource, EventSender, SourceEvent};
use live_chat_ui::theme::BaseStyles;
use live_chat_ui::{LiveChatApp, SourceFactory};

/// Resident pages (each page is 4 KiB on x86-64/aarch64 Linux).
fn resident_pages() -> u64 {
    let statm = std::fs::read_to_string("/proc/self/statm").expect("read /proc/self/statm");
    statm
        .split_whitespace()
        .nth(1)
        .expect("rss field")
        .parse()
        .expect("rss is numeric")
}

/// Pushes far more events than the buffers can hold, then stays connected.
struct FloodSource;

#[async_trait]
impl ChatSource for FloodSource {
    fn name(&self) -> &'static str {
        "flood"
    }

    async fn run(self: Box<Self>, _username: String, tx: EventSender) {
        if tx
            .send(SourceEvent::Connection(ConnectionState::Live))
            .is_err()
        {
            return;
        }
        let user = |id: String, name: &str| User::new(id, name, name, None);
        for index in 0..3_000u32 {
            let nickname = format!("viewer{index}");
            let events = [
                SourceEvent::Chat {
                    user: user(format!("u{index}"), &nickname),
                    text: format!("message number {index} 🎉"),
                },
                SourceEvent::Gift(Box::new(GiftEvent {
                    streak_id: format!("s{index}"),
                    user: user(format!("g{index}"), &nickname),
                    gift_id: "5655".to_owned(),
                    gift_name: "Rose".to_owned(),
                    repeat: 1,
                    diamond_cost: 1,
                    streak_finished: true,
                })),
            ];
            for event in events {
                if tx.send(event).is_err() {
                    return;
                }
            }
        }
        // Stay alive so the controller keeps reporting "live".
        tx.closed().await;
    }
}

fn render_frames(app: &mut LiveChatApp, ctx: &egui::Context, frames: usize) {
    let input = egui::RawInput::default();
    for _ in 0..frames {
        let _ = ctx.run(input.clone(), |ctx| app.frame(ctx));
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_long_frame_loop_keeps_memory_flat() {
    let ctx = egui::Context::default();
    let factory: SourceFactory = Arc::new(|| Box::new(FloodSource) as Box<dyn ChatSource>);
    let config_path = std::env::temp_dir().join("live-chat-memory-guard.toml");
    let _ = std::fs::remove_file(&config_path);

    let mut app = LiveChatApp::build(AppConfig::default(), factory, BaseStyles::capture(&ctx))
        .expect("app builds");
    app.set_config_path(Some(config_path.clone()));
    app.connect(&ctx);

    // Warm up: fonts, texture atlas, the 500-message feed and the gift table all
    // fill up during these frames. Growth here is expected.
    render_frames(&mut app, &ctx, 400);
    let settled = resident_pages();

    render_frames(&mut app, &ctx, 400);
    let later = resident_pages();

    let _ = std::fs::remove_file(&config_path);

    let growth_pages = later.saturating_sub(settled);
    // 256 pages == 1 MiB of slack for allocator and atlas churn; a leak of the
    // chat buffer (500 messages) or of one texture per frame would blow past it.
    assert!(
        growth_pages < 256,
        "resident set grew by {growth_pages} pages ({:.1} MiB) after the buffers were full",
        growth_pages as f64 * 4.0 / 1024.0
    );
}
