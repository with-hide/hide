//! The keys Hide presses in a pane by its own names (`hide pane send
//! --key`). They are Hide's, never the engine's: each engine names them in
//! its own terms, so another engine presses the same
//! keys for the same names.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One key, by the name `hide pane send --key` takes. Every one of them is
/// a non-printing key, so naming it in a log never records what was typed.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PaneKey {
    Esc,
    Enter,
    Tab,
    ShiftTab,
    Up,
    Down,
    Left,
    Right,
    Backspace,
    CtrlC,
}

impl PaneKey {
    /// Every key, in the order `hide pane send --help` lists them.
    pub const ALL: [PaneKey; 10] = [
        Self::Esc,
        Self::Enter,
        Self::Tab,
        Self::ShiftTab,
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Backspace,
        Self::CtrlC,
    ];

    /// The name `--key` takes.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Esc => "esc",
            Self::Enter => "enter",
            Self::Tab => "tab",
            Self::ShiftTab => "shift-tab",
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
            Self::Backspace => "backspace",
            Self::CtrlC => "ctrl-c",
        }
    }

    /// Every key's name, in the order of [`Self::ALL`].
    pub const NAMES: [&'static str; 10] = {
        let mut names = [""; 10];
        let mut index = 0;
        while index < Self::ALL.len() {
            names[index] = Self::ALL[index].name();
            index += 1;
        }
        names
    };

    /// The key `name` names, exactly as [`Self::name`] spells it.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.name() == name)
    }
}

/// The bytes of one key pressed with modifiers, or of a key [`PaneKey`] has
/// no name for, as a terminal with no keyboard mode set sends it: `ctrl+r`,
/// `alt+enter`, `ctrl+alt+x`, `shift+up`, `home`. The modifiers come first,
/// each once, then a character or a key's name. `None` for what such a
/// terminal has no bytes of its own for, such as Ctrl with a digit.
///
/// The bytes are the plain form whatever mode the pane's program asked for:
/// a holder started by an earlier build encodes only [`PaneKey`]'s keys, and
/// a program that asks for the longer forms reads the plain ones too. Enter
/// and Tab have no plain form with Ctrl or Shift, so they go as `CSI u`.
pub fn chord_bytes(key: &str) -> Option<Vec<u8>> {
    let (mut ctrl, mut alt, mut shift, mut base) = (false, false, false, key);
    loop {
        let (held, rest) = if let Some(rest) = base.strip_prefix("ctrl+") {
            (&mut ctrl, rest)
        } else if let Some(rest) = base.strip_prefix("alt+") {
            (&mut alt, rest)
        } else if let Some(rest) = base.strip_prefix("shift+") {
            (&mut shift, rest)
        } else {
            break;
        };
        if std::mem::replace(held, true) {
            return None;
        }
        base = rest;
    }
    let held = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let escaped = |bytes: &[u8]| {
        let mut typed = if alt { vec![0x1b] } else { Vec::new() };
        typed.extend_from_slice(bytes);
        typed
    };
    let letter = |last: char| match held {
        1 => format!("\x1b[{last}"),
        _ => format!("\x1b[1;{held}{last}"),
    };
    let tilde = |number: u8| match held {
        1 => format!("\x1b[{number}~"),
        _ => format!("\x1b[{number};{held}~"),
    };
    let named = match base {
        "up" => letter('A'),
        "down" => letter('B'),
        "right" => letter('C'),
        "left" => letter('D'),
        "home" => letter('H'),
        "end" => letter('F'),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "tab" if shift && !ctrl => return Some(escaped(b"\x1b[Z")),
        "tab" if !ctrl => return Some(escaped(b"\t")),
        "tab" => format!("\x1b[9;{held}u"),
        "enter" if !ctrl && !shift => return Some(escaped(b"\r")),
        "enter" => format!("\x1b[13;{held}u"),
        "escape" => return Some(escaped(b"\x1b")),
        _ => {
            let mut chars = base.chars();
            let (Some(one), None) = (chars.next(), chars.next()) else {
                return None;
            };
            let byte = u8::try_from(one)
                .ok()
                .filter(|byte| matches!(byte, b' '..=b'~'))?;
            return Some(escaped(&[match (ctrl, byte.to_ascii_lowercase()) {
                (
                    true,
                    letter @ (b'a'..=b'z' | b'@' | b'[' | b'\\' | b']' | b'^' | b'_' | b' '),
                ) => letter & 0x1f,
                (true, _) => return None,
                (false, _) if shift => byte.to_ascii_uppercase(),
                (false, _) => byte,
            }]));
        }
    };
    Some(named.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected bytes are xterm's own (ctlseqs, PC-Style Function Keys)
    /// and, for Enter and Tab with Ctrl or Shift, fixterms' `CSI u`.
    #[test]
    fn a_key_with_modifiers_types_the_bytes_a_plain_terminal_sends() {
        for (key, bytes) in [
            ("ctrl+r", "\x12"),
            ("ctrl+ ", "\0"),
            ("ctrl+[", "\x1b"),
            ("alt+x", "\x1bx"),
            ("alt+shift+x", "\x1bX"),
            ("ctrl+alt+x", "\x1b\x18"),
            ("alt++", "\x1b+"),
            ("alt+enter", "\x1b\r"),
            ("shift+enter", "\x1b[13;2u"),
            ("shift+tab", "\x1b[Z"),
            ("shift+up", "\x1b[1;2A"),
            ("alt+left", "\x1b[1;3D"),
            ("ctrl+right", "\x1b[1;5C"),
            ("home", "\x1b[H"),
            ("ctrl+end", "\x1b[1;5F"),
            ("pageup", "\x1b[5~"),
            ("delete", "\x1b[3~"),
        ] {
            assert_eq!(chord_bytes(key).as_deref(), Some(bytes.as_bytes()), "{key}");
        }
        for refused in [
            "",
            "ctrl+",
            "ctrl+1",
            "ctrl+ctrl+r",
            "alt+é",
            "f13",
            "ctrl+f13",
        ] {
            assert_eq!(chord_bytes(refused), None, "{refused}");
        }
    }

    #[test]
    fn every_key_is_found_by_its_name_and_serializes_as_it() {
        for key in PaneKey::ALL {
            assert_eq!(PaneKey::parse(key.name()), Some(key));
            assert_eq!(serde_json::to_value(key).unwrap(), key.name());
        }
        assert_eq!(PaneKey::parse("ESC"), None);
        assert_eq!(PaneKey::parse("escape"), None);
        assert_eq!(PaneKey::parse("ctrl+c"), None);
    }
}
