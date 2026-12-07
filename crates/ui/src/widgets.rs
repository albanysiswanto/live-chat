//! Reusable widgets: avatars, header cards, the chat feed and the gift feed.
//!
//! Both feeds are virtualised: [`egui::ScrollArea::show_rows`] lays out only the
//! rows that are actually on screen, so a full 500-message buffer costs the same
//! as a handful of lines. That requires every row to have the same height, which
//! is also what gives the two panels their aligned grid.

use egui::{Align, Color32, Label, Layout, RichText, Sense, TextStyle, Ui, Vec2};
use live_chat_core::model::User;
use live_chat_core::SessionState;

use crate::avatar::AvatarCache;
use crate::theme::{avatar_font, card_fill, user_color};

/// Edge length of a feed avatar in points.
pub const AVATAR_SIZE: f32 = 28.0;

/// Accent used for gift repeats and other highlights.
pub const ACCENT: Color32 = Color32::from_rgb(0xf0, 0x9a, 0x2e);

/// Horizontal gap between the avatar column and the text column.
const GUTTER: f32 = 8.0;

/// Width reserved for the gift name, repeat and diamond count.
const GIFT_INFO_WIDTH: f32 = 132.0;

/// Draw a user avatar, falling back to a coloured circle with the initial.
pub fn avatar(ui: &mut Ui, cache: &mut AvatarCache, user: &User, size: f32) {
    let (rect, _response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());

    if let Some(url) = user.avatar_url.as_deref() {
        if let Some(texture) = cache.texture(ui.ctx(), url) {
            ui.painter().image(
                texture.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            return;
        }
    }

    let name = user.display_name();
    ui.painter()
        .circle_filled(rect.center(), size * 0.5, user_color(name));
    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_owned());
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initial,
        avatar_font(size),
        Color32::WHITE,
    );
}

/// Height of one feed row, derived from the current font scale.
#[must_use]
pub fn row_height(ui: &Ui) -> f32 {
    let small = ui.text_style_height(&TextStyle::Small);
    let body = ui.text_style_height(&TextStyle::Body);
    (small + body + 8.0).max(AVATAR_SIZE + 4.0)
}

/// Height of a header statistic card.
pub const STAT_CARD_HEIGHT: f32 = 44.0;

/// A rounded card showing one header statistic.
///
/// The card allocates an exact `width × STAT_CARD_HEIGHT` rectangle and paints
/// its own background, so a row of cards forms a rigid grid: no widget can
/// stretch a card and shift its neighbours. Returns the rectangle it occupied.
pub fn stat_card(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    value: impl std::fmt::Display,
    width: f32,
) -> egui::Rect {
    let (rect, _response) =
        ui.allocate_exact_size(Vec2::new(width, STAT_CARD_HEIGHT), Sense::hover());
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(8), card_fill(ui.visuals()));

    // A plain child `Ui` (rather than `scope_builder`) so the parent cursor is
    // not advanced a second time: the exact allocation above already did that.
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(10.0, 6.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    content.label(RichText::new(icon).size(15.0));
    content.add_space(6.0);
    content.vertical(|ui| {
        ui.label(RichText::new(label).small().weak());
        ui.label(RichText::new(value.to_string()).strong().size(15.0));
    });
    rect
}

/// A single-line text field whose box is exactly as tall as a standard button.
///
/// egui sizes a `TextEdit` from its font row height and a `Button` from
/// `interact_size + button_padding`, so side by side they end up a few points
/// apart. Padding the field to the button height keeps the toolbar on one line.
pub fn text_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> egui::Response {
    let pad = ui.spacing().button_padding.y.round() as i8;
    ui.add(
        egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(width)
            .margin(egui::Margin::symmetric(6, pad)),
    )
}

/// Draw a panel title bar.
///
/// Returns `true` when the optional action button was clicked.
pub fn panel_header(ui: &mut Ui, title: &str, count: usize, action: Option<&str>) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong());
        ui.label(RichText::new(count.to_string()).small().weak());
        if let Some(action) = action {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = ui.small_button(action).clicked();
            });
        }
    });
    ui.separator();
    clicked
}

/// Run `add_contents` inside an exact rectangle without moving the parent cursor.
///
/// [`Ui::scope_builder`] would shrink the allocation to whatever the content
/// happened to measure, which makes fixed columns drift; a bare child `Ui` keeps
/// every column exactly where the grid put it.
fn at_rect<R>(
    ui: &mut Ui,
    rect: egui::Rect,
    layout: Layout,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    add_contents(&mut child)
}

/// The square, vertically centred slot an avatar occupies in a feed row.
fn avatar_rect(row: egui::Rect) -> egui::Rect {
    egui::Rect::from_center_size(
        egui::pos2(row.min.x + AVATAR_SIZE * 0.5, row.center().y),
        Vec2::splat(AVATAR_SIZE),
    )
}

/// Draw the live chat feed.
///
/// The feed sticks to the newest message but pauses as soon as the user scrolls
/// up; `scroll_to_bottom` forces it back down on the next frame.
pub fn chat_panel(
    ui: &mut Ui,
    state: &SessionState,
    cache: &mut AvatarCache,
    scroll_to_bottom: &mut bool,
) {
    let chat = state.chat();
    if panel_header(ui, "Chat", chat.len(), Some("⤓ Latest")) {
        *scroll_to_bottom = true;
    }

    if chat.is_empty() {
        empty_hint(ui, "No messages yet.");
        return;
    }

    let height = row_height(ui);
    let mut area = egui::ScrollArea::vertical()
        .id_salt("chat-scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true);
    if *scroll_to_bottom {
        area = area.vertical_scroll_offset(f32::INFINITY);
        *scroll_to_bottom = false;
    }

    area.show_rows(ui, height, chat.len(), |ui, rows| {
        for index in rows {
            let Some(message) = chat.get(index) else {
                continue;
            };
            let width = ui.available_width();
            let (rect, _response) =
                ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());

            at_rect(
                ui,
                avatar_rect(rect),
                Layout::left_to_right(Align::Center),
                |ui| {
                    avatar(ui, cache, &message.user, AVATAR_SIZE);
                },
            );

            let text_rect = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + AVATAR_SIZE + GUTTER, rect.min.y),
                rect.max,
            );
            at_rect(ui, text_rect, Layout::top_down(Align::Min), |ui| {
                ui.label(
                    RichText::new(message.user.display_name())
                        .small()
                        .strong()
                        .color(user_color(message.user.display_name())),
                );
                ui.add(Label::new(&message.text).truncate())
                    .on_hover_text(&message.text);
            });
        }
    });
}

/// Draw the gift feed.
pub fn gifts_panel(ui: &mut Ui, state: &SessionState, cache: &mut AvatarCache) {
    let gifts = state.gifts();
    panel_header(ui, "Gifts", gifts.len(), None);

    if gifts.is_empty() {
        empty_hint(ui, "No gifts yet.");
        return;
    }

    let height = row_height(ui);
    egui::ScrollArea::vertical()
        .id_salt("gift-scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show_rows(ui, height, gifts.len(), |ui, rows| {
            for index in rows {
                let Some(line) = gifts.get(index) else {
                    continue;
                };
                let width = ui.available_width();
                let (rect, _response) =
                    ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let info_width = GIFT_INFO_WIDTH.min(width * 0.5);

                at_rect(
                    ui,
                    avatar_rect(rect),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        avatar(ui, cache, &line.user, AVATAR_SIZE);
                    },
                );

                let name_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x + AVATAR_SIZE + GUTTER, rect.min.y),
                    egui::pos2(rect.max.x - info_width, rect.max.y),
                );
                at_rect(ui, name_rect, Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        Label::new(
                            RichText::new(line.user.display_name())
                                .small()
                                .strong()
                                .color(user_color(line.user.display_name())),
                        )
                        .truncate(),
                    );
                });

                let info_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.max.x - info_width, rect.min.y),
                    rect.max,
                );
                at_rect(ui, info_rect, Layout::right_to_left(Align::Center), |ui| {
                    if line.diamond_cost > 0 {
                        ui.label(
                            RichText::new(format!("💎 {}", line.diamonds()))
                                .small()
                                .weak(),
                        );
                    }
                    if line.repeat > 1 {
                        ui.label(
                            RichText::new(format!("×{}", line.repeat))
                                .small()
                                .strong()
                                .color(ACCENT),
                        );
                    }
                    ui.add(Label::new(RichText::new(&line.gift_name).small()).truncate());
                });
            }
        });
}

/// Format a counter with thousands separators (`1284` → `1,284`).
#[must_use]
pub fn format_count(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Draw a coloured status pill.
pub fn status_pill(ui: &mut Ui, text: &str, colour: Color32) {
    egui::Frame::new()
        .fill(colour.gamma_multiply(0.22))
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(colour).small().strong());
        });
}

/// Centred placeholder shown by an empty feed.
fn empty_hint(ui: &mut Ui, text: &str) {
    ui.add_space(12.0);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(text).weak());
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use live_chat_core::model::{ChatMessage, ConnectionState, GiftEvent};
    use live_chat_core::source::SourceEvent;

    fn user() -> User {
        User::new("1", "Nick", "nick", None)
    }

    #[test]
    fn stat_cards_form_a_rigid_grid() {
        // Regression: a `Frame` inside a `Grid` cell made the cards staircase
        // downwards a little more on every frame.
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1100.0, 720.0),
            )),
            ..Default::default()
        };

        let mut previous: Option<Vec<egui::Rect>> = None;
        for _ in 0..3 {
            let mut rects = Vec::new();
            let _ = ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let gap = 8.0;
                    let card = ((ui.available_width() - gap * 3.0) / 4.0).max(90.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for _ in 0..4 {
                            rects.push(stat_card(ui, "👁", "Viewers", 28, card));
                        }
                    });
                });
            });

            assert_eq!(rects.len(), 4);
            let first = rects[0];
            for rect in &rects {
                assert_eq!(rect.min.y, first.min.y, "cards are not on one row");
                assert_eq!(rect.height(), STAT_CARD_HEIGHT);
            }
            for pair in rects.windows(2) {
                assert_eq!(pair[1].min.x - pair[0].min.x, first.width() + 8.0);
            }
            if let Some(previous) = &previous {
                assert_eq!(previous, &rects, "the grid moved between frames");
            }
            previous = Some(rects);
        }
    }

    #[test]
    fn chat_panel_renders_without_panicking() {
        let ctx = egui::Context::default();
        let mut state = SessionState::default();
        state.apply(SourceEvent::Connection(ConnectionState::Live));
        for i in 0..10 {
            state.apply(SourceEvent::Chat {
                user: user(),
                text: format!("message {i}"),
            });
        }

        let mut cache = AvatarCache::new(None);
        let mut scroll = false;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chat_panel(ui, &state, &mut cache, &mut scroll);
            });
        });
    }

    #[test]
    fn gifts_panel_renders_without_panicking() {
        let ctx = egui::Context::default();
        let mut state = SessionState::default();
        state.apply(SourceEvent::Gift(Box::new(GiftEvent {
            streak_id: "g1".to_owned(),
            user: user(),
            gift_id: "5655".to_owned(),
            gift_name: "Rose".to_owned(),
            repeat: 4,
            diamond_cost: 1,
            streak_finished: true,
        })));

        let mut cache = AvatarCache::new(None);
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                gifts_panel(ui, &state, &mut cache);
            });
        });
    }

    #[test]
    fn empty_panels_render_placeholders() {
        let ctx = egui::Context::default();
        let state = SessionState::default();
        let mut cache = AvatarCache::new(None);
        let mut scroll = false;
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chat_panel(ui, &state, &mut cache, &mut scroll);
                gifts_panel(ui, &state, &mut cache);
            });
        });
    }

    #[test]
    fn a_full_buffer_renders_inside_a_small_viewport() {
        let ctx = egui::Context::default();
        let mut state = SessionState::default();
        for i in 0..500 {
            state.apply(SourceEvent::Chat {
                user: user(),
                text: format!("message {i}"),
            });
        }

        let mut cache = AvatarCache::new(None);
        let mut scroll = false;
        let mut height = 0.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 200.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                chat_panel(ui, &state, &mut cache, &mut scroll);
                height = ui.min_rect().height();
            });
        });
        // Virtualised: the panel stays inside its 200 pt viewport instead of
        // growing to the height of all 500 rows.
        assert!(height < 400.0, "panel grew to {height}");
    }

    #[test]
    fn counts_are_grouped_in_threes() {
        assert_eq!(format_count(0), "0");
        assert_eq!(format_count(999), "999");
        assert_eq!(format_count(1_000), "1,000");
        assert_eq!(format_count(1_284), "1,284");
        assert_eq!(format_count(45_200), "45,200");
        assert_eq!(format_count(1_234_567), "1,234,567");
    }

    #[test]
    fn chat_message_sequence_is_preserved() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Chat {
            user: user(),
            text: "a".to_owned(),
        });
        state.apply(SourceEvent::Chat {
            user: user(),
            text: "b".to_owned(),
        });
        let texts: Vec<_> = state.chat().iter().map(|m| m.text.clone()).collect();
        assert_eq!(texts, vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            state.chat().last().unwrap(),
            &ChatMessage::new(1, user(), "b")
        );
    }
}
