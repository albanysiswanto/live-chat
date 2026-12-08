//! Theme and typography handling.

use egui::{Color32, FontId, Style, Theme, ThemePreference};
use live_chat_config::{ThemeMode, UiConfig};

/// Map the persisted theme mode onto egui's preference.
#[must_use]
pub fn theme_preference(mode: ThemeMode) -> ThemePreference {
    match mode {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
    }
}

/// The untouched dark and light styles captured once at startup.
///
/// egui keeps a separate [`Style`] per theme, and [`egui::Context::style`] only
/// returns the one for the *active* theme. Rebuilding both themes from a single
/// captured style would therefore paint the light theme with dark visuals, so
/// both are captured up front and scaled independently.
#[derive(Debug, Clone)]
pub struct BaseStyles {
    dark: Style,
    light: Style,
}

impl BaseStyles {
    /// Capture the current dark and light styles from `ctx`.
    #[must_use]
    pub fn capture(ctx: &egui::Context) -> Self {
        Self {
            dark: (*ctx.style_of(Theme::Dark)).clone(),
            light: (*ctx.style_of(Theme::Light)).clone(),
        }
    }

    /// Build a pair of base styles from explicit values, for tests.
    #[must_use]
    pub fn new(dark: Style, light: Style) -> Self {
        Self { dark, light }
    }

    /// The captured style for `theme`.
    #[must_use]
    pub fn style(&self, theme: Theme) -> &Style {
        match theme {
            Theme::Dark => &self.dark,
            Theme::Light => &self.light,
        }
    }
}

/// Apply the persisted look and feel to `ctx`.
///
/// `base` holds the untouched styles captured at startup; every call rebuilds
/// both themes from it so repeated applications never compound the font scale.
/// `opacity` is the window transparency (`1.0` = fully opaque).
pub fn apply(ctx: &egui::Context, base: &BaseStyles, ui: &UiConfig, opacity: f32) {
    ctx.set_theme(theme_preference(ui.theme.mode));

    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    for theme in [Theme::Dark, Theme::Light] {
        let mut style = base.style(theme).clone();
        scale(&mut style, ui.font_scale);

        let fill = style.visuals.panel_fill;
        style.visuals.panel_fill =
            Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), alpha);
        ctx.set_style_of(theme, style);
    }
}

/// Scale every font and the spacing that depends on it.
fn scale(style: &mut Style, font_scale: f32) {
    for font_id in style.text_styles.values_mut() {
        font_id.size = (font_id.size * font_scale).max(6.0);
    }
    style.spacing.item_spacing.y = 6.0 * font_scale;
    style.spacing.button_padding = egui::vec2(8.0, 4.0) * font_scale;
}

/// Colour used for a user name, derived from the name so it stays stable.
#[must_use]
pub fn user_color(name: &str) -> Color32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let hue = (hash % 360) as f32 / 360.0;
    egui::ecolor::Hsva::new(hue, 0.55, 0.95, 1.0).into()
}

/// Background of a raised card, derived from the panel fill.
///
/// The alpha of `panel_fill` is preserved so cards stay consistent with the
/// configured window opacity.
#[must_use]
pub fn card_fill(visuals: &egui::Visuals) -> Color32 {
    let base = visuals.panel_fill;
    let (tint, amount) = if visuals.dark_mode {
        (Color32::from_gray(255), 0.07)
    } else {
        (Color32::from_gray(0), 0.05)
    };
    let mixed = base.lerp_to_gamma(tint, amount);
    Color32::from_rgba_premultiplied(mixed.r(), mixed.g(), mixed.b(), base.a())
}

/// Font used for the small avatar placeholder initial.
#[must_use]
pub fn avatar_font(size: f32) -> FontId {
    FontId::proportional(size * 0.45)
}

#[cfg(test)]
mod tests {
    use super::*;
    use live_chat_config::ThemeConfig;

    #[test]
    fn theme_preference_maps_every_mode() {
        assert_eq!(theme_preference(ThemeMode::System), ThemePreference::System);
        assert_eq!(theme_preference(ThemeMode::Light), ThemePreference::Light);
        assert_eq!(theme_preference(ThemeMode::Dark), ThemePreference::Dark);
    }

    #[test]
    fn user_colour_is_stable_and_distinct() {
        assert_eq!(user_color("alice"), user_color("alice"));
        assert_ne!(user_color("alice"), user_color("bob"));
    }

    #[test]
    fn apply_scales_fonts_without_compounding() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        let body = base.style(Theme::Dark).text_styles[&egui::TextStyle::Body].size;

        let ui = UiConfig {
            font_scale: 1.5,
            ..UiConfig::default()
        };
        apply(&ctx, &base, &ui, 1.0);
        let scaled = ctx.style_of(Theme::Dark).text_styles[&egui::TextStyle::Body].size;
        assert!((scaled - body * 1.5).abs() < 0.01);

        // Applying again must not multiply twice.
        apply(&ctx, &base, &ui, 1.0);
        let again = ctx.style_of(Theme::Dark).text_styles[&egui::TextStyle::Body].size;
        assert!((again - scaled).abs() < 0.01);
    }

    #[test]
    fn apply_sets_theme_preference() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        let ui = UiConfig {
            theme: ThemeConfig {
                mode: ThemeMode::Light,
            },
            ..UiConfig::default()
        };
        apply(&ctx, &base, &ui, 1.0);
        assert_eq!(ctx.theme(), Theme::Light);
    }

    #[test]
    fn light_and_dark_keep_their_own_visuals() {
        // Regression: both themes used to be rebuilt from the *active* style,
        // so switching to light mode still painted the dark palette.
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        apply(&ctx, &base, &UiConfig::default(), 1.0);

        let dark = ctx.style_of(Theme::Dark).visuals.clone();
        let light = ctx.style_of(Theme::Light).visuals.clone();
        assert!(dark.dark_mode);
        assert!(!light.dark_mode);
        assert_ne!(dark.panel_fill, light.panel_fill);
        assert!(light.panel_fill.r() > dark.panel_fill.r());
    }

    #[test]
    fn switching_theme_changes_the_active_style() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);

        let mut ui = UiConfig {
            theme: ThemeConfig {
                mode: ThemeMode::Dark,
            },
            ..UiConfig::default()
        };
        apply(&ctx, &base, &ui, 1.0);
        let dark_fill = ctx.style().visuals.panel_fill;

        ui.theme.mode = ThemeMode::Light;
        apply(&ctx, &base, &ui, 1.0);
        let light_fill = ctx.style().visuals.panel_fill;

        assert_eq!(ctx.theme(), Theme::Light);
        assert_ne!(dark_fill, light_fill);
        assert!(light_fill.r() > dark_fill.r());
    }

    #[test]
    fn apply_bakes_opacity_into_the_panel_fill() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        let ui = UiConfig::default();

        apply(&ctx, &base, &ui, 1.0);
        let opaque = ctx.style_of(Theme::Dark).visuals.panel_fill;
        assert_eq!(opaque.a(), 255);

        apply(&ctx, &base, &ui, 0.5);
        let half = ctx.style_of(Theme::Dark).visuals.panel_fill;
        assert!((i32::from(half.a()) - 128).abs() <= 1);

        // The colour channels must not drift between applications.
        apply(&ctx, &base, &ui, 1.0);
        assert_eq!(ctx.style_of(Theme::Dark).visuals.panel_fill, opaque);
    }

    #[test]
    fn card_fill_follows_the_theme() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        apply(&ctx, &base, &UiConfig::default(), 1.0);

        let dark = card_fill(&ctx.style_of(Theme::Dark).visuals);
        let light = card_fill(&ctx.style_of(Theme::Light).visuals);
        assert!(dark.r() > ctx.style_of(Theme::Dark).visuals.panel_fill.r());
        assert!(light.r() < ctx.style_of(Theme::Light).visuals.panel_fill.r());
    }
}
