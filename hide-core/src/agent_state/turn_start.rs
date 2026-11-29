//! When the turn an agent runs now began, as the core saw it: the row's
//! `last_prompt_at_unix_ms` while that turn runs, which the working line on
//! every screen counts from (docs/adr/0021-agent-labels.md, Time).
//!
//! The start moves in the same pass that turns the row working, judged by the
//! activity the row shows ([`agent_activity`], the hook's turn ahead of the
//! engine's state), so the time never waits for the session read that lands
//! after it. A turn the core did not see begin (one already running when this
//! core, or a device's engine, first showed the pane, or one the pane's new
//! agent or session brought, or one that may have begun unseen while the pane
//! waited or could not be read) has no start here, and the row's time is then
//! the session's own request.

use std::collections::{HashMap, HashSet};

use super::axes::{AgentActivity, agent_activity, agent_blocked, turn_end_read_owed};
use crate::sidebar::{SessionAgentPayload, SessionSnapshotPayload};

/// Each pane's running turn, kept only for the panes the last pass listed.
#[derive(Debug, Default)]
pub(crate) struct TurnStarts {
    panes: HashMap<String, Pane>,
}

#[derive(Debug)]
struct Pane {
    who: Who,
    turn: Turn,
}

/// The agent and the session a turn belongs to: another one in the same pane
/// never takes its start.
#[derive(Debug, Eq, PartialEq)]
struct Who {
    agent: Option<String>,
    session: Option<String>,
}

impl Who {
    fn of(agent: &SessionAgentPayload) -> Self {
        Self {
            agent: agent.agent.clone(),
            session: agent
                .agent_session
                .as_ref()
                .map(|session| session.value.clone()),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Turn {
    Resting,
    /// It began at this time, in epoch milliseconds.
    Seen(u64),
    /// It may run, but the core did not see it begin.
    Unseen,
}

/// What a pass says of the pane's turn.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Moment {
    Working,
    /// Stopped with nothing asked of the operator: the turn is over.
    Resting,
    /// Waiting on the operator, or in a state no one can read: the turn, if
    /// one runs, goes on.
    Held,
}

impl Moment {
    fn of(agent: &SessionAgentPayload) -> Self {
        match agent_activity(agent) {
            // The row stays working until the ended turn's session is read,
            // but the turn is over: a prompt that lands first starts its own.
            AgentActivity::Working if agent.hook.is_none() && turn_end_read_owed(agent) => {
                Self::Resting
            }
            AgentActivity::Working => Self::Working,
            AgentActivity::Stopped if !agent_blocked(agent) => Self::Resting,
            AgentActivity::Stopped | AgentActivity::Unknown => Self::Held,
        }
    }
}

impl Turn {
    /// The turn of a pane seen for the first time, or anew: one that may run
    /// has no start the core saw.
    fn first(moment: Moment) -> Self {
        match moment {
            Moment::Resting => Self::Resting,
            Moment::Working | Moment::Held => Self::Unseen,
        }
    }

    fn next(self, moment: Moment, now_unix_ms: u64) -> Self {
        match (self, moment) {
            (_, Moment::Resting) => Self::Resting,
            (Self::Resting, Moment::Working) => Self::Seen(now_unix_ms),
            // A wait or an unreadable state right after rest: a turn may have
            // begun and asked within one pass, so its start went unseen.
            (Self::Resting, Moment::Held) => Self::Unseen,
            (turn, _) => turn,
        }
    }

    fn seen(self) -> Option<u64> {
        match self {
            Self::Seen(at) => Some(at),
            Self::Resting | Self::Unseen => None,
        }
    }
}

impl TurnStarts {
    /// Follows each of `payload`'s agents to its turn and lays the turn's
    /// start on it (`turn_started_at_unix_ms`). `key` turns a payload's pane id
    /// into the one kept, and `owns` says which kept panes this payload speaks
    /// for, so a pane it no longer lists is dropped, as the hook facts are
    /// (`agent_hooks::facts::HookFacts::lay`). Call it after the hook facts and
    /// the labels are laid, since the activity reads both.
    pub(crate) fn lay(
        &mut self,
        payload: &mut SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
        now_unix_ms: u64,
    ) {
        let mut listed = HashSet::new();
        for agent in &mut payload.agents {
            let Some(pane) = agent.pane_id.as_deref().or(agent.id.as_deref()) else {
                continue;
            };
            let pane = key(pane);
            let who = Who::of(agent);
            let moment = Moment::of(agent);
            let turn = match self.panes.get_mut(&pane) {
                Some(kept) if kept.who == who => {
                    kept.turn = kept.turn.next(moment, now_unix_ms);
                    kept.turn
                }
                _ => {
                    let turn = Turn::first(moment);
                    self.panes.insert(pane.clone(), Pane { who, turn });
                    turn
                }
            };
            agent.turn_started_at_unix_ms = turn.seen();
            listed.insert(pane);
        }
        self.panes
            .retain(|pane, _| !owns(pane) || listed.contains(pane));
    }

    /// The engine that read the panes `owns` speaks for ended with its
    /// device's link, as the hook facts are told
    /// (`agent_hooks::facts::HookFacts::engine_ended`): the next engine's
    /// states say nothing of the turns before it, so each of those panes is
    /// seen anew and a turn running then has no start the core saw.
    pub(crate) fn engine_ended(&mut self, owns: impl Fn(&str) -> bool) {
        self.panes.retain(|pane, _| !owns(pane));
    }
}

#[cfg(test)]
mod tests {
    use hide_node_link::panes::HookTurn;
    use serde_json::json;

    use super::*;

    const PANE: &str = "w1:p1";

    fn payload(status: &str, seq: u64, hook: Option<HookTurn>) -> SessionSnapshotPayload {
        payload_of("claude", "native-a", status, seq, hook)
    }

    fn payload_of(
        agent: &str,
        session: &str,
        status: &str,
        seq: u64,
        hook: Option<HookTurn>,
    ) -> SessionSnapshotPayload {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [{
            "pane_id": PANE, "agent": agent, "agent_status": status, "state_change_seq": seq,
            "agent_session": {"kind": "id", "value": session},
        }]}))
        .unwrap();
        payload.agents[0].hook = hook;
        payload
    }

    /// The start laid on the pane's agent by a pass at `now`.
    fn laid(starts: &mut TurnStarts, mut payload: SessionSnapshotPayload, now: u64) -> Option<u64> {
        starts.lay(&mut payload, str::to_owned, |_| true, now);
        payload.agents[0].turn_started_at_unix_ms
    }

    #[test]
    fn a_second_prompt_counts_from_the_pass_that_turns_the_row_working() {
        let mut starts = TurnStarts::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        // Thirteen minutes after the last turn the operator sends again.
        let sent = 13 * 60_000;
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), sent),
            Some(sent)
        );
        // A dialog the operator answers, and a state no one can read, keep the turn.
        let asks = payload("working", 5, Some(HookTurn::Waiting));
        assert_eq!(laid(&mut starts, asks, sent + 5_000), Some(sent));
        assert_eq!(
            laid(&mut starts, payload("blocked", 6, None), sent + 6_000),
            Some(sent)
        );
        assert_eq!(
            laid(&mut starts, payload("unknown", 7, None), sent + 7_000),
            Some(sent)
        );
        assert_eq!(
            laid(&mut starts, payload("working", 8, None), sent + 9_000),
            Some(sent)
        );
        // At rest the row reads the session's request, and the next turn its own start.
        assert_eq!(
            laid(&mut starts, payload("idle", 9, None), sent + 20_000),
            None
        );
        let again = sent + 80_000;
        assert_eq!(
            laid(&mut starts, payload("working", 10, None), again),
            Some(again)
        );
    }

    #[test]
    fn the_hook_s_turn_decides_when_a_turn_starts_and_ends_as_the_row_shows_it() {
        let mut starts = TurnStarts::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        // The hook says the turn began while the engine still reads the pane idle.
        let working = payload("idle", 3, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, working, 2_000), Some(2_000));
        // A long turn the engine reads as done stays the hook's running turn.
        let done = payload("done", 4, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, done, 60_000), Some(2_000));
        let back = payload("working", 5, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, back, 61_000), Some(2_000));
        // The hook's end ends it, whatever the engine reads.
        let ended = payload("working", 5, Some(HookTurn::Done));
        assert_eq!(laid(&mut starts, ended, 70_000), None);
    }

    #[test]
    fn a_prompt_that_lands_before_the_ended_turn_is_read_starts_its_own_turn() {
        let mut starts = TurnStarts::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 2_000),
            Some(2_000)
        );
        // An agent with no hook ended its turn; until its session is read the
        // row still reads working.
        let mut ended = payload("idle", 5, None);
        ended.agents[0].facts = Some(crate::request_view::RowFacts {
            turn_end_unread: true,
            ..Default::default()
        });
        assert_eq!(agent_activity(&ended.agents[0]), AgentActivity::Working);
        assert_eq!(laid(&mut starts, ended, 60_000), None);
        // A letter typed into it at once is a new turn.
        assert_eq!(
            laid(&mut starts, payload("working", 6, None), 60_200),
            Some(60_200)
        );
    }

    #[test]
    fn a_turn_already_running_when_the_pane_is_first_seen_has_no_start() {
        let mut starts = TurnStarts::default();
        // This core started while the agent worked.
        assert_eq!(
            laid(&mut starts, payload("working", 0, None), 600_000),
            None
        );
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 601_000),
            None
        );
        // A pane that restores as unknown and then reads working is the same case.
        let mut restored = TurnStarts::default();
        assert_eq!(
            laid(&mut restored, payload("unknown", 0, None), 600_000),
            None
        );
        assert_eq!(
            laid(&mut restored, payload("working", 1, None), 601_000),
            None
        );
        // Its next turn has a start.
        assert_eq!(laid(&mut restored, payload("idle", 2, None), 650_000), None);
        assert_eq!(
            laid(&mut restored, payload("working", 3, None), 700_000),
            Some(700_000)
        );
    }

    #[test]
    fn a_new_engine_s_first_working_state_is_not_a_turn_the_core_saw_begin() {
        let mut starts = TurnStarts::default();
        assert_eq!(laid(&mut starts, payload("idle", 1, None), 1_000), None);
        // A device's link ended and came back while the agent began a turn: the
        // new engine counts from the start again, here past the last one's count.
        starts.engine_ended(|pane| pane == PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 2, None), 500_000),
            None
        );
        assert_eq!(
            laid(&mut starts, payload("working", 3, None), 501_000),
            None
        );
        // Its next turn has a start; another device's engine ending leaves it.
        assert_eq!(laid(&mut starts, payload("idle", 4, None), 502_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 5, None), 503_000),
            Some(503_000)
        );
        starts.engine_ended(|pane| pane != PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 1, None), 504_000),
            Some(503_000)
        );
        // A link that ends again brings an engine whose count is below the last.
        assert_eq!(laid(&mut starts, payload("idle", 6, None), 505_000), None);
        starts.engine_ended(|pane| pane == PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 0, None), 900_000),
            None
        );
        // Without the link's end, a lower count is the same engine's pane seen on.
        let mut same = TurnStarts::default();
        assert_eq!(laid(&mut same, payload("idle", 9, None), 1_000), None);
        assert_eq!(
            laid(&mut same, payload("working", 2, None), 2_000),
            Some(2_000)
        );
    }

    #[test]
    fn a_turn_that_asks_before_the_core_sees_it_work_has_no_start() {
        // The prompt and its approval passed within one pass after rest; the
        // answer resumes the same turn, not a new one.
        for asks in [
            payload("blocked", 5, None),
            payload("idle", 5, Some(HookTurn::Waiting)),
        ] {
            let mut starts = TurnStarts::default();
            assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
            assert_eq!(laid(&mut starts, asks, 2_000), None);
            assert_eq!(laid(&mut starts, payload("working", 6, None), 62_000), None);
            assert_eq!(laid(&mut starts, payload("idle", 7, None), 70_000), None);
            assert_eq!(
                laid(&mut starts, payload("working", 8, None), 80_000),
                Some(80_000)
            );
        }
    }

    #[test]
    fn another_agent_or_session_in_the_pane_never_takes_the_last_one_s_start() {
        let mut starts = TurnStarts::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 2_000),
            Some(2_000)
        );
        // Its agent ended and another runs in the same pane, seen first at work.
        let codex = payload_of("codex", "native-b", "working", 6, None);
        assert_eq!(laid(&mut starts, codex, 90_000), None);
        // A new session of the same agent is no more the old turn's.
        let mut again = TurnStarts::default();
        assert_eq!(laid(&mut again, payload("working", 4, None), 2_000), None);
        assert_eq!(laid(&mut again, payload("idle", 5, None), 3_000), None);
        assert_eq!(
            laid(&mut again, payload("working", 6, None), 4_000),
            Some(4_000)
        );
        let cleared = payload_of("claude", "native-c", "working", 7, None);
        assert_eq!(laid(&mut again, cleared, 5_000), None);
    }

    #[test]
    fn a_pane_the_payload_no_longer_lists_is_forgotten_and_others_kept() {
        let mut starts = TurnStarts::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        let mut other: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": []})).unwrap();
        // A payload that speaks for another machine's panes leaves this one.
        starts.lay(&mut other, str::to_owned, |pane| pane != PANE, 2_000);
        assert!(starts.panes.contains_key(PANE));
        starts.lay(&mut other, str::to_owned, |_| true, 3_000);
        assert!(starts.panes.is_empty());
    }
}
