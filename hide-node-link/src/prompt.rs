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
/// Windows or not, before the gap and the keys after it: `body`, with a
/// focus report before it or an arrow after it for an agent whose definition
/// says it needs one (`[input]`). Only Hide's own text gets either: the
/// operator's keys are never changed.
pub fn prompt_text(kind: &str, windows: bool, body: PaneInput) -> Vec<PaneInput> {
    let needs =
        hide_agent_adapter::definition::builtin_input(hide_agent_adapter::runtime_kind(kind));
    let mut text = Vec::with_capacity(3);
    if needs.focus_report {
        text.push(PaneInput::Bytes(FOCUS_GAINED.to_vec()));
    }
    text.push(body);
    if needs
        .arrow_after
        .is_some_and(|systems| systems.include(windows))
    {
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

    /// A focus report before a Copilot prompt, an arrow after a Windows
    /// Codex one's text, before the gap.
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
