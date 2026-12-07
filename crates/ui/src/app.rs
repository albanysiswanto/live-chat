//! The eframe application: header, settings and the two feed panels.

use std::time::{Duration, Instant};

use egui::{Align, Color32, Layout, RichText};
use live_chat_config::{
    AppConfig, LayoutMode, PanelId, ThemeMode, MAX_FONT_SCALE, MAX_OPACITY, MAX_SPLIT_RATIO,
    MIN_FONT_SCALE, MIN_OPACITY, MIN_SPLIT_RATIO,
};
use live_chat_core::model::ConnectionState;
use live_chat_core::source::SourceEvent;
use live_chat_core::{normalize_username, SessionState};

use crate::avatar::AvatarCache;
use crate::connection::{ConnectionController, SourceFactory};
use crate::theme;
use crate::widgets;

/// How often the configuration is written to disk after a change.
const SAVE_INTERVAL: Duration = Duration::from_secs(2);

/// Minimum width/height a panel may be resized to.
const MIN_PANEL_SIZE: f32 = 140.0;

/// The live-chat reader window.
pub struct LiveChatApp {
    config: AppConfig,
    state: SessionState,
    controller: ConnectionController,
    avatars: AvatarCache,
    base_style: egui::Style,
    username_input: String,
    show_settings: bool,
    scroll_to_bottom: bool,
    style_dirty: bool,
    config_dirty: bool,
    last_save: Instant,
    pending_auto_connect: bool,
    last_connection: ConnectionState,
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
        let base_style = (*cc.egui_ctx.style()).clone();
        Self::build(config, factory, base_style)
    }

    /// Build the application with an explicit base style.
    ///
    /// # Errors
    ///
    /// Returns an error when the Tokio runtime used for networking cannot be
    /// created.
    pub fn build(
        config: AppConfig,
        factory: SourceFactory,
        base_style: egui::Style,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let controller = ConnectionController::new(factory)?;
        let username_input = config.chat.last_username.clone().unwrap_or_default();
        let pending_auto_connect = config.chat.auto_connect && !username_input.is_empty();
        Ok(Self {
            config,
            state: SessionState::default(),
            controller,
            avatars: AvatarCache::default(),
            base_style,
            username_input,
            show_settings: false,
            scroll_to_bottom: false,
            style_dirty: true,
            config_dirty: false,
            last_save: Instant::now(),
            pending_auto_connect,
            last_connection: ConnectionState::Idle,
            config_path: None,
        })
    }

    /// Override where the configuration is written.
    ///
    /// `None` (the default) means `~/.config/live-chat/config.toml`. Tests use
    /// this to avoid touching the real file.
    pub fn set_config_path(&mut self, path: Option<std::path::PathBuf>) {
        self.config_path = path;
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

    fn header(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::new()
            .fill(ctx.style().visuals.panel_fill)
            .inner_margin(egui::Margin::symmetric(12, 8));
        egui::TopBottomPanel::top("header")
            .frame(frame)
            .show(ctx, |ui| {
                self.header_row(ui);
                ui.add_space(8.0);
                self.stats_row(ui);
            });
    }

    /// Brand, connection controls and status, on one aligned line.
    fn header_row(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Live Chat Reader").strong().size(15.0));
            ui.add_space(14.0);

            ui.label(RichText::new("TikTok user").small().weak());
            let edit = widgets::text_field(ui, &mut self.username_input, "username", 180.0);
            let submitted = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            if self.controller.is_connected() {
                if ui.button("Disconnect").clicked() {
                    self.disconnect();
                }
            } else if ui.button("Connect").clicked() || submitted {
                self.connect(ui.ctx());
            }

            let (text, colour) = self.status();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("⚙")
                    .on_hover_text("Layout, theme and appearance")
                    .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                ui.add_space(6.0);
                widgets::status_pill(ui, &text, colour);
            });
        });
    }

    /// Four equally wide statistic cards on a fixed grid.
    fn stats_row(&mut self, ui: &mut egui::Ui) {
        let stats = self.state.stats();
        let gap = 8.0;
        let card = ((ui.available_width() - gap * 3.0) / 4.0).max(90.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            widgets::stat_card(
                ui,
                "👁",
                "Viewers",
                widgets::format_count(stats.viewers),
                card,
            );
            widgets::stat_card(
                ui,
                "📈",
                "Peak",
                widgets::format_count(stats.peak_viewers),
                card,
            );
            widgets::stat_card(ui, "❤", "Likes", widgets::format_count(stats.likes), card);
            widgets::stat_card(
                ui,
                "💎",
                "Diamonds",
                widgets::format_count(stats.diamonds),
                card,
            );
        });
    }

    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut open = self.show_settings;
        egui::Window::new("Settings")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(340.0)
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
                            if ui.button("⇄ Swap").clicked() {
                                self.config.ui.layout.swap();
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
        let layout = self.config.ui.layout.clone();
        let visible: Vec<PanelId> = [layout.first(), layout.second()]
            .into_iter()
            .filter(|panel| layout.is_visible(*panel))
            .collect();
        let frame = Self::panel_frame(ctx);

        match visible.as_slice() {
            [] => {
                egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new("All panels are hidden — enable one in settings.").weak(),
                        );
                    });
                });
            }
            [only] => {
                let only = *only;
                egui::CentralPanel::default()
                    .frame(frame)
                    .show(ctx, |ui| self.draw_panel(ui, only));
            }
            [first, second] => {
                let (first, second) = (*first, *second);
                let ratio = layout.split_ratio;
                match layout.mode {
                    LayoutMode::Horizontal => {
                        let available = ctx.available_rect().width().max(1.0);
                        let response = egui::SidePanel::left("panel-first")
                            .frame(frame)
                            .resizable(true)
                            .default_width(available * ratio)
                            .width_range(MIN_PANEL_SIZE..=(available - MIN_PANEL_SIZE).max(160.0))
                            .show(ctx, |ui| self.draw_panel(ui, first));
                        self.remember_ratio(response.response.rect.width() / available, ratio);
                        egui::CentralPanel::default()
                            .frame(Self::panel_frame(ctx))
                            .show(ctx, |ui| self.draw_panel(ui, second));
                    }
                    LayoutMode::Vertical => {
                        let available = ctx.available_rect().height().max(1.0);
                        let response = egui::TopBottomPanel::top("panel-first")
                            .frame(frame)
                            .resizable(true)
                            .default_height(available * ratio)
                            .height_range(MIN_PANEL_SIZE..=(available - MIN_PANEL_SIZE).max(160.0))
                            .show(ctx, |ui| self.draw_panel(ui, first));
                        self.remember_ratio(response.response.rect.height() / available, ratio);
                        egui::CentralPanel::default()
                            .frame(Self::panel_frame(ctx))
                            .show(ctx, |ui| self.draw_panel(ui, second));
                    }
                }
            }
            _ => {}
        }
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
                &self.base_style,
                &self.config.ui,
                self.config.window.opacity,
            );
            self.style_dirty = false;
        }

        if self.pending_auto_connect {
            self.pending_auto_connect = false;
            self.connect(ctx);
        }

        self.controller.drain_into(&mut self.state);
        self.avatars.poll(ctx);

        if *self.state.connection() != self.last_connection {
            self.last_connection = self.state.connection().clone();
            tracing::info!(state = %self.last_connection.label(), "connection state changed");
        }

        self.header(ctx);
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
    use live_chat_core::model::{GiftEvent, User};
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
        let mut app =
            LiveChatApp::build(AppConfig::default(), factory, egui::Style::default()).expect("app");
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
        assert_eq!(app.state().chat().len(), 1);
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
}
