//! The agents that search their own conversation, and the keys that open it.
//!
//! A full-screen agent (Claude Code with `tui: fullscreen`, Codex on its
//! default alternate screen) keeps its conversation inside itself: the engine holds
//! no history for the pane, so a search of what the engine holds finds only the
//! rows on screen. The agent's own find covers the whole conversation and
//! scrolls to each match, so ⌘F hands such a pane to it and the agent's own
//! prompt, keys and count take over. An agent that draws inline leaves its
//! conversation in the engine's history, and Hide's find bar searches that, so the
//! decision also asks the engine whether it holds any (`crate::find::pane::spawn_agent_find`).
//!
//! The agent's definition file names its keys (`[find]`); this module chooses
//! among them. An agent without one keeps Hide's find bar.

use hide_agent_adapter::Find;

/// `agent_kind`'s own search over its conversation, or `None` for an agent
/// Hide knows no such search for.
pub(crate) fn agent_find(agent_kind: &str) -> Option<Find> {
    hide_agent_adapter::adapter(agent_kind)?.definition.find
}

/// The keys of `find` for a pane whose screen shows `visible`; `None` when the
/// screen was not read because nothing here depends on it. A footer that
/// changed in a later version sends the opening keys again.
pub(crate) fn keys(find: Find, visible: Option<&str>) -> &'static [&'static str] {
    match (find.already_open, visible) {
        (Some(view), Some(screen)) if screen.contains(view.footer) => view.keys,
        _ => find.open,
    }
}
