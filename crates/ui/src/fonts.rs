//! The font stack: bundled emoji plus the system fonts that fill the gaps.
//!
//! egui ships a *subset* of Noto Emoji — enough for the icons the widget set
//! draws, but its whole font family covers only 556 of the 866 most common
//! emoji, so a chat message containing 🍿, 🥺 or 🪿 used to render as a blank
//! box. The obvious fix, loading the system emoji font, does not work on
//! Debian and Ubuntu: the only one installed is `NotoColorEmoji.ttf`, a CBDT
//! bitmap font, and epaint rasterises glyph outlines with `ab_glyph`, which
//! cannot read those bitmaps.
//!
//! So a monochrome Noto Emoji is compiled into the binary. It is read straight
//! out of the executable's read-only pages ([`FontData::from_static`]), which
//! means it costs no anonymous memory per process and is shared by every copy
//! that runs. The same font renders no matter what the distribution ships.
//!
//! Decorative nicknames are a second gap: `𝓝𝓸𝓿𝓪` lives in the Mathematical
//! Alphanumeric Symbols block, which the bundled text fonts do not cover. There
//! is no portable way to ship every script, so a short list of fonts that are
//! almost always present is appended as fallback, and anything that is missing
//! is simply skipped.

use egui::{FontData, FontDefinitions, FontFamily};

/// Monochrome Noto Emoji, instanced at weight 400.
///
/// Licensed under the SIL Open Font License 1.1; see `assets/NotoEmoji-OFL.txt`.
const EMOJI: &[u8] = include_bytes!("../assets/NotoEmoji-Regular.ttf");

/// Name the bundled emoji font is registered under.
const EMOJI_NAME: &str = "live-chat-emoji";

/// Fonts the bundled families leave gaps in, most specific first.
///
/// Every entry is a plain `.ttf` file: epaint can open a `.ttc` collection but
/// the CJK families are 19 MiB each, which is far too much memory to spend on
/// the off chance that a nickname is in Chinese.
#[cfg(not(target_os = "android"))]
pub(crate) const SYSTEM_FALLBACKS: &[&str] = &[
    // U+1D400..U+1D7FF, the "fancy font" block nicknames are written in.
    "/usr/share/fonts/truetype/noto/NotoSansMath-Regular.ttf",
    // Cyrillic, Thai, Arabic, Devanagari, arrows, box drawing, dingbats.
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    // Arabic and Cyrillic again, for systems without DejaVu.
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
];

/// Android ships its fonts in `/system/fonts` and none of the desktop paths
/// exist there. Only the compact symbol and math faces are listed: the CJK
/// collections would cost tens of megabytes for a rare nickname, so they are
/// deliberately left out to keep the resident set small.
#[cfg(target_os = "android")]
pub(crate) const SYSTEM_FALLBACKS: &[&str] = &[
    // U+1D400..U+1D7FF, the "fancy font" block nicknames are written in.
    "/system/fonts/NotoSansMath-Regular.ttf",
    // Arrows, dingbats, box drawing and other symbols.
    "/system/fonts/NotoSansSymbols-Regular.ttf",
    "/system/fonts/NotoSansSymbols2-Regular.ttf",
];

/// Build the font definitions, using `fallbacks` as the system font candidates.
///
/// Returns the definitions and the names of the fallback fonts that were
/// actually added, which makes the behaviour testable without touching the
/// real font directories.
#[must_use]
pub fn definitions(fallbacks: &[&str]) -> (FontDefinitions, Vec<String>) {
    let mut definitions = FontDefinitions::default();
    definitions
        .font_data
        .insert(EMOJI_NAME.to_owned(), FontData::from_static(EMOJI).into());

    let mut added = Vec::new();
    for (index, path) in fallbacks.iter().enumerate() {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        let name = format!("live-chat-fallback-{index}");
        definitions
            .font_data
            .insert(name.clone(), FontData::from_owned(bytes).into());
        added.push(name);
    }

    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let Some(order) = definitions.families.get_mut(&family) else {
            continue;
        };
        // egui's own partial emoji fonts would win over the bundled one, and
        // mixing two emoji fonts in one line looks inconsistent.
        order.retain(|name| name != "NotoEmoji-Regular" && name != "emoji-icon-font");
        order.push(EMOJI_NAME.to_owned());
        order.extend(added.iter().cloned());
    }

    (definitions, added)
}

/// Install the font stack on `ctx`.
///
/// Must run before the first frame, otherwise egui has already laid out text
/// with the default fonts.
pub fn install(ctx: &egui::Context) {
    let (definitions, added) = definitions(SYSTEM_FALLBACKS);
    tracing::debug!(fallbacks = ?added, "installing font stack");
    ctx.set_fonts(definitions);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Run the context once so fonts are built, then report the glyphs it can
    /// actually draw.
    fn glyph_coverage(ctx: &egui::Context, sample: &str) -> Vec<char> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1024.0, 768.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |_| {});

        ctx.fonts_mut(|fonts| {
            let font = egui::FontId::proportional(14.0);
            sample
                .chars()
                .filter(|ch| !ch.is_whitespace() && fonts.has_glyphs(&font, &ch.to_string()))
                .collect()
        })
    }

    fn installed_context(fallbacks: &[&str]) -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(definitions(fallbacks).0);
        ctx
    }

    /// The bug the bundled font fixes: chat emoji that egui's own subset lacks.
    #[test]
    fn bundled_emoji_covers_the_common_emoji() {
        let ctx = installed_context(&[]);
        let sample = "🍕🍺🚀🥺🧿🦄🌮🥑🍿🎉👍🏽❤👨‍👩‍👧🇮🇩";
        let missing = glyph_coverage(&ctx, sample);

        let expected = sample.chars().filter(|ch| !ch.is_whitespace()).count();
        assert_eq!(
            missing.len(),
            expected,
            "these emoji still have no glyph: {:?}",
            sample
                .chars()
                .filter(|ch| !missing.contains(ch) && !ch.is_whitespace())
                .collect::<String>()
        );
    }

    /// The emoji font must not shadow the text fonts: ordinary text still uses
    /// Ubuntu Light, which keeps the layout metrics unchanged.
    #[test]
    fn installing_fonts_keeps_the_text_fonts() {
        let (definitions, _) = definitions(&[]);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let order = &definitions.families[&family];
            assert_eq!(
                order.first().map(String::as_str),
                Some(if family == FontFamily::Proportional {
                    "Ubuntu-Light"
                } else {
                    "Hack"
                })
            );
            assert_eq!(order.last().map(String::as_str), Some(EMOJI_NAME));
        }
    }

    /// A missing fallback file is skipped instead of aborting the install, so a
    /// distribution without Noto Latin still starts.
    #[test]
    fn missing_fallback_files_are_skipped() {
        let (definitions, added) =
            definitions(&["/nonexistent/does-not-exist.ttf", SYSTEM_FALLBACKS[0]]);
        assert!(added.len() <= 1);
        assert!(!definitions.font_data.contains_key("live-chat-fallback-0"));
        for name in &added {
            assert!(definitions.font_data.contains_key(name));
        }
    }

    /// Decorative nicknames are the third reported problem.
    #[test]
    fn decorative_nicknames_have_glyphs_when_the_math_font_exists() {
        if !std::path::Path::new(SYSTEM_FALLBACKS[0]).exists() {
            return;
        }
        let ctx = installed_context(&SYSTEM_FALLBACKS[..1]);
        let sample = "𝓝𝓸𝓿𝓪𝕹𝖔𝖛𝖆𝟗";
        assert_eq!(glyph_coverage(&ctx, sample).len(), sample.chars().count());
    }
}
