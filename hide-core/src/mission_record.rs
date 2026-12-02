//! The mission file's record: a mission and its nodes in the one flat shape
//! a book has always held (book schema 5), apart from how the core keeps them
//! (ADR 0067). The core keeps a mission as its blueprint copy
//! (`workflow::Blueprint`) and each node's run (`NodeState`); a book holds
//! both in one record per node, the plan's fields and the run's side by side
//! in the order every build before wrote them, so nothing is migrated and an
//! older build reads every mission. Writing borrows the two halves into that
//! record (`MissionOut`); reading takes the record apart (`StoredMission`).
//!
//! A node's finish lines stay whole in its run, which is what the file holds;
//! the plan's definitions of them (its own lines' words, its reviews and
//! verifications, its gate) are read back from those lines.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::mission_criteria::{CheckInput, CheckKind, Criterion, CriterionKind};
use crate::missions::*;
use crate::workflow::{Blueprint, NodePlan};

impl Serialize for Mission {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Each run record is joined with its plan by place; a run and a plan
        // that disagree would drop or misfile a node, so nothing is written.
        let joined = self.nodes.len() == self.blueprint.nodes.len()
            && self
                .nodes
                .iter()
                .zip(&self.blueprint.nodes)
                .all(|(state, plan)| state.key == plan.key);
        if !joined {
            return Err(serde::ser::Error::custom(format!(
                "mission {} holds a run that is not its blueprint's",
                self.id
            )));
        }
        MissionOut::new(self).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Mission {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        StoredMission::deserialize(deserializer).map(Mission::from)
    }
}

/// The words of a node's own lines, `c1` first.
fn own_lines(lines: &[Criterion]) -> Vec<String> {
    lines
        .iter()
        .filter(|line| line.kind == CriterionKind::Own)
        .map(|line| line.text.clone().unwrap_or_default())
        .collect()
}

/// The reviews and verifications a node's lines were planned with.
fn checks(lines: &[Criterion]) -> Vec<CheckInput> {
    [CheckKind::Review, CheckKind::Verify]
        .into_iter()
        .filter_map(|kind| {
            let line = lines.iter().find(|line| line.kind == kind.kind())?;
            Some(CheckInput {
                kind,
                rule: line.rule.unwrap_or_default(),
                by: line
                    .checkers
                    .iter()
                    .map(|checker| checker.worker.clone())
                    .collect(),
            })
        })
        .collect()
}

/// The gate a node's human line was planned with.
fn gate(lines: &[Criterion]) -> Option<GateInput> {
    crate::mission_criteria::gate(lines).map(|line| GateInput {
        look: line.text.clone().unwrap_or_default(),
        when: line.when,
        after: line.after,
    })
}

fn null_is_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Option::<String>::deserialize(deserializer).map(Option::unwrap_or_default)
}

fn slice_empty<T>(slice: &&[T]) -> bool {
    slice.is_empty()
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

/// A node as the file holds it; its fields are documented on `NodeState`
/// and `workflow::NodePlan`.
#[derive(Deserialize)]
pub(crate) struct StoredNode {
    key: String,
    title: String,
    kind: NodeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    preset: Option<Preset>,
    #[serde(default)]
    depends_on: Vec<Dependency>,
    status: NodeStatus,
    #[serde(default)]
    delivery: Option<Delivery>,
    #[serde(default)]
    worker: Option<Worker>,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    prs: Vec<u32>,
    #[serde(default)]
    base_pr: Option<u32>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    attempts: u8,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    views: Vec<ViewLink>,
    #[serde(default)]
    line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reported: Option<String>,
    #[serde(default)]
    change: Option<String>,
    #[serde(default)]
    review: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    criteria: Vec<Criterion>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    steps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brief: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait_target: Option<crate::waits::WaitTarget>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait_until_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait_outcome: Option<crate::waits::WaitOutcome>,
    #[serde(default, skip_serializing_if = "is_zero")]
    reopened: u8,
    #[serde(default)]
    issues: Vec<u32>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    finished_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pr_seen: Vec<PrSeen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    remote_folder: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    done_head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    in_main: Option<Landed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch_ahead: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    outside_round: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checks: Option<Checks>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attention: Option<Attention>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    handled: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resumed: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    round: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hide: Option<HideMark>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    lines_met: Vec<Dependency>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    woken: Vec<Woken>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    launched: Option<NodeLaunch>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pushed_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    worked_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    own_met_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    warnings: Vec<NodeWarning>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    hold: Option<NodeHold>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    operator_merge: Option<String>,
}

/// A mission as the file holds it; its fields are documented on `Mission`
/// and `workflow::Blueprint`.
#[derive(Deserialize)]
pub(crate) struct StoredMission {
    id: String,
    title: String,
    project: String,
    #[serde(default, deserialize_with = "null_is_empty")]
    workspace_id: String,
    #[serde(default)]
    checkout_path: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    plain_folder: bool,
    device_id: String,
    conductor: Conductor,
    status: MissionStatus,
    scope: MissionScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    destination: Option<String>,
    cap: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    strength: Option<Strength>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checkers: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    exempt: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    decided: Vec<Decided>,
    #[serde(default)]
    nodes: Vec<StoredNode>,
    #[serde(default)]
    merge_order: Vec<String>,
    #[serde(default)]
    check: Option<String>,
    #[serde(default)]
    github: Option<String>,
    #[serde(default)]
    decision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    question: Option<Question>,
    #[serde(default)]
    question_seq: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    conductor_views: Vec<ViewLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answer: Option<Answer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    answer_failed: Option<AnswerFailure>,
    #[serde(default)]
    delay: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delay_until_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    put_away_unix_ms: Option<u64>,
    #[serde(default)]
    report: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder_line: Option<FolderLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin_report: Option<OriginReport>,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    closed_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    wakes: Vec<PendingWake>,
    #[serde(default)]
    wake_seq: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    round_seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end_asked_at_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    attention_seq: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reopened_on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    handover: Option<Handover>,
}

/// A node written as the file holds it, borrowed from its plan and its run.
#[derive(Serialize)]
struct NodeOut<'a> {
    key: &'a String,
    title: &'a String,
    kind: &'a NodeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    preset: Option<&'a Preset>,
    depends_on: &'a [Dependency],
    status: &'a NodeStatus,
    delivery: Option<&'a Delivery>,
    worker: Option<&'a Worker>,
    agent_id: Option<&'a String>,
    #[serde(skip_serializing_if = "slice_empty")]
    prs: &'a [u32],
    base_pr: Option<&'a u32>,
    branch: Option<&'a String>,
    attempts: u8,
    #[serde(skip_serializing_if = "slice_empty")]
    views: &'a [ViewLink],
    line: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reported: Option<&'a String>,
    change: Option<&'a String>,
    review: Option<&'a String>,
    #[serde(skip_serializing_if = "slice_empty")]
    criteria: &'a [Criterion],
    #[serde(skip_serializing_if = "slice_empty")]
    steps: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    brief: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait_target: Option<&'a crate::waits::WaitTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait_until_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    wait_outcome: Option<&'a crate::waits::WaitOutcome>,
    #[serde(skip_serializing_if = "is_zero")]
    reopened: u8,
    issues: &'a [u32],
    paths: &'a [String],
    started_at_unix_ms: Option<&'a u64>,
    finished_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "slice_empty")]
    pr_seen: &'a [PrSeen],
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remote_folder: Option<&'a (String, String)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    done_head: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    in_main: Option<&'a Landed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch_ahead: Option<&'a String>,
    #[serde(skip_serializing_if = "is_zero_u64")]
    outside_round: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    verdict: Option<&'a Verdict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checks: Option<&'a Checks>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attention: Option<&'a Attention>,
    #[serde(skip_serializing_if = "slice_empty")]
    handled: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    resumed: Option<&'a String>,
    #[serde(skip_serializing_if = "is_zero_u32")]
    round: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    hide: Option<&'a HideMark>,
    #[serde(skip_serializing_if = "slice_empty")]
    lines_met: &'a [Dependency],
    #[serde(skip_serializing_if = "slice_empty")]
    woken: &'a [Woken],
    #[serde(skip_serializing_if = "Option::is_none")]
    launched: Option<&'a NodeLaunch>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pushed_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    worked_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    own_met_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "slice_empty")]
    warnings: &'a [NodeWarning],
    #[serde(skip_serializing_if = "Option::is_none")]
    hold: Option<&'a NodeHold>,
    #[serde(skip_serializing_if = "Option::is_none")]
    operator_merge: Option<&'a String>,
}

/// A mission written as the file holds it, borrowed from its blueprint
/// and its run.
#[derive(Serialize)]
struct MissionOut<'a> {
    id: &'a String,
    title: &'a String,
    project: &'a String,
    workspace_id: &'a String,
    checkout_path: &'a String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    plain_folder: bool,
    device_id: &'a String,
    conductor: &'a Conductor,
    status: &'a MissionStatus,
    scope: &'a MissionScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    destination: Option<&'a String>,
    cap: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    strength: Option<&'a Strength>,
    #[serde(skip_serializing_if = "Option::is_none")]
    checkers: Option<&'a serde_json::Value>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    exempt: bool,
    #[serde(skip_serializing_if = "slice_empty")]
    decided: &'a [Decided],
    nodes: Vec<NodeOut<'a>>,
    merge_order: &'a [String],
    check: Option<&'a String>,
    github: Option<&'a String>,
    decision: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    question: Option<&'a Question>,
    question_seq: u64,
    #[serde(skip_serializing_if = "slice_empty")]
    conductor_views: &'a [ViewLink],
    #[serde(skip_serializing_if = "Option::is_none")]
    answer: Option<&'a Answer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    answer_failed: Option<&'a AnswerFailure>,
    delay: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    delay_until_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    put_away_unix_ms: Option<&'a u64>,
    report: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    folder_line: Option<&'a FolderLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    origin_report: Option<&'a OriginReport>,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    started_at_unix_ms: Option<&'a u64>,
    closed_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "slice_empty")]
    wakes: &'a [PendingWake],
    wake_seq: u64,
    #[serde(skip_serializing_if = "is_zero_u64")]
    round_seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_asked_at_unix_ms: Option<&'a u64>,
    #[serde(skip_serializing_if = "is_zero_u64")]
    attention_seq: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reopened_on: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    handover: Option<&'a Handover>,
}

impl<'a> NodeOut<'a> {
    fn new(plan: &'a NodePlan, state: &'a NodeState) -> Self {
        Self {
            key: &state.key,
            title: &plan.title,
            kind: &plan.kind,
            preset: plan.preset.as_ref(),
            depends_on: &plan.depends_on,
            status: &state.status,
            delivery: plan.delivery.as_ref(),
            worker: plan.worker.as_ref(),
            agent_id: state.agent_id.as_ref(),
            prs: &state.prs,
            base_pr: state.base_pr.as_ref(),
            branch: state.branch.as_ref(),
            attempts: state.attempts,
            views: &state.views,
            line: state.line.as_ref(),
            reported: state.reported.as_ref(),
            change: plan.change.as_ref(),
            review: state.review.as_ref(),
            criteria: &state.criteria,
            steps: &plan.steps,
            brief: state.brief.as_ref(),
            wait_target: plan.wait_target.as_ref(),
            wait_until_unix_ms: plan.wait_until_unix_ms.as_ref(),
            wait_outcome: state.wait_outcome.as_ref(),
            reopened: state.reopened,
            issues: &plan.issues,
            paths: &plan.paths,
            started_at_unix_ms: state.started_at_unix_ms.as_ref(),
            finished_at_unix_ms: state.finished_at_unix_ms.as_ref(),
            pr_seen: &state.pr_seen,
            commit: state.commit.as_ref(),
            folder: state.folder.as_ref(),
            remote_folder: state.remote_folder.as_ref(),
            done_head: state.done_head.as_ref(),
            in_main: state.in_main.as_ref(),
            branch_ahead: state.branch_ahead.as_ref(),
            outside_round: state.outside_round,
            verdict: state.verdict.as_ref(),
            checks: state.checks.as_ref(),
            attention: state.attention.as_ref(),
            handled: &state.handled,
            resumed: state.resumed.as_ref(),
            round: state.round,
            hide: state.hide.as_ref(),
            lines_met: &state.lines_met,
            woken: &state.woken,
            launched: state.launched.as_ref(),
            pushed_at_unix_ms: state.pushed_at_unix_ms.as_ref(),
            worked_at_unix_ms: state.worked_at_unix_ms.as_ref(),
            own_met_at_unix_ms: state.own_met_at_unix_ms.as_ref(),
            warnings: &state.warnings,
            hold: state.hold.as_ref(),
            operator_merge: plan.operator_merge.as_ref(),
        }
    }
}

impl<'a> MissionOut<'a> {
    fn new(mission: &'a Mission) -> Self {
        Self {
            id: &mission.id,
            title: &mission.blueprint.title,
            project: &mission.project,
            workspace_id: &mission.workspace_id,
            checkout_path: &mission.checkout_path,
            plain_folder: mission.plain_folder,
            device_id: &mission.device_id,
            conductor: &mission.conductor,
            status: &mission.status,
            scope: &mission.blueprint.scope,
            destination: mission.blueprint.destination.as_ref(),
            cap: mission.blueprint.cap,
            strength: mission.blueprint.strength.as_ref(),
            checkers: mission.checkers.as_ref(),
            exempt: mission.exempt,
            decided: &mission.decided,
            nodes: mission
                .nodes()
                .map(|node| NodeOut::new(node.plan, node.state))
                .collect(),
            merge_order: &mission.blueprint.merge_order,
            check: mission.blueprint.check.as_ref(),
            github: mission.blueprint.github.as_ref(),
            decision: mission.decision.as_ref(),
            question: mission.question.as_ref(),
            question_seq: mission.question_seq,
            conductor_views: &mission.conductor_views,
            answer: mission.answer.as_ref(),
            answer_failed: mission.answer_failed.as_ref(),
            delay: mission.delay.as_ref(),
            delay_until_unix_ms: mission.delay_until_unix_ms.as_ref(),
            put_away_unix_ms: mission.put_away_unix_ms.as_ref(),
            report: mission.report.as_ref(),
            folder_line: mission.folder_line.as_ref(),
            origin_report: mission.origin_report.as_ref(),
            created_at_unix_ms: mission.created_at_unix_ms,
            updated_at_unix_ms: mission.updated_at_unix_ms,
            started_at_unix_ms: mission.started_at_unix_ms.as_ref(),
            closed_at_unix_ms: mission.closed_at_unix_ms.as_ref(),
            wakes: &mission.wakes,
            wake_seq: mission.wake_seq,
            round_seq: mission.round_seq,
            end_asked_at_unix_ms: mission.end_asked_at_unix_ms.as_ref(),
            attention_seq: mission.attention_seq,
            reopened_on: mission.reopened_on.as_ref(),
            handover: mission.handover.as_ref(),
        }
    }
}

impl StoredNode {
    /// The node's plan and its run.
    fn split(self) -> (NodePlan, NodeState) {
        let plan = NodePlan {
            key: self.key.clone(),
            title: self.title,
            kind: self.kind,
            preset: self.preset,
            depends_on: self.depends_on,
            delivery: self.delivery,
            worker: self.worker,
            criteria: own_lines(&self.criteria),
            checks: checks(&self.criteria),
            gate: gate(&self.criteria),
            steps: self.steps,
            wait_target: self.wait_target,
            wait_until_unix_ms: self.wait_until_unix_ms,
            issues: self.issues,
            paths: self.paths,
            change: self.change,
            operator_merge: self.operator_merge,
        };
        let state = NodeState {
            key: self.key,
            status: self.status,
            agent_id: self.agent_id,
            prs: self.prs,
            base_pr: self.base_pr,
            branch: self.branch,
            attempts: self.attempts,
            views: self.views,
            line: self.line,
            reported: self.reported,
            review: self.review,
            criteria: self.criteria,
            brief: self.brief,
            wait_outcome: self.wait_outcome,
            reopened: self.reopened,
            started_at_unix_ms: self.started_at_unix_ms,
            finished_at_unix_ms: self.finished_at_unix_ms,
            pr_seen: self.pr_seen,
            commit: self.commit,
            folder: self.folder,
            remote_folder: self.remote_folder,
            done_head: self.done_head,
            in_main: self.in_main,
            branch_ahead: self.branch_ahead,
            outside_round: self.outside_round,
            verdict: self.verdict,
            checks: self.checks,
            attention: self.attention,
            handled: self.handled,
            resumed: self.resumed,
            round: self.round,
            hide: self.hide,
            lines_met: self.lines_met,
            woken: self.woken,
            launched: self.launched,
            pushed_at_unix_ms: self.pushed_at_unix_ms,
            worked_at_unix_ms: self.worked_at_unix_ms,
            own_met_at_unix_ms: self.own_met_at_unix_ms,
            warnings: self.warnings,
            hold: self.hold,
        };
        (plan, state)
    }
}

impl From<StoredMission> for Mission {
    fn from(stored: StoredMission) -> Self {
        let (plans, nodes): (Vec<NodePlan>, Vec<NodeState>) =
            stored.nodes.into_iter().map(StoredNode::split).unzip();
        Mission {
            id: stored.id,
            project: stored.project,
            workspace_id: stored.workspace_id,
            checkout_path: stored.checkout_path,
            plain_folder: stored.plain_folder,
            device_id: stored.device_id,
            conductor: stored.conductor,
            status: stored.status,
            checkers: stored.checkers,
            exempt: stored.exempt,
            decided: stored.decided,
            decision: stored.decision,
            question: stored.question,
            question_seq: stored.question_seq,
            conductor_views: stored.conductor_views,
            answer: stored.answer,
            answer_failed: stored.answer_failed,
            delay: stored.delay,
            delay_until_unix_ms: stored.delay_until_unix_ms,
            put_away_unix_ms: stored.put_away_unix_ms,
            report: stored.report,
            folder_line: stored.folder_line,
            origin_report: stored.origin_report,
            created_at_unix_ms: stored.created_at_unix_ms,
            updated_at_unix_ms: stored.updated_at_unix_ms,
            started_at_unix_ms: stored.started_at_unix_ms,
            closed_at_unix_ms: stored.closed_at_unix_ms,
            wakes: stored.wakes,
            wake_seq: stored.wake_seq,
            round_seq: stored.round_seq,
            end_asked_at_unix_ms: stored.end_asked_at_unix_ms,
            attention_seq: stored.attention_seq,
            reopened_on: stored.reopened_on,
            handover: stored.handover,
            blueprint: Blueprint {
                title: stored.title,
                scope: stored.scope,
                destination: stored.destination,
                cap: stored.cap,
                strength: stored.strength,
                github: stored.github,
                check: stored.check,
                merge_order: stored.merge_order,
                nodes: plans,
            },
            nodes,
        }
    }
}

#[cfg(test)]
impl Mission {
    /// Sets the mission's nodes from records written as the file holds them.
    pub(crate) fn set_node_records(&mut self, records: Vec<serde_json::Value>) {
        let mut value = serde_json::to_value(&*self).expect("a mission encodes");
        value["nodes"] = serde_json::Value::Array(records);
        *self = serde_json::from_value(value).expect("node records decode");
    }

    /// Node `at` as the file holds it.
    pub(crate) fn node_record(&self, at: usize) -> serde_json::Value {
        serde_json::to_value(self).expect("a mission encodes")["nodes"][at].clone()
    }
}
