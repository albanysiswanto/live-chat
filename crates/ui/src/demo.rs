//! A scripted [`ChatSource`] used by `live-chat --demo`.
//!
//! It replays a plausible stream so the interface can be explored (and
//! screenshotted) without a live TikTok broadcast. It never touches the
//! network.

use std::time::Duration;

use async_trait::async_trait;
use live_chat_core::model::{ConnectionState, GiftEvent, User};
use live_chat_core::source::{ChatSource, EventSender, SourceEvent};

/// A fake streamer that keeps emitting chat, gifts and viewer updates.
#[derive(Debug, Default, Clone, Copy)]
pub struct DemoSource;

const CHAT: &[(&str, &str, &str)] = &[
    ("u1", "Rina", "halo semua 👋"),
    ("u2", "Budi", "keren banget suaranya kak ✨"),
    ("u3", "Sinta", "dari mana nih viewers? 🌏"),
    ("u4", "Agus", "semangat terus ya kak 💪🔥"),
    ("u5", "Maya", "request lagu dong 🎶🎤"),
    ("u6", "Dimas", "baru mampir, mantap 🚀"),
    ("u7", "Putri", "jangan lupa minum air ya 🥤"),
    ("u8", "Eko", "giftnya banyak juga 😮🍕"),
    ("u9", "Lia", "aku dari Surabaya 🇮🇩"),
    ("u10", "𝓝𝓸𝓿𝓪", "suaranya jernih banget 🎧"),
];

const JOINERS: &[(&str, &str)] = &[
    ("u11", "Nadia"),
    ("u12", "Rizky"),
    ("u13", "Wulan"),
    ("u14", "Bayu"),
];

const LIKERS: &[(&str, &str, u32)] = &[("u2", "Budi", 12), ("u5", "Maya", 4), ("u9", "Lia", 30)];

const SHARERS: &[(&str, &str)] = &[("u3", "Sinta"), ("u7", "Putri")];

const GIFTS: &[(&str, &str, u32)] = &[
    ("5655", "Rose", 1),
    ("5827", "TikTok", 1),
    ("5655", "Rose", 5),
    ("6104", "Finger Heart", 3),
    ("5655", "Rose", 10),
    ("5827", "TikTok", 1),
];

fn user(id: &str, nickname: &str) -> User {
    User::new(id, nickname, nickname.to_lowercase(), None)
}

#[async_trait]
impl ChatSource for DemoSource {
    fn name(&self) -> &'static str {
        "Demo"
    }

    async fn run(self: Box<Self>, _username: String, tx: EventSender) {
        if tx
            .send(SourceEvent::Connection(ConnectionState::Connecting))
            .is_err()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
        if tx
            .send(SourceEvent::Connection(ConnectionState::Live))
            .is_err()
        {
            return;
        }

        let mut viewers = 1_240u64;
        let mut likes = 8_400u64;
        let mut chat_index = 0usize;
        let mut gift_index = 0usize;
        let mut notice_index = 0usize;

        loop {
            viewers = viewers.saturating_add(3);
            likes = likes.saturating_add(17);
            if tx.send(SourceEvent::Viewers(viewers)).is_err()
                || tx.send(SourceEvent::Likes(likes)).is_err()
            {
                return;
            }

            let (id, nickname, text) = CHAT[chat_index % CHAT.len()];
            chat_index += 1;
            if tx
                .send(SourceEvent::Chat {
                    user: user(id, nickname),
                    text: text.to_owned(),
                })
                .is_err()
            {
                return;
            }

            // Interleave the activity notices so every feed kind is visible.
            let notice = match notice_index % 4 {
                0 => {
                    let (id, nickname) = JOINERS[notice_index / 4 % JOINERS.len()];
                    Some(SourceEvent::Join {
                        user: user(id, nickname),
                    })
                }
                1 => {
                    let (id, nickname, count) = LIKERS[notice_index / 4 % LIKERS.len()];
                    Some(SourceEvent::Like {
                        user: user(id, nickname),
                        count: count.into(),
                    })
                }
                2 => {
                    let (id, nickname) = SHARERS[notice_index / 4 % SHARERS.len()];
                    Some(SourceEvent::Share {
                        user: user(id, nickname),
                    })
                }
                _ => None,
            };
            notice_index += 1;
            if let Some(event) = notice {
                if tx.send(event).is_err() {
                    return;
                }
            }

            if chat_index % 3 == 0 {
                let (gift_id, gift_name, repeat) = GIFTS[gift_index % GIFTS.len()];
                gift_index += 1;
                let streak_id = format!("demo-{gift_index}");
                // Emit the streak growing, then finishing, so the UI shows the
                // same merge behaviour as a real stream.
                for step in 1..=repeat {
                    let event = GiftEvent {
                        streak_id: streak_id.clone(),
                        user: user("u2", "Budi"),
                        gift_id: gift_id.to_owned(),
                        gift_name: gift_name.to_owned(),
                        repeat: step,
                        diamond_cost: 1,
                        streak_finished: step == repeat,
                    };
                    if tx.send(SourceEvent::Gift(Box::new(event))).is_err() {
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(120)).await;
                }
            }

            tokio::time::sleep(Duration::from_millis(700)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, Context, FontId, Rect};

    /// A private-use code point that no font in the stack covers, so epaint
    /// draws its replacement glyph (a white square) and we can find that square
    /// in the atlas again.
    const ABSENT: char = '\u{e000}';

    /// Top-left and bottom-right corner of a glyph in the font atlas.
    type Cell = ([u16; 2], [u16; 2]);

    /// Atlas cell of every glyph the string lays out as.
    fn atlas_cells(ctx: &Context, text: &str) -> Vec<(char, Cell)> {
        ctx.fonts_mut(|fonts| {
            let galley =
                fonts.layout_no_wrap(text.to_owned(), FontId::proportional(14.0), Color32::WHITE);
            galley
                .rows
                .iter()
                .flat_map(|row| row.glyphs.iter())
                .map(|glyph| (glyph.chr, (glyph.uv_rect.min, glyph.uv_rect.max)))
                .collect()
        })
    }

    /// Every string the demo replays must render as real glyphs.
    ///
    /// A character no font covers is drawn as epaint's replacement square, which
    /// is the "komentar beremoji jadi kotak" that was reported. This walks all
    /// the demo text so adding an uncovered emoji or nickname to the script
    /// fails here rather than on a user's screen.
    #[test]
    fn the_demo_never_draws_a_tofu_box() {
        let ctx = Context::default();
        ctx.set_fonts(crate::fonts::definitions(crate::fonts::SYSTEM_FALLBACKS).0);
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                ..Default::default()
            },
            |_| {},
        );

        let mut absent = [0u8; 4];
        let replacement = atlas_cells(&ctx, ABSENT.encode_utf8(&mut absent))[0].1;
        // The math font carries decorative nicknames, but it is an optional
        // system fallback, so do not demand it where a distribution lacks it.
        let math_font = std::path::Path::new(crate::fonts::SYSTEM_FALLBACKS[0]).is_file();

        let mut samples: Vec<&str> = Vec::new();
        for (_, nickname, text) in CHAT {
            samples.push(nickname);
            samples.push(text);
        }
        samples.extend(JOINERS.iter().map(|(_, nickname)| *nickname));
        samples.extend(LIKERS.iter().map(|(_, nickname, _)| *nickname));
        samples.extend(SHARERS.iter().map(|(_, nickname)| *nickname));
        samples.extend(GIFTS.iter().map(|(_, gift, _)| *gift));

        let mut boxes = Vec::new();
        for sample in &samples {
            for (chr, cell) in atlas_cells(&ctx, sample) {
                if cell != replacement {
                    continue;
                }
                if ('\u{1d400}'..='\u{1d7ff}').contains(&chr) && !math_font {
                    continue;
                }
                boxes.push(format!("{chr} (U+{:04X}) in {sample:?}", chr as u32));
            }
        }

        assert!(
            boxes.is_empty(),
            "the demo would draw these as boxes: {boxes:?}"
        );
    }
}
