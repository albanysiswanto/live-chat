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

/// Apply the persisted look and feel to `ctx`.
///
/// `base` is the untouched style captured at startup; every call rebuilds the
/// style from it so repeated applications never compound the font scale.
/// `opacity` is the window transparency (`1.0` = fully opaque).
pub fn apply(ctx: &egui::Context, base: &Style, ui: &UiConfig, opacity: f32) {
    ctx.set_theme(theme_preference(ui.theme.mode));

    let mut style = base.clone();
    for font_id in style.text_styles.values_mut() {
        font_id.size = (font_id.size * ui.font_scale).max(6.0);
    }
    style.spacing.item_spacing.y = 6.0 * ui.font_scale;
    style.spacing.button_padding = egui::vec2(8.0, 4.0) * ui.font_scale;

    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    for theme in [Theme::Light, Theme::Dark] {
        let mut themed = style.clone();
        let fill = themed.visuals.panel_fill;
        themed.visuals.panel_fill =
            Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), alpha);
        ctx.set_style_of(theme, themed);
    }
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
        let base = (*ctx.style()).clone();
        let body = base.text_styles[&egui::TextStyle::Body].size;

        let ui = UiConfig {
            font_scale: 1.5,
            ..UiConfig::default()
        };
        apply(&ctx, &base, &ui, 1.0);
        let scaled = ctx.style().text_styles[&egui::TextStyle::Body].size;
        assert!((scaled - body * 1.5).abs() < 0.01);

        // Applying again must not multiply twice.
        apply(&ctx, &base, &ui, 1.0);
        let again = ctx.style().text_styles[&egui::TextStyle::Body].size;
        assert!((again - scaled).abs() < 0.01);
    }

    #[test]
    fn apply_sets_theme_preference() {
        let ctx = egui::Context::default();
        let base = (*ctx.style()).clone();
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
    fn apply_bakes_opacity_into_the_panel_fill() {
        let ctx = egui::Context::default();
        let base = (*ctx.style()).clone();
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
}
