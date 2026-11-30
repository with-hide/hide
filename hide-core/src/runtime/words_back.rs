//! Words a conversation box sent, given back when Hide's stop ended the turn
//! they began before the agent did anything (`agent_state::agent_turn`,
//! words given back; `docs/adr/0064-one-turn-per-agent.md`).
//!
//! The turn says which words are owed (`Turns::owed`); this says how each is
//! given, under the lock and without I/O. An agent whose definition does not
//! put cancelled words back in its input (`[interrupt] returns_words`) has
//! them given back at once. One that does holds them in its input too, so
//! the doorbell's thread reads its composer, as it does for a letter's
//! draft, and clears exactly those words with the definition's key before
//! they are given back (`delivery::composer::give_back`); anything else in
//! the input is the agent's or the operator's, and is left as it is, with the
//! words.

use super::*;

/// Words owed back whose agent holds them in its own input: what the
/// doorbell's thread needs to read its composer and clear them, off the lock.
pub(crate) struct GiveBack {
    pub pane: String,
    pub raw_pane: String,
    pub kind: String,
    pub text: String,
    /// The definition's key, once per line and once per line break.
    pub presses: Vec<String>,
    pub engine: crate::engine::SharedEngine,
    pub terminals: Arc<dyn hide_node_link::terminal::TerminalRoutes>,
    pub gate: Arc<crate::input_gate::PaneInputGate>,
}

impl Runtime {
    /// The words owed back now. Those of an agent that does not put them
    /// back in its input are given at once; the others are handed to the
    /// doorbell's thread to read and clear first. A pane Hide no longer
    /// observes, or whose machine's engine is gone, keeps its words where
    /// they are.
    pub(crate) fn words_back_due(&mut self, now_unix_ms: u64) -> Vec<GiveBack> {
        let mut due = Vec::new();
        for (pane, text) in self.turns.owed() {
            let found = self.delivery_observations.get(&pane).and_then(|observed| {
                let returns = hide_agent_adapter::definition::find(
                    hide_agent_adapter::definition::builtins(),
                    &observed.actor.kind,
                )
                .and_then(|definition| definition.interrupt.as_ref())
                .map(|interrupt| interrupt.returns_words.clone());
                Some((observed.clone(), returns?))
            });
            let Some((observed, returns)) = found else {
                self.answer_words_back(&pane, &text, false, now_unix_ms);
                continue;
            };
            let Some(returns) = returns else {
                self.answer_words_back(&pane, &text, true, now_unix_ms);
                continue;
            };
            let Some(engine) = self.delivery_engine(&observed.actor.device_id) else {
                self.answer_words_back(&pane, &text, false, now_unix_ms);
                continue;
            };
            due.push(GiveBack {
                presses: returns
                    .presses(&text)
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                pane,
                raw_pane: observed.raw_pane_id.clone(),
                kind: observed.actor.kind.clone(),
                text,
                engine,
                terminals: Arc::clone(&self.terminals),
                gate: Arc::clone(&self.input_gate),
            });
        }
        due
    }

    /// Whether `text` is still owed back in `pane`: the last look before
    /// the doorbell's keys clear the agent's input, so a stop record that
    /// landed since (the turn interrupted, not never ran) types nothing.
    pub(crate) fn words_back_still_owed(&self, pane: &str, text: &str) -> bool {
        self.turns.still_owed(pane, text)
    }

    /// The keys that clear given-back words are Hide's: no draft is left by
    /// them, and the doorbell does not read the pane as the operator's while
    /// they land.
    pub(crate) fn note_words_back_typing(&mut self, pane: &str) {
        self.note_hide_typing(pane);
    }

    /// Settles `text` owed in `pane`: given back to the conversation boxes,
    /// or left where the agent keeps it.
    pub(crate) fn answer_words_back(
        &mut self,
        pane: &str,
        text: &str,
        given: bool,
        now_unix_ms: u64,
    ) {
        self.turns.answer_owed(pane, text, given, now_unix_ms);
        crate::diagnostic!(serde_json::json!({
            "component": "input_queue", "kind": "input_queue.words_back",
            "pane_id": pane, "given": given, "chars": text.chars().count(),
        }));
        self.request_republish();
    }
}
