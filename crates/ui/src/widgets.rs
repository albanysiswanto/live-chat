//! Reusable widgets: avatars, the chat feed and the gift feed.

use egui::{Align2, Color32, RichText, Sense, Ui};
use live_chat_core::model::User;
use live_chat_core::SessionState;

use crate::avatar::AvatarCache;
use crate::theme::{avatar_font, user_color};

/// Edge length of a feed avatar in points.
pub const AVATAR_SIZE: f32 = 26.0;

/// Draw a user avatar, falling back to a coloured circle with the initial.
pub fn avatar(ui: &mut Ui, cache: &mut AvatarCache, user: &User, size: f32) {
    let (rect, _response) = ui.allocate_exact_size(egui::vec2(size, size), Sense::hover());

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
    let colour = user_color(name);
    ui.painter()
        .circle_filled(rect.center(), size * 0.5, colour);
    let initial = name
        .chars()
        .next()
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_owned());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        avatar_font(size),
        Color32::WHITE,
    );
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

    ui.horizontal(|ui| {
        ui.label(RichText::new("Chat").strong());
        ui.label(RichText::new(format!("{}", chat.len())).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("⤓ Latest").clicked() {
                *scroll_to_bottom = true;
            }
        });
    });
    ui.separator();

    if chat.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("No messages yet.").weak());
        return;
    }

    let mut area = egui::ScrollArea::vertical()
        .id_salt("chat-scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true);
    if *scroll_to_bottom {
        area = area.vertical_scroll_offset(f32::INFINITY);
        *scroll_to_bottom = false;
    }

    area.show(ui, |ui| {
        for message in chat.iter() {
            ui.horizontal_top(|ui| {
                avatar(ui, cache, &message.user, AVATAR_SIZE);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new(message.user.display_name())
                            .small()
                            .strong()
                            .color(user_color(message.user.display_name())),
                    );
                    ui.label(&message.text);
                });
            });
            ui.add_space(2.0);
        }
    });
}

/// Draw the gift feed.
pub fn gifts_panel(ui: &mut Ui, state: &SessionState, cache: &mut AvatarCache) {
    let gifts = state.gifts();

    ui.horizontal(|ui| {
        ui.label(RichText::new("Gifts").strong());
        ui.label(RichText::new(format!("{}", gifts.len())).weak());
    });
    ui.separator();

    if gifts.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("No gifts yet.").weak());
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("gift-scroll")
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for line in gifts.iter() {
                ui.horizontal_top(|ui| {
                    avatar(ui, cache, &line.user, AVATAR_SIZE);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(line.user.display_name())
                                .small()
                                .strong()
                                .color(user_color(line.user.display_name())),
                        );
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&line.gift_name).strong());
                            if line.repeat > 1 {
                                ui.label(
                                    RichText::new(format!("×{}", line.repeat))
                                        .strong()
                                        .color(Color32::from_rgb(0xf0, 0x9a, 0x2e)),
                                );
                            }
                            if line.diamond_cost > 0 {
                                ui.label(RichText::new(format!("💎 {}", line.diamonds())).weak());
                            }
                        });
                    });
                });
                ui.add_space(2.0);
            }
        });
}

/// Draw one header statistic.
pub fn stat(ui: &mut Ui, icon: &str, label: &str, value: impl std::fmt::Display) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).size(16.0));
        ui.vertical(|ui| {
            ui.label(RichText::new(label).small().weak());
            ui.label(RichText::new(value.to_string()).strong());
        });
    });
}

/// Draw a coloured status pill.
pub fn status_pill(ui: &mut Ui, text: &str, colour: Color32) {
    egui::Frame::new()
        .fill(colour.gamma_multiply(0.25))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(colour).small().strong());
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
