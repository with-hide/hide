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
//!
//! A mission's repositories (PRD mission-multi-repo D-14) take one spelling
//! rule, the same for a record of any build: a node's first repository's
//! work is in the node's own fields (`prs`, `base_pr`, `pr_seen`, `folder`,
//! `remote_folder`, `commit`, `in_main`, `done_head`), unnamed, and only its
//! other repositories' work is named, in `more`; the mission's table
//! (`repos`), a node's `repos`, `more` and `work_folder` are written only
//! when they hold something. So a mission in its home alone, one written
//! before repositories included, is written byte for byte as before.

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
    #[serde(default)]
    preset: Option<Preset>,
    #[serde(default)]
    depends_on: Vec<Dependency>,
    status: NodeStatus,
    #[serde(default)]
    delivery: Option<Delivery>,
    #[serde(default)]
    worker: Option<Worker>,
    #[serde(default)]
    repos: Vec<String>,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    prs: Vec<u32>,
    #[serde(default)]
    base_pr: Option<u32>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    attempts: u8,
    #[serde(default)]
    views: Vec<ViewLink>,
    #[serde(default)]
    line: Option<String>,
    #[serde(default)]
    reported: Option<String>,
    #[serde(default)]
    change: Option<String>,
    #[serde(default)]
    review: Option<String>,
    #[serde(default)]
    criteria: Vec<Criterion>,
    #[serde(default)]
    line_work: Vec<LineWork>,
    #[serde(default)]
    steps: Vec<String>,
    #[serde(default)]
    brief: Option<String>,
    #[serde(default)]
    wait_target: Option<crate::waits::WaitTarget>,
    #[serde(default)]
    wait_until_unix_ms: Option<u64>,
    #[serde(default)]
    wait_outcome: Option<crate::waits::WaitOutcome>,
    #[serde(default)]
    reopened: u8,
    #[serde(default)]
    issues: Vec<u32>,
    #[serde(default)]
    other_issues: Vec<crate::mission_issues::OtherIssue>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    finished_at_unix_ms: Option<u64>,
    #[serde(default)]
    pr_seen: Vec<PrSeen>,
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    remote_folder: Option<(String, String)>,
    #[serde(default)]
    done_head: Option<String>,
    #[serde(default)]
    in_main: Option<Landed>,
    #[serde(default)]
    more: Vec<crate::mission_repos::RepoWork>,
    #[serde(default)]
    work_folder: Option<String>,
    #[serde(default)]
    branch_ahead: Option<String>,
    #[serde(default)]
    outside_round: u64,
    #[serde(default)]
    verdict: Option<Verdict>,
    #[serde(default)]
    checks: Option<Checks>,
    #[serde(default)]
    attention: Option<Attention>,
    #[serde(default)]
    handled: Vec<String>,
    #[serde(default)]
    resumed: Option<String>,
    #[serde(default)]
    round: u32,
    #[serde(default)]
    hide: Option<HideMark>,
    #[serde(default)]
    lines_met: Vec<Dependency>,
    #[serde(default)]
    woken: Vec<Woken>,
    #[serde(default)]
    launched: Option<NodeLaunch>,
    #[serde(default)]
    pushed_at_unix_ms: Option<u64>,
    #[serde(default)]
    worked_at_unix_ms: Option<u64>,
    #[serde(default)]
    own_met_at_unix_ms: Option<u64>,
    #[serde(default)]
    warnings: Vec<NodeWarning>,
    #[serde(default)]
    hold: Option<NodeHold>,
    #[serde(default)]
    operator_merge: Option<String>,
    #[serde(default)]
    given_title: Option<String>,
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
    #[serde(default)]
    plain_folder: bool,
    #[serde(default)]
    bot_folder: Option<String>,
    device_id: String,
    conductor: Conductor,
    status: MissionStatus,
    scope: MissionScope,
    #[serde(default)]
    destination: Option<String>,
    cap: u8,
    #[serde(default)]
    strength: Option<Strength>,
    #[serde(default)]
    checkers: Option<serde_json::Value>,
    #[serde(default)]
    exempt: bool,
    #[serde(default)]
    decided: Vec<Decided>,
    #[serde(default)]
    nodes: Vec<StoredNode>,
    #[serde(default)]
    merge_order: Vec<String>,
    #[serde(default)]
    repos: Vec<crate::mission_repos::RepoPlan>,
    #[serde(default)]
    check: Option<String>,
    #[serde(default)]
    github: Option<String>,
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    question: Option<Question>,
    #[serde(default)]
    question_seq: u64,
    #[serde(default)]
    conductor_views: Vec<ViewLink>,
    #[serde(default)]
    answer: Option<Answer>,
    #[serde(default)]
    turn_answers: Vec<crate::missions::TurnAnswer>,
    #[serde(default)]
    answer_failed: Option<AnswerFailure>,
    #[serde(default)]
    delay: Option<String>,
    #[serde(default)]
    delay_until_unix_ms: Option<u64>,
    #[serde(default)]
    put_away_unix_ms: Option<u64>,
    #[serde(default)]
    report: Option<String>,
    #[serde(default)]
    folder_line: Option<FolderLine>,
    #[serde(default)]
    folder_lines: Vec<FolderLine>,
    #[serde(default)]
    origin_report: Option<OriginReport>,
    #[serde(default)]
    net_parent: Option<NetParent>,
    created_at_unix_ms: u64,
    updated_at_unix_ms: u64,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    closed_at_unix_ms: Option<u64>,
    #[serde(default)]
    wakes: Vec<PendingWake>,
    #[serde(default)]
    wake_seq: u64,
    #[serde(default)]
    round_seq: u64,
    #[serde(default)]
    end_asked_at_unix_ms: Option<u64>,
    #[serde(default)]
    attention_seq: u64,
    #[serde(default)]
    reopened_on: Option<String>,
    #[serde(default)]
    handover: Option<Handover>,
    #[serde(default)]
    given_title: Option<String>,
    #[serde(default)]
    halt: Option<crate::mission_halt::Halt>,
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
    #[serde(skip_serializing_if = "slice_empty")]
    repos: &'a [String],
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
    line_work: &'a [LineWork],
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
    #[serde(skip_serializing_if = "slice_empty")]
    other_issues: &'a [crate::mission_issues::OtherIssue],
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
    #[serde(skip_serializing_if = "slice_empty")]
    more: &'a [crate::mission_repos::RepoWork],
    #[serde(skip_serializing_if = "Option::is_none")]
    work_folder: Option<&'a String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    given_title: Option<&'a String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    bot_folder: &'a Option<String>,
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
    #[serde(skip_serializing_if = "slice_empty")]
    repos: &'a [crate::mission_repos::RepoPlan],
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
    #[serde(skip_serializing_if = "slice_empty")]
    turn_answers: &'a [crate::missions::TurnAnswer],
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
    #[serde(skip_serializing_if = "slice_empty")]
    folder_lines: &'a [FolderLine],
    #[serde(skip_serializing_if = "Option::is_none")]
    origin_report: Option<&'a OriginReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    net_parent: Option<&'a NetParent>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    given_title: Option<&'a String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    halt: Option<&'a crate::mission_halt::Halt>,
}

impl<'a> NodeOut<'a> {
    fn new(plan: &'a NodePlan, state: &'a NodeState) -> Self {
        // Every field of both halves is named, so a field added to either
        // fails to build until the record writes it. A plan's key and its
        // lines' definitions are written from the run (`criteria`).
        let NodePlan {
            key: _,
            title,
            kind,
            preset,
            depends_on,
            delivery,
            worker,
            repos,
            criteria: _,
            checks: _,
            gate: _,
            steps,
            wait_target,
            wait_until_unix_ms,
            issues,
            other_issues,
            paths,
            change,
            operator_merge,
        } = plan;
        let NodeState {
            key,
            status,
            agent_id,
            prs,
            base_pr,
            branch,
            attempts,
            views,
            line,
            reported,
            review,
            criteria,
            line_work,
            brief,
            wait_outcome,
            reopened,
            started_at_unix_ms,
            finished_at_unix_ms,
            pr_seen,
            commit,
            folder,
            remote_folder,
            done_head,
            in_main,
            branch_ahead,
            outside_round,
            verdict,
            checks,
            attention,
            handled,
            resumed,
            round,
            hide,
            lines_met,
            woken,
            launched,
            pushed_at_unix_ms,
            worked_at_unix_ms,
            own_met_at_unix_ms,
            warnings,
            hold,
            given_title,
            more,
            work_folder,
        } = state;
        Self {
            key,
            title,
            kind,
            preset: preset.as_ref(),
            depends_on,
            status,
            delivery: delivery.as_ref(),
            worker: worker.as_ref(),
            repos,
            agent_id: agent_id.as_ref(),
            prs,
            base_pr: base_pr.as_ref(),
            branch: branch.as_ref(),
            attempts: *attempts,
            views,
            line: line.as_ref(),
            reported: reported.as_ref(),
            change: change.as_ref(),
            review: review.as_ref(),
            criteria,
            line_work,
            steps,
            brief: brief.as_ref(),
            wait_target: wait_target.as_ref(),
            wait_until_unix_ms: wait_until_unix_ms.as_ref(),
            wait_outcome: wait_outcome.as_ref(),
            reopened: *reopened,
            issues,
            other_issues,
            paths,
            started_at_unix_ms: started_at_unix_ms.as_ref(),
            finished_at_unix_ms: finished_at_unix_ms.as_ref(),
            pr_seen,
            commit: commit.as_ref(),
            folder: folder.as_ref(),
            remote_folder: remote_folder.as_ref(),
            done_head: done_head.as_ref(),
            in_main: in_main.as_ref(),
            more,
            work_folder: work_folder.as_ref(),
            branch_ahead: branch_ahead.as_ref(),
            outside_round: *outside_round,
            verdict: verdict.as_ref(),
            checks: checks.as_ref(),
            attention: attention.as_ref(),
            handled,
            resumed: resumed.as_ref(),
            round: *round,
            hide: hide.as_ref(),
            lines_met,
            woken,
            launched: launched.as_ref(),
            pushed_at_unix_ms: pushed_at_unix_ms.as_ref(),
            worked_at_unix_ms: worked_at_unix_ms.as_ref(),
            own_met_at_unix_ms: own_met_at_unix_ms.as_ref(),
            warnings,
            hold: hold.as_ref(),
            operator_merge: operator_merge.as_ref(),
            given_title: given_title.as_ref(),
        }
    }
}

impl<'a> MissionOut<'a> {
    fn new(mission: &'a Mission) -> Self {
        // Every field is named, so one added fails to build until the
        // record writes it.
        let Mission {
            id,
            project,
            workspace_id,
            checkout_path,
            plain_folder,
            bot_folder,
            device_id,
            conductor,
            status,
            checkers,
            exempt,
            decided,
            blueprint,
            nodes,
            decision,
            question,
            question_seq,
            conductor_views,
            answer,
            turn_answers,
            answer_failed,
            delay,
            delay_until_unix_ms,
            put_away_unix_ms,
            report,
            folder_line,
            folder_lines,
            origin_report,
            net_parent,
            created_at_unix_ms,
            updated_at_unix_ms,
            started_at_unix_ms,
            closed_at_unix_ms,
            wakes,
            wake_seq,
            round_seq,
            end_asked_at_unix_ms,
            attention_seq,
            reopened_on,
            handover,
            given_title,
            halt,
        } = mission;
        let Blueprint {
            title,
            scope,
            destination,
            cap,
            strength,
            github,
            check,
            merge_order,
            repos,
            nodes: plans,
        } = blueprint;
        Self {
            id,
            title,
            project,
            workspace_id,
            checkout_path,
            plain_folder: *plain_folder,
            bot_folder,
            device_id,
            conductor,
            status,
            scope,
            destination: destination.as_ref(),
            cap: *cap,
            strength: strength.as_ref(),
            checkers: checkers.as_ref(),
            exempt: *exempt,
            decided,
            nodes: plans
                .iter()
                .zip(nodes)
                .map(|(plan, state)| NodeOut::new(plan, state))
                .collect(),
            merge_order,
            repos,
            check: check.as_ref(),
            github: github.as_ref(),
            decision: decision.as_ref(),
            question: question.as_ref(),
            question_seq: *question_seq,
            conductor_views,
            answer: answer.as_ref(),
            turn_answers,
            answer_failed: answer_failed.as_ref(),
            delay: delay.as_ref(),
            delay_until_unix_ms: delay_until_unix_ms.as_ref(),
            put_away_unix_ms: put_away_unix_ms.as_ref(),
            report: report.as_ref(),
            folder_line: folder_line.as_ref(),
            folder_lines,
            origin_report: origin_report.as_ref(),
            net_parent: net_parent.as_ref(),
            created_at_unix_ms: *created_at_unix_ms,
            updated_at_unix_ms: *updated_at_unix_ms,
            started_at_unix_ms: started_at_unix_ms.as_ref(),
            closed_at_unix_ms: closed_at_unix_ms.as_ref(),
            wakes,
            wake_seq: *wake_seq,
            round_seq: *round_seq,
            end_asked_at_unix_ms: end_asked_at_unix_ms.as_ref(),
            attention_seq: *attention_seq,
            reopened_on: reopened_on.as_ref(),
            handover: handover.as_ref(),
            given_title: given_title.as_ref(),
            halt: halt.as_ref(),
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
            repos: self.repos,
            criteria: own_lines(&self.criteria),
            checks: checks(&self.criteria),
            gate: gate(&self.criteria),
            steps: self.steps,
            wait_target: self.wait_target,
            wait_until_unix_ms: self.wait_until_unix_ms,
            issues: self.issues,
            other_issues: self.other_issues,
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
            line_work: self.line_work,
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
            given_title: self.given_title,
            more: self.more,
            work_folder: self.work_folder,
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
            bot_folder: stored.bot_folder,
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
            turn_answers: stored.turn_answers,
            answer_failed: stored.answer_failed,
            delay: stored.delay,
            delay_until_unix_ms: stored.delay_until_unix_ms,
            put_away_unix_ms: stored.put_away_unix_ms,
            report: stored.report,
            folder_line: stored.folder_line,
            folder_lines: stored.folder_lines,
            origin_report: stored.origin_report,
            net_parent: stored.net_parent,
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
            given_title: stored.given_title,
            halt: stored.halt,
            blueprint: Blueprint {
                title: stored.title,
                scope: stored.scope,
                destination: stored.destination,
                cap: stored.cap,
                strength: stored.strength,
                github: stored.github,
                check: stored.check,
                merge_order: stored.merge_order,
                repos: stored.repos,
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
