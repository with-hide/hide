//! Agents whose conversation moved to their own background session, outside
//! their pane (Claude Code's `/bg` or `←`, with-hide/hide#4066).
//!
//! Claude Code does not say which background session a pane shows, so Hide
//! does not follow the conversation there (operator decision 2026-12-16):
//! the registration of the session a read found moved is in its agent's
//! background, and every surface asks [`AgentsInBackground::holds`], the one
//! decision: its life (`coordination::life`), a letter to it, a bell into its
//! pane, `hide agent end` and the pane's header
//! (docs/delivery/commands.md, An agent in its background).

use std::collections::{BTreeSet, HashMap};

use crate::delivery::Actor;
use crate::labels::overlay::LabelOverlay;

use super::Runtime;

/// By machine, each pane, as an actor names it, with the digest of the
/// session whose last read found the conversation went on elsewhere
/// (`LabelOverlay::continued_elsewhere`). Each machine's observation pass
/// lays its own, so it holds at most one entry per pane of each machine, and
/// a machine's entries go with its connection.
#[derive(Debug, Default)]
pub(crate) struct AgentsInBackground(HashMap<String, BTreeSet<(String, String)>>);

impl AgentsInBackground {
    /// Whether the conversation of `session` in `pane` of `device` moved to
    /// its agent's own background session and has not been taken up in the
    /// pane again. A pane whose process reports no session of its own (a
    /// client of the background session, `claude attach`) reads by the
    /// session its last read found moved; one that reports another session
    /// runs another conversation, which no read found moved.
    pub(crate) fn holds(&self, device: &str, pane: &str, session: Option<&str>) -> bool {
        self.0.get(device).is_some_and(|moved| {
            moved.iter().any(|(moved_pane, moved_session)| {
                moved_pane == pane && session.is_none_or(|session| moved_session == session)
            })
        })
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Forgets what `device`'s passes laid, as its connection goes.
    pub(super) fn forget(&mut self, device: &str) {
        self.0.remove(device);
    }
}

impl Runtime {
    /// Lays which agents of `device` moved their conversation to their own
    /// background session, from its pass's `labels`: none without labels,
    /// since then nothing read says so. Each move and each return is logged
    /// once.
    pub(super) fn lay_agents_in_background(&mut self, device: &str, labels: Option<&LabelOverlay>) {
        let node = self.node.as_str();
        let moved: BTreeSet<(String, String)> = labels
            .into_iter()
            .flat_map(LabelOverlay::continued_elsewhere)
            .filter_map(|(pane, session)| {
                let pane =
                    crate::address::pane_for_caller(crate::address::Reader::On(node), device, pane);
                Some((pane, crate::engine::tokens::session_digest(session)?))
            })
            .collect();
        let before = self
            .agents_in_background
            .0
            .get(device)
            .cloned()
            .unwrap_or_default();
        for (pane, _) in moved.difference(&before) {
            crate::diagnostic!(serde_json::json!({"component": "delivery",
                "kind": "agent.in_background", "device": device, "pane_id": pane}));
        }
        for (pane, _) in before.difference(&moved) {
            crate::diagnostic!(serde_json::json!({"component": "delivery",
                "kind": "agent.back_from_background", "device": device, "pane_id": pane}));
        }
        if moved.is_empty() {
            self.agents_in_background.forget(device);
        } else {
            self.agents_in_background.0.insert(device.to_owned(), moved);
        }
    }

    /// Whether `actor`'s agent moved its conversation to its own background
    /// session ([`AgentsInBackground::holds`] for its session): no letter can
    /// reach it there, since the pane shows that session, another one or the
    /// agent's list of them.
    pub(crate) fn in_background(&self, actor: &Actor) -> bool {
        actor.session.as_deref().is_some_and(|session| {
            self.agents_in_background
                .holds(&actor.device_id, &actor.pane_id, Some(session))
        })
    }

    /// The live registrations whose agent moved its conversation to its own
    /// background session ([`Runtime::in_background`]): the store's next
    /// pass ends the letters still waiting for them
    /// (`Ledger::end_letters_in_background`). Empty, with no ledger walk,
    /// while no agent is in its background.
    pub(crate) fn delivery_in_background(&self) -> Vec<crate::agent_sleep::DormantRegistration> {
        if self.agents_in_background.is_empty() {
            return Vec::new();
        }
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return Vec::new();
        };
        ledger
            .agents
            .iter()
            .filter(|record| !record.ended && self.in_background(&record.actor))
            .map(|record| crate::agent_sleep::DormantRegistration {
                id: record.id.clone(),
                actor: record.actor.clone(),
            })
            .collect()
    }
}
