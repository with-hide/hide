//! Agents whose conversation moved to their own background session, outside
//! their pane (Claude Code's `/bg` or `←`, with-hide/hide#4066).
//!
//! Claude Code does not say which background session a pane shows, so Hide
//! types nothing for such an agent into its pane (operator decision
//! 2026-12-16): the registration of the session a read found moved is in its
//! agent's background, and every surface asks [`AgentsInBackground::holds`],
//! the one decision: its life (`coordination::life`), a letter to it, a bell
//! into its pane, `hide agent end` and the pane's header
//! (docs/delivery/commands.md, An agent in its background).
//!
//! The moved session's file does name the background session its conversation
//! went on in, and that session is the pane's agent's still (operator
//! decision 2026-12-23): the pane's conversation is read from it
//! ([`AgentsInBackground::went_on_in`]), and a View its commands open is that
//! agent's ([`Runtime::view_caller`]). Which pane a command's process
//! descends from says nothing of that: Claude Code's one supervisor runs every
//! background session under the pane that started it first, with that pane's
//! environment.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use crate::delivery::Actor;
use crate::labels::overlay::LabelOverlay;
use crate::workspace_control::{Caller, checkout_caller_id};

use super::Runtime;

/// By machine, each pane, as an actor names it, with the session whose last
/// read found the conversation went on elsewhere
/// (`LabelOverlay::continued_elsewhere`). Each machine's observation pass
/// lays its own, so it holds at most one entry per pane of each machine, and
/// a machine's entries go with its connection.
#[derive(Debug, Default)]
pub(crate) struct AgentsInBackground(HashMap<String, BTreeMap<String, Moved>>);

/// A pane's session whose conversation went on in a background session.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Moved {
    /// The digest of the pane's own session.
    session: String,
    /// The background session it went on in; none from a read that did not
    /// name it.
    into: Option<String>,
}

impl AgentsInBackground {
    /// Whether the conversation of `session` in `pane` of `device` moved to
    /// its agent's own background session and has not been taken up in the
    /// pane again. A pane whose process reports no session of its own (a
    /// client of the background session, `claude attach`) reads by the
    /// session its last read found moved; one that reports another session
    /// runs another conversation, which no read found moved.
    pub(crate) fn holds(&self, device: &str, pane: &str, session: Option<&str>) -> bool {
        self.moved(device, pane)
            .is_some_and(|moved| session.is_none_or(|session| moved.session == session))
    }

    /// The background session the conversation `session` of `pane` went on
    /// in, while it is there.
    pub(super) fn went_on_in(&self, device: &str, pane: &str, session: &str) -> Option<&str> {
        self.moved(device, pane)
            .filter(|moved| {
                crate::engine::tokens::session_digest(session).as_ref() == Some(&moved.session)
            })?
            .into
            .as_deref()
    }

    fn moved(&self, device: &str, pane: &str) -> Option<&Moved> {
        self.0.get(device)?.get(pane)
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
        let moved: BTreeMap<String, Moved> = labels
            .into_iter()
            .flat_map(LabelOverlay::continued_elsewhere)
            .filter_map(|(pane, session, into)| {
                let pane =
                    crate::address::pane_for_caller(crate::address::Reader::On(node), device, pane);
                let moved = Moved {
                    session: crate::engine::tokens::session_digest(session)?,
                    into: into.map(str::to_owned),
                };
                Some((pane, moved))
            })
            .collect();
        let before = self
            .agents_in_background
            .0
            .get(device)
            .cloned()
            .unwrap_or_default();
        let held = |of: &BTreeMap<String, Moved>, pane: &str, moved: &Moved| {
            of.get(pane)
                .is_some_and(|other| other.session == moved.session)
        };
        for (pane, _) in moved.iter().filter(|(pane, m)| !held(&before, pane, m)) {
            crate::diagnostic!(serde_json::json!({"component": "delivery",
                "kind": "agent.in_background", "device": device, "pane_id": pane}));
        }
        for (pane, _) in before.iter().filter(|(pane, m)| !held(&moved, pane, m)) {
            crate::diagnostic!(serde_json::json!({"component": "delivery",
                "kind": "agent.back_from_background", "device": device, "pane_id": pane}));
        }
        if moved.is_empty() {
            self.agents_in_background.forget(device);
        } else {
            self.agents_in_background.0.insert(device.to_owned(), moved);
        }
    }

    /// Whether the conversation `row` of `device` runs went on in its agent's
    /// background, so what its session asked is answered there and nothing
    /// written in this session can close it.
    pub(super) fn row_in_background(
        &self,
        device: &str,
        row: &crate::model::SidebarAgentSnapshot,
    ) -> bool {
        let pane = crate::address::pane_for_caller(
            crate::address::Reader::On(self.node.as_str()),
            device,
            &row.pane_id,
        );
        row.lineage_session.as_deref().is_some_and(|session| {
            self.agents_in_background
                .holds(device, &pane, Some(session))
        })
    }

    /// Whose a Workspace command's Views are, as a caller id: the caller as
    /// the daemon proved it, but for a command a background session ran
    /// ([`Caller::Background`]), whose process says only which pane's agent
    /// started its supervisor. Its Views are those of the agent whose
    /// conversation that session is, and nobody's when no pane's is.
    pub(super) fn view_caller<'a>(
        &self,
        device: &str,
        checkout: &str,
        caller_id: &'a str,
    ) -> Cow<'a, str> {
        let Caller::Background { session, proved } = Caller::parse(caller_id) else {
            return Cow::Borrowed(caller_id);
        };
        let pane = match Caller::parse(proved) {
            Caller::Pane(pane) => Some(pane),
            _ => None,
        };
        match self.conversation_pane(device, pane, session) {
            Some(pane) => Cow::Owned(pane),
            None => {
                crate::diagnostic!(serde_json::json!({"component": "workspace_control",
                    "kind": "background_caller.no_pane", "device": device, "proved": pane}));
                Cow::Owned(checkout_caller_id("background", checkout))
            }
        }
    }

    /// The pane of `device` whose agent's conversation is `session`, a
    /// background session: the pane whose session went on in it, or that
    /// reports it as its own. `proved` is the pane the caller's process
    /// descends from; it is the answer too while Hide cannot say which
    /// conversation that pane's agent holds, as for one that runs in a
    /// process Claude Code kept warm and reports no session.
    fn conversation_pane(
        &self,
        device: &str,
        proved: Option<&str>,
        session: &str,
    ) -> Option<String> {
        let moved = self.agents_in_background.0.get(device);
        let rows = self.machine_agents(device);
        let holds = |pane: &str| {
            moved
                .and_then(|moved| moved.get(pane))
                .is_some_and(|moved| moved.into.as_deref() == Some(session))
                || rows
                    .iter()
                    .any(|row| row.pane_id == pane && row.session_id.as_deref() == Some(session))
        };
        if let Some(pane) = proved.filter(|pane| holds(pane)) {
            return Some(pane.to_owned());
        }
        if let Some(row) = rows.iter().find(|row| holds(&row.pane_id)) {
            return Some(row.pane_id.clone());
        }
        let proved = proved?;
        let known = match moved.and_then(|moved| moved.get(proved)) {
            Some(moved) => moved.into.is_some(),
            None => rows
                .iter()
                .any(|row| row.pane_id == proved && row.session_id.is_some()),
        };
        (!known).then(|| proved.to_owned())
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
