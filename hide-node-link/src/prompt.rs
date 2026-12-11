//! How Hide types text into an agent's pane when a key, an Enter most
//! often, follows it: the text's parts, then the keys once
//! [`PROMPT_SUBMIT_DELAY`] has passed, as one submission whose gap the
//! pane's holder keeps at the program's terminal
//! ([`crate::holders::PaneHolders::letter`]). The core's engine types a
//! prompt and a `hide pane send` with text and keys this way, and the
//! holder restart lane's node types its prompt by the same rule
//! (docs/TESTING.md, The holder restart lane).

use std::time::Duration;

use crate::holders::{HolderKey, PaneInput};

/// How long the keys after a text wait. An agent that reads fast keys as a
/// paste takes keys close behind them as part of it: Codex reads an Enter
/// within 120 ms of a burst's last key as a line break, even after the
/// burst is drawn, since 0.174.0 (openai/codex#63785; 0.163.0 took one
/// once the burst was drawn).
pub const PROMPT_SUBMIT_DELAY: Duration = Duration::from_millis(300);

/// What is typed as the text for an agent of `kind` on a machine that runs
/// Windows or not, before the gap and the keys after it, as Herdr's
/// `agent.prompt` types it (src/app/api/agents.rs at 2ecf19a). Copilot
/// ignores a typed Enter after it lost focus until it is told focus came
/// back, so a focus report goes first. Codex's Windows input reader does not
/// surface bracketed paste: it reads the text as a paste burst and, while
/// the burst is buffered, takes an Enter for a newline; a non-character key
/// flushes the burst at once and ends its window, so an arrow right after
/// the text, ahead of the gap, makes the submit's boundary certain however
/// late the console delivers the text. At the end of the composer the arrow
/// moves nothing. Only Hide's own text gets either: the operator's keys are
/// never changed.
pub fn prompt_text(kind: &str, windows: bool, body: PaneInput) -> Vec<PaneInput> {
    let kind = hide_agent_adapter::canonical_kind(hide_agent_adapter::runtime_kind(kind));
    let mut text = Vec::with_capacity(3);
    if kind == "copilot" {
        text.push(PaneInput::Bytes(FOCUS_GAINED.to_vec()));
    }
    text.push(body);
    if windows && kind == "codex" {
        text.push(PaneInput::Keys(vec![HolderKey::Right]));
    }
    text
}

/// A terminal's focus report that focus came back (`CSI I`), as Ghostty's
/// encoder writes it.
const FOCUS_GAINED: &[u8] = b"\x1b[I";

#[cfg(test)]
mod tests {
    use super::*;

    /// Herdr's `agent.prompt` at 2ecf19a (src/app/api/agents.rs): a focus
    /// report before a Copilot prompt, an arrow after a Windows Codex one's
    /// text, before the gap.
    #[test]
    fn a_prompt_to_copilot_reports_focus_and_one_to_codex_on_windows_ends_its_paste_burst() {
        let body = || PaneInput::Paste(b"brief".to_vec());
        assert_eq!(
            prompt_text("codex", true, body()),
            vec![body(), PaneInput::Keys(vec![HolderKey::Right])]
        );
        assert_eq!(prompt_text("codex", false, body()), vec![body()]);
        assert_eq!(prompt_text("claude-code", true, body()), vec![body()]);
        assert_eq!(
            prompt_text("copilot", false, body()),
            vec![PaneInput::Bytes(b"\x1b[I".to_vec()), body()]
        );
    }
}
