//! The eframe application: header, settings and the two feed panels.

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use egui::{Align, Color32, Layout, RichText};
use live_chat_config::{
    AppConfig, LayoutMode, PanelId, ThemeMode, MAX_FONT_SCALE, MAX_OPACITY, MAX_SPLIT_RATIO,
    MIN_FONT_SCALE, MIN_OPACITY, MIN_SPLIT_RATIO,
};
use live_chat_core::model::ConnectionState;
use live_chat_core::source::SourceEvent;
use live_chat_core::{normalize_username, NoticeFilter, SessionState};

use crate::avatar::AvatarCache;
use crate::connection::{ConnectionController, SourceFactory};
use crate::glyphs;
use crate::keyboard;
use crate::theme::{self, BaseStyles};
use crate::widgets;

/// How often the configuration is written to disk after a change.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);

/// Smallest a panel may be resized to before the split is abandoned.
///
/// Two panels narrower than this show so few characters that a single
/// full-width panel is the better use of a tiny window.
const MIN_PANEL_SIZE: f32 = 120.0;

/// Space the split needs on top of two panels before it is worth splitting.
const PANEL_GAP: f32 = 24.0;

/// Below this width the toolbar switches to its two-row compact form.
const COMPACT_TOOLBAR_WIDTH: f32 = 560.0;

/// Below this width the brand is dropped so the controls keep their room.
const BRAND_MIN_WIDTH: f32 = 420.0;

/// Wide-toolbar labels for the two panel toggles, formatted once.
///
/// The toolbar is redrawn every frame, so building these with `format!` each
/// time would allocate for text that never changes.
static CHAT_TOGGLE: LazyLock<String> = LazyLock::new(|| format!("{} Chat", glyphs::CHAT));
static GIFTS_TOGGLE: LazyLock<String> = LazyLock::new(|| format!("{} Gifts", glyphs::GIFTS));
/// Wide-toolbar label for the overlay toggle.
static OVERLAY_TOGGLE: LazyLock<String> = LazyLock::new(|| format!("{} Overlay", glyphs::OVERLAY));

/// The overlay settings currently applied to the viewport.
///
/// Viewport commands are only sent when this changes, so a steady frame costs
/// nothing more than a comparison of two booleans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OverlayState {
    /// The window is pinned above every other window.
    floating: bool,
    /// Clicks fall through to whatever is below the window.
    passthrough: bool,
}

/// Click-through is wanted exactly while the overlay is on and unfocused.
///
/// Focus is what makes the window usable: `Alt+Tab` brings it back, and the
/// next frame turns click-through off again.
fn passthrough(overlay: bool, focused: bool) -> bool {
    overlay && !focused
}

/// Whether the platform supports the floating overlay and window opacity.
///
/// Android has no always-on-top/click-through window mode and its surface is
/// always opaque, so those controls are hidden there. The desktop build keeps
/// both features unchanged.
const DESKTOP_WINDOW_FEATURES: bool = !cfg!(target_os = "android");

/// Whether username entry uses the built-in touch keyboard.
///
/// Android's winit backend does not expose soft-keyboard text events, so the
/// phone build shows an in-app keyboard instead of an `egui::TextEdit`.
const TOUCH_KEYBOARD: bool = cfg!(target_os = "android");

/// How the two visible panels are arranged for the current window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrangement {
    /// Side by side.
    Horizontal,
    /// Stacked.
    Vertical,
    /// The window is too small to split; only the first panel is shown.
    Single,
}

/// Pick the arrangement that fits `width × height`.
///
/// The preferred mode wins while it fits; otherwise the other orientation is
/// tried, and a window too small for either shows a single panel instead of
/// squeezing two unusable slivers.
fn arrangement(mode: LayoutMode, width: f32, height: f32) -> Arrangement {
    let needed = MIN_PANEL_SIZE * 2.0 + PANEL_GAP;
    let fits_horizontal = width >= needed;
    let fits_vertical = height >= needed;
    match mode {
        LayoutMode::Horizontal if fits_horizontal => Arrangement::Horizontal,
        LayoutMode::Horizontal if fits_vertical => Arrangement::Vertical,
        LayoutMode::Vertical if fits_vertical => Arrangement::Vertical,
        LayoutMode::Vertical if fits_horizontal => Arrangement::Horizontal,
        _ => Arrangement::Single,
    }
}

/// The live-chat reader window.
pub struct LiveChatApp {
    config: AppConfig,
    state: SessionState,
    controller: ConnectionController,
    avatars: AvatarCache,
    base_styles: BaseStyles,
    username_input: String,
    keyboard_open: bool,
    show_settings: bool,
    scroll_to_bottom: bool,
    style_dirty: bool,
    config_dirty: bool,
    last_save: Instant,
    pending_auto_connect: bool,
    last_connection: ConnectionState,
    applied_overlay: Option<OverlayState>,
    config_path: Option<std::path::PathBuf>,
}

impl std::fmt::Debug for LiveChatApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveChatApp")
            .field("config", &self.config)
            .field("state", &self.state)
            .field("controller", &self.controller)
            .finish_non_exhaustive()
    }
}

impl LiveChatApp {
    /// Build the application from an eframe creation context.
    ///
    /// # Errors
    ///
    /// Returns an error when the Tokio runtime used for networking cannot be
    /// created.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: AppConfig,
        factory: SourceFactory,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        crate::fonts::install(&cc.egui_ctx);
        let base_styles = BaseStyles::capture(&cc.egui_ctx);
        Self::build(config, factory, base_styles)
    }

    /// Build the application with explicit base styles.
    ///
    /// # Errors
    ///
    /// Returns an error when the Tokio runtime used for networking cannot be
    /// created.
    pub fn build(
        config: AppConfig,
        factory: SourceFactory,
        base_styles: BaseStyles,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let controller = ConnectionController::new(factory)?;
        let username_input = config.chat.last_username.clone().unwrap_or_default();
        let pending_auto_connect = config.chat.auto_connect && !username_input.is_empty();
        Ok(Self {
            config,
            state: SessionState::default(),
            controller,
            avatars: AvatarCache::default(),
            base_styles,
            keyboard_open: TOUCH_KEYBOARD && username_input.is_empty() && !pending_auto_connect,
            username_input,
            show_settings: false,
            scroll_to_bottom: false,
            style_dirty: true,
            config_dirty: false,
            last_save: Instant::now(),
            pending_auto_connect,
            last_connection: ConnectionState::Idle,
            applied_overlay: None,
            config_path: None,
        })
    }

    /// Override where the configuration is written.
    ///
    /// `None` (the default) means `~/.config/live-chat/config.toml`. Android
    /// passes its private storage path, and tests use this to avoid touching
    /// the real file.
    pub fn set_config_path(&mut self, path: Option<std::path::PathBuf>) {
        self.config_path = path;
    }

    /// Override where profile pictures are cached on disk.
    ///
    /// `None` disables the disk layer (the default constructor already uses
    /// `~/.cache/live-chat/avatars` on desktop). Android passes its private app
    /// cache directory because XDG paths do not exist there.
    pub fn set_cache_dir(&mut self, dir: Option<std::path::PathBuf>) {
        self.avatars = AvatarCache::new(dir);
    }

    /// Current configuration, for tests and for the host application.
    #[must_use]
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Current aggregated session state.
    #[must_use]
    pub fn state(&self) -> &SessionState {
        &self.state
    }

    /// `true` while a connection is running.
    #[must_use]
    pub fn is_connected(&self) -> bool {
        self.controller.is_connected()
    }

    /// Connect to the username currently in the input field.
    pub fn connect(&mut self, ctx: &egui::Context) {
        match normalize_username(&self.username_input) {
            Ok(username) => {
                self.username_input.clone_from(&username);
                self.keyboard_open = false;
                self.state.reset_session();
                self.controller.connect(ctx, &username);
                self.config.chat.last_username = Some(username);
                self.config_dirty = true;
            }
            Err(err) => {
                self.state
                    .apply(SourceEvent::Connection(ConnectionState::Error(
                        err.to_string(),
                    )));
            }
        }
    }

    /// Re-check the live status right now.
    ///
    /// A connection attempt is the only way to learn whether a streamer is live,
    /// so this restarts the adapter for the same username and reports
    /// `Connecting` immediately instead of waiting for the next frame. Like any
    /// new connection it starts a fresh session, so the statistics and feeds
    /// reset — because the platform gives no way to resume them.
    ///
    /// When nothing is connected yet this falls back to a normal connect.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        if self.controller.is_connected() {
            self.state
                .apply(SourceEvent::Connection(ConnectionState::Connecting));
            self.controller.reconnect(ctx);
        } else if !self.username_input.trim().is_empty() {
            self.connect(ctx);
        }
    }

    /// Stop the running connection.
    pub fn disconnect(&mut self) {
        self.controller.disconnect();
        self.state
            .apply(SourceEvent::Connection(ConnectionState::Idle));
    }

    /// Persist the configuration if it changed recently.
    pub fn save_if_dirty(&mut self) {
        if !self.config_dirty || self.last_save.elapsed() < SAVE_INTERVAL {
            return;
        }
        self.config_dirty = false;
        self.last_save = Instant::now();
        self.persist();
    }

    fn persist(&self) {
        let result = match self.config_path.as_deref() {
            Some(path) => live_chat_config::save_to(path, &self.config),
            None => live_chat_config::save(&self.config),
        };
        if let Err(err) = result {
            tracing::warn!(error = %err, "could not save config");
        }
    }

    fn status(&self) -> (String, Color32) {
        let state = self.state.connection();
        let colour = match state {
            ConnectionState::Live => Color32::from_rgb(0x2e, 0xc4, 0x6b),
            ConnectionState::Connecting => Color32::from_rgb(0x3b, 0x9d, 0xf0),
            ConnectionState::Idle => Color32::from_gray(0x88),
            ConnectionState::Offline | ConnectionState::Reconnecting { .. } => {
                Color32::from_rgb(0xf0, 0x9a, 0x2e)
            }
            ConnectionState::Error(_) => Color32::from_rgb(0xe0, 0x4f, 0x4f),
        };
        (state.label(), colour)
    }

    /// Push the panel and notice preferences into the aggregator.
    ///
    /// Hiding the chat panel also stops the feed from buffering, which is the
    /// cheapest way to read gifts only: no message strings are retained at all.
    fn sync_filters(&mut self) {
        self.state.set_capture_chat(self.config.ui.layout.show_chat);
        let notices = self.config.ui.notices;
        self.state.set_notices(NoticeFilter {
            join: notices.join,
            like: notices.like,
            share: notices.share,
        });
    }

    fn header(&mut self, ctx: &egui::Context) {
        let window_height = ctx.available_rect().height();
        let frame = egui::Frame::new()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(egui::Margin::symmetric(12, 8));
        egui::TopBottomPanel::top("header")
            .frame(frame)
            .show(ctx, |ui| {
                let available = ui.available_width();
                if available >= COMPACT_TOOLBAR_WIDTH {
                    self.wide_toolbar(ui);
                    ui.add_space(8.0);
                } else {
                    self.compact_toolbar(ui, available);
                    ui.add_space(4.0);
                }
                self.stats_row(ui, window_height);
            });
    }

    /// Username input: a text field on desktop, a tap-to-open touch field on Android.
    ///
    /// Returns `true` when Enter was pressed inside the desktop field.
    fn username_field(&mut self, ui: &mut egui::Ui, width: f32) -> bool {
        if TOUCH_KEYBOARD {
            let clicked = {
                let label = if self.username_input.is_empty() {
                    RichText::new("username").weak()
                } else {
                    RichText::new(self.username_input.as_str())
                };
                let height = ui.spacing().interact_size.y.max(28.0);
                ui.add_sized([width, height], egui::Button::new(label))
                    .on_hover_text("Tap to type the TikTok username")
                    .clicked()
            };
            if clicked {
                self.keyboard_open = !self.keyboard_open;
            }
            false
        } else {
            let edit = widgets::text_field(ui, &mut self.username_input, "username", width);
            edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
        }
    }

    /// One wrapping row: brand, field, connect, toggles, status and settings.
    fn wide_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Live Chat Reader").strong().size(15.0));
            ui.add_space(14.0);
            ui.label(RichText::new("TikTok user").small().weak());

            let submitted = self.username_field(ui, 180.0);

            if self.controller.is_connected() {
                if ui.button("Disconnect").clicked() {
                    self.disconnect();
                }
                self.refresh_button(ui);
            } else if ui.button("Connect").clicked() || submitted {
                self.connect(ui.ctx());
            }

            ui.add_space(6.0);
            self.panel_toggles(ui, false);
            self.overlay_toggle(ui, false);

            let (text, colour) = self.status();
            if ui.available_width() > 200.0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.settings_button(ui);
                    ui.add_space(6.0);
                    widgets::status_pill(ui, &text, colour);
                });
            } else {
                widgets::status_pill(ui, &text, colour);
                self.settings_button(ui);
            }
        });
    }

    /// Two rows for narrow windows: controls first, then the username field.
    ///
    /// Everything wraps instead of clipping, so the window can be dragged all
    /// the way down to the smallest size the window manager allows.
    fn compact_toolbar(&mut self, ui: &mut egui::Ui, available: f32) {
        let (text, colour) = self.status();
        ui.horizontal_wrapped(|ui| {
            if available >= BRAND_MIN_WIDTH {
                ui.label(RichText::new("Live Chat Reader").strong().size(15.0));
                ui.add_space(8.0);
            }
            self.panel_toggles(ui, true);
            self.overlay_toggle(ui, true);
            ui.add_space(4.0);
            widgets::status_pill(ui, &text, colour);
            self.settings_button(ui);
        });

        ui.horizontal_wrapped(|ui| {
            // Shrink the field so it and the buttons share one line.
            let button = if self.controller.is_connected() {
                // "Disconnect" plus the icon-only refresh button.
                132.0
            } else {
                78.0
            };
            let field_width = (available - button - 12.0).clamp(70.0, 180.0);
            let submitted = self.username_field(ui, field_width);

            if self.controller.is_connected() {
                if ui.button("Disconnect").clicked() {
                    self.disconnect();
                }
                self.refresh_button(ui);
            } else if ui.button("Connect").clicked() || submitted {
                self.connect(ui.ctx());
            }
        });
    }

    /// Icon-only re-check of the live status.
    fn refresh_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .button(glyphs::REFRESH)
            .on_hover_text("Check the live status again now")
            .clicked()
        {
            self.refresh(ui.ctx());
        }
    }

    /// One-click overlay switch, kept beside the panel toggles.
    ///
    /// Like the panel toggles it drops its label in the compact toolbar, which
    /// is what keeps a narrow window on one row.
    fn overlay_toggle(&mut self, ui: &mut egui::Ui, compact: bool) {
        if !DESKTOP_WINDOW_FEATURES {
            return;
        }
        let on = self.config.window.overlay;
        let hint = if on {
            "Overlay on: floating above other windows and letting clicks through. \
             Alt+Tab to interact again"
        } else {
            "Overlay: float above other windows and let clicks through"
        };
        let text = if compact {
            glyphs::OVERLAY
        } else {
            &*OVERLAY_TOGGLE
        };
        if ui.selectable_label(on, text).on_hover_text(hint).clicked() {
            self.config.window.overlay = !on;
            self.config_dirty = true;
        }
    }

    fn settings_button(&mut self, ui: &mut egui::Ui) {
        if ui
            .button(glyphs::SETTINGS)
            .on_hover_text("Layout, theme and appearance")
            .clicked()
        {
            self.show_settings = !self.show_settings;
        }
    }

    /// One-click toggles so the reader can watch only chat or only gifts.
    ///
    /// `compact` drops the labels and keeps just the icons, which is what makes
    /// the toolbar fit on a single line in a very narrow window.
    fn panel_toggles(&mut self, ui: &mut egui::Ui, compact: bool) {
        for (panel, icon, wide, show_hint, hide_hint) in [
            (
                PanelId::Chat,
                glyphs::CHAT,
                &*CHAT_TOGGLE,
                "Show the chat panel",
                "Hide the chat panel",
            ),
            (
                PanelId::Gifts,
                glyphs::GIFTS,
                &*GIFTS_TOGGLE,
                "Show the gift panel",
                "Hide the gift panel",
            ),
        ] {
            let visible = self.config.ui.layout.is_visible(panel);
            let hint = if visible { hide_hint } else { show_hint };
            let text = if compact { icon } else { wide };
            if ui
                .selectable_label(visible, text)
                .on_hover_text(hint)
                .clicked()
            {
                self.config.ui.layout.set_visible(panel, !visible);
                self.config_dirty = true;
            }
        }
    }

    /// Statistic cards, or a compact inline summary when the window is small.
    fn stats_row(&mut self, ui: &mut egui::Ui, window_height: f32) {
        let stats = self.state.stats();
        let available = ui.available_width();
        let cards = [
            (
                glyphs::VIEWERS,
                "Viewers",
                widgets::format_count(stats.viewers),
            ),
            (
                glyphs::PEAK,
                "Peak",
                widgets::format_count(stats.peak_viewers),
            ),
            (glyphs::LIKES, "Likes", widgets::format_count(stats.likes)),
            (
                glyphs::DIAMONDS,
                "Diamonds",
                widgets::format_count(stats.diamonds),
            ),
        ];

        if widgets::use_compact_stats(available, window_height) {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (icon, label, value) in &cards {
                    widgets::stat_chip(ui, icon, label, value);
                }
            });
            return;
        }

        let columns = widgets::stat_columns(available);
        let card = widgets::stat_card_width(available, columns);
        for chunk in cards.chunks(columns) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (icon, label, value) in chunk {
                    widgets::stat_card(ui, icon, label, value, card);
                }
            });
        }
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        let width = (ctx.available_rect().width() - 24.0).clamp(180.0, 340.0);
        let height = (ctx.available_rect().height() - 32.0).max(120.0);
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .vscroll(true)
            .default_width(width)
            .max_height(height)
            .show(ctx, |ui| {
                egui::Grid::new("settings-grid")
                    .num_columns(2)
                    .spacing([14.0, 10.0])
                    .show(ui, |ui| {
                        ui.label("Layout");
                        ui.horizontal(|ui| {
                            for mode in [LayoutMode::Horizontal, LayoutMode::Vertical] {
                                if ui
                                    .selectable_label(
                                        self.config.ui.layout.mode == mode,
                                        mode.label(),
                                    )
                                    .clicked()
                                {
                                    self.config.ui.layout.mode = mode;
                                    self.config_dirty = true;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Theme");
                        ui.horizontal(|ui| {
                            for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
                                if ui
                                    .selectable_label(
                                        self.config.ui.theme.mode == mode,
                                        mode.label(),
                                    )
                                    .clicked()
                                {
                                    self.config.ui.theme.mode = mode;
                                    self.style_dirty = true;
                                    self.config_dirty = true;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Panels");
                        ui.horizontal(|ui| {
                            for panel in [PanelId::Chat, PanelId::Gifts] {
                                let mut visible = self.config.ui.layout.is_visible(panel);
                                if ui.checkbox(&mut visible, panel.label()).changed() {
                                    self.config.ui.layout.set_visible(panel, visible);
                                    self.config_dirty = true;
                                }
                            }
                            if ui.button(format!("{} Swap", glyphs::SWAP)).clicked() {
                                self.config.ui.layout.swap();
                                self.config_dirty = true;
                            }
                        });
                        ui.end_row();

                        ui.label("Notices");
                        ui.horizontal(|ui| {
                            let notices = &mut self.config.ui.notices;
                            let mut changed = ui.checkbox(&mut notices.join, "Join").changed();
                            changed |= ui.checkbox(&mut notices.like, "Like").changed();
                            changed |= ui.checkbox(&mut notices.share, "Share").changed();
                            if changed {
                                self.config_dirty = true;
                            }
                        });
                        ui.end_row();

                        ui.label("Font size");
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.ui.font_scale,
                                    MIN_FONT_SCALE..=MAX_FONT_SCALE,
                                )
                                .fixed_decimals(2),
                            )
                            .changed()
                        {
                            self.style_dirty = true;
                            self.config_dirty = true;
                        }
                        ui.end_row();

                        if DESKTOP_WINDOW_FEATURES {
                            ui.label("Opacity");
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.config.window.opacity,
                                        MIN_OPACITY..=MAX_OPACITY,
                                    )
                                    .fixed_decimals(2),
                                )
                                .changed()
                            {
                                self.style_dirty = true;
                                self.config_dirty = true;
                            }
                            ui.end_row();

                            ui.label("Overlay");
                            ui.horizontal(|ui| {
                                let mut overlay = self.config.window.overlay;
                                if ui
                                    .checkbox(&mut overlay, "Float on top")
                                    .on_hover_text(
                                        "Stays visible over other windows and lets mouse clicks \
                                         pass through to them while it is unfocused. Alt+Tab \
                                         brings it back to the front for typing and clicking.",
                                    )
                                    .changed()
                                {
                                    self.config.window.overlay = overlay;
                                    self.config_dirty = true;
                                }
                            });
                            ui.end_row();
                        }

                        ui.label("Split");
                        if ui
                            .add(
                                egui::Slider::new(
                                    &mut self.config.ui.layout.split_ratio,
                                    MIN_SPLIT_RATIO..=MAX_SPLIT_RATIO,
                                )
                                .fixed_decimals(2),
                            )
                            .changed()
                        {
                            self.config_dirty = true;
                        }
                        ui.end_row();
                    });
            });
        self.show_settings = open;
    }

    fn draw_panel(&mut self, ui: &mut egui::Ui, panel: PanelId) {
        match panel {
            PanelId::Chat => widgets::chat_panel(
                ui,
                &self.state,
                &mut self.avatars,
                &mut self.scroll_to_bottom,
            ),
            PanelId::Gifts => widgets::gifts_panel(ui, &self.state, &mut self.avatars),
        }
    }

    /// Padding and background shared by every panel.
    fn panel_frame(ctx: &egui::Context) -> egui::Frame {
        egui::Frame::new()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(egui::Margin::symmetric(10, 8))
    }

    fn panels(&mut self, ctx: &egui::Context) {
        // `LayoutConfig` is `Copy`, so this is a register-sized read: no clone
        // and no `Vec` for the visible panels, every frame.
        let layout = self.config.ui.layout;
        let frame = Self::panel_frame(ctx);
        let first = layout.first();
        let second = layout.second();

        match (layout.is_visible(first), layout.is_visible(second)) {
            (false, false) => {
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("All panels are hidden — enable one in settings.").weak(),
                        );
                    });
                });
            }
            (true, false) => {
                egui::CentralPanel::default()
                    .frame(frame)
                    .show(ctx, |ui| self.draw_panel(ui, first));
            }
            (false, true) => {
                egui::CentralPanel::default()
                    .frame(frame)
                    .show(ctx, |ui| self.draw_panel(ui, second));
            }
            (true, true) => {
                let rect = ctx.available_rect();
                let ratio = layout.split_ratio;
                match arrangement(layout.mode, rect.width(), rect.height()) {
                    Arrangement::Horizontal => {
                        let available = rect.width().max(1.0);
                        let response = egui::SidePanel::left("panel-first")
                            .frame(frame)
                            .resizable(true)
                            .default_width(available * ratio)
                            .width_range(
                                MIN_PANEL_SIZE..=(available - MIN_PANEL_SIZE).max(MIN_PANEL_SIZE),
                            )
                            .show(ctx, |ui| self.draw_panel(ui, first));
                        self.remember_ratio(response.response.rect.width() / available, ratio);
                        egui::CentralPanel::default()
                            .frame(Self::panel_frame(ctx))
                            .show(ctx, |ui| self.draw_panel(ui, second));
                    }
                    Arrangement::Vertical => {
                        let available = rect.height().max(1.0);
                        let response = egui::TopBottomPanel::top("panel-first")
                            .frame(frame)
                            .resizable(true)
                            .default_height(available * ratio)
                            .height_range(
                                MIN_PANEL_SIZE..=(available - MIN_PANEL_SIZE).max(MIN_PANEL_SIZE),
                            )
                            .show(ctx, |ui| self.draw_panel(ui, first));
                        self.remember_ratio(response.response.rect.height() / available, ratio);
                        egui::CentralPanel::default()
                            .frame(Self::panel_frame(ctx))
                            .show(ctx, |ui| self.draw_panel(ui, second));
                    }
                    Arrangement::Single => {
                        egui::CentralPanel::default()
                            .frame(frame)
                            .show(ctx, |ui| self.draw_panel(ui, first));
                    }
                }
            }
        }
    }

    /// Keep the window's stacking order and hit-testing in step with the
    /// overlay setting and the current focus.
    ///
    /// Commands are only emitted when the desired state changes, because
    /// `set_cursor_hittest` is a round trip to the display server.
    fn sync_overlay(&mut self, ctx: &egui::Context) {
        if !DESKTOP_WINDOW_FEATURES {
            return;
        }
        let focused = ctx.input(|i| i.focused);
        let wanted = OverlayState {
            floating: self.config.window.overlay,
            passthrough: passthrough(self.config.window.overlay, focused),
        };
        if self.applied_overlay == Some(wanted) {
            return;
        }
        self.applied_overlay = Some(wanted);
        tracing::debug!(
            floating = wanted.floating,
            passthrough = wanted.passthrough,
            "applying overlay state"
        );
        let level = if wanted.floating {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
        ctx.send_viewport_cmd(egui::ViewportCommand::MousePassthrough(wanted.passthrough));
    }

    fn remember_ratio(&mut self, measured: f32, previous: f32) {
        if !measured.is_finite() {
            return;
        }
        let measured = measured.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
        if (measured - previous).abs() > 0.005 {
            self.config.ui.layout.split_ratio = measured;
            self.config_dirty = true;
        }
    }

    /// Render one frame. Split out from [`eframe::App::update`] so tests can
    /// drive the UI without constructing an [`eframe::Frame`].
    pub fn frame(&mut self, ctx: &egui::Context) {
        if self.style_dirty {
            theme::apply(
                ctx,
                &self.base_styles,
                &self.config.ui,
                self.config.window.opacity,
            );
            self.style_dirty = false;
        }

        if self.pending_auto_connect {
            self.pending_auto_connect = false;
            self.connect(ctx);
        }

        self.sync_filters();
        self.sync_overlay(ctx);
        self.controller.drain_into(&mut self.state);
        self.avatars.poll(ctx);

        if *self.state.connection() != self.last_connection {
            self.last_connection = self.state.connection().clone();
            tracing::info!(state = %self.last_connection.label(), "connection state changed");
        }

        self.header(ctx);
        if TOUCH_KEYBOARD && self.keyboard_open {
            match keyboard::show(ctx, &mut self.username_input) {
                keyboard::Outcome::Submit => self.connect(ctx),
                keyboard::Outcome::Close => self.keyboard_open = false,
                keyboard::Outcome::None => {}
            }
        }
        self.settings_window(ctx);
        self.panels(ctx);

        self.save_if_dirty();

        if self.avatars.has_pending() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

impl eframe::App for LiveChatApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame(ctx);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // `theme::apply` already baked the configured opacity into
        // `panel_fill`, so the clear colour is just that colour. Re-applying
        // the alpha here would premultiply twice and darken the window.
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

impl Drop for LiveChatApp {
    fn drop(&mut self) {
        self.controller.disconnect();
        if self.config_dirty {
            self.persist();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use live_chat_core::model::{FeedItem, GiftEvent, NoticeKind, User};
    use live_chat_core::source::{ChatSource, EventSender};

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
            }
        }
    }

    fn app(events: Vec<SourceEvent>) -> LiveChatApp {
        let factory: SourceFactory = std::sync::Arc::new(move || {
            Box::new(ScriptedSource {
                events: events.clone(),
            }) as Box<dyn ChatSource>
        });
        let ctx = egui::Context::default();
        let mut app = LiveChatApp::build(AppConfig::default(), factory, BaseStyles::capture(&ctx))
            .expect("app");
        // Never touch the real ~/.config/live-chat/config.toml from a test.
        app.set_config_path(Some(
            std::env::temp_dir().join(format!("live-chat-test-{}.toml", std::process::id())),
        ));
        app
    }

    fn run_frames(app: &mut LiveChatApp, ctx: &egui::Context, frames: usize) {
        for _ in 0..frames {
            let _ = ctx.run(Default::default(), |ctx| app.frame(ctx));
        }
    }

    fn viewport(width: f32, height: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, height),
            )),
            ..Default::default()
        }
    }

    fn run_in(app: &mut LiveChatApp, ctx: &egui::Context, width: f32, height: f32) {
        let _ = ctx.run(viewport(width, height), |ctx| app.frame(ctx));
    }

    #[test]
    fn layout_mode_and_theme_are_remembered() {
        let mut app = app(Vec::new());
        app.config.ui.layout.mode = LayoutMode::Vertical;
        app.config.ui.theme.mode = ThemeMode::Dark;
        app.config.ui.layout.swap();
        app.config.ui.layout.set_visible(PanelId::Gifts, false);

        assert_eq!(app.config().ui.layout.mode, LayoutMode::Vertical);
        assert_eq!(app.config().ui.theme.mode, ThemeMode::Dark);
        assert_eq!(app.config().ui.layout.first(), PanelId::Gifts);
        assert!(!app.config().ui.layout.is_visible(PanelId::Gifts));
    }

    #[test]
    fn invalid_username_surfaces_an_error_state() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.username_input = "bad name!".to_owned();
        app.connect(&ctx);
        assert!(matches!(
            app.state().connection(),
            ConnectionState::Error(_)
        ));
        assert!(!app.is_connected());
    }

    #[test]
    fn connecting_normalises_the_username() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.username_input = "  @SomeOne ".to_owned();
        app.connect(&ctx);
        assert_eq!(app.username_input, "someone");
        assert_eq!(app.config().chat.last_username.as_deref(), Some("someone"));
        assert!(app.is_connected());
        app.disconnect();
        assert!(!app.is_connected());
    }

    #[test]
    fn events_flow_into_the_rendered_state() {
        let mut app = app(vec![
            SourceEvent::Connection(ConnectionState::Live),
            SourceEvent::Viewers(321),
            SourceEvent::Likes(9001),
            SourceEvent::Chat {
                user: User::new("1", "Nick", "nick", None),
                text: "hello".to_owned(),
            },
            SourceEvent::Gift(Box::new(GiftEvent {
                streak_id: "g1".to_owned(),
                user: User::new("1", "Nick", "nick", None),
                gift_id: "5655".to_owned(),
                gift_name: "Rose".to_owned(),
                repeat: 3,
                diamond_cost: 2,
                streak_finished: true,
            })),
        ]);

        let ctx = egui::Context::default();
        app.username_input = "someone".to_owned();
        app.connect(&ctx);

        for _ in 0..100 {
            run_frames(&mut app, &ctx, 1);
            if app.state().stats().diamonds == 6 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let stats = app.state().stats();
        assert_eq!(stats.viewers, 321);
        assert_eq!(stats.likes, 9001);
        assert_eq!(stats.diamonds, 6);
        assert_eq!(app.state().feed().len(), 1);
        assert_eq!(app.state().gifts().len(), 1);
    }

    #[test]
    fn hidden_panels_still_render() {
        let mut app = app(Vec::new());
        app.config.ui.layout.set_visible(PanelId::Chat, false);
        app.config.ui.layout.set_visible(PanelId::Gifts, false);
        let ctx = egui::Context::default();
        run_frames(&mut app, &ctx, 2);
    }

    #[test]
    fn vertical_layout_renders() {
        let mut app = app(Vec::new());
        app.config.ui.layout.mode = LayoutMode::Vertical;
        let ctx = egui::Context::default();
        run_frames(&mut app, &ctx, 2);
    }

    #[test]
    fn clear_colour_follows_the_configured_opacity() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();

        app.config.window.opacity = 1.0;
        run_frames(&mut app, &ctx, 1);
        let opaque = eframe::App::clear_color(&app, &ctx.style().visuals);
        assert!((opaque[3] - 1.0).abs() < 0.01);

        app.config.window.opacity = 0.5;
        app.style_dirty = true;
        run_frames(&mut app, &ctx, 1);
        let half = eframe::App::clear_color(&app, &ctx.style().visuals);
        assert!((half[3] - 0.5).abs() < 0.02);
    }

    #[test]
    fn switching_to_light_repaints_with_light_visuals() {
        // Regression: the light theme used to be rebuilt from the dark style,
        // so the window stayed dark after choosing "Light".
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();

        app.config.ui.theme.mode = ThemeMode::Dark;
        app.style_dirty = true;
        run_frames(&mut app, &ctx, 1);
        let dark = ctx.style().visuals.panel_fill;
        assert!(ctx.style().visuals.dark_mode);

        app.config.ui.theme.mode = ThemeMode::Light;
        app.style_dirty = true;
        run_frames(&mut app, &ctx, 1);
        let light = ctx.style().visuals.panel_fill;

        assert!(!ctx.style().visuals.dark_mode);
        assert_ne!(dark, light);
        assert!(light.r() > dark.r(), "light theme is not lighter");
    }

    #[test]
    fn arrangement_prefers_the_configured_mode() {
        assert_eq!(
            arrangement(LayoutMode::Horizontal, 1200.0, 800.0),
            Arrangement::Horizontal
        );
        assert_eq!(
            arrangement(LayoutMode::Vertical, 1200.0, 800.0),
            Arrangement::Vertical
        );
    }

    #[test]
    fn arrangement_falls_back_when_the_window_is_narrow() {
        // 200 pt wide: too narrow to split, but tall enough to stack.
        assert_eq!(
            arrangement(LayoutMode::Horizontal, 200.0, 800.0),
            Arrangement::Vertical
        );
        // 200 pt tall: too short to stack, but wide enough to split.
        assert_eq!(
            arrangement(LayoutMode::Vertical, 1200.0, 200.0),
            Arrangement::Horizontal
        );
    }

    #[test]
    fn arrangement_shows_one_panel_when_nothing_fits() {
        assert_eq!(
            arrangement(LayoutMode::Horizontal, 120.0, 120.0),
            Arrangement::Single
        );
        assert_eq!(
            arrangement(LayoutMode::Vertical, 120.0, 120.0),
            Arrangement::Single
        );
    }

    #[test]
    fn renders_at_the_smallest_window_size() {
        // The window has no minimum size, so every layout must survive a
        // 200 × 150 window without panicking or overflowing.
        for mode in [LayoutMode::Horizontal, LayoutMode::Vertical] {
            let mut app = app(Vec::new());
            app.config.ui.layout.mode = mode;
            let ctx = egui::Context::default();
            run_in(&mut app, &ctx, 200.0, 150.0);
            run_in(&mut app, &ctx, 200.0, 150.0);
        }
    }

    #[test]
    fn renders_across_a_range_of_window_sizes() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        for (width, height) in [
            (200.0, 150.0),
            (320.0, 240.0),
            (480.0, 360.0),
            (640.0, 480.0),
            (1280.0, 800.0),
            (1920.0, 1080.0),
        ] {
            run_in(&mut app, &ctx, width, height);
        }
    }

    #[test]
    fn hiding_chat_stops_buffering_messages() {
        let mut app = app(vec![
            SourceEvent::Connection(ConnectionState::Live),
            SourceEvent::Chat {
                user: User::new("1", "Nick", "nick", None),
                text: "hello".to_owned(),
            },
        ]);
        app.config.ui.layout.set_visible(PanelId::Chat, false);

        let ctx = egui::Context::default();
        app.username_input = "someone".to_owned();
        app.connect(&ctx);
        for _ in 0..50 {
            run_frames(&mut app, &ctx, 1);
            if app.state().connection() == &ConnectionState::Live {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        run_frames(&mut app, &ctx, 2);

        assert!(!app.state().captures_chat());
        assert!(app.state().feed().is_empty());
    }

    #[test]
    fn notice_preferences_reach_the_aggregator() {
        let mut app = app(Vec::new());
        app.config.ui.notices.like = false;
        app.config.ui.notices.share = false;
        let ctx = egui::Context::default();
        run_frames(&mut app, &ctx, 1);

        let filter = app.state().notices();
        assert!(filter.join);
        assert!(!filter.like);
        assert!(!filter.share);
    }

    #[test]
    fn notices_appear_in_the_feed() {
        let mut app = app(vec![
            SourceEvent::Connection(ConnectionState::Live),
            SourceEvent::Join {
                user: User::new("1", "Nick", "nick", None),
            },
            SourceEvent::Like {
                user: User::new("2", "Ada", "ada", None),
                count: 5,
            },
            SourceEvent::Share {
                user: User::new("3", "Zoe", "zoe", None),
            },
        ]);

        let ctx = egui::Context::default();
        app.username_input = "someone".to_owned();
        app.connect(&ctx);
        for _ in 0..50 {
            run_frames(&mut app, &ctx, 1);
            if app.state().feed().len() == 3 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }

        let kinds: Vec<_> = app
            .state()
            .feed()
            .iter()
            .map(|item| match item {
                FeedItem::Notice(notice) => notice.kind,
                FeedItem::Message(_) => panic!("expected a notice"),
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                NoticeKind::Join,
                NoticeKind::Like { count: 5 },
                NoticeKind::Share
            ]
        );
    }

    #[test]
    fn settings_window_renders_every_control() {
        let mut app = app(Vec::new());
        app.show_settings = true;
        let ctx = egui::Context::default();
        run_in(&mut app, &ctx, 1280.0, 800.0);
        run_in(&mut app, &ctx, 1280.0, 800.0);
        // The window must survive a window too small to hold it.
        run_in(&mut app, &ctx, 200.0, 150.0);
    }

    #[test]
    fn panel_toggles_flip_visibility() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        run_frames(&mut app, &ctx, 1);

        let before = app.config().ui.layout.is_visible(PanelId::Chat);
        app.config.ui.layout.set_visible(PanelId::Chat, !before);
        run_frames(&mut app, &ctx, 1);
        assert_eq!(app.config().ui.layout.is_visible(PanelId::Chat), !before);
    }

    #[test]
    fn passthrough_needs_both_the_overlay_and_a_lost_focus() {
        assert!(!passthrough(false, true));
        assert!(!passthrough(false, false));
        assert!(!passthrough(true, true));
        assert!(passthrough(true, false));
    }

    fn viewport_commands(
        app: &mut LiveChatApp,
        ctx: &egui::Context,
        focused: bool,
    ) -> Vec<egui::ViewportCommand> {
        let mut input = viewport(1280.0, 800.0);
        input.focused = focused;
        let output = ctx.run(input, |ctx| app.frame(ctx));
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|viewport| viewport.commands.clone())
            .unwrap_or_default()
    }

    #[test]
    fn the_overlay_floats_and_lets_clicks_through() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.config.window.overlay = true;

        let commands = viewport_commands(&mut app, &ctx, false);
        assert!(commands.contains(&egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::AlwaysOnTop
        )));
        assert!(commands.contains(&egui::ViewportCommand::MousePassthrough(true)));

        // Gaining focus (Alt+Tab) must hand the mouse back to the window.
        let commands = viewport_commands(&mut app, &ctx, true);
        assert!(commands.contains(&egui::ViewportCommand::MousePassthrough(false)));

        // The commands are sent once: a quiet frame emits neither.
        let quiet = viewport_commands(&mut app, &ctx, true);
        assert!(!quiet
            .iter()
            .any(|cmd| matches!(cmd, egui::ViewportCommand::MousePassthrough(_))));
    }

    #[test]
    fn turning_the_overlay_off_restores_a_normal_window() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.config.window.overlay = true;
        assert!(viewport_commands(&mut app, &ctx, false)
            .contains(&egui::ViewportCommand::MousePassthrough(true)));

        app.config.window.overlay = false;
        let commands = viewport_commands(&mut app, &ctx, false);
        assert!(commands.contains(&egui::ViewportCommand::WindowLevel(
            egui::WindowLevel::Normal
        )));
        assert!(commands.contains(&egui::ViewportCommand::MousePassthrough(false)));
    }

    fn wait_for<F: Fn(&LiveChatApp) -> bool>(app: &mut LiveChatApp, ctx: &egui::Context, done: F) {
        for _ in 0..100 {
            run_frames(app, ctx, 1);
            if done(app) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the expected state never arrived");
    }

    fn live_app() -> (LiveChatApp, egui::Context) {
        let mut app = app(vec![
            SourceEvent::Connection(ConnectionState::Live),
            SourceEvent::Likes(42),
        ]);
        let ctx = egui::Context::default();
        app.username_input = "someone".to_owned();
        app.connect(&ctx);
        wait_for(&mut app, &ctx, |app| {
            app.state().stats().likes == 42 && app.is_connected()
        });
        (app, ctx)
    }

    #[test]
    fn refresh_restarts_the_same_connection() {
        let (mut app, ctx) = live_app();
        app.username_input = "@SomeoneElse".to_owned();

        app.refresh(&ctx);

        // The running username wins over a half-edited input field.
        assert_eq!(app.controller.username(), Some("someone"));
        assert_eq!(app.config().chat.last_username.as_deref(), Some("someone"));
        assert!(app.is_connected());
        // A new attempt is a new session, exactly like pressing Connect.
        assert_eq!(app.state().stats().likes, 0);
        wait_for(&mut app, &ctx, |app| {
            app.state().stats().likes == 42 && app.is_connected()
        });
    }

    #[test]
    fn refresh_without_a_connection_connects_the_input() {
        let mut app = app(Vec::new());
        let ctx = egui::Context::default();
        app.refresh(&ctx);
        assert!(!app.is_connected());

        app.username_input = " @SomeOne ".to_owned();
        app.refresh(&ctx);
        assert_eq!(app.username_input, "someone");
        assert!(app.is_connected());
    }

    #[test]
    fn refresh_reports_connecting_immediately() {
        let (mut app, ctx) = live_app();
        app.refresh(&ctx);
        assert_eq!(app.state().connection(), &ConnectionState::Connecting);
    }
}
