//! A phone reads one agent pane through the engine that runs it (PRD D-13).
//! A reply or key goes through the core's one operator write
//! (`hide_core::operator_input`), the desktop conversation's too: the pane
//! node's input permit, the input gate, then the engine; success means the
//! engine answered the write. Neither changes the core's attach set, focus,
//! terminal size or visible tab.

use std::time::Duration;

use hide_core::engine::keys::chord_bytes;
use hide_core::engine::{EngineError, EngineHandle};
use hide_core::operator_input::Unwritten;

const TIMEOUT: Duration = Duration::from_secs(5);

/// The rows a detail asks for first, how many a pull adds, and the most it may hold.
pub const FIRST_LINES: u32 = 200;
pub const MORE_LINES: u32 = 200;
pub const MAX_LINES: u32 = 1000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaneError {
    /// The pane is closed or no longer exists.
    Gone,
    /// The SSH device that owns it is not connected.
    DeviceUnreachable,
    /// This Mac's engine did not answer.
    Unavailable(String),
}

impl PaneError {
    pub fn reason(&self) -> &'static str {
        match self {
            Self::Gone => "gone",
            Self::DeviceUnreachable => "device_unreachable",
            Self::Unavailable(_) => "unavailable",
        }
    }
}

/// The reason a phone is told for a write that did not land, in the phone's
/// words (`gone` where the desktop says `pane_gone`).
pub fn unwritten_reason(unwritten: Unwritten) -> &'static str {
    match unwritten {
        Unwritten::Gone => PaneError::Gone.reason(),
        other => other.reason(),
    }
}

fn classify(error: EngineError) -> PaneError {
    match error.code() {
        Some(code) if code.contains("not_found") => PaneError::Gone,
        _ => PaneError::Unavailable(error.to_string()),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Rows {
    pub text: String,
    pub truncated: bool,
    pub alternate_screen: bool,
}

pub fn read(engine: &EngineHandle, pane_id: &str, lines: u32) -> Result<Rows, PaneError> {
    let read = engine
        .read_rows(pane_id, lines.min(MAX_LINES), TIMEOUT)
        .map_err(classify)?;
    Ok(Rows {
        text: read.text,
        truncated: read.truncated,
        alternate_screen: read.alternate_screen,
    })
}

/// The keys a phone may send, as key-combo strings. The last four came later:
/// a phone sends them only to a computer whose `hello` says `terminal_keys`.
/// Any other key is one pressed with modifiers, or one the row can be given,
/// by its own name ([`chord_bytes`]), from a phone whose computer says
/// `terminal_chords`.
pub fn engine_key(key: &str) -> Option<&str> {
    match key {
        "enter" => Some("enter"),
        "escape" => Some("esc"),
        "up" => Some("up"),
        "down" => Some("down"),
        "ctrl_c" => Some("ctrl+c"),
        "tab" => Some("tab"),
        "shift_tab" => Some("shift-tab"),
        "left" => Some("left"),
        "right" => Some("right"),
        // A lone character is text, which a reply types.
        chord if chord.chars().count() > 1 && chord_bytes(chord).is_some() => Some(chord),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use hide_core::engine::keys::PaneKey;

    use super::*;

    #[test]
    fn only_the_quick_keys_map_to_engine_keys() {
        assert_eq!(engine_key("escape"), Some("esc"));
        assert_eq!(engine_key("ctrl_c"), Some("ctrl+c"));
        for (key, pressed) in [
            ("tab", PaneKey::Tab),
            ("shift_tab", PaneKey::ShiftTab),
            ("left", PaneKey::Left),
            ("right", PaneKey::Right),
        ] {
            assert_eq!(engine_key(key).and_then(PaneKey::parse), Some(pressed));
        }
        assert_eq!(engine_key("shift-tab"), None);
        assert_eq!(engine_key("ctrl+r"), Some("ctrl+r"));
        assert_eq!(engine_key("pageup"), Some("pageup"));
        assert_eq!(engine_key("r"), None);
        assert_eq!(engine_key("ctrl_d"), None);
        assert_eq!(engine_key("prefix+c"), None);
    }
}
