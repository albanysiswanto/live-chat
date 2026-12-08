//! `live-chat` — a TikTok LIVE reader for Linux.
//!
//! Wires the configuration, the TikTok adapter and the egui front-end together.

#![forbid(unsafe_code)]

use std::sync::Arc;

use live_chat_core::ChatSource;
use live_chat_tiktok::TikTokSource;
use live_chat_ui::{DemoSource, LiveChatApp, SourceFactory};
use tracing_subscriber::EnvFilter;

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_env("LIVE_CHAT_LOG").unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    let config = live_chat_config::load_or_default();
    match live_chat_config::default_path() {
        Ok(path) => tracing::info!(path = %path.display(), "using config"),
        Err(err) => tracing::warn!(error = %err, "no config directory"),
    }

    let demo = std::env::args().any(|arg| arg == "--demo");
    let factory: SourceFactory = if demo {
        tracing::info!("running with the scripted demo source");
        Arc::new(|| Box::new(DemoSource) as Box<dyn ChatSource>)
    } else {
        Arc::new(|| Box::new(TikTokSource::with_defaults()) as Box<dyn ChatSource>)
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([config.window.width, config.window.height])
            // No minimum size: the layout degrades gracefully all the way down
            // to the smallest window the window manager allows.
            .with_title("Live Chat Reader")
            .with_transparent(true),
        // The reader draws flat 2D content: no depth, stencil or MSAA buffers
        // are needed, and skipping them keeps the GPU footprint minimal.
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };

    eframe::run_native(
        "live-chat",
        options,
        Box::new(move |cc| {
            let app = LiveChatApp::new(cc, config, factory)?;
            Ok(Box::new(app))
        }),
    )
}
