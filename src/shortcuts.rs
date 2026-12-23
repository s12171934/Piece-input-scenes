use eframe::egui::{self, Event, ImeEvent, Key};

use input_scenes::Screen;

pub(crate) const WINDOW_KEYS: [Key; 3] = [Key::Num1, Key::Num2, Key::Num3];
pub(crate) const WINDOW_LABELS: [&str; 3] = ["⌘1", "⌘2", "⌘3"];

pub(crate) fn window_shortcut(
    input: &mut egui::InputState,
    composing: &mut bool,
) -> (Option<Screen>, bool) {
    let mut destination = None;
    let mut ime_event = false;
    input.events.retain(|event| {
        match event {
            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                *composing = !text.is_empty();
                ime_event = true;
            }
            Event::Ime(ImeEvent::Commit(_)) => {
                *composing = false;
                ime_event = true;
            }
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if input.focused
                && modifiers.mac_cmd
                && !modifiers.ctrl
                && !modifiers.alt
                && !modifiers.shift =>
            {
                if let Some(index) = WINDOW_KEYS.iter().position(|shortcut| shortcut == key) {
                    if !*repeat && !*composing {
                        destination = Some(Screen::ALL[index]);
                    }
                    return false;
                }
            }
            _ => {}
        }
        true
    });
    if !input.focused {
        *composing = false;
    }
    (destination.filter(|_| !*composing), ime_event)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, pressed: bool, modifiers: egui::Modifiers) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    fn run(
        ctx: &egui::Context,
        composing: &mut bool,
        focused: bool,
        events: Vec<Event>,
    ) -> (Option<Screen>, Vec<Event>) {
        let mut result = None;
        ctx.run_ui(
            egui::RawInput {
                focused,
                events,
                ..Default::default()
            },
            |ui| {
                result = Some(ui.input_mut(|input| {
                    (window_shortcut(input, composing).0, input.events.clone())
                }));
            },
        )
        .drop_without_applying_deltas();
        result.unwrap()
    }

    #[test]
    fn maps_exact_command_number_presses_and_keeps_plain_input() {
        let mut composing = false;
        for (index, logical) in WINDOW_KEYS.into_iter().enumerate() {
            let ctx = egui::Context::default();
            let events = vec![
                key(
                    logical,
                    true,
                    egui::Modifiers::MAC_CMD | egui::Modifiers::COMMAND,
                ),
                key(logical, false, egui::Modifiers::MAC_CMD),
            ];
            assert_eq!(
                run(&ctx, &mut composing, true, events).0,
                Some(Screen::ALL[index])
            );
        }
        for modifiers in [
            egui::Modifiers::NONE,
            egui::Modifiers::COMMAND,
            egui::Modifiers::MAC_CMD | egui::Modifiers::SHIFT,
            egui::Modifiers::MAC_CMD | egui::Modifiers::CTRL,
            egui::Modifiers::MAC_CMD | egui::Modifiers::ALT,
        ] {
            let events = vec![key(Key::Num2, true, modifiers), Event::Text("2".into())];
            let result = run(
                &egui::Context::default(),
                &mut composing,
                true,
                events.clone(),
            );
            assert_eq!(result, (None, events));
        }
        let event = key(Key::Num2, true, egui::Modifiers::MAC_CMD);
        assert_eq!(
            run(
                &egui::Context::default(),
                &mut composing,
                false,
                vec![event]
            )
            .0,
            None
        );
    }

    #[test]
    fn waits_for_new_press_after_composition_and_preserves_commit() {
        let ctx = egui::Context::default();
        let mut composing = false;
        let press = key(Key::Num2, true, egui::Modifiers::MAC_CMD);
        let release = key(Key::Num2, false, egui::Modifiers::MAC_CMD);
        let preedit = Event::Ime(ImeEvent::Preedit {
            text: "한".into(),
            active_range_chars: None,
        });
        let commit = Event::Ime(ImeEvent::Commit("한글".into()));
        assert_eq!(
            run(
                &ctx,
                &mut composing,
                true,
                vec![preedit.clone(), press.clone()]
            ),
            (None, vec![preedit])
        );
        assert_eq!(
            run(
                &ctx,
                &mut composing,
                true,
                vec![commit.clone(), press.clone()]
            ),
            (None, vec![commit])
        );
        assert_eq!(
            run(&ctx, &mut composing, true, vec![release, press]).0,
            Some(Screen::Detail)
        );
    }
}
