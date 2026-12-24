//! Touch-friendly username keyboard used on Android.
//!
//! winit 0.30's Android backend forwards hardware key events but not the soft
//! keyboard's `InputConnection` text commits, so an `egui::TextEdit` cannot be
//! typed into on a phone. This keyboard is drawn with ordinary egui buttons
//! inside the same frame: every tap uses the normal touch/pointer path, needs
//! no JNI bridge, and is hidden on desktop where the system text field works.

use egui::{Align, Layout, RichText};

/// Longest username accepted from the on-screen keys.
///
/// TikTok usernames are at most 24 characters; the margin keeps the buffer
/// bounded without rejecting legacy names.
const MAX_LEN: usize = 32;

/// Label of the backspace key.
const BACKSPACE_LABEL: &str = "Del";

/// Characters valid in a TikTok username, laid out ten columns wide.
///
/// Each row is ten units wide once [`BACKSPACE_LABEL`] is counted as two.
const ROWS: &[&[&str]] = &[
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
    &["a", "s", "d", "f", "g", "h", "j", "k", "l", "_"],
    &["z", "x", "c", "v", "b", "n", "m", ".", BACKSPACE_LABEL],
];

/// What a key press does to the username buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Append a character (lowercased) if it is legal and the buffer has room.
    Append(char),
    /// Remove the last character.
    Backspace,
    /// Empty the field.
    Clear,
    /// Connect with the current value.
    Submit,
    /// Hide the keyboard without connecting.
    Close,
}

/// Result of one frame of the keyboard panel.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Keep the keyboard open.
    #[default]
    None,
    /// The user finished typing and wants to connect.
    Submit,
    /// The user dismissed the keyboard.
    Close,
}

/// Apply one [`Action`] to `username`.
pub(crate) fn apply(username: &mut String, action: Action) {
    match action {
        Action::Append(ch) => {
            if username.len() >= MAX_LEN {
                return;
            }
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '.' {
                username.push(ch.to_ascii_lowercase());
            }
        }
        Action::Backspace => {
            username.pop();
        }
        Action::Clear => username.clear(),
        Action::Submit | Action::Close => {}
    }
}

/// Translate hardware-keyboard events into buffer edits.
///
/// Bluetooth keyboards still work even though the desktop `TextEdit` is not
/// used on Android. Only events the keyboard owns are read, so nothing else in
/// the frame can consume them first.
fn handle_events(ctx: &egui::Context, username: &mut String, outcome: &mut Outcome) {
    ctx.input(|input| {
        for event in &input.events {
            match event {
                egui::Event::Text(text) => {
                    for ch in text.chars() {
                        apply(username, Action::Append(ch));
                    }
                }
                egui::Event::Key {
                    key, pressed: true, ..
                } => match key {
                    egui::Key::Backspace => apply(username, Action::Backspace),
                    egui::Key::Enter => *outcome = Outcome::Submit,
                    egui::Key::Escape => *outcome = Outcome::Close,
                    _ => {}
                },
                _ => {}
            }
        }
    });
}

/// One key's label, column width in units, and action.
fn key_spec(label: &str) -> (f32, Action) {
    if label == BACKSPACE_LABEL {
        return (2.0, Action::Backspace);
    }
    let action = label.chars().next().map_or(Action::Close, Action::Append);
    (1.0, action)
}

/// Draw the keyboard panel at the bottom of the window.
///
/// `username` is edited in place; the returned [`Outcome`] tells the caller
/// whether to connect or simply close the panel.
pub(crate) fn show(ctx: &egui::Context, username: &mut String) -> Outcome {
    let mut outcome = Outcome::None;
    handle_events(ctx, username, &mut outcome);

    let frame = egui::Frame::new()
        .fill(ctx.style().visuals.panel_fill)
        .inner_margin(egui::Margin::symmetric(10, 8));
    egui::TopBottomPanel::bottom("android-keyboard")
        .frame(frame)
        .show(ctx, |ui| {
            let mut action = None;
            ui.horizontal(|ui| {
                ui.label(RichText::new("TikTok username").small().weak());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let has_text = !username.is_empty();
                    if ui
                        .add_enabled(has_text, egui::Button::new("Done"))
                        .clicked()
                    {
                        action = Some(Action::Submit);
                    }
                    if ui
                        .add_enabled(has_text, egui::Button::new("Clear"))
                        .clicked()
                    {
                        action = Some(Action::Clear);
                    }
                });
            });
            ui.add_space(4.0);

            let available = ui.available_width();
            let gap = 4.0;
            let key_w = ((available.min(520.0) - gap * 9.0) / 10.0).clamp(22.0, 44.0);
            let key_h = (key_w * 1.25).clamp(34.0, 46.0);
            let row_width = key_w * 10.0 + gap * 9.0;
            let offset = ((available - row_width) / 2.0).max(0.0);

            for row in ROWS {
                ui.add_space(gap);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.add_space(offset);
                    for label in *row {
                        let (units, key_action) = key_spec(label);
                        let width = units * key_w + (units - 1.0) * gap;
                        if ui
                            .add_sized([width, key_h], egui::Button::new(*label))
                            .clicked()
                        {
                            action = Some(key_action);
                        }
                    }
                });
            }

            if let Some(action) = action {
                apply(username, action);
                match action {
                    Action::Submit if !username.is_empty() => outcome = Outcome::Submit,
                    Action::Close => outcome = Outcome::Close,
                    _ => {}
                }
            }
        });
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appending_lowercases_and_accepts_username_characters() {
        let mut input = String::new();
        for ch in "Streamer_1.2".chars() {
            apply(&mut input, Action::Append(ch));
        }
        assert_eq!(input, "streamer_1.2");
    }

    #[test]
    fn invalid_characters_are_ignored() {
        let mut input = "abc".to_owned();
        for ch in "!@ #😀".chars() {
            apply(&mut input, Action::Append(ch));
        }
        assert_eq!(input, "abc");
    }

    #[test]
    fn length_is_bounded() {
        let mut input = String::new();
        for _ in 0..(MAX_LEN + 5) {
            apply(&mut input, Action::Append('a'));
        }
        assert_eq!(input.len(), MAX_LEN);
    }

    #[test]
    fn backspace_and_clear_edit_the_buffer() {
        let mut input = "creator".to_owned();
        apply(&mut input, Action::Backspace);
        assert_eq!(input, "creato");
        apply(&mut input, Action::Clear);
        assert!(input.is_empty());
        apply(&mut input, Action::Backspace);
        assert!(input.is_empty());
    }

    #[test]
    fn rows_are_ten_columns_wide() {
        for row in ROWS {
            let units: f32 = row.iter().map(|label| key_spec(label).0).sum();
            assert_eq!(units, 10.0, "row {row:?} must be ten columns wide");
        }
    }

    #[test]
    fn hardware_events_edit_and_submit() {
        let ctx = egui::Context::default();
        let mut input = String::new();
        let mut outcome = Outcome::None;
        let raw = egui::RawInput {
            events: vec![
                egui::Event::Text("AbC".to_owned()),
                egui::Event::Key {
                    key: egui::Key::Backspace,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::Key {
                    key: egui::Key::Enter,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            outcome = show(ctx, &mut input);
        });
        assert_eq!(input, "ab");
        assert_eq!(outcome, Outcome::Submit);
    }

    #[test]
    fn keyboard_renders_on_a_phone_sized_window() {
        let ctx = egui::Context::default();
        let mut input = "streamer".to_owned();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 640.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            let _ = show(ctx, &mut input);
        });
    }
}
