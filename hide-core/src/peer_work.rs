//! What a machine tells the machines that may open it about its own work,
//! and what this machine holds of what it was told (PRD device-connect-iroh
//! D-50, B49).
//!
//! A machine that may open another sees that machine's Needs You and Done
//! beside its own. The machine that answers for the work is the only source:
//! [`told`] reads this core's list and keeps what the one table gives the
//! machines that may open it (`whose_work::Reach::peers`), hided sends it on
//! the connection, and the receiving hided hands it to its core as one
//! `peer_work` event per machine, replaced whole. What was received is never
//! sent on, rings nothing here (`whose_work::Whose::TheirsAway`) and goes
//! when the machine is no longer connected.

use serde::{Deserialize, Serialize};

pub use hide_peer_protocol::told::{
    GROUPS, LINE_MISSIONS_BUDGET, MAX_DETAIL_CHARS, MAX_LINE_MISSION_BYTES, MAX_NAME_CHARS,
    MAX_ROW_LINE_BYTES, MAX_ROWS, Told, WorkLine, WorkRow, valid,
};

use crate::agent_state::phone::{GroupRow, PhoneAgent, PhoneBots, PhoneMissions, Projection};
use crate::agent_state::push::{LineKind, OwnAsks, TurnList};

const MAX_ID_BYTES: usize = 256;

/// What this machine holds of one machine it opens.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PeerWork {
    /// The machine's product device id, the id `peers` names it by.
    pub device_id: String,
    /// Its connection id.
    pub key: String,
    #[serde(flatten)]
    pub told: Told,
}

fn clipped(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// `value` written as a JSON object while it fits a row's line bytes.
fn small(value: Option<impl Serialize>) -> Option<serde_json::Value> {
    let value = serde_json::to_value(value?).ok()?;
    let fits = serde_json::to_vec(&value).is_ok_and(|bytes| bytes.len() <= MAX_ROW_LINE_BYTES);
    (fits && value.is_object()).then_some(value)
}

fn row(agent: &PhoneAgent, group: &str) -> WorkRow {
    // The row's line and the facts the shared row rules word it with, as
    // this machine's phones receive them; a line past its bytes goes with
    // its turn, so the reader words the row as a build before them.
    let (line, turn) = match (small(agent.line.as_ref()), agent.turn.as_ref()) {
        (Some(line), None) => (Some(line), None),
        (Some(line), Some(turn)) => match small(Some(turn)) {
            Some(turn) => (Some(line), Some(turn)),
            None => (None, None),
        },
        (None, _) => (None, None),
    };
    WorkRow {
        id: agent.pane_id.clone(),
        group: group.to_owned(),
        title: clipped(&agent.title, MAX_NAME_CHARS),
        agent_kind: clipped(&agent.agent_kind, MAX_NAME_CHARS),
        place: agent
            .place
            .as_deref()
            .map(|place| clipped(place, MAX_NAME_CHARS)),
        mark: clipped(&agent.mark, MAX_NAME_CHARS),
        status_code: clipped(&agent.status_code, MAX_NAME_CHARS),
        detail: agent
            .detail
            .as_deref()
            .map(|detail| clipped(detail, MAX_DETAIL_CHARS)),
        read: agent.read,
        changed_at_unix_ms: agent.changed_at_unix_ms,
        line,
        turn,
        ask: small(agent.ask.as_ref()),
        wait: agent
            .wait
            .as_deref()
            .map(|wait| clipped(wait, MAX_NAME_CHARS)),
        wait_count: agent.wait_count,
        wait_subagents: agent.wait_subagents,
        background_left: agent.background_left,
        children_left: agent.children_left,
        subagents_left: agent.subagents_left,
        asks_behind: agent.asks_behind,
    }
}

/// What this core tells the machines that may open it, read from its own
/// list. Only what the table sends to them: this core's work that runs here,
/// and its own mission, automation and Hide Bot lines that wait on a person,
/// as its notifier rings them (`push::TurnList`), so a line shows on the
/// machine that opens this one exactly while it rings. Work it placed on
/// another machine is not passed on, an external tool's work is the tool's,
/// in no one's shared list (D-50), and a connection request stays on this
/// machine (`LineKind::stays_here`).
///
/// A mission line carries the project it works in and the mission as this
/// machine's phones receive it (`missions`), which the reader's screen words
/// with the rules its own mission rows use; a mission past
/// [`MAX_LINE_MISSION_BYTES`], or past [`LINE_MISSIONS_BUDGET`] with the ones
/// before it, or one the phones' frame left out, goes without.
pub fn told(
    agents: &Projection,
    bots: &PhoneBots,
    own: &OwnAsks,
    missions: &PhoneMissions,
) -> Told {
    let mut told = Told::default();
    for name in GROUPS {
        let Some(group) = agents.groups.iter().find(|group| group.group == name) else {
            continue;
        };
        for top in group.rows.iter().chain(&group.more) {
            let GroupRow::Agent(agent) = top else {
                continue;
            };
            if !agent.whose.reach().peers
                || agent.tool.is_some()
                || agent.pane_id.len() > MAX_ID_BYTES
            {
                continue;
            }
            match name {
                "needs_you" => told.needs_you += 1,
                _ => told.done += 1,
            }
            if told.rows.len() < MAX_ROWS {
                told.rows.push(row(agent, name));
            }
        }
    }
    let mut budget = LINE_MISSIONS_BUDGET;
    for turn in TurnList::of(agents, bots, own).rows() {
        let notice = &turn.notice;
        if !matches!(
            notice.kind,
            LineKind::Mission | LineKind::Automation | LineKind::Bot
        ) || notice.key.pane_id.is_empty()
            || notice.key.pane_id.len() > MAX_ID_BYTES
        {
            continue;
        }
        told.lines_needs_you += 1;
        if told.lines.len() < MAX_ROWS {
            let id = notice.key.pane_id.as_str();
            let (place, mission) = match notice.kind {
                LineKind::Mission => (
                    own.mission_place(id)
                        .map(|place| clipped(place, MAX_NAME_CHARS)),
                    carried(missions, id, &mut budget),
                ),
                _ => (None, None),
            };
            told.lines.push(WorkLine {
                kind: notice.kind.as_str().to_owned(),
                id: notice.key.pane_id.clone(),
                title: clipped(&notice.title, MAX_NAME_CHARS),
                detail: notice
                    .detail
                    .as_deref()
                    .map(|detail| clipped(detail, MAX_DETAIL_CHARS)),
                changed_at_unix_ms: turn.since_unix_ms,
                place,
                mission,
            });
        }
    }
    told
}

/// The mission `id` as the phones' frame holds it, while it fits its line's
/// bytes and what is left of the list's.
fn carried(missions: &PhoneMissions, id: &str, budget: &mut usize) -> Option<serde_json::Value> {
    let mission = missions.items.iter().find(|mission| mission.id == id)?;
    let value = serde_json::to_value(mission).ok()?;
    let bytes = serde_json::to_vec(&value).ok()?.len();
    if bytes > MAX_LINE_MISSION_BYTES || bytes > *budget {
        crate::diagnostic!(serde_json::json!({
            "component": "peer_work", "kind": "peer_work.mission_left_out",
            "mission": id, "bytes": bytes, "left": *budget,
        }));
        return None;
    }
    *budget -= bytes;
    Some(value)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent_state::phone::{project, with_tasks};

    fn agent(pane: &str, group: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut agent = json!({
            "pane_id": pane, "group": group, "agent_kind": "claude",
            "identity_label": format!("task {pane}"), "status_code": "question",
            "detail": "Which branch?", "mark": "turn", "demand": "question",
            "changed_at_unix_ms": 7,
        });
        agent
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        agent
    }

    /// B49, D-50: a machine tells of its own work that runs on it and
    /// waits on a person or is done; work it placed on another machine and
    /// an external tool's work stay with it.
    #[test]
    fn a_machine_tells_only_its_own_work_that_runs_on_it() {
        let rest = json!({
            "navigator": { "agents": [
                agent("w1:p1", "needs_you", json!({
                    "state": {
                        "line": {"text": "Which branch?", "mode": "request", "tone": {"kind": "warning"}},
                        "ask": {"verb": "question", "what": "Which branch?", "more": 0},
                    },
                })),
                agent("w1:p2", "done", json!({"status_code": "done"})),
                agent("w1:p3", "working", json!({})),
                agent("w1:p4", "needs_you", json!({"tool": {"name": "Conductor"}})),
            ]},
            "status": { "remote": [{
                "target_id": "windows", "state": "connected",
                "session": { "agents": [
                    agent("remote:windows:pane:w1:p9", "needs_you", json!({})),
                ]},
            }]},
        });
        let projection = project(&with_tasks(rest), "mac");
        let told = told(
            &projection,
            &PhoneBots::default(),
            &OwnAsks::default(),
            &PhoneMissions::default(),
        );
        assert_eq!((told.needs_you, told.done), (1, 1));
        assert_eq!(
            told.rows
                .iter()
                .map(|row| (row.id.as_str(), row.group.as_str()))
                .collect::<Vec<_>>(),
            [("w1:p1", "needs_you"), ("w1:p2", "done")]
        );
        assert_eq!(told.rows[0].title, "task w1:p1");
        assert_eq!(told.rows[0].detail.as_deref(), Some("Which branch?"));
        // Its second line goes as this machine's phones receive it, for the
        // reader to word by its own rows' rule.
        let phone = projection
            .agents()
            .find(|agent| agent.pane_id == "w1:p1")
            .unwrap();
        assert!(phone.line.is_some());
        assert_eq!(told.rows[0].line, serde_json::to_value(&phone.line).ok());
        assert_eq!(
            told.rows[0].ask,
            Some(json!({"verb": "question", "what": "Which branch?", "more": 0}))
        );
        assert!(valid(&told));
    }

    /// The counts are every row; the rows stop at the cap.
    #[test]
    fn rows_stop_at_the_cap_and_the_counts_do_not() {
        let agents: Vec<_> = (0..MAX_ROWS + 5)
            .map(|at| agent(&format!("w1:p{at}"), "needs_you", json!({})))
            .collect();
        let told = told(
            &project(&with_tasks(json!({"navigator": {"agents": agents}})), "mac"),
            &PhoneBots::default(),
            &OwnAsks::default(),
            &PhoneMissions::default(),
        );
        assert_eq!(told.needs_you as usize, MAX_ROWS + 5);
        assert_eq!(told.rows.len(), MAX_ROWS);
        assert!(valid(&told));
    }

    /// mission-135 peer: a machine tells its own lines that ring, words and
    /// all, beside its agent rows and counted apart from them; a connection
    /// request stays on this machine.
    #[test]
    fn a_machine_tells_its_own_lines_as_they_ring_and_no_connection_request() {
        let rest = json!({
            "navigator": {
                "agents": [agent("w1:p1", "needs_you", json!({}))],
                "workspaces": [
                    {"id": "w1", "label": "elsewhere", "device_id": "mini"},
                    {"id": "w1", "label": "herdr-ide", "device_id": "mac"},
                ],
                "agent_scope": {
                    "mission_asks": ["mission-1"],
                    "connection_requests": [{
                        "line": "00000000000000a1", "name": "claude-code", "since_unix_ms": 3,
                    }],
                },
            },
            "missions": {"items": [{
                "id": "mission-1", "title": "Fix the bug", "workspace_id": "w1", "device_id": "mac",
            }]},
        });
        let own = OwnAsks::read(&rest, None);
        let projection = project(&with_tasks(rest), "mac");
        let told = told(
            &projection,
            &PhoneBots::default(),
            &own,
            &PhoneMissions::default(),
        );
        assert_eq!((told.needs_you, told.done), (1, 0));
        assert_eq!(told.lines_needs_you, 1);
        assert_eq!(
            told.lines,
            [WorkLine {
                kind: "mission".into(),
                id: "mission-1".into(),
                title: "Fix the bug".into(),
                detail: None,
                changed_at_unix_ms: None,
                // Its project, as its row names it; its mission goes with it
                // only while the phones' frame holds it.
                place: Some("herdr-ide".into()),
                mission: None,
            }]
        );
        assert!(valid(&told));
    }
}
