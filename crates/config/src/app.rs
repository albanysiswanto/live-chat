//! The configuration data model.

use serde::{Deserialize, Serialize};

/// Directory (inside the XDG config dir) that holds the settings.
pub const CONFIG_DIR_NAME: &str = "live-chat";
/// Name of the settings file.
pub const CONFIG_FILE_NAME: &str = "config.toml";

/// Smallest accepted font scale.
pub const MIN_FONT_SCALE: f32 = 0.7;
/// Largest accepted font scale.
pub const MAX_FONT_SCALE: f32 = 2.0;
/// Smallest accepted window opacity.
pub const MIN_OPACITY: f32 = 0.3;
/// Largest accepted window opacity.
pub const MAX_OPACITY: f32 = 1.0;
/// Smallest accepted split ratio.
pub const MIN_SPLIT_RATIO: f32 = 0.15;
/// Largest accepted split ratio.
pub const MAX_SPLIT_RATIO: f32 = 0.85;
/// Smallest accepted window width in logical pixels.
///
/// The layout is responsive down to this size, so the window manager is free to
/// shrink the window as far as the user wants.
pub const MIN_WINDOW_WIDTH: f32 = 200.0;
/// Smallest accepted window height in logical pixels.
pub const MIN_WINDOW_HEIGHT: f32 = 150.0;
/// Largest accepted window width in logical pixels.
pub const MAX_WINDOW_WIDTH: f32 = 7680.0;
/// Largest accepted window height in logical pixels.
pub const MAX_WINDOW_HEIGHT: f32 = 4320.0;

/// How the chat and gift panels are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    /// Chat and gifts side by side.
    #[default]
    Horizontal,
    /// Chat and gifts stacked.
    Vertical,
}

impl LayoutMode {
    /// Toggle between the two modes.
    pub fn toggle(&mut self) {
        *self = match self {
            Self::Horizontal => Self::Vertical,
            Self::Vertical => Self::Horizontal,
        };
    }

    /// Human readable label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }
}

/// Which theme the application should use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the desktop environment.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ThemeMode {
    /// Human readable label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// Identifier of a movable panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelId {
    /// The live chat panel.
    Chat,
    /// The gift panel.
    Gifts,
}

impl PanelId {
    /// Human readable label.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Chat => "Chat",
            Self::Gifts => "Gifts",
        }
    }

    /// The other panel.
    #[must_use]
    pub fn other(self) -> Self {
        match self {
            Self::Chat => Self::Gifts,
            Self::Gifts => Self::Chat,
        }
    }
}

/// Panel arrangement, visibility and split.
///
/// `Copy` because the UI reads it on every frame: it is a handful of small
/// values, so a copy is cheaper than a borrow dance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutConfig {
    /// Horizontal or vertical arrangement.
    pub mode: LayoutMode,
    /// Left-to-right (or top-to-bottom) panel order.
    pub order: [PanelId; 2],
    /// Fraction of the space given to the first panel in [`Self::order`].
    pub split_ratio: f32,
    /// Whether the chat panel is shown.
    pub show_chat: bool,
    /// Whether the gift panel is shown.
    pub show_gifts: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            mode: LayoutMode::Horizontal,
            order: [PanelId::Chat, PanelId::Gifts],
            split_ratio: 0.6,
            show_chat: true,
            show_gifts: true,
        }
    }
}

impl LayoutConfig {
    /// Panel rendered first.
    #[must_use]
    pub fn first(&self) -> PanelId {
        self.order[0]
    }

    /// Panel rendered second.
    #[must_use]
    pub fn second(&self) -> PanelId {
        self.order[1]
    }

    /// Swap the two panels.
    pub fn swap(&mut self) {
        self.order.swap(0, 1);
    }

    /// Whether `panel` is currently visible.
    #[must_use]
    pub fn is_visible(&self, panel: PanelId) -> bool {
        match panel {
            PanelId::Chat => self.show_chat,
            PanelId::Gifts => self.show_gifts,
        }
    }

    /// Show or hide `panel`.
    pub fn set_visible(&mut self, panel: PanelId, visible: bool) {
        match panel {
            PanelId::Chat => self.show_chat = visible,
            PanelId::Gifts => self.show_gifts = visible,
        }
    }

    /// Number of visible panels.
    #[must_use]
    pub fn visible_count(&self) -> usize {
        usize::from(self.show_chat) + usize::from(self.show_gifts)
    }

    /// Clamp the split ratio into the accepted range.
    pub fn sanitize(&mut self) {
        if !self.split_ratio.is_finite() {
            self.split_ratio = LayoutConfig::default().split_ratio;
        }
        self.split_ratio = self.split_ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
        if self.order[0] == self.order[1] {
            self.order = LayoutConfig::default().order;
        }
    }
}

/// Theme selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ThemeConfig {
    /// Light, dark or follow the system.
    pub mode: ThemeMode,
}

/// Which room activity notices appear in the feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoticeConfig {
    /// Show "viewer joined" notices.
    pub join: bool,
    /// Show "viewer liked" notices.
    pub like: bool,
    /// Show "viewer shared" notices.
    pub share: bool,
}

impl Default for NoticeConfig {
    fn default() -> Self {
        Self {
            join: true,
            like: true,
            share: true,
        }
    }
}

impl NoticeConfig {
    /// `true` when at least one notice kind is enabled.
    #[must_use]
    pub fn any_enabled(&self) -> bool {
        self.join || self.like || self.share
    }
}

/// Look and feel of the interface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    /// Panel arrangement.
    pub layout: LayoutConfig,
    /// Theme selection.
    pub theme: ThemeConfig,
    /// Activity notices shown in the feed.
    pub notices: NoticeConfig,
    /// Multiplier applied to every font size.
    pub font_scale: f32,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            layout: LayoutConfig::default(),
            theme: ThemeConfig::default(),
            notices: NoticeConfig::default(),
            font_scale: 1.0,
        }
    }
}

impl UiConfig {
    /// Clamp every numeric field into its accepted range.
    pub fn sanitize(&mut self) {
        self.layout.sanitize();
        if !self.font_scale.is_finite() {
            self.font_scale = 1.0;
        }
        self.font_scale = self.font_scale.clamp(MIN_FONT_SCALE, MAX_FONT_SCALE);
    }
}

/// Window geometry and transparency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    /// Initial width in logical pixels.
    pub width: f32,
    /// Initial height in logical pixels.
    pub height: f32,
    /// Background opacity, `1.0` being fully opaque.
    ///
    /// Desktop-only: the Android build always renders at full opacity.
    pub opacity: f32,
    /// Restore the last window size on startup.
    pub remember_size: bool,
    /// Keep the window above every other window and let the pointer pass
    /// through it unless it has focus.
    ///
    /// Desktop-only: the Android build ignores this flag and hides the
    /// overlay controls, because Android has no click-through window mode.
    pub overlay: bool,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1100.0,
            height: 720.0,
            opacity: 1.0,
            remember_size: true,
            overlay: false,
        }
    }
}

impl WindowConfig {
    /// Clamp every numeric field into its accepted range.
    pub fn sanitize(&mut self) {
        if !self.width.is_finite() {
            self.width = WindowConfig::default().width;
        }
        if !self.height.is_finite() {
            self.height = WindowConfig::default().height;
        }
        self.width = self.width.clamp(MIN_WINDOW_WIDTH, MAX_WINDOW_WIDTH);
        self.height = self.height.clamp(MIN_WINDOW_HEIGHT, MAX_WINDOW_HEIGHT);
        if !self.opacity.is_finite() {
            self.opacity = 1.0;
        }
        self.opacity = self.opacity.clamp(MIN_OPACITY, MAX_OPACITY);
    }
}

/// Chat related preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatConfig {
    /// Last username that was connected, pre-filled on startup.
    pub last_username: Option<String>,
    /// Connect automatically when a username is remembered.
    pub auto_connect: bool,
    /// Number of chat lines kept in memory.
    pub buffer_capacity: usize,
}

impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            last_username: None,
            auto_connect: false,
            buffer_capacity: 500,
        }
    }
}

impl ChatConfig {
    /// Clamp every numeric field into its accepted range.
    pub fn sanitize(&mut self) {
        self.buffer_capacity = self.buffer_capacity.clamp(50, 5_000);
        if let Some(name) = &self.last_username {
            if name.trim().is_empty() {
                self.last_username = None;
            }
        }
    }
}

/// Root of the persisted configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    /// Interface settings.
    pub ui: UiConfig,
    /// Window settings.
    pub window: WindowConfig,
    /// Chat settings.
    pub chat: ChatConfig,
}

impl AppConfig {
    /// Clamp every field into its accepted range.
    ///
    /// Called after deserialising so a hand-edited file cannot put the UI into
    /// an unusable state.
    pub fn sanitize(&mut self) {
        self.ui.sanitize();
        self.window.sanitize();
        self.chat.sanitize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let config = AppConfig::default();
        assert_eq!(config.ui.layout.mode, LayoutMode::Horizontal);
        assert_eq!(config.ui.theme.mode, ThemeMode::System);
        assert_eq!(config.ui.font_scale, 1.0);
        assert_eq!(config.window.opacity, 1.0);
        assert_eq!(config.chat.buffer_capacity, 500);
        assert_eq!(config.ui.layout.visible_count(), 2);
    }

    #[test]
    fn layout_swap_and_visibility() {
        let mut layout = LayoutConfig::default();
        assert_eq!(layout.first(), PanelId::Chat);
        layout.swap();
        assert_eq!(layout.first(), PanelId::Gifts);
        assert_eq!(layout.second(), PanelId::Chat);

        layout.set_visible(PanelId::Gifts, false);
        assert!(!layout.is_visible(PanelId::Gifts));
        assert_eq!(layout.visible_count(), 1);
    }

    #[test]
    fn layout_mode_toggles() {
        let mut mode = LayoutMode::Horizontal;
        mode.toggle();
        assert_eq!(mode, LayoutMode::Vertical);
        mode.toggle();
        assert_eq!(mode, LayoutMode::Horizontal);
    }

    #[test]
    fn sanitize_clamps_out_of_range_values() {
        let mut config = AppConfig::default();
        config.ui.font_scale = 99.0;
        config.window.opacity = -3.0;
        config.ui.layout.split_ratio = 0.0;
        config.chat.buffer_capacity = 1;
        config.sanitize();

        assert_eq!(config.ui.font_scale, MAX_FONT_SCALE);
        assert_eq!(config.window.opacity, MIN_OPACITY);
        assert_eq!(config.ui.layout.split_ratio, MIN_SPLIT_RATIO);
        assert_eq!(config.chat.buffer_capacity, 50);
    }

    #[test]
    fn sanitize_repairs_duplicate_panel_order() {
        let mut config = AppConfig::default();
        config.ui.layout.order = [PanelId::Chat, PanelId::Chat];
        config.sanitize();
        assert_eq!(config.ui.layout.order, [PanelId::Chat, PanelId::Gifts]);
    }

    #[test]
    fn sanitize_drops_blank_username() {
        let mut config = AppConfig::default();
        config.chat.last_username = Some("   ".to_owned());
        config.sanitize();
        assert_eq!(config.chat.last_username, None);
    }

    #[test]
    fn partial_toml_uses_defaults_for_missing_keys() {
        let config: AppConfig = toml::from_str("[ui]\nfont_scale = 1.5\n").unwrap();
        assert_eq!(config.ui.font_scale, 1.5);
        assert_eq!(config.ui.layout.mode, LayoutMode::Horizontal);
        assert_eq!(config.window.width, WindowConfig::default().width);
    }

    #[test]
    fn serialises_to_readable_toml() {
        let text = toml::to_string_pretty(&AppConfig::default()).unwrap();
        assert!(text.contains("[ui.layout]"));
        assert!(text.contains("mode = \"horizontal\""));
        assert!(text.contains("mode = \"system\""));
    }

    #[test]
    fn notices_default_to_all_enabled() {
        let config = AppConfig::default();
        assert!(config.ui.notices.join);
        assert!(config.ui.notices.like);
        assert!(config.ui.notices.share);
        assert!(config.ui.notices.any_enabled());
    }

    #[test]
    fn notices_round_trip_through_toml() {
        let mut config = AppConfig::default();
        config.ui.notices.like = false;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("[ui.notices]"));

        let parsed: AppConfig = toml::from_str(&text).unwrap();
        assert!(!parsed.ui.notices.like);
        assert!(parsed.ui.notices.join);
    }

    #[test]
    fn missing_notice_keys_fall_back_to_enabled() {
        let config: AppConfig = toml::from_str("[ui.notices]\njoin = false\n").unwrap();
        assert!(!config.ui.notices.join);
        assert!(config.ui.notices.like);
        assert!(config.ui.notices.share);
    }

    #[test]
    fn window_size_can_shrink_to_the_minimum() {
        let mut config = AppConfig::default();
        config.window.width = 10.0;
        config.window.height = 10.0;
        config.sanitize();
        assert_eq!(config.window.width, MIN_WINDOW_WIDTH);
        assert_eq!(config.window.height, MIN_WINDOW_HEIGHT);
    }

    #[test]
    fn window_size_is_capped_at_the_maximum() {
        let mut config = AppConfig::default();
        config.window.width = 99_999.0;
        config.window.height = 99_999.0;
        config.sanitize();
        assert_eq!(config.window.width, MAX_WINDOW_WIDTH);
        assert_eq!(config.window.height, MAX_WINDOW_HEIGHT);
    }

    #[test]
    fn overlay_is_off_by_default_and_round_trips() {
        assert!(!AppConfig::default().window.overlay);

        let mut config = AppConfig::default();
        config.window.overlay = true;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("overlay = true"));

        let parsed: AppConfig = toml::from_str(&text).unwrap();
        assert!(parsed.window.overlay);
    }

    #[test]
    fn a_config_without_the_overlay_key_still_loads() {
        // Files written by 0.2.1 and earlier have no `overlay` key at all.
        let config: AppConfig = toml::from_str("[window]\nwidth = 800.0\nopacity = 0.6\n").unwrap();
        assert_eq!(config.window.width, 800.0);
        assert!(!config.window.overlay);
    }
}
