//! What this core saw of each registration's own agent in its pane: that
//! it ran there, and whether it has left. Owned by delivery, which records
//! it from the panes it observes; read by the judgement of a registration's
//! end (`coordination::gone_registrations`, a pane its agent left) and by a
//! parent's hearing of its child's end (`runtime::child_ends`, a missing row
//! that proves nothing until the agent was seen to leave).

use std::collections::{BTreeSet, HashMap};

use crate::coordination::AgentRecord;
use crate::delivery::Actor;
use crate::delivery::ledger::Ledger;
use crate::sidebar::SessionSnapshotPayload;

/// Each registration whose agent this core saw in its pane before that
/// pane's observation changed or went. Pruned with the ledger (one entry a
/// live registration, so bound by its cap).
#[derive(Default)]
pub(crate) struct SeenAgents {
    seen: HashMap<String, Seen>,
}

struct Seen {
    actor: Actor,
    /// The pane's own id on its machine.
    raw_pane: String,
    /// The pane's last read shows the agent gone from it: its shell alone,
    /// or another conversation there.
    left: bool,
}

impl SeenAgents {
    /// Records that `observation`'s agent, a registration's in `ledger`,
    /// ran in its pane, as its observation changes or goes.
    pub(crate) fn remember(
        &mut self,
        ledger: Option<&Ledger>,
        observation: &super::delivery::Observation,
    ) {
        let actor = &observation.actor;
        if observation.observed_at_unix_ms != 0
            && actor.session.is_some()
            && let Some(id) =
                ledger.and_then(|ledger| crate::coordination::registered_id(ledger, actor))
        {
            self.seen.insert(
                id,
                Seen {
                    actor: actor.clone(),
                    raw_pane: observation.raw_pane_id.clone(),
                    left: false,
                },
            );
        }
    }

    /// Whether this core saw `record`'s own agent in its pane and then saw
    /// it leave ([`Self::remember`]): what a pane read as running no agent
    /// is known to follow, so its registration may end there.
    pub(crate) fn saw_leave(&self, record: &AgentRecord) -> bool {
        self.seen.get(&record.id).is_some_and(|seen| {
            seen.raw_pane == record.pane && seen.actor.same_identity(&record.actor)
        })
    }

    /// What this core saw of registration `id`'s agent: `None` never in its
    /// pane, else whether the pane's last read shows it gone.
    pub(crate) fn left(&self, id: &str) -> Option<bool> {
        self.seen.get(id).map(|seen| seen.left)
    }

    /// Reads, from `device`'s new read, whether each agent seen there has
    /// left its pane: another conversation in it, or the engine reading it
    /// as running no agent (`ProjectedPane::no_agent`), never a job the
    /// shell stopped, which still runs there. Whether any of it moved.
    pub(crate) fn read_departures(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
    ) -> bool {
        let mut seen = self
            .seen
            .values_mut()
            .filter(|seen| seen.actor.device_id == device)
            .peekable();
        if seen.peek().is_none() {
            return false;
        }
        // Inspect the raw agents, including agents without a delivery
        // observation. An unnamed or stale agent could still be the one seen.
        let agents: HashMap<_, _> = payload
            .agents
            .iter()
            .filter_map(|agent| Some((agent.pane_id.as_deref().or(agent.id.as_deref())?, agent)))
            .collect();
        let shells: BTreeSet<_> = payload
            .panes
            .iter()
            .filter(|pane| pane.no_agent.is_some())
            .map(|pane| pane.pane_id.as_str())
            .collect();
        let mut moved = false;
        for seen in seen {
            let left = match agents.get(seen.raw_pane.as_str()) {
                Some(agent) => {
                    !agent.telemetry_stale
                        && agent
                            .lineage_session
                            .as_ref()
                            .is_some_and(|session| Some(session) != seen.actor.session.as_ref())
                }
                None => shells.contains(seen.raw_pane.as_str()),
            };
            if seen.left != left {
                seen.left = left;
                moved = true;
            }
        }
        moved
    }

    /// Keeps the entries of registrations `live` still holds by the same
    /// agent.
    pub(crate) fn retain_live(&mut self, live: impl Fn(&str, &Actor) -> bool) {
        self.seen.retain(|id, seen| live(id, &seen.actor));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(agents: serde_json::Value, shells: &[&str]) -> SessionSnapshotPayload {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(serde_json::json!({
            "agents": agents, "panes": [{"pane_id": "p1"}, {"pane_id": "p2"}],
        }))
        .unwrap();
        for pane in &mut payload.panes {
            pane.no_agent = shells
                .contains(&pane.pane_id.as_str())
                .then_some(crate::session_sync::NoAgent::Exited);
        }
        payload
    }

    /// A registration's agent seen in its pane is known to have left it once
    /// a read shows the pane running no agent or another conversation there,
    /// for the end of its registration and its parent alike; another pane's
    /// registration of the same conversation was not seen leaving its own.
    #[test]
    fn an_agent_seen_in_its_pane_is_known_to_leave_it_for_both_readers() {
        let actor = Actor {
            pane_id: "p1".into(),
            name: "worker".into(),
            kind: "claude".into(),
            device_id: "node".into(),
            session: crate::engine::tokens::session_digest("s1"),
        };
        let mut seen = SeenAgents::default();
        seen.seen.insert(
            "agent-1".into(),
            Seen {
                actor: actor.clone(),
                raw_pane: "p1".into(),
                left: false,
            },
        );
        let mut record: AgentRecord = serde_json::from_value(serde_json::json!({
            "id": "agent-1", "name": "worker", "machine": "node", "host_scope": "scope",
            "native_machine": "machine", "session": "s1", "instance": "t1", "pane": "p1",
            "parent": null, "project": null, "actor": actor, "ended": false,
        }))
        .unwrap();
        assert!(seen.saw_leave(&record));
        assert_eq!(seen.left("agent-1"), Some(false));
        assert!(!seen.read_departures("node", &read(serde_json::json!([]), &[])));
        assert!(seen.read_departures("node", &read(serde_json::json!([]), &["p1"])));
        assert_eq!(seen.left("agent-1"), Some(true));
        record.pane = "p2".into();
        assert!(!seen.saw_leave(&record), "seen in another pane");
        seen.retain_live(|_, _| false);
        assert_eq!(seen.left("agent-1"), None);
    }
}
