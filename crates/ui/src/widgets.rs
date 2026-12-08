//! Reusable widgets: avatars, header cards, the activity feed and the gift feed.
//!
//! Both feeds are virtualised: [`egui::ScrollArea::show_rows`] lays out only the
//! rows that are actually on screen, so a full 500-row buffer costs the same as
//! a handful of lines. That requires every row to have the same height, which is
//! also what gives the two panels their aligned grid.

use egui::{Align, Color32, Label, Layout, RichText, Sense, TextStyle, Ui, Vec2};
use live_chat_core::model::{FeedItem, Notice, NoticeKind, User};
use live_chat_core::SessionState;

use crate::avatar::AvatarCache;
use crate::glyphs;
use crate::theme::{
    accent, avatar_font, card_fill, legible, legible_with, on_color, over, user_color,
};

/// Edge length of a feed avatar in points.
pub const AVATAR_SIZE: f32 = 28.0;

/// Horizontal gap between the avatar column and the text column.
const GUTTER: f32 = 8.0;

/// Width reserved for the gift name, repeat and diamond count.
const GIFT_INFO_WIDTH: f32 = 132.0;

/// Narrowest a statistic card may become before the row drops a column.
const MIN_STAT_CARD: f32 = 96.0;

/// Gap between statistic cards.
const STAT_GAP: f32 = 8.0;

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
    let fill = user_color(ui.visuals(), name);
    ui.painter().circle_filled(rect.center(), size * 0.5, fill);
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
        on_color(fill),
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

/// How many statistic cards fit side by side in `available` points.
///
/// The header keeps four columns while they stay readable, then falls back to a
/// 2×2 block and finally to a single column, so the window can be shrunk to any
/// size without the cards overflowing.
#[must_use]
pub fn stat_columns(available: f32) -> usize {
    for columns in [4, 2, 1] {
        let card = (available - STAT_GAP * (columns as f32 - 1.0)) / columns as f32;
        if card >= MIN_STAT_CARD {
            return columns;
        }
    }
    1
}

/// Width of one statistic card when `columns` share `available` points.
#[must_use]
pub fn stat_card_width(available: f32, columns: usize) -> f32 {
    let columns = columns.max(1) as f32;
    ((available - STAT_GAP * (columns - 1.0)) / columns).max(1.0)
}

/// `true` when the header should fall back to compact inline statistics.
///
/// The card grid needs one row per group of [`stat_columns`]; when that would
/// eat more than 40 % of the window height the cards are replaced by a single
/// wrapped line so the feeds keep most of the space.
#[must_use]
pub fn use_compact_stats(available_width: f32, window_height: f32) -> bool {
    let columns = stat_columns(available_width);
    let rows = 4usize.div_ceil(columns);
    let needed = rows as f32 * STAT_CARD_HEIGHT + rows.saturating_sub(1) as f32 * STAT_GAP;
    needed > (window_height * 0.4).max(STAT_CARD_HEIGHT)
}

/// Draw one compact statistic (`👁 1,284`) for very small windows.
pub fn stat_chip(ui: &mut Ui, icon: &str, label: &str, value: impl std::fmt::Display) {
    ui.label(RichText::new(format!("{icon} {value}")).small())
        .on_hover_text(label);
}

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

/// Build the single-line layout of an activity notice.
///
/// A [`egui::text::LayoutJob`] is used instead of several labels so the line
/// truncates as a whole and never pushes the row wider than the panel.
fn notice_job(ui: &Ui, notice: &Notice) -> egui::text::LayoutJob {
    let font = TextStyle::Small.resolve(ui.style());
    let weak = ui.visuals().weak_text_color();
    let name = notice.user.display_name();

    let mut job = egui::text::LayoutJob::default();
    let mut push = |text: &str, color: Color32| {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    };

    push(notice.kind.icon(), weak);
    push(" ", weak);
    push(name, user_color(ui.visuals(), name));
    push(" ", weak);
    push(notice.kind.verb(), weak);
    if let NoticeKind::Like { count } = notice.kind {
        push(&format!(" {} ", glyphs::TIMES), weak);
        push(&format_count(count), accent(ui.visuals()));
    }
    job
}

/// Draw the activity feed: chat lines and join/like/share notices, in order.
///
/// The feed sticks to the newest row but pauses as soon as the user scrolls up;
/// `scroll_to_bottom` forces it back down on the next frame.
pub fn chat_panel(
    ui: &mut Ui,
    state: &SessionState,
    cache: &mut AvatarCache,
    scroll_to_bottom: &mut bool,
) {
    let feed = state.feed();
    if panel_header(
        ui,
        "Chat",
        feed.len(),
        Some(&format!("{} Latest", glyphs::LATEST)),
    ) {
        *scroll_to_bottom = true;
    }

    if feed.is_empty() {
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

    area.show_rows(ui, height, feed.len(), |ui, rows| {
        for index in rows {
            let Some(item) = feed.get(index) else {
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
                    avatar(ui, cache, item.user(), AVATAR_SIZE);
                },
            );

            let text_rect = egui::Rect::from_min_max(
                egui::pos2(rect.min.x + AVATAR_SIZE + GUTTER, rect.min.y),
                rect.max,
            );
            match item {
                FeedItem::Message(message) => {
                    at_rect(ui, text_rect, Layout::top_down(Align::Min), |ui| {
                        ui.label(
                            RichText::new(message.user.display_name())
                                .small()
                                .strong()
                                .color(user_color(ui.visuals(), message.user.display_name())),
                        );
                        ui.add(Label::new(&message.text).truncate())
                            .on_hover_text(&message.text);
                    });
                }
                FeedItem::Notice(notice) => {
                    at_rect(ui, text_rect, Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(notice_job(ui, notice)).truncate());
                    });
                }
            }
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
                                .color(user_color(ui.visuals(), line.user.display_name())),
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
                            RichText::new(format!("{} {}", glyphs::DIAMONDS, line.diamonds()))
                                .small()
                                .weak(),
                        );
                    }
                    if line.repeat > 1 {
                        ui.label(
                            RichText::new(format!("{}{}", glyphs::TIMES, line.repeat))
                                .small()
                                .strong()
                                .color(accent(ui.visuals())),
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
///
/// The tint is a translucent wash of `colour`, which means the label has to be
/// legible against that *washed* background and not just against the panel -
/// otherwise a light theme turns the pill into pale text on pale blue.
pub fn status_pill(ui: &mut Ui, text: &str, colour: Color32) {
    let (fill, ink) = pill_colours(colour, ui.visuals().panel_fill);
    egui::Frame::new()
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(ink).small().strong());
        });
}

/// Contrast the status pill label aims for.
const PILL_CONTRAST: f32 = 6.0;

/// Fill and label colour of a status pill.
///
/// The tint is a translucent wash, so the label has to be legible against the
/// *painted* colour rather than against the panel behind it.
#[must_use]
fn pill_colours(colour: Color32, panel: Color32) -> (Color32, Color32) {
    let tint = legible(colour, panel);
    let fill = tint.gamma_multiply(0.22);
    // The label is only 10 px, so antialiasing costs it a fifth of its ink:
    // aim above the body-text bar to keep the *rendered* contrast comfortable.
    (fill, legible_with(tint, over(fill, panel), PILL_CONTRAST))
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
    use crate::theme::{contrast_ratio, MIN_CONTRAST};
    use live_chat_core::model::{ChatMessage, ConnectionState, GiftEvent};
    use live_chat_core::source::SourceEvent;

    fn user() -> User {
        User::new("1", "Nick", "nick", None)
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

    #[test]
    fn stat_cards_form_a_rigid_grid() {
        // Regression: a `Frame` inside a `Grid` cell made the cards staircase
        // downwards a little more on every frame.
        let ctx = egui::Context::default();
        let input = viewport(1100.0, 720.0);

        let mut previous: Option<Vec<egui::Rect>> = None;
        for _ in 0..3 {
            let mut rects = Vec::new();
            let _ = ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let card = stat_card_width(ui.available_width(), 4);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = STAT_GAP;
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
                assert_eq!(pair[1].min.x - pair[0].min.x, first.width() + STAT_GAP);
            }
            if let Some(previous) = &previous {
                assert_eq!(previous, &rects, "the grid moved between frames");
            }
            previous = Some(rects);
        }
    }

    #[test]
    fn stat_columns_shrink_with_the_window() {
        assert_eq!(stat_columns(1100.0), 4);
        assert_eq!(stat_columns(520.0), 4);
        assert_eq!(stat_columns(400.0), 2);
        assert_eq!(stat_columns(240.0), 2);
        assert_eq!(stat_columns(150.0), 1);
        assert_eq!(stat_columns(0.0), 1);
    }

    #[test]
    fn status_pills_read_on_both_themes() {
        let states = [
            Color32::from_rgb(0x2e, 0xc4, 0x6b),
            Color32::from_rgb(0x3b, 0x9d, 0xf0),
            Color32::from_gray(0x88),
            Color32::from_rgb(0xf0, 0x9a, 0x2e),
            Color32::from_rgb(0xe0, 0x4f, 0x4f),
        ];
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            for colour in states {
                let (fill, ink) = pill_colours(colour, visuals.panel_fill);
                let painted = over(fill, visuals.panel_fill);
                let ratio = contrast_ratio(ink, painted);
                assert!(ratio >= MIN_CONTRAST, "{colour:?} label is {ratio:.2}");
            }
        }
    }

    #[test]
    fn stat_card_width_never_goes_negative() {
        assert!(stat_card_width(0.0, 4) > 0.0);
        assert!(stat_card_width(10.0, 4) > 0.0);
        assert_eq!(stat_card_width(100.0, 1), 100.0);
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
    fn notices_render_inside_the_feed() {
        let ctx = egui::Context::default();
        let mut state = SessionState::default();
        state.apply(SourceEvent::Join { user: user() });
        state.apply(SourceEvent::Like {
            user: user(),
            count: 1_200,
        });
        state.apply(SourceEvent::Share { user: user() });

        let mut cache = AvatarCache::new(None);
        let mut scroll = false;
        let _ = ctx.run(viewport(600.0, 400.0), |ctx| {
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
        let _ = ctx.run(viewport(400.0, 200.0), |ctx| {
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
    fn feed_sequence_is_preserved() {
        let mut state = SessionState::default();
        state.apply(SourceEvent::Chat {
            user: user(),
            text: "a".to_owned(),
        });
        state.apply(SourceEvent::Chat {
            user: user(),
            text: "b".to_owned(),
        });
        let texts: Vec<_> = state
            .feed()
            .iter()
            .filter_map(|item| match item {
                FeedItem::Message(message) => Some(message.text.clone()),
                FeedItem::Notice(_) => None,
            })
            .collect();
        assert_eq!(texts, vec!["a".to_owned(), "b".to_owned()]);
        assert_eq!(
            state.feed().last().unwrap(),
            &FeedItem::Message(ChatMessage::new(1, user(), "b"))
        );
    }
}
