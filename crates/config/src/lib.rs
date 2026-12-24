//! Persistent application settings.
//!
//! Settings live in `~/.config/live-chat/config.toml` (honouring
//! `$XDG_CONFIG_HOME`) and are restored on startup. Every field has a sensible
//! default so a missing or partially written file never prevents the app from
//! starting.

#![forbid(unsafe_code)]
#![warn(missing_docs, missing_debug_implementations)]

mod app;

pub use app::{
    AppConfig, ChatConfig, LayoutConfig, LayoutMode, NoticeConfig, PanelId, ThemeConfig, ThemeMode,
    UiConfig, WindowConfig, CONFIG_DIR_NAME, CONFIG_FILE_NAME, MAX_FONT_SCALE, MAX_OPACITY,
    MAX_SPLIT_RATIO, MAX_WINDOW_HEIGHT, MAX_WINDOW_WIDTH, MIN_FONT_SCALE, MIN_OPACITY,
    MIN_SPLIT_RATIO, MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH,
};

use std::path::{Path, PathBuf};

use thiserror::Error;

/// Errors produced while loading or storing the configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The configuration file could not be read.
    #[error("failed to read config at {path}: {source}")]
    Read {
        /// Path that was read.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The configuration file could not be written.
    #[error("failed to write config at {path}: {source}")]
    Write {
        /// Path that was written.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The configuration file exists but is not valid TOML.
    #[error("failed to parse config at {path}: {source}")]
    Parse {
        /// Path that was parsed.
        path: PathBuf,
        /// Underlying TOML error.
        source: toml::de::Error,
    },
    /// The configuration could not be serialised.
    #[error("failed to serialise config: {0}")]
    Serialize(#[from] toml::ser::Error),
    /// The home directory could not be determined.
    #[error("could not determine the user config directory")]
    NoConfigDir,
}

/// Default location of the configuration file.
///
/// Returns [`ConfigError::NoConfigDir`] when neither `$XDG_CONFIG_HOME` nor the
/// home directory can be resolved.
pub fn default_path() -> Result<PathBuf, ConfigError> {
    let dir = dirs::config_dir().ok_or(ConfigError::NoConfigDir)?;
    Ok(dir.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME))
}

/// Load the configuration from the default path.
///
/// A missing file yields [`AppConfig::default`] so a first run is silent.
pub fn load() -> Result<AppConfig, ConfigError> {
    load_from(default_path()?)
}

/// Load the configuration from `path`.
pub fn load_from(path: impl AsRef<Path>) -> Result<AppConfig, ConfigError> {
    let path = path.as_ref();
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let mut config: AppConfig =
                toml::from_str(&text).map_err(|source| ConfigError::Parse {
                    path: path.to_path_buf(),
                    source,
                })?;
            config.sanitize();
            Ok(config)
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(AppConfig::default()),
        Err(source) => Err(ConfigError::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Save the configuration to the default path, creating parent directories.
pub fn save(config: &AppConfig) -> Result<(), ConfigError> {
    save_to(default_path()?, config)
}

/// Save the configuration to `path`, creating parent directories.
pub fn save_to(path: impl AsRef<Path>, config: &AppConfig) -> Result<(), ConfigError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let text = toml::to_string_pretty(config)?;
    std::fs::write(path, text).map_err(|source| ConfigError::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Load the configuration, falling back to defaults and logging on failure.
///
/// This is what the application calls at startup: a broken config file must
/// never stop the app from opening.
#[must_use]
pub fn load_or_default() -> AppConfig {
    match default_path() {
        Ok(path) => load_or_default_from(path),
        Err(err) => {
            tracing::warn!(error = %err, "could not load config, using defaults");
            AppConfig::default()
        }
    }
}

/// Load the configuration from an explicit `path`, falling back to defaults.
///
/// Used by platforms that receive their storage directory from the runtime
/// instead of the XDG environment (the Android build), and handy in tests.
#[must_use]
pub fn load_or_default_from(path: impl AsRef<Path>) -> AppConfig {
    let path = path.as_ref();
    match load_from(path) {
        Ok(config) => config,
        Err(err) => {
            tracing::warn!(
                error = %err,
                path = %path.display(),
                "could not load config, using defaults"
            );
            AppConfig::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_returns_defaults() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-missing-{}", std::process::id()));
        let path = dir.join("config.toml");
        let config = load_from(&path).expect("missing file is fine");
        assert_eq!(config, AppConfig::default());
    }

    #[test]
    fn round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-roundtrip-{}", std::process::id()));
        let path = dir.join("nested").join("config.toml");
        let mut config = AppConfig::default();
        config.ui.layout.mode = LayoutMode::Vertical;
        config.ui.theme.mode = ThemeMode::Light;
        config.ui.font_scale = 1.25;
        config.window.opacity = 0.85;
        config.chat.last_username = Some("@someone".to_owned());

        save_to(&path, &config).expect("save works");
        let loaded = load_from(&path).expect("load works");
        assert_eq!(loaded, config);

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_toml_is_reported() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "this is not toml = = =").unwrap();

        let err = load_from(&path).expect_err("must fail");
        assert!(matches!(err, ConfigError::Parse { .. }));

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn default_path_ends_with_expected_file() {
        let path = default_path().expect("config dir exists");
        assert!(path.ends_with(Path::new(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME)));
    }

    #[test]
    fn load_or_default_from_reads_an_explicit_path() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-explicit-{}", std::process::id()));
        let path = dir.join("config.toml");
        let mut config = AppConfig::default();
        config.ui.layout.mode = LayoutMode::Vertical;
        save_to(&path, &config).expect("save works");

        assert_eq!(load_or_default_from(&path), config);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_or_default_from_falls_back_on_corruption() {
        let dir = std::env::temp_dir().join(format!("lc-cfg-fallback-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "broken = = =").unwrap();

        assert_eq!(load_or_default_from(&path), AppConfig::default());
        // The broken file is left alone so the user can inspect it.
        assert!(path.exists());

        std::fs::remove_dir_all(&dir).ok();
    }
}
