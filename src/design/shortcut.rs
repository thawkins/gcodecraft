//! Keys that run a command.

use eframe::egui::{Event, InputState, Key};
use std::fmt;
use std::str::FromStr;

/// Keys that do nothing on their own.
const HELD_WITH_OTHERS: [Key; 8] = [
    Key::ShiftLeft,
    Key::ShiftRight,
    Key::ControlLeft,
    Key::ControlRight,
    Key::AltLeft,
    Key::AltRight,
    Key::SuperLeft,
    Key::SuperRight,
];

/// A key, with the keys to hold down with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// Cmd on a Mac.
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Shortcut {
    pub const fn key(key: Key) -> Self {
        Self {
            ctrl: false,
            shift: false,
            alt: false,
            key,
        }
    }

    pub const fn ctrl(key: Key) -> Self {
        Self {
            ctrl: true,
            ..Self::key(key)
        }
    }

    pub const fn alt(key: Key) -> Self {
        Self {
            alt: true,
            ..Self::key(key)
        }
    }

    pub const fn ctrl_shift(key: Key) -> Self {
        Self {
            shift: true,
            ..Self::ctrl(key)
        }
    }

    /// Without what differs from one keyboard to another: some need Shift for a "+".
    fn anywhere(self) -> Self {
        Self {
            shift: self.shift && self.key != Key::Plus,
            ..self
        }
    }

    /// The keys pressed just now, if any.
    pub fn pressed(input: &InputState) -> Option<Self> {
        // These don't come as keys. On Windows, Shift+Delete and Shift+Insert do the same.
        let held = input.modifiers;
        let clipboard = |key| Self {
            shift: held.command && held.shift,
            alt: held.alt,
            ..Self::ctrl(key)
        };
        let pressed = input.events.iter().find_map(|event| match event {
            Event::Key {
                key,
                pressed: true,
                modifiers: held,
                ..
            } if !HELD_WITH_OTHERS.contains(key) => Some(Self {
                ctrl: held.command,
                shift: held.shift,
                alt: held.alt,
                key: *key,
            }),
            Event::Cut => Some(clipboard(Key::X)),
            Event::Copy => Some(clipboard(Key::C)),
            Event::Paste(_) => Some(clipboard(Key::V)),
            _ => None,
        });
        pressed.map(Self::anywhere)
    }

    /// Why these keys can't be given to a command, if they can't: the program or the
    /// drawing of sketches needs them.
    pub fn taken(&self) -> Option<&'static str> {
        const PROGRAM: [Shortcut; 6] = [
            Shortcut::ctrl(Key::O),
            Shortcut::ctrl(Key::S),
            Shortcut::ctrl_shift(Key::S),
            Shortcut::ctrl(Key::Z),
            Shortcut::ctrl_shift(Key::Z),
            Shortcut::ctrl(Key::Y),
        ];
        const HELD: [Key; 2] = [Key::J, Key::Q];
        const SKETCH: [Key; 7] = [
            Key::Escape,
            Key::Enter,
            Key::Tab,
            Key::Backspace,
            Key::X,
            Key::Comma,
            Key::Period,
        ];
        let digit = self.key.name().chars().all(|c| c.is_ascii_digit());
        if PROGRAM.contains(self) {
            Some("The program uses those keys itself.")
        } else if self.ctrl || self.alt {
            None
        } else if HELD.contains(&self.key) {
            Some("That key is held down for something else.")
        } else if SKETCH.contains(&self.key) || digit {
            Some("That key is needed while sketching.")
        } else {
            None
        }
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        f.write_str(self.key.name())
    }
}

impl FromStr for Shortcut {
    type Err = String;

    /// Reads what `Display` writes.
    fn from_str(text: &str) -> Result<Self, String> {
        let wrong = || format!("\"{text}\" is no shortcut.");
        let mut parts = text.split('+').rev();
        let key = parts.next().and_then(Key::from_name).ok_or_else(wrong)?;
        let mut shortcut = Self::key(key);
        for held in parts {
            match held {
                "Ctrl" => shortcut.ctrl = true,
                "Shift" => shortcut.shift = true,
                "Alt" => shortcut.alt = true,
                _ => return Err(wrong()),
            }
        }
        Ok(shortcut.anywhere())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;

    #[test]
    fn test_holding_ctrl_is_no_shortcut_yet() {
        let press = |key, modifiers| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let mut input = InputState::default();
        input.events = vec![press(Key::ControlLeft, Modifiers::COMMAND)];
        assert_eq!(Shortcut::pressed(&input), None);
        input.events.push(press(Key::B, Modifiers::COMMAND));
        assert_eq!(Shortcut::pressed(&input), Some(Shortcut::ctrl(Key::B)));
    }

    #[test]
    fn test_the_keys_of_the_clipboard_are_read() {
        for (event, key) in [
            (Event::Cut, Key::X),
            (Event::Copy, Key::C),
            (Event::Paste("text".into()), Key::V),
        ] {
            let mut input = InputState::default();
            input.events = vec![event];
            assert_eq!(Shortcut::pressed(&input), Some(Shortcut::ctrl(key)));
            input.modifiers = Modifiers::COMMAND | Modifiers::SHIFT;
            assert_eq!(Shortcut::pressed(&input), Some(Shortcut::ctrl_shift(key)));
            // Shift+Delete and Shift+Insert, on Windows.
            input.modifiers = Modifiers::SHIFT;
            assert_eq!(Shortcut::pressed(&input), Some(Shortcut::ctrl(key)));
        }
    }

    #[test]
    fn test_shortcuts_read_back_as_written() {
        for (shortcut, text) in [
            (Shortcut::key(Key::H), "H"),
            (Shortcut::ctrl(Key::K), "Ctrl+K"),
            (Shortcut::ctrl_shift(Key::G), "Ctrl+Shift+G"),
            (Shortcut::key(Key::Delete), "Delete"),
        ] {
            assert_eq!(shortcut.to_string(), text);
            assert_eq!(text.parse(), Ok(shortcut));
        }
        for wrong in ["", "Ctrl+", "Hyper+K", "Ctrl+Nothing"] {
            assert!(wrong.parse::<Shortcut>().is_err(), "{wrong}");
        }
        assert!(Shortcut::ctrl(Key::S).taken().is_some());
        assert!(Shortcut::key(Key::Num7).taken().is_some());
        assert!(Shortcut::ctrl(Key::Num7).taken().is_none());
        assert!(Shortcut::key(Key::B).taken().is_none());
    }

    #[test]
    fn test_a_plus_is_the_same_with_and_without_shift() {
        let shift = eframe::egui::Modifiers::SHIFT;
        for held in [shift, Default::default()] {
            let ctx = eframe::egui::Context::default();
            let input = eframe::egui::RawInput {
                events: vec![Event::Key {
                    key: Key::Plus,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: held,
                }],
                ..Default::default()
            };
            let mut pressed = None;
            let mut drawn = ctx.run_ui(input, |ui| pressed = ui.input(Shortcut::pressed));
            drawn.textures_delta.clear();
            assert_eq!(pressed, Some(Shortcut::key(Key::Plus)));
        }
        assert_eq!("Shift+Plus".parse(), Ok(Shortcut::key(Key::Plus)));
    }
}
