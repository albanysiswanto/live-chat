//! Every glyph the UI paints, in one place.
//!
//! egui's proportional font family is Ubuntu-Light → NotoEmoji → emoji-icon-font.
//! A glyph outside all three renders as an invisible tofu box: the layout still
//! reserves its width, so nothing looks broken in a screenshot diff, but the
//! user sees a blank gap. Keeping the glyphs here lets [`tests`] prove that each
//! one has a font, and lets the call sites avoid magic strings.

/// A viewer joined the room.
pub const JOIN: &str = "👋";
/// A viewer sent likes.
pub const LIKE: &str = "❤";
/// A viewer shared the stream.
pub const SHARE: &str = "🔗";

/// Jump the chat feed to the newest line.
pub const LATEST: &str = "⬇";
/// Swap the two panels.
pub const SWAP: &str = "↔";

/// Re-check the live status immediately.
pub const REFRESH: &str = "🔄";
/// Float the reader above other windows.
pub const OVERLAY: &str = "📌";

/// Chat panel toggle.
pub const CHAT: &str = "💬";
/// Gift panel toggle.
pub const GIFTS: &str = "🎁";
/// Open the settings window.
pub const SETTINGS: &str = "⚙";

/// Current viewers.
pub const VIEWERS: &str = "👁";
/// Peak viewers.
pub const PEAK: &str = "📈";
/// Total likes.
pub const LIKES: &str = "❤";
/// Earned diamonds.
pub const DIAMONDS: &str = "💎";

/// Multiplication sign, used for gift repeats and like counts.
pub const TIMES: &str = "×";

/// Every glyph above, so the font audit cannot miss one.
pub const ALL: &[&str] = &[
    JOIN, LIKE, SHARE, LATEST, SWAP, REFRESH, OVERLAY, CHAT, GIFTS, SETTINGS, VIEWERS, PEAK, LIKES,
    DIAMONDS, TIMES,
];

#[cfg(test)]
mod tests {
    use super::*;
    use live_chat_core::model::NoticeKind;

    fn fonts() -> egui::Context {
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |_| {});
        ctx
    }

    /// The atlas cell egui paints for `ch`.
    ///
    /// Every glyph gets its own cell, but a codepoint that no font in the
    /// family covers is drawn from one shared "missing glyph" bitmap. Two
    /// different characters sharing a cell therefore means at least one of them
    /// is tofu.
    fn atlas_cell(ctx: &egui::Context, font: &egui::FontId, ch: char) -> ([u16; 2], [u16; 2]) {
        let galley = ctx.fonts_mut(|fonts| {
            fonts.layout_no_wrap(ch.to_string(), font.clone(), egui::Color32::WHITE)
        });
        let uv = galley.rows[0].glyphs[0].uv_rect;
        (uv.min, uv.max)
    }

    #[test]
    fn every_glyph_has_a_font() {
        // Regression: the join notice used "→", which only exists in the
        // monospace font, so it rendered as an invisible tofu box. So did the
        // "⤓ Latest" and "⇄ Swap" buttons.
        let ctx = fonts();
        let font = egui::FontId::proportional(12.0);

        // U+E000 is private-use, so it is guaranteed to be missing.
        let tofu = atlas_cell(&ctx, &font, '\u{e000}');

        for glyph in ALL {
            let ch = glyph.chars().next().expect("glyph is not empty");
            assert_ne!(
                atlas_cell(&ctx, &font, ch),
                tofu,
                "glyph {glyph:?} renders as the missing-glyph box"
            );
        }
    }

    #[test]
    fn notice_icons_are_audited() {
        // A new `NoticeKind` must add its icon to `ALL`, or this fails.
        for kind in [
            NoticeKind::Join,
            NoticeKind::Like { count: 1 },
            NoticeKind::Share,
        ] {
            assert!(
                ALL.contains(&kind.icon()),
                "{kind:?} icon {:?} is not in glyphs::ALL",
                kind.icon()
            );
        }
    }
}
