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
        // Secondary text (diamond costs, notice verbs, hints) fades out on a
        // light panel at egui's default alpha, so it gets a boost there only.
        if !style.visuals.dark_mode {
            style.visuals.weak_text_alpha = WEAK_TEXT_ALPHA_LIGHT;
        }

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

/// Accent used for gift repeats, notice counters and other highlights.
pub const ACCENT: Color32 = Color32::from_rgb(0xf0, 0x9a, 0x2e);

/// Opacity of secondary text on a light background.
///
/// egui ships `0.6`, which composites to roughly 3:1 against a near-white
/// panel; `0.8` clears WCAG AA without losing the "secondary" feel.
pub const WEAK_TEXT_ALPHA_LIGHT: f32 = 0.8;

/// Minimum contrast ratio the theme aims for on body-sized coloured text.
///
/// WCAG AA asks for 4.5:1 at body size; every hue picked here is a decorative
/// tint rather than a brand colour, so it can always be darkened or lightened
/// until it clears that bar.
pub const MIN_CONTRAST: f32 = 4.5;

/// Hue derived from a user name, stable across sessions.
fn hue_for(name: &str) -> f32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (hash % 360) as f32 / 360.0
}

/// Colour used for a user name.
///
/// The same hue is used in both themes, but a pastel that reads on a dark panel
/// is nearly invisible on a light one, so the brightness is chosen per theme:
/// light text for dark mode, deep saturated text for light mode. The result is
/// then pushed with [`legible`] as a guarantee rather than a hope, because the
/// panel fill also depends on the configured window opacity.
#[must_use]
pub fn user_color(visuals: &egui::Visuals, name: &str) -> Color32 {
    let hue = hue_for(name);
    let color: Color32 = if visuals.dark_mode {
        egui::ecolor::Hsva::new(hue, 0.55, 0.95, 1.0).into()
    } else {
        egui::ecolor::Hsva::new(hue, 0.80, 0.14, 1.0).into()
    };
    legible(color, visuals.panel_fill)
}

/// Accent colour that stays readable on the active theme.
#[must_use]
pub fn accent(visuals: &egui::Visuals) -> Color32 {
    legible(ACCENT, visuals.panel_fill)
}

/// Text colour that reads on top of `background` (black or white).
#[must_use]
pub fn on_color(background: Color32) -> Color32 {
    if relative_luminance(background) > 0.35 {
        Color32::from_gray(0x11)
    } else {
        Color32::WHITE
    }
}

/// WCAG relative luminance of an opaque colour.
#[must_use]
pub fn relative_luminance(color: Color32) -> f32 {
    fn channel(value: u8) -> f32 {
        let v = f32::from(value) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// WCAG contrast ratio between two colours, from `1.0` (identical) to `21.0`.
#[must_use]
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Darken or lighten `color` until it clears [`MIN_CONTRAST`] against `background`.
///
/// Moving away from the background keeps the hue instead of replacing it, so a
/// palette can be defined once and still survive a theme swap.
#[must_use]
pub fn legible(color: Color32, background: Color32) -> Color32 {
    legible_with(color, background, MIN_CONTRAST)
}

/// [`legible`] with an explicit contrast target.
#[must_use]
pub fn legible_with(color: Color32, background: Color32, target: f32) -> Color32 {
    if contrast_ratio(color, background) >= target {
        return color;
    }
    let away = if relative_luminance(background) > 0.35 {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    let mut best = color;
    for step in 1..=20u8 {
        let candidate = color.lerp_to_gamma(away, f32::from(step) / 20.0);
        best = candidate;
        if contrast_ratio(candidate, background) >= target {
            break;
        }
    }
    Color32::from_rgba_premultiplied(best.r(), best.g(), best.b(), color.a())
}

/// Composite a premultiplied `top` colour over an opaque `bottom` colour.
#[must_use]
pub fn over(top: Color32, bottom: Color32) -> Color32 {
    let alpha = u32::from(top.a());
    let mix = |t: u8, b: u8| {
        let scaled = (u32::from(b) * (255 - alpha)) / 255;
        (u32::from(t) + scaled).min(255) as u8
    };
    Color32::from_rgb(
        mix(top.r(), bottom.r()),
        mix(top.g(), bottom.g()),
        mix(top.b(), bottom.b()),
    )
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
        let light = egui::Visuals::light();
        assert_eq!(user_color(&light, "alice"), user_color(&light, "alice"));
        assert_ne!(user_color(&light, "alice"), user_color(&light, "bob"));
    }

    fn names() -> Vec<String> {
        (0..256).map(|index| format!("viewer_{index}")).collect()
    }

    #[test]
    fn every_user_colour_reads_on_both_themes() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            for name in names() {
                let ink = user_color(&visuals, &name);
                let ratio = contrast_ratio(ink, visuals.panel_fill);
                assert!(
                    ratio >= MIN_CONTRAST,
                    "{name} on {:?} is only {ratio:.2}",
                    visuals.dark_mode
                );
            }
        }
    }

    #[test]
    fn weak_text_reads_on_the_light_panel() {
        let ctx = egui::Context::default();
        let base = BaseStyles::capture(&ctx);
        apply(&ctx, &base, &UiConfig::default(), 1.0);
        let visuals = &ctx.style_of(Theme::Light).visuals;
        let shown = over(visuals.weak_text_color(), visuals.panel_fill);
        let ratio = contrast_ratio(shown, visuals.panel_fill);
        assert!(ratio >= MIN_CONTRAST, "light weak text is only {ratio:.2}");
    }

    #[test]
    fn the_accent_reads_on_both_themes() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let ratio = contrast_ratio(accent(&visuals), visuals.panel_fill);
            assert!(ratio >= MIN_CONTRAST, "accent is only {ratio:.2}");
        }
        // The hue is kept rather than replaced by grey.
        let warmed = accent(&egui::Visuals::light());
        assert!(warmed.r() > warmed.b() + 40, "{warmed:?} lost its warmth");
    }

    #[test]
    fn legible_only_moves_a_colour_that_needs_it() {
        let panel = egui::Visuals::light().panel_fill;
        let already = Color32::from_gray(0x40);
        assert_eq!(legible(already, panel), already);

        let pale = Color32::from_rgb(0xf9, 0xd0, 0xaf);
        let fixed = legible(pale, panel);
        assert!(contrast_ratio(fixed, panel) >= MIN_CONTRAST);
        assert_eq!(fixed.a(), pale.a(), "the alpha must be preserved");
    }

    #[test]
    fn on_color_flips_with_the_background() {
        assert_eq!(on_color(Color32::from_gray(0xf8)), Color32::from_gray(0x11));
        assert_eq!(on_color(Color32::from_gray(0x20)), Color32::WHITE);
        for fill in [
            Color32::from_gray(0xf8),
            Color32::from_gray(0x20),
            Color32::from_rgb(0x2e, 0xc4, 0x6b),
            Color32::from_rgb(0x0d, 0x3b, 0x6e),
        ] {
            assert!(contrast_ratio(on_color(fill), fill) >= MIN_CONTRAST);
        }
    }

    #[test]
    fn over_composites_a_translucent_wash() {
        let panel = Color32::from_gray(0xf8);
        assert_eq!(over(panel, panel), panel);
        let half = Color32::from_rgba_premultiplied(0x40, 0x20, 0x10, 128);
        let blended = over(half, panel);
        assert!(blended.r() <= 0x40 + 0x7c, "{blended:?}");
        assert!(relative_luminance(blended) < relative_luminance(panel));
    }

    #[test]
    fn contrast_ratio_matches_the_wcag_extremes() {
        assert!((contrast_ratio(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(Color32::WHITE, Color32::WHITE) - 1.0).abs() < 0.01);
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
