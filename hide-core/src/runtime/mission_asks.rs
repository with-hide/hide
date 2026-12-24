//! What a mission asks of the operator now, as its one 내 차례 row says it
//! (with-hide/hide-private docs/missions.md, A mission's one 내 차례 row).
//!
//! Every ask a mission raises gathers here, the first asked leading: its
//! open decision, no Conductor, the safety net, the Conductor's held letters
//! and notices, a raise only the operator settles, a worker's own block or
//! person's turn, and a merge left to the operator. The Conductor's own row
//! carries none of them, so one thing is never counted twice; the device's
//! Needs You number, the sidebar's row, the Missions tool and the phone all
//! read this list and work none of it out again.

#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;

use super::missions::{AnswerState, MissionView, NodeView};
use crate::agent_state::escalation::Cause;
use crate::coordination::human_turn::HumanKind;
use crate::labels::analysis::LabelEnd;
use crate::missions::{AttentionReason, AttentionTo, MissionStatus, NodeStatus};
use crate::model::SidebarAgentSnapshot;

/// The kind of one ask, which says what the operator does about it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MissionAskKind {
    /// The open decision the Conductor asked, whether it works or rests.
    Decision,
    /// No Conductor holds a planning or running mission.
    Takeover,
    /// Raises the Conductor has not settled (`mission_health::safety_net`).
    SafetyNet,
    /// Letters or notices to the Conductor only the operator can let
    /// through (`delivery::held::letters_held`).
    Letters,
    /// A raise only the operator settles (`AttentionReason::operator_first`).
    Attention,
    /// A node's worker raised past its Conductor (an escalation cause).
    WorkerBlocked,
    /// A step only a person can take that a node's worker declared.
    HumanTurn,
    /// Ready pull requests the plan left to the operator to merge.
    Merge,
}

/// A worker's person's turn as the row says it: what kind of step, where.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct AskHuman {
    pub kind: HumanKind,
    pub place: String,
}

/// One thing a mission asks of the operator now.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionTurnAsk"))]
pub struct MissionAskView {
    pub kind: MissionAskKind,
    /// The node it is about: a raise's, a worker's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// A merge's nodes, in the order to take them (`landing_order`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Why a worker was raised past its Conductor.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
    /// The line a worker's blocked turn left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// A worker's person's turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub human: Option<AskHuman>,
    /// When it was asked, which orders the list.
    pub since_unix_ms: u64,
}

impl MissionAskView {
    fn of(kind: MissionAskKind, since_unix_ms: u64) -> Self {
        Self {
            kind,
            node: None,
            nodes: Vec::new(),
            cause: None,
            line: None,
            human: None,
            since_unix_ms,
        }
    }

    fn on(kind: MissionAskKind, node: &NodeView, since_unix_ms: u64) -> Self {
        Self {
            node: Some(node.key.clone()),
            ..Self::of(kind, since_unix_ms)
        }
    }
}

/// A node worker's raise as a view keeps it (`WorkerRaise::owned`).
#[derive(Debug, Eq, PartialEq)]
pub(super) struct WorkerAsk {
    pub cause: Cause,
    pub since_unix_ms: Option<u64>,
    pub line: Option<String>,
    pub human: Option<AskHuman>,
}

/// What a node worker's row asks the operator now, borrowed from the row,
/// so the views' digest hashes it on every snapshot without a copy and a
/// view being made takes it as its own (`owned`).
#[derive(Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct WorkerRaise<'a> {
    cause: Cause,
    since_unix_ms: Option<u64>,
    line: Option<&'a str>,
    human: Option<(HumanKind, &'a str)>,
}

impl WorkerRaise<'_> {
    pub(super) fn owned(self) -> WorkerAsk {
        WorkerAsk {
            cause: self.cause,
            since_unix_ms: self.since_unix_ms,
            line: self.line.map(str::to_owned),
            human: self.human.map(|(kind, place)| AskHuman {
                kind,
                place: place.to_owned(),
            }),
        }
    }
}

/// A node worker's raise as its row carries it: its escalation, the line a
/// blocked turn left and its declared person's turn.
pub(super) fn worker_raise(row: &SidebarAgentSnapshot) -> Option<WorkerRaise<'_>> {
    let escalation = row.escalation.as_ref()?;
    let line = row
        .request
        .as_ref()
        .filter(|request| request.end == Some(LabelEnd::Blocked))
        .and_then(|request| request.line.as_deref());
    Some(WorkerRaise {
        cause: escalation.cause,
        since_unix_ms: escalation.since_unix_ms,
        line,
        human: row
            .declared_human_turn
            .as_ref()
            .map(|human| (human.kind, human.place.as_str())),
    })
}

/// Every ask of `view`, the first asked first; empty while it asks nothing.
/// `worker` reads a node's worker row's escalation. A closed mission asks
/// only through a raise it still holds, and a cancelled one asks nothing.
pub(super) fn asks_of(
    view: &MissionView,
    worker: impl Fn(&NodeView) -> Option<WorkerAsk>,
) -> Vec<MissionAskView> {
    if !view.status.asks() {
        return Vec::new();
    }
    let mut asks = Vec::new();
    let open = view.status.open();
    let question = view.question.as_ref().map_or(0, |question| question.key);
    // Answered, the decision leaves the row at once while the answer is on
    // its way (`보냄 · 전달 대기` on the map); one that did not arrive asks
    // again.
    let answered = view.answer.as_ref().is_some_and(|answer| {
        answer.key == question && answer.state != Some(AnswerState::Unconfirmed)
    }) && view.answer_failed.is_none();
    let deciding = open && view.decision.is_some() && !answered;
    if deciding {
        // A decision from before questions carried their time is dated by
        // its mission.
        let since = view
            .question
            .as_ref()
            .map_or(view.created_at_unix_ms, |question| {
                question.asked_at_unix_ms
            });
        asks.push(MissionAskView::of(MissionAskKind::Decision, since));
    }
    // An open decision asks the operator first; while it does, no Conductor
    // and the raises it left unsettled wait behind its answer.
    if open && !deciding {
        let running = matches!(
            view.status,
            MissionStatus::Planning | MissionStatus::Running
        );
        if running && !view.conductor.present {
            let since = view.safety_net.as_ref().map_or(
                view.started_at_unix_ms.unwrap_or(view.created_at_unix_ms),
                |net| net.since_unix_ms,
            );
            asks.push(MissionAskView::of(MissionAskKind::Takeover, since));
        } else if let Some(net) = &view.safety_net {
            asks.push(MissionAskView::of(
                MissionAskKind::SafetyNet,
                net.since_unix_ms,
            ));
        }
    }
    let letters = view
        .conductor_letters
        .as_ref()
        .filter(|letters| open && (letters.count > 0 || letters.notices > 0));
    if let Some(letters) = letters {
        asks.push(MissionAskView::of(
            MissionAskKind::Letters,
            letters.since_unix_ms,
        ));
    }
    for node in &view.nodes {
        let Some(attention) = &node.attention else {
            continue;
        };
        if attention.to != AttentionTo::Operator || node.status == NodeStatus::Dropped {
            continue;
        }
        // A gate the decision asks now is answered on the decision, never
        // as an ask of its own too (PRD mission-human-gate D-25).
        let gate_asked = attention.reason == AttentionReason::HumanGate
            && view.question.is_some()
            && node.gate.as_ref().is_some_and(|gate| {
                gate.state == super::mission_gates::GateState::Open && gate.ask == Some(question)
            });
        if !gate_asked {
            asks.push(MissionAskView::on(
                MissionAskKind::Attention,
                node,
                attention.since_unix_ms,
            ));
        }
    }
    // A worker raised only because its letter to the Conductor is held is
    // said by the held letters already.
    let letters_held = letters.is_some_and(|letters| letters.count > 0);
    for node in view
        .nodes
        .iter()
        // The operator stopped the mission themselves: its workers' prompts
        // wait with it.
        .filter(|node| open && view.halt.is_none() && node.status.asks_for_its_worker())
    {
        let Some(raised) = worker(node) else {
            continue;
        };
        if letters_held && matches!(raised.cause, Cause::Draft | Cause::ParentBlocked) {
            continue;
        }
        let since = raised
            .since_unix_ms
            .or(node.started_at_unix_ms)
            .unwrap_or(view.created_at_unix_ms);
        let kind = if raised.cause == Cause::HumanTurn {
            MissionAskKind::HumanTurn
        } else {
            MissionAskKind::WorkerBlocked
        };
        asks.push(MissionAskView {
            cause: (kind == MissionAskKind::WorkerBlocked).then_some(raised.cause),
            line: raised
                .line
                .filter(|_| kind == MissionAskKind::WorkerBlocked),
            human: raised.human.filter(|_| kind == MissionAskKind::HumanTurn),
            ..MissionAskView::on(kind, node, since)
        });
    }
    // A ready pull request the plan gives the operator to merge is one, the
    // mission running or waiting on its merges; the rest of a merge wait's
    // landing is the mission's state, not an ask.
    if open {
        let due = |key: &String| {
            view.nodes
                .iter()
                .find(|node| &node.key == key)
                .filter(|node| merge_due(node))
        };
        let nodes: Vec<&NodeView> = view.landing_order.iter().filter_map(due).collect();
        if let Some(since) = nodes
            .iter()
            .map(|node| node.finished_at_unix_ms.unwrap_or_default())
            .min()
        {
            asks.push(MissionAskView {
                nodes: nodes.iter().map(|node| node.key.clone()).collect(),
                ..MissionAskView::of(MissionAskKind::Merge, since)
            });
        }
    }
    asks.sort_by_key(|ask| ask.since_unix_ms);
    asks
}

fn merge_due(node: &NodeView) -> bool {
    node.merge
        .as_ref()
        .is_some_and(|merge| merge.state == super::mission_landing::MergeStep::Due)
}

/// The newest of what `view` asks now, by when each was raised, a safety
/// net by its newest held node and a merge by its newest due node, since
/// each of those asks shows its oldest; none while it asks nothing. The
/// operator's 치우기 holds the row out until this passes it.
pub(super) fn newest_ask_since(view: &MissionView) -> Option<u64> {
    view.asks
        .iter()
        .map(|ask| match (ask.kind, &view.safety_net) {
            (MissionAskKind::SafetyNet | MissionAskKind::Takeover, Some(net)) => net
                .nodes
                .iter()
                .map(|node| node.since_unix_ms)
                .max()
                .unwrap_or(net.since_unix_ms)
                .max(ask.since_unix_ms),
            (MissionAskKind::Merge, _) => view
                .nodes
                .iter()
                .filter(|node| ask.nodes.contains(&node.key))
                .map(|node| node.finished_at_unix_ms.unwrap_or_default())
                .max()
                .unwrap_or_default()
                .max(ask.since_unix_ms),
            _ => ask.since_unix_ms,
        })
        .max()
}
