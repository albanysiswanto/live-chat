//! Android entry point for Live Chat Reader.
//!
//! The desktop binary lives at the workspace root; this crate is compiled as a
//! `cdylib` by `cargo apk2` and exports [`android_main`], the entry point that
//! `android-activity` calls from `android.app.NativeActivity`.
//!
//! All UI, configuration and networking code is shared with the desktop app.
//! The only Android-specific parts are the storage directory (Android has no
//! XDG paths), logging to logcat, and disabling the desktop-only overlay and
//! window opacity features.

#![cfg(target_os = "android")]
// `#[unsafe(no_mangle)]` on the exported entry point is the only "unsafe"
// item allowed by this crate; no unsafe blocks are used anywhere.
#![deny(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;

use live_chat_config::{AppConfig, LayoutMode, CONFIG_DIR_NAME, CONFIG_FILE_NAME};
use live_chat_core::ChatSource;
use live_chat_tiktok::TikTokSource;
use live_chat_ui::{LiveChatApp, SourceFactory};
use winit::platform::android::activity::AndroidApp;

/// Sub-directory inside the app's private files directory holding avatars.
const AVATAR_CACHE_DIR_NAME: &str = "avatars";

/// Where the app keeps its files inside Android's private storage.
#[derive(Debug, Clone)]
struct StoragePaths {
    config: PathBuf,
    avatars: PathBuf,
}

impl StoragePaths {
    /// Derive the config and avatar-cache paths from the private data folder.
    fn from_data_dir(data_dir: PathBuf) -> Self {
        let root = data_dir.join(CONFIG_DIR_NAME);
        Self {
            config: root.join(CONFIG_FILE_NAME),
            avatars: root.join(AVATAR_CACHE_DIR_NAME),
        }
    }
}

/// Android entry point, called on a dedicated native thread by
/// `android-activity`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("live-chat"),
    );

    let storage = app.internal_data_path().map(StoragePaths::from_data_dir);
    if storage.is_none() {
        tracing::warn!("private storage is unavailable; settings will not persist");
    }

    let mut config = match &storage {
        Some(paths) => live_chat_config::load_or_default_from(&paths.config),
        None => AppConfig::default(),
    };
    let first_run = storage.as_ref().is_none_or(|paths| !paths.config.exists());
    if first_run {
        // A phone screen is narrow and tall; stacked panels use it better than
        // side-by-side columns.
        config.ui.layout.mode = LayoutMode::Vertical;
    }
    // Overlay and translucency are desktop-only features.
    config.window.overlay = false;
    config.window.opacity = 1.0;

    let config_path = storage.as_ref().map(|paths| paths.config.clone());
    let cache_dir = storage.map(|paths| paths.avatars);
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        config = ?config_path,
        "starting Live Chat Reader"
    );

    let factory: SourceFactory =
        Arc::new(|| Box::new(TikTokSource::with_defaults()) as Box<dyn ChatSource>);
    let options = eframe::NativeOptions {
        android_app: Some(app),
        // Flat 2D content needs no depth, stencil or MSAA buffers.
        depth_buffer: 0,
        stencil_buffer: 0,
        multisampling: 0,
        ..Default::default()
    };

    let result = eframe::run_native(
        "live-chat",
        options,
        Box::new(move |cc| {
            let mut app = LiveChatApp::new(cc, config, factory)?;
            app.set_config_path(config_path);
            app.set_cache_dir(cache_dir);
            Ok(Box::new(app))
        }),
    );
    if let Err(err) = result {
        tracing::error!(error = %err, "eframe exited with an error");
    }
}
