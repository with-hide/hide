//! What a phone sees of the missions (PRD mobile-companion-ui B28, B31-B36,
//! D-14): the record the desktop's Mission tool reads (`rest.missions`),
//! trimmed to the fields the shared mission rules and the phone's two screens
//! draw. It carries no path, repository, session or review text: only the
//! structs below can reach the wire, so a field the core adds to a mission
//! stays on the Mac until it is named here.
//!
//! Which group a mission stands in, what waits on the operator and the
//! progress cells are the web's own rules (`web/src/missionList.ts`,
//! `missions.ts`), run on the phone over this value; nothing here decides them.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{AgentKey, LIST_BUDGET, Projection, wire_len};
use crate::missions::Question;

/// How many open and how many closed missions one frame carries, the newest
/// first; the rest are counted in `omitted` and logged (engineering #15).
/// The frame's bytes are capped too (`LIST_BUDGET`): see `fit`.
pub const MAX_OPEN: usize = 24;
pub const MAX_CLOSED: usize = 24;
/// The longest title or name kept, in characters.
const TEXT_CHARS: usize = 200;
/// The longest text of a step card's one row kept, in characters: a model,
/// the step being worked and a finished step's result line, each drawn on one
/// row that ends in an ellipsis long before. Shorter than a title, because
/// an open mission is sent whole or not at all.
const CARD_CHARS: usize = 80;
/// The most kept pictures one mission's done steps carry (mission-136): the
/// core keeps at most `TOTAL_STILLS` (200) across every mission, so this
/// binds only a record that broke that cap; past it a step keeps its newest
/// and the rest are counted in the log.
pub const MISSION_PICTURES: usize = 200;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct PhoneMissions {
    pub items: Vec<PhoneMission>,
    /// The record could not be read at start: the phone says so instead of
    /// drawing a number, as the desktop does.
    pub failed: bool,
    /// Missions past the caps, which no frame carries.
    #[serde(skip_serializing_if = "is_zero")]
    pub omitted: usize,
}

impl PhoneMissions {
    /// The steps of finished missions the frame left out to stay within its
    /// budget, summed over the missions it carries.
    pub fn nodes_omitted(&self) -> usize {
        self.items.iter().map(|mission| mission.nodes_omitted).sum()
    }
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

/// One mission as the phone's missions frame carries it.
/// It also crosses the peer link inside `hide_peer_protocol::told`, as `WorkLine.mission`, so a change to its
/// shape is a peer wire change: an older build on the other machine reads it, and draws the row as from a
/// build that told none when it cannot (`withoutToldShapes`, `web/src/guestWork.ts`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneMission {
    pub id: String,
    pub title: String,
    pub device_id: String,
    /// The branch the mission's results go to, as the map names it
    /// (`MissionView::destination`, PRD mission-destination D-38, B17):
    /// absent when the core cannot read one, and so from a core before
    /// destinations, where the phone names no branch.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// The device's name for a mission away from the paired Mac; `None` on the Mac.
    pub device_label: Option<String>,
    /// The mission's repositories, its home first (`MissionView::repos`,
    /// PRD mission-multi-repo D-1): each step names its own by key
    /// (`PhoneNode::repos`). Absent from a core before them; an older
    /// bundle ignores it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<PhoneRepo>,
    pub status: String,
    pub decision: Option<String>,
    pub question: Option<Question>,
    pub answer: Option<PhoneAnswer>,
    pub answer_failed: Option<String>,
    pub conductor: PhoneConductor,
    /// The Views linked to the open decision (`MissionView::decision_views`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decision_views: Vec<PhoneDecisionView>,
    /// The Conductor's letters only the operator can let through
    /// (`MissionView::conductor_letters`), which the shared 내 차례 rule reads.
    pub conductor_letters: Option<PhoneHeldLetters>,
    /// The mission's one card for the raises its Conductor has not settled
    /// (`MissionView::safety_net`), which the shared 내 차례 rule reads.
    pub safety_net: Option<PhoneSafetyNet>,
    /// Everything the mission asks of the operator now, the first asked
    /// first (`MissionView::asks`): its 내 차례 row leads with the first and
    /// counts the rest. Empty while it asks nothing, and sent even then: a
    /// core before it sends none, which the phone reads by its older rule.
    pub asks: Vec<PhoneAsk>,
    /// The lines the Conductor skipped on its own (`MissionView::skipped_alone`):
    /// the detail's `Conductor가 정한 것`. Left out with the steps of a
    /// finished mission that has no room for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped_alone: Vec<PhoneSkip>,
    pub nodes: Vec<PhoneNode>,
    /// The steps a finished mission left behind on the Mac because the frame
    /// had no room for them; `nodes` and `landing_order` are empty then.
    #[serde(skip_serializing_if = "is_zero")]
    pub nodes_omitted: usize,
    pub landing_order: Vec<String>,
    pub created_at_unix_ms: u64,
    pub started_at_unix_ms: Option<u64>,
    pub closed_at_unix_ms: Option<u64>,
    /// The mission's device does not answer, so the values are the last ones.
    pub stale: bool,
}

/// One repository of a mission as the phone names it (`MissionRepoView`):
/// its key, its folder's name and the branch its results go to, so a step
/// in it reads `be-b → develop` (PRD mission-multi-repo B-5, D-18); no
/// destination when the Mac reads none, as the mission's own `destination`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneRepo {
    pub key: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
}

/// How many letters, and how many of Hide's notices, wait for the
/// Conductor, what the operator does about them and since when
/// (`delivery::held::HeldLetters`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneHeldLetters {
    pub count: u32,
    /// Absent from a core before held notices were counted, read as none.
    #[serde(default, skip_serializing_if = "no_notices")]
    pub notices: u32,
    pub reason: String,
    pub since_unix_ms: u64,
}

fn no_notices(count: &u32) -> bool {
    *count == 0
}

/// The safety net as its card draws it (`SafetyNetView`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneSafetyNet {
    pub conductor_present: bool,
    pub since_unix_ms: u64,
    pub nodes: Vec<PhoneHeldNode>,
    /// Why the Conductor has not got Hide's notice about a held node, when
    /// the operator lifts it (`SafetyNetView::notice_held`); absent
    /// otherwise and from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice_held: Option<String>,
    /// The Conductor's parent Hide told first, which did not settle it
    /// either (`SafetyNetView::parent_told`); absent when none was told and
    /// from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_told: Option<PhoneParentTold>,
    /// The choices on the card as a whole (`SafetyNetView::choices`),
    /// `hand_back`, sent as `settle_mission_net` with no node: the phone
    /// offers only what is listed, so a core before it, which lists none,
    /// gets none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// The parent told first of a safety net (`ParentToldView`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneParentTold {
    pub agent_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<u64>,
    pub told_at_unix_ms: u64,
}

/// One node the safety net holds (`HeldNodeView`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneHeldNode {
    pub key: String,
    pub title: String,
    pub reason: String,
    /// The reason as this build names it, when `reason` is an older one that
    /// stands for it (`released_reason`); absent otherwise and from a core
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raised_as: Option<String>,
    #[serde(default)]
    pub pr: Option<u32>,
    /// `pr` as its host's unit names it (`HeldNodeView::reference`); absent
    /// with none and from a core before it, which the phone reads as `#n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<crate::code_host::ChangeRequestRef>,
    pub since_unix_ms: u64,
    /// The choices on this row (`HeldNodeView::choices`), `resume` and
    /// `drop`, sent as `settle_mission_net` with this node; none from a
    /// core before it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

/// One line the Conductor skipped on its own (`SkippedAloneView`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneSkip {
    pub node: String,
    pub title: String,
    pub line: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub reason: String,
    pub by: String,
    pub at_unix_ms: u64,
}

/// Where the operator's answer is: `sending`, `waiting` or `unconfirmed`;
/// none for a Hide Bot thread Conductor's, which its next turn takes and
/// which has no delivery to say (PRD bot-thread-conductor D-07).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneAnswer {
    pub key: u64,
    pub text: String,
    #[serde(default)]
    pub option: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Why it waits, as the core says it; the frame carries only `held_as`.
    #[serde(default, skip_serializing)]
    pub hold: Option<String>,
    /// `halted` for one that waits for the operator's stop of its mission:
    /// a name of its own, since the 1.5.2 app has no words for that hold and
    /// goes on reading a waiting answer that names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_as: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneConductor {
    pub name: String,
    pub agent_kind: String,
    pub present: bool,
    pub takes_answers: bool,
    /// The Conductor's row in the phone's list, when it has one, so `대화 ›` opens it.
    pub agent: Option<AgentKey>,
    /// The Hide Bot thread that conducts, where a press on the Conductor
    /// goes in place of a row (PRD bot-thread-conductor D-15, B4); absent
    /// for a pane Conductor and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<crate::model::BotThreadRef>,
}

/// What waits on someone to look at a node (`AttentionView`).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneAttention {
    pub reason: String,
    /// The reason as this build names it, when `reason` is an older one that
    /// stands for it (`released_reason`); absent otherwise and from a core
    /// before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raised_as: Option<String>,
    #[serde(default)]
    pub pr: Option<u32>,
    /// The key of the repository `pr` is in (`AttentionView::repo`); absent
    /// from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// `pr` as its host's unit names it (`AttentionView::reference`); absent
    /// with none and from a core before it, which the phone reads as `#n`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<crate::code_host::ChangeRequestRef>,
    pub to: String,
    pub since_unix_ms: u64,
}

/// A raise's reason as a frame names it, and the one it stands for when they
/// differ: a phone app already installed throws on a reason it has no words
/// for and draws nothing at all, so a reason added since the 1.5.2 app
/// crosses as the nearest one that app knows. A new `AttentionReason` or
/// `CellReason` joins here, which
/// `no_raise_crosses_to_a_phone_under_a_name_its_released_app_lacks` holds.
fn released_reason(reason: String) -> (String, Option<String>) {
    match reason.as_str() {
        "work_unlinked" | "work_unread" => ("merged_unproven".to_owned(), Some(reason)),
        _ => (reason, None),
    }
}

/// Where a node's work is on its way to main (`NodeLanding`), copied variant
/// by variant: a state or a field the core adds is not on the wire until it is
/// named here, and the contract test over the published record fails first.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PhoneLanding {
    Landed { proof: PhoneLandingProof },
    Left { action: PhoneLandingAction },
    Unread { action: PhoneLandingAction },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum PhoneLandingProof {
    Merged,
    InMain { commit: String },
    Outside,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneLandingAction {
    Merge,
    Join,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneNode {
    pub key: String,
    pub title: String,
    pub kind: String,
    /// A general step's preset and icon key, as the map reads them (PRD
    /// node-presets D-11); absent on any other step, and from a core before
    /// them. An older bundle ignores both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub depends_on: Vec<String>,
    pub status: String,
    pub blocked: Option<String>,
    pub delivery: Option<String>,
    /// The keys of the repositories the step works in, its first first
    /// (`NodeView::repos`): `pr`, `base_pr` and `merge` are in the first.
    /// Absent from a core before them; an older bundle ignores it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub repos: Vec<String>,
    pub pr: Option<u32>,
    /// The current pull request as its host's unit named it
    /// (`NodeView::pr_reference`), so the step's line names it `!12` on
    /// gitlab.com; absent while no read holds it and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_reference: Option<crate::code_host::ChangeRequestRef>,
    pub pr_state: Option<String>,
    pub base_pr: Option<u32>,
    /// The pull request it is stacked on as its host's unit names it
    /// (`NodeView::base_reference`); absent with none, and from a core before
    /// it, which an older bundle ignores and a newer one reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_reference: Option<crate::code_host::ChangeRequestRef>,
    /// The branch its current pull request merges into, as GitHub last
    /// answered (`NodePrView::base`), which ends its branch line when it
    /// is not the destination (PRD mission-destination D-14); absent until
    /// GitHub answered and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pr_base: Option<String>,
    /// How many pull requests the step holds besides its current one, the
    /// `+N` after its number (D-37); left out at zero.
    #[serde(skip_serializing_if = "is_zero")]
    pub pr_more: usize,
    /// The pull request a waiting step watches (`WaitTarget::Pr`), its
    /// `↗#n`; absent for one that watches a branch, for every other step
    /// and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_pr: Option<u32>,
    /// The pull request a waiting step watches or whose CI it watches, as
    /// its host's unit names it (`OutsideView::reference`), so it reads
    /// `!12` on gitlab.com; absent with none, and from a core before it,
    /// which reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_reference: Option<crate::code_host::ChangeRequestRef>,
    /// The branch a waiting step watches (`WaitTarget::Branch`), its
    /// `↗ <branch>`; absent otherwise and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_branch: Option<String>,
    /// Where an outside step's work goes (`NodeView::outside`): its pull
    /// request's base or the default branch its branch is judged against,
    /// the end of its line; absent until read and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_base: Option<String>,
    /// An outside step's pull request state as GitHub last answered;
    /// absent for a branch, until GitHub answered and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_state: Option<String>,
    /// The issues the step works on, as the map names them
    /// (`mission_issues::NodeIssue`), the line's head on the phone; empty
    /// for none and from a core before them (with-hide/hide#3466).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<crate::mission_issues::NodeIssue>,
    pub stage: Option<u8>,
    pub attention: Option<PhoneAttention>,
    /// Where the work is on its way to main.
    pub landing: Option<PhoneLanding>,
    pub agent_runtime: Option<String>,
    /// Whether a step in progress is worked now (`NodeWork`), its state
    /// alone, which the step's ring and frame draw: the phone draws no time
    /// or cause. Absent for a step not in progress, while Hide cannot see
    /// its worker's row and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work: Option<PhoneWork>,
    /// When the step last went to work, its start or back from a finish
    /// (`NodeState::worked_at_unix_ms`, else its start): the step list's
    /// `작업 중 · N분` counts from here on the phone. Absent before it
    /// started and from a core before it, where the line has no time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub worked_at_unix_ms: Option<u64>,
    /// The agent kind of the node's worker.
    pub worker_agent: Option<String>,
    /// The worker's row in the phone's list, when it has one, so the step opens it (B36).
    pub agent: Option<AgentKey>,
    /// The core raised the worker past its Conductor to the operator.
    pub escalation: Option<PhoneEscalation>,
    /// The place the plan has the operator look before the step is done
    /// (`GateView`, PRD mission-human-gate B13); absent for a step without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<PhoneGate>,
    /// Who merges the step's pull request and where that stands
    /// (`NodeMerge`, PRD mission-destination D-45): the operator's turn on a
    /// ready one the plan gave them reads it; absent for a step that is no
    /// change by pull request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<PhoneMerge>,
    /// What the step waits on that its Conductor set (`Mission::wait_of`):
    /// its own hold or the mission's delay, the map's `기다리는 중 · 이유 ·
    /// 언제까지`; absent while nothing holds it and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait: Option<PhoneWait>,
    /// What a waiting step waits on (`NodeView::wait_target`, PRD core-wait
    /// D-15, B22): every target, the pull request and branch too; absent on
    /// any other step and from a core before it. An older bundle ignores it
    /// and draws the step from `external_pr`/`external_branch`, a step of
    /// another target as a wait with no line. A wait on free memory or on a
    /// command line is not here but in `wait_memory` or `wait_run`: the
    /// bundle before them reads any other shape as a node target and would
    /// fail on it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_target: Option<crate::waits::WaitTarget>,
    /// What a waiting step on free memory of the mission's machine asks
    /// (`WaitTarget::Memory`, mission-151), `true` or its size, `"4GB"`;
    /// absent otherwise and from a core before it. An older bundle ignores
    /// it and draws the step as a wait with no line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_memory: Option<crate::waits::MemoryAsk>,
    /// The value such a step's machine cannot give now (`unread` is set
    /// with it); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_unread: Option<crate::waits::MemoryValue>,
    /// What a waiting step on a command line runs (`WaitTarget::Run`,
    /// mission-151): the command whole, `every` and `timeout`; absent
    /// otherwise and from a core before it. An older bundle ignores it and
    /// draws the step as a wait with no line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_run: Option<crate::waits::RunAsk>,
    /// Such a step's last run (`NodeView::wait_last_run`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_last_run: Option<crate::waits::RunSeen>,
    /// When its wait passes its deadline (`NodeView::wait_until_unix_ms`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_until_unix_ms: Option<u64>,
    /// The progress of the mission it waits on, `끝 2/7` (D-16).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_progress: Option<crate::waits::WaitProgress>,
    /// How its wait failed (`WaitFailure`, D-17).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_outcome: Option<String>,
    /// The checks a failed CI wait named (`NodeView::wait_checks`), the
    /// card's `CI 실패 · <first> 외 n`; absent for any other wait.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wait_checks: Vec<String>,
    /// A waiting step Hide could not read this time (`NodeView::unread`),
    /// the card's `확인 못 함`; absent while it reads.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    /// The card's worker row, decided as the desktop's is (`useNodeRun`):
    /// the launch Hide proved, else the plan's while the step is not
    /// finished. Null is sent: a core before it sends no `run` at all, and
    /// only then does the card name the worker's kind instead.
    pub run: Option<PhoneRun>,
    /// When the step first went to work and when it last finished
    /// (`NodeState::started_at_unix_ms`, `finished_at_unix_ms`): the card's
    /// `n분째` or `n 걸림`, as the desktop counts it (`nodeTook`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at_unix_ms: Option<u64>,
    /// The card's steps bar (`nodeSteps` on the desktop): each step's tone
    /// and the current step's title, never the plan's other words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_bar: Option<PhoneSteps>,
    /// The agents checking the step, its review and verification lines'
    /// checkers in order: the card's satellites. Their answers stay on the Mac.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checkers: Vec<PhoneChecker>,
    /// A finished general step's verdict and checks, or with no verdict its
    /// result line (`resultLine`); absent on any other step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<crate::missions::Checks>,
    /// A done step's kept pictures, the pages its worker opened as they last
    /// drew (`LinkedView::still` on the node's `views`, the rows the desktop's
    /// `결과` reads, mission-136), oldest first, so the last is the newest:
    /// the step row's small picture is the last, and its count is how many.
    /// Absent for a step that kept none, and from a Mac before pictures,
    /// where the row is drawn as before.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<PhonePicture>,
}

/// One kept picture of a done step: the name the phone asks the Mac for its
/// bytes by (`still_open`, `hided/src/mobile/looks.rs`), which says no path,
/// and its View's name as its tab says it, the large view's name pill.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhonePicture {
    pub still: String,
    pub label: String,
}

/// Who works a step as its card's worker row names them: the agent and its
/// model by the name the Mac shows, never a registration, profile or effort.
/// No model on a launch is the agent's own default.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneRun {
    pub from: PhoneRunFrom,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneRunFrom {
    Launch,
    Plan,
}

/// One cell of the steps bar (`StepTone` on the web): finished, being
/// worked, or only planned. The web turns a worked cell stopped by the
/// step's pace.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneStepTone {
    Done,
    Working,
    Plan,
}

/// The steps bar's one source, as the desktop's `nodeSteps` picks it: the
/// worker's own plan once it has a step left in it, else the steps the
/// Conductor planned, all `plan`.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneSteps {
    /// `worker` or `plan`.
    pub source: &'static str,
    pub tones: Vec<PhoneStepTone>,
    /// The worker's current step's title while its plan is not finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
}

/// One checker as its satellite draws it (`satelliteLines`): the line it
/// checks, its agent, its answer's state and whether an agent is bound to
/// it, and its row in the phone's list, which a tap opens.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneChecker {
    /// `review` or `verify`.
    pub kind: String,
    pub agent: String,
    /// `open`, `pass`, `fail` or `skipped`, as the line's state is spelled.
    pub state: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bound: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row: Option<AgentKey>,
}

/// A step's wait as the map reads it (`NodeWait`), copied field by field.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneWait {
    pub why: String,
    pub until_unix_ms: u64,
    pub mission: bool,
}

/// A step's merge as the map reads it (`NodeMerge`), copied field by field:
/// a field the core adds stays on the Mac until it is named here.
/// A step's `NodeWork` as the phone frame carries it: `working`,
/// `waiting`, `asleep`, `stopped` or `no_worker`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneWork {
    pub state: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneMerge {
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub state: String,
    /// Still-open held PRs by number, a summary of `pulls` an older bundle
    /// reads; absent only from cores before this field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prs: Option<Vec<u32>>,
    /// The same pull requests with their repositories (`NodeMerge::pulls`,
    /// PRD mission-multi-repo D-7), the one a newer bundle reads; absent
    /// from a core before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pulls: Option<Vec<crate::mission_repos::RepoPr>>,
}

/// A step's gate as the map reads it (`GateView`), copied field by field: a
/// field the core adds stays on the Mac until it is named here.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneGate {
    pub state: String,
    pub look: String,
    /// `start` for a gate that asks before the step starts (PRD
    /// node-presets D-06); absent for one that asks at its end, and from a
    /// core before start gates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default)]
    pub ask: Option<u64>,
    #[serde(default)]
    pub since_unix_ms: Option<u64>,
    #[serde(default)]
    pub long_wait_at_unix_ms: Option<u64>,
    #[serde(default)]
    pub via: Option<String>,
    #[serde(default)]
    pub said: Option<String>,
    /// How many cells of the steps bar stand before the step's 👤 pin, as
    /// the core decided it for both screens (`gate_pin`); absent with no
    /// bar, and from a Mac before it, which draws no pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<u32>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneEscalation {
    pub cause: String,
    /// The line its blocked turn left, when it left one.
    pub line: Option<String>,
    /// The person's turn it declared, which the step says as its waiting
    /// reason (PRD ask-human D-18, B25); absent for every other cause.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub human: Option<PhoneHuman>,
}

/// A View linked to a mission's open decision, as the phone's decision card
/// lists it: its row opens the 볼 것 of the agent that opened it; a closed
/// one stays listed, marked closed, and its row asks the Mac to open it
/// again first (`reopen_mission_view`) while that agent is there.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneDecisionView {
    pub device_id: String,
    pub display_id: String,
    /// The name a press asks for it by, which says no path
    /// (`LinkedView::view`); empty from a device on a build before it,
    /// whose rows a press cannot name.
    #[serde(default)]
    pub view: String,
    pub kind: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unseen: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    pub by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    /// What became of each kept press that asked it to open again
    /// (`LinkedView::reopens`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reopens: Vec<PhoneDecisionReopen>,
}

/// A press's request id, and whether nothing will open for it; open again
/// is the row no longer closed.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneDecisionReopen {
    pub request_id: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
}

/// One thing a mission asks of the operator (`MissionAskView`), its words cut.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneAsk {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human: Option<PhoneHuman>,
    pub since_unix_ms: u64,
}

/// What a person's turn asks and where, as a step's waiting reason says it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct PhoneHuman {
    pub kind: String,
    pub place: String,
}

#[derive(Deserialize)]
struct MissionIn {
    id: String,
    title: String,
    device_id: String,
    #[serde(default)]
    destination: Option<String>,
    #[serde(default)]
    repos: Vec<PhoneRepo>,
    status: String,
    #[serde(default)]
    decision: Option<String>,
    #[serde(default)]
    question: Option<Question>,
    #[serde(default)]
    answer: Option<PhoneAnswer>,
    #[serde(default)]
    answer_failed: Option<String>,
    #[serde(default)]
    decision_views: Vec<PhoneDecisionView>,
    conductor: ConductorIn,
    #[serde(default)]
    conductor_letters: Option<PhoneHeldLetters>,
    #[serde(default)]
    safety_net: Option<PhoneSafetyNet>,
    #[serde(default)]
    asks: Vec<PhoneAsk>,
    #[serde(default)]
    skipped_alone: Vec<PhoneSkip>,
    #[serde(default)]
    nodes: Vec<NodeIn>,
    #[serde(default)]
    landing_order: Vec<String>,
    created_at_unix_ms: u64,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    closed_at_unix_ms: Option<u64>,
    #[serde(default)]
    stale: bool,
    /// Whether the operator stopped the whole mission (`MissionView::halt`).
    #[serde(default)]
    halt: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct ConductorIn {
    pane_id: String,
    name: String,
    agent_kind: String,
    present: bool,
    takes_answers: bool,
    #[serde(default)]
    thread: Option<crate::model::BotThreadRef>,
}

#[derive(Deserialize)]
struct NodeIn {
    key: String,
    title: String,
    kind: String,
    #[serde(default)]
    preset: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    depends_on: Vec<String>,
    status: String,
    #[serde(default)]
    blocked: Option<String>,
    #[serde(default)]
    delivery: Option<String>,
    #[serde(default)]
    pane_id: Option<String>,
    #[serde(default)]
    repos: Vec<NodeRepoIn>,
    #[serde(default)]
    pr: Option<u32>,
    #[serde(default)]
    pr_reference: Option<crate::code_host::ChangeRequestRef>,
    #[serde(default)]
    pr_state: Option<String>,
    #[serde(default)]
    base_pr: Option<u32>,
    #[serde(default)]
    base_reference: Option<crate::code_host::ChangeRequestRef>,
    #[serde(default)]
    prs: Vec<NodePrIn>,
    #[serde(default)]
    external: Option<ExternalIn>,
    #[serde(default)]
    outside: Option<OutsideIn>,
    #[serde(default)]
    stage: Option<u8>,
    #[serde(default)]
    attention: Option<PhoneAttention>,
    #[serde(default)]
    landing: Option<PhoneLanding>,
    #[serde(default)]
    agent_runtime: Option<String>,
    #[serde(default)]
    work: Option<PhoneWork>,
    #[serde(default)]
    started_at_unix_ms: Option<u64>,
    #[serde(default)]
    worked_at_unix_ms: Option<u64>,
    #[serde(default)]
    worker: Option<WorkerIn>,
    #[serde(default)]
    gate: Option<PhoneGate>,
    #[serde(default)]
    merge: Option<PhoneMerge>,
    #[serde(default)]
    wait: Option<PhoneWait>,
    #[serde(default)]
    wait_target: Option<crate::waits::WaitTarget>,
    #[serde(default)]
    wait_unread: Option<crate::waits::MemoryValue>,
    #[serde(default)]
    wait_last_run: Option<crate::waits::RunSeen>,
    #[serde(default)]
    wait_until_unix_ms: Option<u64>,
    #[serde(default)]
    wait_progress: Option<WaitProgressIn>,
    #[serde(default)]
    wait_outcome: Option<String>,
    #[serde(default)]
    wait_checks: Vec<String>,
    #[serde(default)]
    unread: bool,
    #[serde(default)]
    machine: Option<String>,
    #[serde(default)]
    launched: Option<LaunchIn>,
    #[serde(default)]
    issues: Vec<crate::mission_issues::NodeIssue>,
    #[serde(default)]
    finished_at_unix_ms: Option<u64>,
    #[serde(default)]
    plan: Option<PlanIn>,
    #[serde(default)]
    steps: Vec<String>,
    #[serde(default)]
    criteria: Vec<CriterionIn>,
    #[serde(default)]
    line: Option<String>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    checks: Option<crate::missions::Checks>,
    #[serde(default)]
    views: Vec<NodeViewIn>,
}

/// A done node's View as its `결과` row reads it (`LinkedView`): only its
/// name and its kept picture reach the phone.
#[derive(Deserialize)]
struct NodeViewIn {
    label: String,
    #[serde(default)]
    still: Option<String>,
}

/// The kept pictures of a done step's Views, in their order, each as the
/// phone names it; a name that is not the core's shape is left out, since
/// it could not be asked for. `room` is what is left of the mission's
/// `MISSION_PICTURES`, and a step past it keeps its newest.
fn phone_pictures(views: Vec<NodeViewIn>, room: &mut usize) -> Vec<PhonePicture> {
    let mut pictures: Vec<PhonePicture> = views
        .into_iter()
        .filter_map(|view| {
            let still = view.still.filter(|name| crate::valid_still_name(name))?;
            Some(PhonePicture {
                still,
                label: cut_to(&view.label, CARD_CHARS),
            })
        })
        .collect();
    let over = pictures.len().saturating_sub(*room);
    if over > 0 {
        crate::diagnostic!(serde_json::json!({
            "component": "mobile_phone", "kind": "mission.pictures_capped",
            "left_out": over, "cap": MISSION_PICTURES,
        }));
        pictures.drain(..over);
    }
    *room -= pictures.len();
    pictures
}

/// The worker's plan as the steps bar reads it (`PlanView`).
#[derive(Deserialize)]
struct PlanIn {
    #[serde(default)]
    steps: Vec<PlanStepIn>,
    progress: PlanProgressIn,
}

#[derive(Deserialize)]
struct PlanStepIn {
    key: String,
    title: String,
    #[serde(default)]
    depends_on: Vec<String>,
    status: String,
}

impl crate::dag::Node for PlanStepIn {
    fn key(&self) -> &str {
        &self.key
    }
    fn depends_on(&self) -> impl Iterator<Item = &str> {
        self.depends_on.iter().map(String::as_str)
    }
}

#[derive(Deserialize)]
struct PlanProgressIn {
    #[serde(default)]
    current: Option<String>,
    #[serde(default)]
    finished: bool,
}

/// A finish line as the satellites read it: its kind and its checkers.
#[derive(Deserialize)]
struct CriterionIn {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    checkers: Vec<CheckerIn>,
}

#[derive(Deserialize)]
struct CheckerIn {
    worker: WorkerIn,
    #[serde(default)]
    agent_id: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    pane_id: Option<String>,
}

#[derive(Deserialize)]
struct WaitProgressIn {
    done: u32,
    total: u32,
}

/// A step's kind as the phone frame carries it (PRD node-presets D-11): a
/// general step of the `research` or `verify` preset keeps that preset's name,
/// the kind a bundle from before general steps names and draws it by; a newer
/// bundle reads it back as the general step it is (`missionsOnWire`). A
/// general step of another preset or none is `general`, which an older
/// bundle draws as a step it has no word for. A waiting step keeps its name
/// from before, `external`, which every bundle draws as a wait (PRD
/// core-wait B22).
fn phone_kind(kind: String, preset: Option<&str>) -> String {
    match (kind.as_str(), preset) {
        ("general", Some(old @ ("research" | "verify"))) => old.to_owned(),
        ("wait", _) => "external".to_owned(),
        _ => kind,
    }
}

#[derive(Deserialize)]
struct WorkerIn {
    agent: String,
    #[serde(default)]
    profile: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    effort_auto: bool,
}

#[derive(Deserialize)]
struct LaunchIn {
    agent: String,
    #[serde(default)]
    profile: Option<ProfileRefIn>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
}

impl LaunchIn {
    /// A pane Hide proved no choice for is recorded with none, so a launch
    /// with neither profile, model nor effort says nothing (`runWords`).
    fn chosen(&self) -> bool {
        self.profile.is_some() || self.model.is_some() || self.effort.is_some()
    }
}

impl WorkerIn {
    /// The plan names something to show of its worker (`runWords`).
    fn chosen(&self) -> bool {
        self.profile.is_some() || self.model.is_some() || self.effort.is_some() || self.effort_auto
    }
}

/// `useNodeRun`'s rule over the step's own facts; `planned` is whether the
/// step is still to finish, after which a plan never reads as what ran.
fn phone_run(
    names: &ModelNames,
    launched: Option<LaunchIn>,
    launched_here: bool,
    worker: Option<&WorkerIn>,
    planned_here: bool,
    planned: bool,
) -> Option<PhoneRun> {
    let shown = |here: bool, agent: &str, profile: Option<&str>, model: Option<String>| {
        model.map(|model| cut_to(&names.shown(here, agent, profile, model), CARD_CHARS))
    };
    if let Some(launch) = launched.filter(LaunchIn::chosen) {
        let profile = launch.profile.as_ref().map(|profile| profile.id.as_str());
        return Some(PhoneRun {
            from: PhoneRunFrom::Launch,
            model: shown(launched_here, &launch.agent, profile, launch.model),
            agent: launch.agent,
        });
    }
    let worker = worker.filter(|worker| planned && worker.chosen())?;
    Some(PhoneRun {
        from: PhoneRunFrom::Plan,
        agent: worker.agent.clone(),
        model: shown(
            planned_here,
            &worker.agent,
            worker.profile.as_deref(),
            worker.model.clone(),
        ),
    })
}

#[derive(Deserialize)]
struct ProfileRefIn {
    id: String,
}

/// The core machine's model lists and profiles as the snapshot carries
/// them (`status.background_ai`, its device row's `kit.profiles`), so a
/// step's model is named as the desktop's card names it: the name its
/// item's list gives it while Hide knows the list, else as the Mac
/// launched it. The rule is the core's one (`ModelLists::label`).
#[derive(Default)]
struct ModelNames {
    providers: Vec<ProviderIn>,
    profiles: Vec<ProfileRowIn>,
}

#[derive(Deserialize)]
struct ProviderIn {
    agent: String,
    /// A connected device's row; none is the core's own machine.
    #[serde(default)]
    device_id: Option<String>,
    #[serde(default)]
    model_labels: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    profile_models: Vec<ProfileModelsIn>,
}

#[derive(Deserialize)]
struct ProfileModelsIn {
    profile: String,
    version: u64,
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    model_labels: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ProfileRowIn {
    id: String,
    kind: String,
    version: u64,
}

impl ModelNames {
    fn read(rest: &Value, node: &str) -> Self {
        fn list<T: serde::de::DeserializeOwned>(value: Option<&Value>) -> Vec<T> {
            value
                .and_then(|value| Vec::deserialize(value).ok())
                .unwrap_or_default()
        }
        let device = rest
            .pointer("/navigator/devices")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|device| device.get("id").and_then(Value::as_str) == Some(node));
        Self {
            providers: list(rest.pointer("/status/background_ai/providers")),
            profiles: list(device.and_then(|device| device.pointer("/kit/profiles/profiles"))),
        }
    }

    /// `model` as the card shows it for `agent`'s item `profile` (none for
    /// the built-in default) on the core's own machine: its list's name, else
    /// the id itself; a step on another machine shows the id, as the
    /// desktop's does.
    fn shown(&self, here: bool, agent: &str, profile: Option<&str>, model: String) -> String {
        here.then(|| self.label(agent, profile, &model))
            .flatten()
            .unwrap_or(model)
    }

    fn label(&self, agent: &str, profile: Option<&str>, model: &str) -> Option<String> {
        let adapter = hide_agent_adapter::adapter(agent)?;
        let provider = self
            .providers
            .iter()
            .find(|row| row.agent == adapter.id && row.device_id.is_none())?;
        let item = match profile {
            None => None,
            Some(id) => {
                let listed = self
                    .profiles
                    .iter()
                    .find(|row| row.kind == adapter.id && row.id == id)?;
                Some((listed.id.as_str(), listed.version))
            }
        };
        crate::runtime::agent_catalog::ModelLists {
            labels: &provider.model_labels,
            profiles: provider
                .profile_models
                .iter()
                .map(|read| {
                    (
                        read.profile.as_str(),
                        read.version,
                        !read.models.is_empty(),
                        &read.model_labels,
                    )
                })
                .collect(),
        }
        .label(item, model)
    }
}

/// The steps bar as the desktop's `nodeSteps` draws it: the worker's plan
/// in its checklist's order (by depth, then as listed: `orderByDependencies`),
/// a dropped step left out, the current step of an unfinished plan worked;
/// with no step left in it, the Conductor's steps, all planned. The step
/// being worked is said only while its node is.
fn phone_steps(plan: Option<PlanIn>, conductor: Vec<String>, worked: bool) -> Option<PhoneSteps> {
    if let Some(plan) = plan
        && let Some(order) = crate::plans::bar_steps(&plan.steps, |step| step.status == "dropped")
    {
        let current = plan
            .progress
            .current
            .as_deref()
            .filter(|_| !plan.progress.finished);
        let tones: Vec<PhoneStepTone> = order
            .iter()
            .filter(|step| step.status != "dropped")
            .map(|step| match step.status.as_str() {
                "done" => PhoneStepTone::Done,
                _ if Some(step.key.as_str()) == current => PhoneStepTone::Working,
                "working" => PhoneStepTone::Working,
                _ => PhoneStepTone::Plan,
            })
            .collect();
        let now = current
            .filter(|_| worked)
            .and_then(|key| plan.steps.iter().find(|step| step.key == key))
            .map(|step| cut_to(&step.title, CARD_CHARS));
        return Some(PhoneSteps {
            source: "worker",
            tones,
            now,
        });
    }
    (!conductor.is_empty()).then(|| PhoneSteps {
        source: "plan",
        tones: vec![PhoneStepTone::Plan; conductor.len()],
        now: None,
    })
}

/// One of a node's pull requests, the current one last: only its base is read.
#[derive(Deserialize)]
struct NodePrIn {
    #[serde(default)]
    base: Option<String>,
}

/// A repository a node works in (`NodeRepoView`): its key reaches the phone.
#[derive(Deserialize)]
struct NodeRepoIn {
    key: String,
}

/// What an outside node watches: a pull request's number or a branch.
#[derive(Deserialize)]
struct ExternalIn {
    #[serde(default)]
    pr: Option<u32>,
    #[serde(default)]
    branch: Option<String>,
}

/// Where an outside node's work goes and how its pull request stands.
#[derive(Deserialize)]
struct OutsideIn {
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    reference: Option<crate::code_host::ChangeRequestRef>,
}

/// The facts of one raw agent row the missions join on: whether the core
/// raised it past its Conductor, and the line its blocked turn left.
struct RawAgent<'a> {
    escalation: Option<&'a str>,
    blocked_line: Option<&'a str>,
    /// The person's turn the row leads with, while that is its escalation.
    human: Option<PhoneHuman>,
}

impl PhoneMissions {
    /// The phone's missions from the same `rest` the agent list is built
    /// from, with `agents` the list built from it, so a step or a Conductor
    /// opens only a row the phone can open.
    pub fn project(rest: &Value, node: &str, agents: &Projection) -> Self {
        let Some(book) = rest.get("missions") else {
            return Self::default();
        };
        let failed = book.get("failed").is_some_and(|reason| !reason.is_null());
        let raw = raw_agents(rest);
        let mut open = Vec::new();
        let mut closed = Vec::new();
        for item in book
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            // A mission an external tool keeps is the tool's, in its cell,
            // which the phone has none of (PRD hide-external-control B30,
            // B46).
            .filter(|item| item.pointer("/tool/owns").and_then(Value::as_bool) != Some(true))
        {
            let mission = match MissionIn::deserialize(item) {
                Ok(mission) => mission,
                Err(error) => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "mobile_phone", "kind": "mission.projection_invalid",
                        "message": error.to_string(),
                    }));
                    continue;
                }
            };
            let target = if matches!(mission.status.as_str(), "done" | "cancelled") {
                &mut closed
            } else {
                &mut open
            };
            target.push(mission);
        }
        open.sort_by_key(|mission| std::cmp::Reverse(mission.created_at_unix_ms));
        closed.sort_by_key(|mission| {
            std::cmp::Reverse(
                mission
                    .closed_at_unix_ms
                    .unwrap_or(mission.created_at_unix_ms),
            )
        });
        let mut omitted =
            open.len().saturating_sub(MAX_OPEN) + closed.len().saturating_sub(MAX_CLOSED);
        open.truncate(MAX_OPEN);
        closed.truncate(MAX_CLOSED);
        let labels = device_labels(rest);
        let names = ModelNames::read(rest, node);
        let project = |mission| phone_mission(mission, node, &labels, &names, &raw, agents);
        let mut open: Vec<PhoneMission> = open.into_iter().map(project).collect();
        let mut closed: Vec<PhoneMission> = closed.into_iter().map(project).collect();
        omitted += fit(&mut open, &mut closed, LIST_BUDGET);
        open.append(&mut closed);
        Self {
            items: open,
            failed,
            omitted,
        }
    }

    pub fn find(&self, id: &str) -> Option<&PhoneMission> {
        self.items.iter().find(|mission| mission.id == id)
    }
}

/// Keeps the missions within `budget` bytes of JSON items, `open` and
/// `closed` each newest first, and answers how many missions it dropped. What
/// matters least goes first: the steps of finished missions, the oldest first
/// (the row stays, with `nodes_omitted`), then finished missions, then open
/// ones, the oldest first. A step of an open mission is never dropped alone,
/// because its progress cells and its decision read every step.
fn fit(open: &mut Vec<PhoneMission>, closed: &mut Vec<PhoneMission>, budget: usize) -> usize {
    let sizes = |items: &[PhoneMission]| items.iter().map(wire_len).collect::<Vec<_>>();
    let (open_sizes, mut closed_sizes) = (sizes(open), sizes(closed));
    // Every item and the comma before it; the brackets are the frame's.
    let mut total: usize = open_sizes
        .iter()
        .chain(&closed_sizes)
        .map(|size| size + 1)
        .sum();
    for (mission, size) in closed.iter_mut().zip(&mut closed_sizes).rev() {
        if total <= budget {
            return 0;
        }
        if mission.nodes.is_empty() {
            continue;
        }
        mission.nodes_omitted = mission.nodes.len();
        mission.nodes.clear();
        mission.landing_order.clear();
        mission.skipped_alone.clear();
        let stripped = wire_len(mission);
        total -= *size - stripped;
        *size = stripped;
    }
    let mut kept_closed = closed.len();
    while total > budget && kept_closed > 0 {
        kept_closed -= 1;
        total -= closed_sizes[kept_closed] + 1;
    }
    let mut kept_open = open.len();
    while total > budget && kept_open > 0 {
        kept_open -= 1;
        total -= open_sizes[kept_open] + 1;
    }
    let dropped = (closed.len() - kept_closed) + (open.len() - kept_open);
    closed.truncate(kept_closed);
    open.truncate(kept_open);
    dropped
}

fn phone_mission(
    mission: MissionIn,
    node: &str,
    labels: &HashMap<&str, &str>,
    names: &ModelNames,
    raw: &HashMap<&str, RawAgent<'_>>,
    agents: &Projection,
) -> PhoneMission {
    let listed = |pane: &str| {
        agents
            .agents()
            .find(|agent| agent.pane_id == pane)
            .map(|agent| agent.key())
    };
    let device_label = (mission.device_id != node).then(|| {
        labels
            .get(mission.device_id.as_str())
            .map_or_else(|| mission.device_id.clone(), |label| (*label).to_owned())
    });
    let conductor = PhoneConductor {
        // A thread Conductor has no row: a press opens its thread.
        agent: mission
            .conductor
            .thread
            .is_none()
            .then(|| listed(&mission.conductor.pane_id))
            .flatten(),
        thread: mission.conductor.thread,
        name: cut(&mission.conductor.name),
        agent_kind: mission.conductor.agent_kind,
        present: mission.conductor.present,
        takes_answers: mission.conductor.takes_answers,
    };
    let halted = mission.halt.is_some();
    let mut pictures_room = MISSION_PICTURES;
    let nodes = mission
        .nodes
        .into_iter()
        .map(|source| {
            let pane = source.pane_id.as_deref();
            // Only a finished general step's card ends in its result (`resultLine`).
            let result = source.kind == "general" && source.status == "done";
            // The model as the desktop's card names it, on the machine each runs on: the launch on its node's, the plan on the mission's.
            let here = |machine: &str| machine == node;
            let worked = source.status == "working";
            let run = phone_run(
                names,
                source.launched,
                here(source.machine.as_deref().unwrap_or(&mission.device_id)),
                source.worker.as_ref(),
                here(&mission.device_id),
                source.status != "done" && source.status != "dropped",
            );
            let escalation = pane.and_then(|pane| raw.get(pane)).and_then(|agent| {
                Some(PhoneEscalation {
                    cause: agent.escalation?.to_owned(),
                    line: agent.blocked_line.map(cut),
                    human: agent.human.clone(),
                })
            });
            PhoneNode {
                key: source.key,
                title: cut(&source.title),
                issues: source.issues,
                kind: phone_kind(source.kind, source.preset.as_deref()),
                preset: source.preset,
                icon: source.icon,
                depends_on: source.depends_on,
                status: source.status,
                blocked: source.blocked,
                delivery: source.delivery,
                repos: source.repos.into_iter().map(|repo| repo.key).collect(),
                pr: source.pr,
                pr_reference: source.pr_reference,
                pr_state: source.pr_state,
                base_pr: source.base_pr,
                base_reference: source.base_reference,
                pr_more: source.prs.len().saturating_sub(1),
                pr_base: source.prs.into_iter().next_back().and_then(|pr| pr.base),
                external_pr: source.external.as_ref().and_then(|external| external.pr),
                external_branch: source.external.and_then(|external| external.branch),
                external_base: source
                    .outside
                    .as_ref()
                    .and_then(|outside| outside.base.clone()),
                external_reference: source
                    .outside
                    .as_ref()
                    .and_then(|outside| outside.reference.clone()),
                external_state: source.outside.and_then(|outside| outside.state),
                stage: source.stage,
                attention: source.attention.map(|attention| {
                    let (reason, raised_as) = released_reason(attention.reason);
                    PhoneAttention {
                        reason,
                        raised_as,
                        ..attention
                    }
                }),
                landing: source.landing,
                // A step a stopped mission rests is told as one nothing works
                // until it is woken, beside its stopped work: a phone from
                // before the stop then draws the step stopped, and the
                // mission's row with a still mark and no step at work.
                agent_runtime: if halted
                    && source
                        .work
                        .as_ref()
                        .is_some_and(|work| work.state == "stopped")
                {
                    Some("asleep".to_owned())
                } else {
                    source.agent_runtime
                },
                work: source.work,
                worked_at_unix_ms: source.worked_at_unix_ms.or(source.started_at_unix_ms),
                worker_agent: source.worker.map(|worker| worker.agent),
                agent: pane.and_then(listed),
                escalation,
                gate: source.gate.map(|gate| PhoneGate {
                    look: cut(&gate.look),
                    said: gate.said.as_deref().map(cut),
                    when: gate.when.filter(|when| when != "end"),
                    ..gate
                }),
                merge: source.merge.map(|merge| PhoneMerge {
                    why: merge.why.as_deref().map(cut),
                    ..merge
                }),
                wait: source.wait.map(|wait| PhoneWait {
                    why: cut(&wait.why),
                    ..wait
                }),
                wait_memory: match &source.wait_target {
                    Some(crate::waits::WaitTarget::Memory(ask)) => Some(*ask),
                    _ => None,
                },
                wait_unread: source.wait_unread,
                wait_run: match &source.wait_target {
                    Some(crate::waits::WaitTarget::Run(ask)) => Some(ask.clone()),
                    _ => None,
                },
                wait_last_run: source.wait_last_run,
                wait_target: source.wait_target.filter(|target| {
                    !matches!(
                        target,
                        crate::waits::WaitTarget::Memory(_) | crate::waits::WaitTarget::Run(_)
                    )
                }),
                wait_until_unix_ms: source.wait_until_unix_ms,
                wait_progress: source
                    .wait_progress
                    .map(|progress| crate::waits::WaitProgress {
                        done: progress.done,
                        total: progress.total,
                    }),
                wait_outcome: source.wait_outcome,
                wait_checks: source
                    .wait_checks
                    .iter()
                    .map(String::as_str)
                    .map(cut)
                    .collect(),
                unread: source.unread,
                run,
                started_at_unix_ms: source.started_at_unix_ms,
                finished_at_unix_ms: source.finished_at_unix_ms,
                step_bar: phone_steps(source.plan, source.steps, worked),
                checkers: source
                    .criteria
                    .into_iter()
                    .filter_map(|line| {
                        let kind = line
                            .kind
                            .filter(|kind| kind == "review" || kind == "verify")?;
                        Some(line.checkers.into_iter().map(move |checker| PhoneChecker {
                            kind: kind.clone(),
                            row: checker.pane_id.as_deref().and_then(listed),
                            agent: checker.worker.agent,
                            state: checker.state.unwrap_or_else(|| "open".to_owned()),
                            bound: checker.agent_id.is_some(),
                        }))
                    })
                    .flatten()
                    .collect(),
                line: (result && source.verdict.is_none())
                    .then_some(source.line)
                    .flatten()
                    .as_deref()
                    .map(|line| cut_to(line, CARD_CHARS)),
                verdict: result.then_some(source.verdict).flatten(),
                checks: result.then_some(source.checks).flatten(),
                // The core lists a node's Views only once it is done.
                pictures: phone_pictures(source.views, &mut pictures_room),
            }
        })
        .collect();
    PhoneMission {
        id: mission.id,
        title: cut(&mission.title),
        device_id: mission.device_id,
        destination: mission.destination,
        device_label,
        repos: mission
            .repos
            .into_iter()
            .map(|repo| PhoneRepo {
                label: cut(&repo.label),
                ..repo
            })
            .collect(),
        status: mission.status,
        decision: mission.decision,
        question: mission.question,
        answer: mission.answer.map(|answer| PhoneAnswer {
            held_as: answer.hold.clone().filter(|hold| hold == "halted"),
            ..answer
        }),
        answer_failed: mission.answer_failed,
        decision_views: mission
            .decision_views
            .into_iter()
            .map(|view| PhoneDecisionView {
                label: cut(&view.label),
                ..view
            })
            .collect(),
        conductor,
        conductor_letters: mission.conductor_letters,
        safety_net: mission.safety_net.map(|net| PhoneSafetyNet {
            nodes: net
                .nodes
                .into_iter()
                .map(|node| {
                    let (reason, raised_as) = released_reason(node.reason);
                    PhoneHeldNode {
                        title: cut(&node.title),
                        reason,
                        raised_as,
                        ..node
                    }
                })
                .collect(),
            ..net
        }),
        asks: mission
            .asks
            .into_iter()
            .map(|ask| PhoneAsk {
                line: ask.line.as_deref().map(cut),
                human: ask.human.map(|human| PhoneHuman {
                    place: cut(&human.place),
                    ..human
                }),
                ..ask
            })
            .collect(),
        skipped_alone: mission
            .skipped_alone
            .into_iter()
            .map(|skip| PhoneSkip {
                title: cut(&skip.title),
                text: skip.text.as_deref().map(cut),
                reason: cut(&skip.reason),
                by: cut(&skip.by),
                ..skip
            })
            .collect(),
        nodes,
        nodes_omitted: 0,
        landing_order: mission.landing_order,
        created_at_unix_ms: mission.created_at_unix_ms,
        started_at_unix_ms: mission.started_at_unix_ms,
        closed_at_unix_ms: mission.closed_at_unix_ms,
        stale: mission.stale,
    }
}

fn cut(text: &str) -> String {
    cut_to(text, TEXT_CHARS)
}

fn cut_to(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// A device's name by id, as the desktop's device list gives it.
fn device_labels(rest: &Value) -> HashMap<&str, &str> {
    rest.pointer("/navigator/devices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|device| {
            let label = device.get("label").and_then(Value::as_str)?;
            (!label.is_empty()).then_some((device.get("id")?.as_str()?, label))
        })
        .collect()
}

/// Every agent row of this Mac and of each device, by pane id, as the
/// desktop's `agentsByPane` joins a node to its worker.
fn raw_agents(rest: &Value) -> HashMap<&str, RawAgent<'_>> {
    let local = rest
        .pointer("/navigator/agents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    let remote = rest
        .pointer("/status/remote")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|status| status.pointer("/session/agents")?.as_array())
        .flatten();
    local
        .chain(remote)
        .filter_map(|agent| {
            let pane = agent.get("pane_id")?.as_str()?;
            let blocked = agent
                .pointer("/request/end")
                .and_then(Value::as_str)
                .is_some_and(|end| end == "blocked");
            Some((
                pane,
                RawAgent {
                    human: agent
                        .pointer("/escalation/cause")
                        .filter(|cause| *cause == "human_turn")
                        .and_then(|_| {
                            Some(PhoneHuman {
                                kind: agent.pointer("/human_turn/kind")?.as_str()?.to_owned(),
                                place: agent.pointer("/human_turn/place")?.as_str()?.to_owned(),
                            })
                        }),
                    escalation: agent.pointer("/escalation/cause").and_then(Value::as_str),
                    blocked_line: blocked
                        .then(|| agent.pointer("/request/line").and_then(Value::as_str))
                        .flatten()
                        .filter(|line| !line.is_empty()),
                },
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::agent_state::phone::project;

    fn node(key: &str, extra: Value) -> Value {
        let mut value = json!({
            "key": key, "title": format!("step {key}"), "kind": "change", "depends_on": [],
            "status": "working", "blocked": null, "delivery": "pr", "worker": {"agent": "codex", "model": "x"},
            "agent_id": "agent-9", "pane_id": null, "machine": null, "pr": null, "prs": [], "base_pr": null,
            "branch": "/private/never-send", "pr_url": "https://github.com/private/never-send",
            "pr_state": null, "stage": 2, "line": "private line", "criteria": [{"text": "private finish line"}],
            "attention": null, "landing": null, "agent_runtime": "running", "review": "private review",
        });
        for (name, field) in extra.as_object().unwrap() {
            value[name] = field.clone();
        }
        value
    }

    fn mission(id: &str, created: u64, status: &str, nodes: Vec<Value>) -> Value {
        json!({
            "id": id, "title": format!("mission {id}"), "workspace_id": "w1",
            "project": "/private/never-send/repo", "checkout_path": "/private/never-send/repo-wt",
            "device_id": "local", "status": status, "scope": "merge", "cap": 3, "exempt": false,
            "strength": "normal",
            "conductor": {"pane_id": "w1:p1", "name": "Conductor", "agent_kind": "claude",
                          "session": {"device_id": "local", "session_id": "private-session"},
                          "present": true, "takes_answers": true},
            "nodes": nodes, "merge_order": [], "landing_order": ["a"], "stack_waiting": 0,
            "check": "private check", "github": "private/repo", "decision": null, "question": null,
            "answer": null, "answer_failed": null, "end_asked": false, "delay": null,
            "report": "private report", "created_at_unix_ms": created, "started_at_unix_ms": created,
            "closed_at_unix_ms": if status == "done" { json!(created + 5) } else { Value::Null },
            "running": 1, "stale": false, "github_stale": false, "github_read_at_unix_ms": null,
        })
    }

    fn agent(pane: &str, extra: Value) -> Value {
        let mut value = json!({
            "pane_id": pane, "group": "working", "mark": "going", "identity_label": format!("task {pane}"),
            "agent_kind": "claude", "changed_at_unix_ms": 1_790_000_000_000_u64, "status_code": "idle", "demand": "none",
        });
        for (name, field) in extra.as_object().unwrap() {
            value[name] = field.clone();
        }
        value
    }

    fn rest(missions: Vec<Value>, extra: Value) -> Value {
        let mut rest = json!({
            "navigator": {"agents": [agent("w1:p1", json!({})), agent("w1:p2", json!({}))], "devices": [{"id": "local", "label": null}, {"id": "mini", "label": "Mac mini"}]},
            "status": {"remote": []},
            "missions": {"items": missions},
        });
        for (name, field) in extra.as_object().unwrap() {
            rest[name] = field.clone();
        }
        rest
    }

    fn projected(rest: &Value) -> PhoneMissions {
        PhoneMissions::project(rest, "local", &project(rest, "local"))
    }

    /// An answer that waits for the operator's stop crosses with that under a
    /// name of its own, and any other wait as the 1.5.2 app reads it.
    #[test]
    fn an_answer_a_stop_holds_crosses_under_a_name_of_its_own() {
        for (hold, held_as) in [("halted", json!("halted")), ("working", Value::Null)] {
            let mut one = mission("m1", 10, "running", vec![node("a", json!({}))]);
            one["answer"] =
                json!({"key": 1, "text": "main", "option": 1, "state": "waiting", "hold": hold});
            let wire = serde_json::to_value(projected(&rest(vec![one], json!({})))).unwrap();
            let answer = &wire["items"][0]["answer"];
            assert_eq!(
                (&answer["state"], &answer["held_as"], &answer["hold"]),
                (&json!("waiting"), &held_as, &Value::Null)
            );
        }
    }

    /// PRD bot-thread-conductor D-07, D-15, B4, B34: a mission a Hide Bot
    /// thread conducts reaches the phone with that thread as where a press
    /// on its Conductor goes, no row, and its answer with no delivery state,
    /// the shape a phone of 1.4.2 also reads (a nullable `agent`, an absent
    /// `state` read as being read with nothing to send again); a pane
    /// Conductor's keeps its row and its answer's state.
    #[test]
    fn a_thread_conductor_reaches_the_phone_as_its_thread_and_its_answer_with_no_delivery_state() {
        let mut by_thread = mission("m1", 10, "running", vec![node("a", json!({}))]);
        by_thread["conductor"]["thread"] = json!({"bot": "planner", "thread": 109});
        by_thread["answer"] = json!({"key": 1, "text": "main", "option": 1});
        let mut by_pane = mission("m2", 11, "running", vec![node("a", json!({}))]);
        by_pane["answer"] = json!({"key": 1, "text": "main", "option": 1, "state": "unconfirmed"});
        let wire =
            serde_json::to_value(projected(&rest(vec![by_thread, by_pane], json!({})))).unwrap();
        let of = |id: &str| {
            wire["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["id"] == id)
                .unwrap()
                .clone()
        };
        let thread = of("m1");
        assert_eq!(
            thread["conductor"]["thread"],
            json!({"bot": "planner", "thread": 109})
        );
        assert_eq!(thread["conductor"]["agent"], Value::Null, "no row opens");
        assert_eq!(
            thread["answer"],
            json!({"key": 1, "text": "main", "option": 1}),
            "no delivery state"
        );
        let pane = of("m2");
        assert!(pane["conductor"].get("thread").is_none());
        assert_eq!(
            pane["conductor"]["agent"],
            json!({"device_id": "local", "pane_id": "w1:p1"})
        );
        assert_eq!(pane["answer"]["state"], "unconfirmed");
    }

    /// Mission-126 A1: what a mission asks of the operator reaches the phone
    /// as the core ordered it, its words cut, so the phone's row leads with
    /// the same first ask; a mission that asks nothing sends an empty list.
    #[test]
    fn a_missions_asks_reach_the_phone_in_the_cores_order_with_their_words_cut() {
        let long = "x".repeat(400);
        let mut asking = mission("m1", 10, "running", vec![node("a", json!({}))]);
        asking["asks"] = json!([
            {"kind": "worker_blocked", "node": "a", "cause": "child_blocked", "line": long, "since_unix_ms": 1},
            {"kind": "human_turn", "node": "a", "human": {"kind": "auth", "place": long}, "since_unix_ms": 2},
            {"kind": "safety_net", "since_unix_ms": 3},
        ]);
        let quiet = mission("m2", 11, "running", vec![node("a", json!({}))]);
        let missions = projected(&rest(vec![asking, quiet], json!({})));
        let asks = &missions.find("m1").unwrap().asks;
        assert_eq!(
            asks.iter().map(|ask| ask.kind.as_str()).collect::<Vec<_>>(),
            ["worker_blocked", "human_turn", "safety_net"]
        );
        assert_eq!(asks[0].line.as_deref(), Some(cut(&long).as_str()));
        assert_eq!(asks[1].human.as_ref().unwrap().place, cut(&long));
        assert!(cut(&long).chars().count() < long.chars().count());
        let wire = serde_json::to_value(&missions).unwrap();
        let items = wire["items"].as_array().unwrap();
        let quiet = items.iter().find(|item| item["id"] == "m2").unwrap();
        assert_eq!(quiet["asks"], json!([]));
    }

    #[test]
    fn a_waiting_step_carries_the_checks_its_ci_failed_on_and_a_read_that_could_not_say() {
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node(
                        "ci",
                        json!({"kind": "wait", "wait_target": {"ci": 12}, "wait_outcome": "ci_failed", "wait_checks": ["rust workspace", "web e2e"]}),
                    ),
                    node(
                        "pr",
                        json!({"kind": "wait", "wait_target": {"pr": 13}, "unread": true}),
                    ),
                    node("own", json!({})),
                ],
            )],
            json!({}),
        );
        let missions = projected(&rest);
        let nodes = &missions.items[0].nodes;
        assert_eq!(nodes[0].wait_checks, ["rust workspace", "web e2e"]);
        assert!(!nodes[0].unread);
        assert!(nodes[1].unread && nodes[1].wait_checks.is_empty());
        let sent = serde_json::to_value(&missions).unwrap();
        let own = &sent["items"][0]["nodes"][2];
        assert!(
            own.get("wait_checks").is_none() && own.get("unread").is_none(),
            "{own}"
        );
    }

    /// A bundle before memory waits reads every `wait_target` shape it does
    /// not know as a node target and fails, so a memory wait travels as
    /// `wait_memory` beside no `wait_target`.
    #[test]
    fn a_wait_on_free_memory_reaches_the_phone_as_its_own_field() {
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node(
                        "mem",
                        json!({"kind": "wait", "wait_target": {"memory": "4GB"}, "unread": true, "wait_unread": "available"}),
                    ),
                    node("pr", json!({"kind": "wait", "wait_target": {"pr": 13}})),
                ],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(projected(&rest)).unwrap();
        let memory = &sent["items"][0]["nodes"][0];
        assert_eq!(memory["wait_memory"], json!("4GB"), "{memory}");
        assert_eq!(memory["unread"], true, "{memory}");
        assert_eq!(memory["wait_unread"], "available", "{memory}");
        assert!(memory.get("wait_target").is_none(), "{memory}");
        let pr = &sent["items"][0]["nodes"][1];
        assert_eq!(pr["wait_target"], json!({"pr": 13}));
        assert!(pr.get("wait_memory").is_none(), "{pr}");
    }

    /// A wait on a command line travels as `wait_run`, its command whole,
    /// with its last run, beside no `wait_target`, which a bundle before it
    /// would fail on.
    #[test]
    fn a_wait_on_a_command_reaches_the_phone_as_its_own_field() {
        let run = json!({"command": "test -f done", "every_secs": 60, "timeout_secs": 300});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![node(
                    "run",
                    json!({"kind": "wait", "wait_target": {"run": run}, "wait_last_run": {"at_unix_ms": 5, "ended": "exited", "code": 1}}),
                )],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(projected(&rest)).unwrap();
        let step = &sent["items"][0]["nodes"][0];
        assert_eq!(step["wait_run"], run, "{step}");
        assert_eq!(
            step["wait_last_run"],
            json!({"at_unix_ms": 5, "ended": "exited", "code": 1})
        );
        assert!(step.get("wait_target").is_none(), "{step}");
    }

    #[test]
    fn a_mission_reaches_the_phone_without_a_path_a_session_or_a_review() {
        let rest = rest(
            vec![mission("m1", 10, "running", vec![node("a", json!({}))])],
            json!({}),
        );
        let missions = projected(&rest);
        assert_eq!(missions.items.len(), 1);
        let sent = serde_json::to_string(&missions).unwrap();
        for private in [
            "never-send",
            "private",
            "agent-9",
            "workspace",
            "checkout",
            "criteria",
            "private finish line",
            "private line",
        ] {
            assert!(!sent.contains(private), "reached the phone: {private}");
        }
        assert_eq!(missions.items[0].title, "mission m1");
        assert_eq!(
            missions.items[0].nodes[0].worker_agent.as_deref(),
            Some("codex")
        );
    }

    /// The words the phone app 1.5.2 has for why a node waits
    /// (`mission.attention.reason.*` in `web/src/i18n/resources/missions.ts`
    /// at its tag): an app in the store, so this list never grows with a
    /// reason added here.
    const WORDS_OF_1_5_2: [&str; 20] = [
        "merged_unproven",
        "worker_ended",
        "pr_closed",
        "unplanned_pr",
        "conductor_failed",
        "wake_refused",
        "close_refused",
        "human_gate",
        "not_started",
        "warning_stood",
        "wait_stood",
        "ci_failed",
        "ci_cancelled",
        "changes_requested",
        "outside_failed",
        "warning_review_fails",
        "warning_stopped",
        "mission_cancelled",
        "node_dropped",
        "wait_expired",
    ];

    /// Every reason the core can raise or hold a node for crosses, on the
    /// step and on the safety net's row, under a name the released app has
    /// words for, with its own beside it when that is another one: that app
    /// draws an empty screen for a name it does not know.
    #[test]
    fn no_raise_crosses_to_a_phone_under_a_name_its_released_app_lacks() {
        let reasons: Vec<Value> = ["MissionAttentionReason", "MissionHeldCellReason"]
            .into_iter()
            .flat_map(crate::schema::words)
            .collect();
        assert!(reasons.len() > WORDS_OF_1_5_2.len() - 3);
        for reason in reasons {
            let mut one = mission(
                "m1",
                10,
                "running",
                vec![node(
                    "a",
                    json!({"attention": {"reason": reason, "pr": 7, "to": "conductor", "since_unix_ms": 1}}),
                )],
            );
            one["safety_net"] = json!({"conductor_present": true, "since_unix_ms": 5, "nodes": [
                {"key": "a", "title": "A", "reason": reason, "pr": 7, "since_unix_ms": 5}]});
            let sent = serde_json::to_value(projected(&rest(vec![one], json!({})))).unwrap();
            let mission = &sent["items"][0];
            for raise in [
                &mission["nodes"][0]["attention"],
                &mission["safety_net"]["nodes"][0],
            ] {
                let named = raise["reason"].as_str().unwrap();
                assert!(
                    WORDS_OF_1_5_2.contains(&named),
                    "{reason} crosses as {named}"
                );
                let own = raise.get("raised_as").unwrap_or(&raise["reason"]);
                assert_eq!(own, &reason);
            }
        }
    }

    /// B2 review, finding 4: the Conductor's held notices and the safety
    /// net's reason that it was not told reach the phone, and a core before
    /// them reads as none.
    #[test]
    fn held_notices_and_the_untold_net_reach_the_phone_and_an_older_core_reads_as_none() {
        let net = |extra: Value| {
            let mut net = json!({"conductor_present": true, "since_unix_ms": 5, "nodes": [
                {"key": "a", "title": "A", "reason": "warning_stopped", "pr": null, "since_unix_ms": 5}]});
            for (name, field) in extra.as_object().unwrap() {
                net[name] = field.clone();
            }
            net
        };
        let with = |letters: Value, net: Value| {
            let mut one = mission("m1", 10, "running", vec![node("a", json!({}))]);
            one["conductor_letters"] = letters;
            one["safety_net"] = net;
            projected(&rest(vec![one], json!({})))
        };
        let only = with(
            json!({"count": 0, "notices": 1, "reason": "draft", "since_unix_ms": 7}),
            net(json!({"notice_held": "draft"})),
        );
        let mission = &only.items[0];
        let letters = mission.conductor_letters.as_ref().unwrap();
        assert_eq!((letters.count, letters.notices), (0, 1));
        assert_eq!(
            mission.safety_net.as_ref().unwrap().notice_held.as_deref(),
            Some("draft")
        );
        let sent = serde_json::to_value(&only).unwrap();
        assert_eq!(sent["items"][0]["conductor_letters"]["notices"], 1);
        assert_eq!(sent["items"][0]["safety_net"]["notice_held"], "draft");

        let mixed = with(
            json!({"count": 2, "notices": 1, "reason": "draft", "since_unix_ms": 7}),
            net(json!({})),
        );
        let letters = mixed.items[0].conductor_letters.as_ref().unwrap();
        assert_eq!((letters.count, letters.notices), (2, 1));

        let older = with(
            json!({"count": 2, "reason": "draft", "since_unix_ms": 7}),
            net(json!({})),
        );
        assert_eq!(
            older.items[0].conductor_letters.as_ref().unwrap().notices,
            0
        );
        assert_eq!(
            older.items[0].safety_net.as_ref().unwrap().notice_held,
            None
        );
        let sent = serde_json::to_value(&older).unwrap();
        assert!(
            sent["items"][0]["conductor_letters"]
                .get("notices")
                .is_none()
        );
        assert!(sent["items"][0]["safety_net"].get("notice_held").is_none());
    }

    /// mission-144 D5, D6: the safety net's card reaches the phone with the
    /// parent told first and the choices the core takes, the card's and
    /// each row's; a core before them sends none, so the phone offers none.
    #[test]
    fn the_safety_nets_parent_and_choices_reach_the_phone_and_an_older_core_offers_none() {
        let with = |net: Value| {
            let mut one = mission("m1", 10, "running", vec![node("a", json!({}))]);
            one["safety_net"] = net;
            projected(&rest(vec![one], json!({})))
        };
        let now = with(json!({
            "conductor_present": true, "since_unix_ms": 5,
            "parent_told": {"agent_id": "agent-9", "name": "#86", "thread": 86, "told_at_unix_ms": 4},
            "choices": ["hand_back"],
            "nodes": [{"key": "a", "title": "A", "reason": "warning_stopped", "pr": null,
                "since_unix_ms": 5, "choices": ["resume", "drop"]}],
        }));
        let net = now.items[0].safety_net.as_ref().unwrap();
        assert_eq!(net.choices, ["hand_back"]);
        assert_eq!(net.nodes[0].choices, ["resume", "drop"]);
        let told = net.parent_told.as_ref().unwrap();
        assert_eq!((told.thread, told.told_at_unix_ms), (Some(86), 4));
        let sent = serde_json::to_value(&now).unwrap();
        assert_eq!(sent["items"][0]["safety_net"]["parent_told"]["name"], "#86");
        assert_eq!(
            sent["items"][0]["safety_net"]["choices"],
            json!(["hand_back"])
        );

        let older = with(
            json!({"conductor_present": true, "since_unix_ms": 5, "nodes": [
            {"key": "a", "title": "A", "reason": "warning_stopped", "pr": null, "since_unix_ms": 5}]}),
        );
        let net = older.items[0].safety_net.as_ref().unwrap();
        assert!(net.choices.is_empty() && net.nodes[0].choices.is_empty());
        assert_eq!(net.parent_told, None);
        let sent = serde_json::to_value(&older).unwrap();
        assert!(sent["items"][0]["safety_net"].get("choices").is_none());
        assert!(sent["items"][0]["safety_net"].get("parent_told").is_none());
    }

    #[test]
    fn a_steps_work_reaches_the_phone_as_its_state_alone() {
        let stopped = json!({"state": "stopped", "since_unix_ms": 5, "cause": {"kind": "limit", "line": "private limit line"}});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node("a", json!({"work": stopped})),
                    node(
                        "b",
                        json!({"work": {"state": "no_worker", "since_unix_ms": 7}}),
                    ),
                    node("c", json!({})),
                ],
            )],
            json!({}),
        );
        let missions = projected(&rest);
        let states: Vec<Option<&str>> = missions.items[0]
            .nodes
            .iter()
            .map(|node| node.work.as_ref().map(|work| work.state.as_str()))
            .collect();
        assert_eq!(states, [Some("stopped"), Some("no_worker"), None]);
        let sent = serde_json::to_string(&missions).unwrap();
        assert!(
            !sent.contains("private limit line"),
            "the cause stays on the Mac"
        );
        assert!(!sent.contains("since_unix_ms"), "the phone draws no time");
    }

    /// What the shared card draws reaches the phone in its smallest form:
    /// the launch's agent and model, the plan's model, the step's start and
    /// end, its steps' tones in the checklist's order with the current
    /// step's title, its checkers by line, and a finished general step's
    /// result; no plan text but that title and no checker's answer.
    #[test]
    fn a_step_carries_what_its_card_draws_and_nothing_of_the_plan_or_the_answers() {
        let plan = json!({
            "pane_id": "w1:p2", "review": "approved", "ask": null,
            "progress": {"current": "build", "next": "ship", "done": 1, "total": 3, "finished": false},
            "steps": [
                {"key": "ship", "title": "private ship", "depends_on": ["build"], "status": "planned"},
                {"key": "spec", "title": "private spec", "depends_on": [], "status": "done"},
                {"key": "old", "title": "private dropped", "depends_on": [], "status": "dropped"},
                {"key": "build", "title": "Build it", "depends_on": ["spec"], "status": "working", "line": "private step line"},
            ],
        });
        let checker = |agent: &str, state: &str, bound: Option<&str>, pane: Option<&str>| {
            json!({"worker": {"agent": agent}, "agent_id": bound, "state": state, "pane_id": pane,
                   "evidence": "private evidence", "summary": "private summary"})
        };
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node(
                        "a",
                        json!({
                            "launched": {"agent_id": "agent-9", "agent": "claude", "model": "sonnet", "effort": "high",
                                         "profile": {"id": "p1", "name": "private profile"}},
                            "worker": {"agent": "claude", "model": "opus"},
                            "started_at_unix_ms": 20, "finished_at_unix_ms": null, "plan": plan,
                            "steps": ["private conductor step"],
                            "criteria": [
                                {"key": "c1", "kind": "own", "text": "private finish line", "state": "open"},
                                {"key": "review", "kind": "review", "state": "open", "checkers": [
                                    checker("codex", "pass", Some("agent-7"), Some("w1:p1")),
                                    checker("claude", "open", None, None),
                                ]},
                                {"key": "verify", "kind": "verify", "state": "open", "checkers": [
                                    checker("claude", "open", Some("agent-8"), Some("w9:gone")),
                                ]},
                            ],
                        }),
                    ),
                    node(
                        "b",
                        json!({"status": "planned", "steps": ["one", "two"], "worker": {"agent": "codex", "profile": "p2", "model": "gpt-x"}}),
                    ),
                    node(
                        "c",
                        json!({"kind": "general", "status": "done", "line": "found it", "verdict": "pass",
                               "checks": {"passed": 3, "total": 4}, "started_at_unix_ms": 30, "finished_at_unix_ms": 90}),
                    ),
                ],
            )],
            json!({"status": {"remote": [], "background_ai": {"providers": [
                {"agent": "claude-code", "model_labels": {"sonnet": "Sonnet"}, "profile_models": [
                    {"profile": "p1", "version": 1, "models": ["sonnet"], "model_labels": {"sonnet": "Sonnet 5.5"}},
                ]},
                {"agent": "codex", "model_labels": {}, "profile_models": [
                    {"profile": "p2", "version": 3, "models": ["gpt-x"], "model_labels": {"gpt-x": "GPT X"}},
                ]},
            ]}}}),
        );
        let mut rest = rest;
        rest["navigator"]["devices"][0]["kit"] = json!({"profiles": {"profiles": [{"id": "p1", "kind": "claude-code", "version": 1}, {"id": "p2", "kind": "codex", "version": 3}]}});
        let missions = projected(&rest);
        let [a, b, c] = &missions.items[0].nodes[..] else {
            panic!("three steps")
        };
        let run = |from, agent: &str, model: Option<&str>| {
            Some(PhoneRun {
                from,
                agent: agent.to_owned(),
                model: model.map(str::to_owned),
            })
        };
        assert_eq!(
            a.run,
            run(PhoneRunFrom::Launch, "claude", Some("Sonnet 5.5")),
            "the launch over the plan, named as its profile's own list names it"
        );
        assert_eq!(
            b.run,
            run(PhoneRunFrom::Plan, "codex", Some("GPT X")),
            "the plan's, by a profile's own list at its version"
        );
        assert_eq!(
            c.run, None,
            "a finished step never shows the plan as what ran"
        );
        assert_eq!(
            (a.started_at_unix_ms, a.finished_at_unix_ms),
            (Some(20), None)
        );
        let steps = a.step_bar.as_ref().unwrap();
        assert_eq!(
            steps.source, "worker",
            "the worker's plan before the Conductor's steps"
        );
        assert_eq!(
            steps.tones,
            [
                PhoneStepTone::Done,
                PhoneStepTone::Working,
                PhoneStepTone::Plan
            ],
            "by depth, a dropped step left out"
        );
        assert_eq!(steps.now.as_deref(), Some("Build it"));
        let checkers: Vec<(&str, &str, &str, bool, bool)> = a
            .checkers
            .iter()
            .map(|one| {
                (
                    one.kind.as_str(),
                    one.agent.as_str(),
                    one.state.as_str(),
                    one.bound,
                    one.row.is_some(),
                )
            })
            .collect();
        assert_eq!(
            checkers,
            [
                ("review", "codex", "pass", true, true),
                ("review", "claude", "open", false, false),
                ("verify", "claude", "open", true, false),
            ],
            "an own line has none; a checker opens only a listed row"
        );
        assert_eq!(
            (a.line.as_deref(), a.verdict.as_deref()),
            (None, None),
            "a change step ends in its branch"
        );
        let planned = b.step_bar.as_ref().unwrap();
        assert_eq!(
            (
                planned.source,
                planned.tones.as_slice(),
                planned.now.as_deref()
            ),
            ("plan", &[PhoneStepTone::Plan; 2][..], None)
        );
        assert_eq!(c.line, None, "its verdict is what the card draws");
        assert_eq!(c.verdict.as_deref(), Some("pass"));
        assert_eq!(
            c.checks,
            Some(crate::missions::Checks {
                passed: 3,
                total: 4
            })
        );
        assert_eq!(
            (c.started_at_unix_ms, c.finished_at_unix_ms),
            (Some(30), Some(90))
        );
        let sent = serde_json::to_string(&missions).unwrap();
        for private in [
            "private ship",
            "private spec",
            "private dropped",
            "private step line",
            "private conductor step",
            "private finish line",
            "private evidence",
            "private summary",
            "private profile",
            "agent-7",
            "high",
        ] {
            assert!(!sent.contains(private), "reached the phone: {private}");
        }
    }

    #[test]
    fn a_step_carries_when_it_went_to_work_and_one_not_started_carries_none() {
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    // Back at work after a finish: its time counts from the return.
                    node(
                        "a",
                        json!({"started_at_unix_ms": 20, "worked_at_unix_ms": 40}),
                    ),
                    // A core before the return stamp: its start.
                    node("b", json!({"started_at_unix_ms": 30})),
                    node("c", json!({"status": "planned"})),
                ],
            )],
            json!({}),
        );
        let missions = projected(&rest);
        let started: Vec<Option<u64>> = missions.items[0]
            .nodes
            .iter()
            .map(|node| node.worked_at_unix_ms)
            .collect();
        assert_eq!(started, [Some(40), Some(30), None]);
        let sent = serde_json::to_value(&missions).unwrap();
        let unstarted = &sent["items"][0]["nodes"][2];
        assert!(
            unstarted.get("worked_at_unix_ms").is_none(),
            "a step not started sends no time, as a core before the field sends none"
        );
        // The step list counts from the return to work; the card's time from the first start.
        assert_eq!(sent["items"][0]["nodes"][0]["started_at_unix_ms"], 20);
    }

    #[test]
    fn a_steps_landing_reaches_the_phone_by_its_named_fields_only() {
        let landed = json!({"state": "landed", "proof": {"by": "in_main", "commit": "abc1234", "path": "/private/never-send"}, "note": "private"});
        let left = json!({"state": "left", "action": "merge", "branch": "private-branch"});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node("a", json!({"landing": landed})),
                    node("b", json!({"landing": left})),
                ],
            )],
            json!({}),
        );
        let nodes = &projected(&rest).items[0].nodes;
        let sent = serde_json::to_value(nodes).unwrap();
        assert_eq!(
            sent[0]["landing"],
            json!({"state": "landed", "proof": {"by": "in_main", "commit": "abc1234"}})
        );
        assert_eq!(
            sent[1]["landing"],
            json!({"state": "left", "action": "merge"})
        );
        assert!(!sent.to_string().contains("private"));
    }

    /// PRD mission-destination D-45, B17: who merges a step's pull request
    /// and where it stands reach the phone by their named fields, so its
    /// 내 차례 rises on a due merge as the desktop's does; a step with none,
    /// as every step of a core before it, sends no key at all.
    #[test]
    fn a_steps_merge_reaches_the_phone_by_its_named_fields_only() {
        let due = json!({"by": "operator", "why": "DB 변경은 직접", "state": "due", "prs": [31, 33], "note": "private"});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![node("a", json!({"merge": due})), node("b", json!({}))],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(&projected(&rest).items[0].nodes).unwrap();
        assert_eq!(
            sent[0]["merge"],
            json!({"by": "operator", "why": "DB 변경은 직접", "state": "due", "prs": [31, 33]})
        );
        assert!(sent[1].get("merge").is_none(), "{}", sent[1]);
        assert!(!sent.to_string().contains("private"));
    }

    /// PRD mission-destination D-14, D-37, D-38, D-52, B17, B59: what the
    /// desktop's branch line reads reaches the phone, so its line ends where
    /// the desktop's does: the branch a mission's results go to, the branch
    /// a step's current pull request merges into, how many more it holds,
    /// and an outside step's pull request or branch with where it goes and
    /// how its pull request stands; a core before them sends none, and the
    /// phone gets no key for them.
    #[test]
    fn what_the_branch_line_reads_reaches_the_phone() {
        let prs = json!([
            {"number": 30, "state": "closed", "url": "https://github.com/private/never-send/30", "base": "main"},
            {"number": 31, "state": "pending", "url": "https://github.com/private/never-send/31", "base": "release/1.2"},
        ]);
        let mut current = mission(
            "m1",
            10,
            "running",
            vec![
                node("a", json!({"pr": 31, "prs": prs})),
                node("b", json!({})),
                node(
                    "c",
                    json!({"kind": "external", "delivery": null, "external": {"pr": 1232}, "outside": {"base": "release/1.2", "state": "mergeable"}}),
                ),
                node(
                    "d",
                    json!({"kind": "external", "delivery": null, "external": {"branch": "work/direct"}, "outside": {"base": "develop"}}),
                ),
            ],
        );
        current["destination"] = json!("feat/login");
        let rest = rest(
            vec![
                current,
                mission("m0", 5, "running", vec![node("a", json!({}))]),
            ],
            json!({}),
        );
        let missions = projected(&rest);
        let sent = serde_json::to_value(&missions).unwrap();
        let (new, old) = (&sent["items"][0], &sent["items"][1]);
        assert_eq!(new["destination"], json!("feat/login"));
        assert_eq!(
            (&new["nodes"][0]["pr_base"], new["nodes"][1].get("pr_base")),
            (&json!("release/1.2"), None)
        );
        // The step holds two pull requests: its line says the current one `+1`; one with a single one says nothing.
        assert_eq!(
            (&new["nodes"][0]["pr_more"], new["nodes"][1].get("pr_more")),
            (&json!(1), None)
        );
        // An outside step's pull request or branch starts its line, and where it goes ends it (D-14): its pull
        // request's base with its state, or the default branch its branch is judged against with no state.
        let outside = |at: usize| {
            [
                "external_pr",
                "external_branch",
                "external_base",
                "external_state",
            ]
            .map(|key| new["nodes"][at].get(key).cloned())
        };
        assert_eq!(
            [outside(2), outside(3), outside(0)],
            [
                [
                    Some(json!(1232)),
                    None,
                    Some(json!("release/1.2")),
                    Some(json!("mergeable"))
                ],
                [
                    None,
                    Some(json!("work/direct")),
                    Some(json!("develop")),
                    None
                ],
                [None, None, None, None],
            ]
        );
        assert!(old.get("destination").is_none(), "{old}");
        assert!(!sent.to_string().contains("never-send"));
    }

    /// Every pull request a step names reaches the phone with the reference
    /// its host's unit made, its current one, the one it is stacked on, the
    /// one an outside step watches and the one its raise is about, so the phone names a gitlab.com one
    /// `!12` (docs/ARCHITECTURE.md, Code hosts); a step with none sends no
    /// key, which the phone reads as `#n`.
    #[test]
    fn a_steps_pull_requests_reach_the_phone_with_their_hosts_references() {
        let reference = |number: u32| {
            json!({
                "repository": {"host": "gitlab", "authority": "gitlab.com", "path": "acme/shop"},
                "number": number, "key": format!("gitlab.com/acme/shop#{number}"), "label": format!("!{number}"),
                "url": format!("https://gitlab.com/acme/shop/-/merge_requests/{number}"),
                "checks_url": format!("https://gitlab.com/acme/shop/-/merge_requests/{number}/pipelines"),
                "files_url": format!("https://gitlab.com/acme/shop/-/merge_requests/{number}/diffs"),
            })
        };
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node(
                        "a",
                        json!({"pr": 12, "pr_reference": reference(12), "base_pr": 11, "base_reference": reference(11),
                            "attention": {"reason": "unplanned_pr", "pr": 13, "reference": reference(13), "to": "operator", "since_unix_ms": 1, "on_row": false, "item": true}}),
                    ),
                    node(
                        "b",
                        json!({"pr": 7, "base_pr": 6,
                            "attention": {"reason": "unplanned_pr", "pr": 8, "to": "operator", "since_unix_ms": 1, "on_row": false, "item": true}}),
                    ),
                    node(
                        "c",
                        json!({"kind": "external", "delivery": null, "external": {"pr": 44}, "outside": {"base": "main", "reference": reference(44)}}),
                    ),
                    node(
                        "d",
                        json!({"kind": "external", "delivery": null, "external": {"pr": 43}, "outside": {"base": "main"}}),
                    ),
                ],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(projected(&rest)).unwrap();
        let labels = |at: usize| {
            let node = &sent["items"][0]["nodes"][at];
            let [own, base, outside] = ["pr_reference", "base_reference", "external_reference"]
                .map(|key| node.get(key).map(|one| one["label"].clone()));
            [
                own,
                base,
                outside,
                node["attention"]
                    .get("reference")
                    .map(|one| one["label"].clone()),
            ]
        };
        assert_eq!(
            [labels(0), labels(1), labels(2), labels(3)],
            [
                [
                    Some(json!("!12")),
                    Some(json!("!11")),
                    None,
                    Some(json!("!13"))
                ],
                [None, None, None, None],
                [None, None, Some(json!("!44")), None],
                [None, None, None, None],
            ]
        );
    }

    /// PRD mission-multi-repo B-27, verification row 1: two repositories'
    /// `#12` reach the phone each with its repository: the step names its
    /// repositories, a raise and an operator's merge turn their pull
    /// request's, and the number list an older bundle reads is the summary
    /// of the turn left (fe-a's open `#12`), which an older reader takes
    /// whole.
    #[test]
    fn two_repositories_pull_requests_of_one_number_reach_the_phone_apart() {
        let mut both = mission(
            "m1",
            10,
            "running",
            vec![
                node(
                    "api",
                    json!({"pr": 12, "repos": [{"key": "be-a"}],
                        "prs": [{"number": 12, "repo": "be-a"}],
                        "merge": {"by": "operator", "state": "merged", "prs": [], "pulls": []}}),
                ),
                node(
                    "login",
                    json!({"pr": 12, "repos": [{"key": "fe-a", "destination": "main"}],
                        "prs": [{"number": 12, "repo": "fe-a"}],
                        "attention": {"reason": "pr_closed", "pr": 12, "repo": "fe-a", "to": "conductor", "since_unix_ms": 1},
                        "merge": {"by": "operator", "why": "release", "state": "due", "prs": [12],
                                  "pulls": [{"repo": "fe-a", "number": 12}]}}),
                ),
            ],
        );
        both["repos"] = json!([
            {"key": "shop", "label": "shop", "root": "/private/never-send/shop", "git": false, "worked": false},
            {"key": "be-a", "label": "be-a", "root": "/private/never-send/shop/be-a", "git": true, "worked": true},
            {"key": "fe-a", "label": "FE A", "root": "/private/never-send/shop/fe-a", "git": true,
             "destination": "develop", "worked": true},
        ]);
        let sent = serde_json::to_value(projected(&rest(vec![both], json!({})))).unwrap();
        let mission = &sent["items"][0];
        assert_eq!(
            mission["repos"],
            json!([{"key": "shop", "label": "shop"}, {"key": "be-a", "label": "be-a"},
                   {"key": "fe-a", "label": "FE A", "destination": "develop"}])
        );
        let [api, login] = [&mission["nodes"][0], &mission["nodes"][1]];
        assert_eq!((&api["repos"], &api["pr"]), (&json!(["be-a"]), &json!(12)));
        assert_eq!(
            (&login["repos"], &login["pr"]),
            (&json!(["fe-a"]), &json!(12))
        );
        assert_eq!(login["attention"]["repo"], "fe-a");
        assert_eq!(login["merge"]["prs"], json!([12]));
        assert_eq!(
            login["merge"]["pulls"],
            json!([{"repo": "fe-a", "number": 12}])
        );
        assert_eq!(api["merge"]["pulls"], json!([]));
        // An older reader of the turn knows no `pulls` and reads it whole.
        #[derive(serde::Deserialize)]
        struct OlderMerge {
            state: String,
            prs: Option<Vec<u32>>,
        }
        let older: OlderMerge = serde_json::from_value(login["merge"].clone()).unwrap();
        assert_eq!((older.state.as_str(), older.prs), ("due", Some(vec![12])));
        // No root reaches the phone.
        assert!(!sent.to_string().contains("never-send/shop"));
    }

    #[test]
    fn a_steps_gate_reaches_the_phone_by_its_named_fields_only() {
        let gate = json!({"state": "passed", "look": "화면 시안 2장", "ask": null, "since_unix_ms": null, "long_wait_at_unix_ms": null, "via": "pane", "said": "ㄱㄱ", "note": "private"});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![node("a", json!({"gate": gate})), node("b", json!({}))],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(&projected(&rest).items[0].nodes).unwrap();
        assert_eq!(
            sent[0]["gate"],
            json!({"state": "passed", "look": "화면 시안 2장", "ask": null, "since_unix_ms": null, "long_wait_at_unix_ms": null, "via": "pane", "said": "ㄱㄱ"})
        );
        assert!(sent[1].get("gate").is_none());
        assert!(!sent.to_string().contains("private"));
    }

    /// PRD node-presets D-06, D-11, B9, B10: a general step's preset and
    /// icon and a start gate's `when` reach the phone; a code step, and an
    /// end gate, add no key, and a research or verify step keeps its old
    /// kind, so an older bundle reads the frame as before.
    #[test]
    fn a_general_steps_preset_and_start_gate_reach_the_phone() {
        let gate = |when: &str| json!({"state": "ahead", "look": "배포해도 될지", "when": when});
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node(
                        "ship",
                        json!({"kind": "general", "preset": "deploy", "icon": "rocket", "gate": gate("start")}),
                    ),
                    node(
                        "look",
                        json!({"kind": "general", "icon": "file-text", "gate": gate("end")}),
                    ),
                    node("fix", json!({})),
                    node(
                        "cause",
                        json!({"kind": "general", "preset": "research", "icon": "search"}),
                    ),
                    node(
                        "check",
                        json!({"kind": "general", "preset": "verify", "icon": "shield-check"}),
                    ),
                ],
            )],
            json!({}),
        );
        let sent = serde_json::to_value(&projected(&rest).items[0].nodes).unwrap();
        assert_eq!(
            (
                &sent[0]["kind"],
                &sent[0]["preset"],
                &sent[0]["icon"],
                &sent[0]["gate"]["when"]
            ),
            (
                &json!("general"),
                &json!("deploy"),
                &json!("rocket"),
                &json!("start")
            )
        );
        assert_eq!(sent[1].get("preset"), None);
        assert_eq!(sent[1]["icon"], "file-text");
        assert_eq!(sent[1]["gate"].get("when"), None, "{}", sent[1]);
        assert_eq!((sent[2].get("preset"), sent[2].get("icon")), (None, None));
        assert_eq!(
            (
                &sent[3]["kind"],
                &sent[3]["preset"],
                &sent[4]["kind"],
                &sent[4]["preset"]
            ),
            (
                &json!("research"),
                &json!("research"),
                &json!("verify"),
                &json!("verify")
            )
        );
    }

    #[test]
    fn a_step_and_the_conductor_open_only_rows_the_phone_lists() {
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node("a", json!({"pane_id": "w1:p2"})),
                    node("b", json!({"pane_id": "w9:p9"})),
                ],
            )],
            json!({}),
        );
        let mission = &projected(&rest).items[0];
        let key = |pane: &str| {
            Some(AgentKey {
                device_id: "local".into(),
                pane_id: pane.into(),
            })
        };
        assert_eq!(mission.conductor.agent, key("w1:p1"));
        assert_eq!(mission.nodes[0].agent, key("w1:p2"));
        assert_eq!(
            mission.nodes[1].agent, None,
            "a pane the list does not hold has no row to open"
        );
    }

    #[test]
    fn a_worker_the_core_raised_carries_its_cause_and_the_line_its_blocked_turn_left_or_its_persons_turn()
     {
        let mut agents = vec![
            agent("w1:p1", json!({})),
            agent(
                "w1:p2",
                json!({
                    "escalation": {"cause": "child_blocked", "letter_id": null}, "request": {"end": "blocked", "line": "Login expired"},
                }),
            ),
        ];
        agents.push(agent("w1:p3", json!({"escalation": {"cause": "draft"}, "request": {"end": "done", "line": "not blocked"}})));
        agents.push(agent("w1:p4", json!({"escalation": {"cause": "human_turn"}, "human_turn": {"id": "w.1", "kind": "auth", "place": "github.com/login", "pane_id": "w1:p4", "title": "w", "since_unix_ms": 1, "own": true}})));
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node("a", json!({"pane_id": "w1:p2"})),
                    node("b", json!({"pane_id": "w1:p3"})),
                    node("c", json!({})),
                    node("d", json!({"pane_id": "w1:p4"})),
                ],
            )],
            json!({"navigator": {"agents": agents, "devices": []}}),
        );
        let nodes = &projected(&rest).items[0].nodes;
        assert_eq!(
            nodes[0].escalation,
            Some(PhoneEscalation {
                cause: "child_blocked".into(),
                line: Some("Login expired".into()),
                human: None,
            })
        );
        assert_eq!(
            nodes[1].escalation,
            Some(PhoneEscalation {
                cause: "draft".into(),
                line: None,
                human: None,
            })
        );
        assert_eq!(nodes[2].escalation, None);
        // A person's turn says what and where, as the step's waiting reason (PRD ask-human B25).
        assert_eq!(
            nodes[3].escalation,
            Some(PhoneEscalation {
                cause: "human_turn".into(),
                line: None,
                human: Some(PhoneHuman {
                    kind: "auth".into(),
                    place: "github.com/login".into(),
                }),
            })
        );
    }

    #[test]
    fn a_mission_on_another_device_names_it_and_one_on_this_mac_does_not() {
        let mut away = mission("away", 20, "running", vec![]);
        away["device_id"] = json!("mini");
        let rest = rest(
            vec![mission("home", 10, "running", vec![]), away],
            json!({}),
        );
        let missions = projected(&rest);
        assert_eq!(missions.find("home").unwrap().device_label, None);
        assert_eq!(
            missions.find("away").unwrap().device_label.as_deref(),
            Some("Mac mini")
        );
    }

    #[test]
    fn the_frame_keeps_the_newest_missions_and_counts_the_rest() {
        let open: Vec<Value> = (0..MAX_OPEN as u64 + 3)
            .map(|at| mission(&format!("o{at}"), 100 + at, "running", vec![]))
            .collect();
        let closed: Vec<Value> = (0..MAX_CLOSED as u64 + 2)
            .map(|at| mission(&format!("c{at}"), 100 + at, "done", vec![]))
            .collect();
        let rest = rest(open.into_iter().chain(closed).collect(), json!({}));
        let missions = projected(&rest);
        assert_eq!(missions.items.len(), MAX_OPEN + MAX_CLOSED);
        assert_eq!(missions.omitted, 5);
        assert_eq!(
            missions.items[0].id,
            format!("o{}", MAX_OPEN + 2),
            "the newest open mission leads"
        );
        assert!(
            missions.find("o0").is_none() && missions.find("c0").is_none(),
            "the oldest of each are the ones left out"
        );
    }

    /// A mission with `nodes` steps whose titles are as long as the frame
    /// keeps them, in a script of three bytes a character.
    fn full(id: &str, created: u64, status: &str, nodes: usize) -> Value {
        let long = "가".repeat(TEXT_CHARS);
        let mut value = mission(
            id,
            created,
            status,
            (0..nodes)
                .map(|at| {
                    node(
                        &format!("n{at}"),
                        json!({"title": long, "pane_id": "w1:p2"}),
                    )
                })
                .collect(),
        );
        value["title"] = json!(long);
        value
    }

    #[test]
    fn the_most_missions_with_the_most_steps_fit_one_relay_message_and_what_is_left_out_is_counted()
    {
        let missions: Vec<Value> = (0..MAX_OPEN as u64)
            .map(|at| full(&format!("o{at}"), 1_000 + at, "running", 64))
            .chain((0..MAX_CLOSED as u64).map(|at| full(&format!("c{at}"), 100 + at, "done", 64)))
            .collect();
        let rest = rest(missions, json!({}));
        let projected = projected(&rest);
        let frame = json!({"type": "missions", "items": projected.items, "failed": projected.failed, "omitted": projected.omitted});
        let bytes = frame.to_string().len();
        assert!(bytes <= super::super::FRAME_LIMIT, "{bytes} bytes");
        let carried = projected.items.len();
        assert_eq!(carried + projected.omitted, MAX_OPEN + MAX_CLOSED);
        assert!(
            projected.omitted > 0,
            "64 steps of 48 missions cannot all fit"
        );
        assert!(
            projected
                .items
                .iter()
                .all(|mission| mission.status == "running"),
            "every finished mission goes before an open one"
        );
        assert_eq!(
            projected.items[0].id,
            format!("o{}", MAX_OPEN - 1),
            "the newest open mission stays"
        );
        assert!(
            projected
                .items
                .iter()
                .all(|mission| mission.nodes.len() == 64),
            "an open mission keeps every step"
        );
    }

    /// The core's side of `contracts/fixtures/mission-card.json`: each step's
    /// worker row and steps bar are what the desktop's card decides for the
    /// same node, and its gate's pin stands where the core's `gate_pin` puts
    /// it on that bar and reaches the phone as it is
    /// (`web/src/missionCard.test.ts` reads the same cases).
    #[test]
    fn a_steps_card_facts_are_the_ones_the_desktop_decides() {
        let table: Value = serde_json::from_str(include_str!(
            "../../../../../contracts/fixtures/mission-card.json"
        ))
        .unwrap();
        for case in table["cases"].as_array().unwrap() {
            let mut extra = case["node"].clone();
            if extra.get("worker").is_none() {
                extra["worker"] = Value::Null;
            }
            if let Some(gate) = case.get("gate") {
                let plan: Vec<PlanStepIn> = extra
                    .get("plan")
                    .map(|plan| serde_json::from_value(plan["steps"].clone()).unwrap())
                    .unwrap_or_default();
                let conductor = extra
                    .get("steps")
                    .map_or(0, |steps| steps.as_array().unwrap().len());
                let when: crate::missions::GateWhen =
                    serde_json::from_value(gate["when"].clone()).unwrap();
                let after = gate
                    .get("after")
                    .map(|after| u32::try_from(after.as_u64().unwrap()).unwrap());
                let dropped = |step: &PlanStepIn| step.status == "dropped";
                let bar: Vec<bool> = crate::plans::bar_steps(&plan, dropped)
                    .map_or(vec![false; conductor], |steps| {
                        steps.into_iter().map(dropped).collect()
                    });
                let pin = crate::runtime::mission_gates::gate_pin(when, after, &bar);
                assert_eq!(pin.map(u64::from), case["pin"].as_u64(), "{}", case["name"]);
                extra["gate"] = json!({"state": "ahead", "look": "the card", "pin": pin});
            }
            let mut rest = rest(
                vec![mission("m1", 10, "running", vec![node("a", extra)])],
                json!({"status": {"remote": [], "background_ai": table["background_ai"]}}),
            );
            rest["navigator"]["devices"][0] = table["device"].clone();
            let sent = projected(&rest).items.remove(0).nodes.remove(0);
            assert_eq!(
                (
                    serde_json::to_value(&sent.run).unwrap(),
                    serde_json::to_value(&sent.step_bar).unwrap(),
                    sent.gate.and_then(|gate| gate.pin).map(u64::from),
                ),
                (
                    case["run"].clone(),
                    case["step_bar"].clone(),
                    case["pin"].as_u64()
                ),
                "{}",
                case["name"]
            );
        }
    }

    /// The worker row's rule, as the desktop's `useNodeRun` and `runWords`
    /// decide it.
    #[test]
    fn a_step_names_the_launch_hide_proved_else_the_plan_it_has_yet_to_finish() {
        let empty = json!({"agent_id": "agent-9", "agent": "claude", "profile": null, "model": null, "effort": null});
        let with = |field: &str, value: Value| {
            let mut launch = empty.clone();
            launch[field] = value;
            launch
        };
        let plan = json!({"agent": "codex", "model": "x"});
        let run = |extra: Value| {
            let rest = rest(
                vec![mission("m1", 10, "running", vec![node("a", extra)])],
                json!({}),
            );
            projected(&rest).items.remove(0).nodes.remove(0).run
        };
        let is = |from, agent: &str, model: Option<&str>| {
            Some(PhoneRun {
                from,
                agent: agent.to_owned(),
                model: model.map(str::to_owned),
            })
        };
        let (launch, planned) = (PhoneRunFrom::Launch, PhoneRunFrom::Plan);
        for (launched, expected) in [
            (empty.clone(), is(planned, "codex", Some("x"))),
            (with("effort", json!("high")), is(launch, "claude", None)),
            (
                with("profile", json!({"id": "p1", "name": "Work"})),
                is(launch, "claude", None),
            ),
            (
                with("model", json!("opus")),
                is(launch, "claude", Some("opus")),
            ),
        ] {
            assert_eq!(
                run(json!({"launched": launched, "worker": plan})),
                expected,
                "{launched}"
            );
        }
        for (status, worker, expected) in [
            (
                "planned",
                json!({"agent": "claude", "effort_auto": true}),
                is(planned, "claude", None),
            ),
            ("planned", json!({"agent": "claude"}), None),
            ("done", plan.clone(), None),
            ("dropped", plan.clone(), None),
        ] {
            assert_eq!(
                run(json!({"status": status, "worker": worker, "launched": empty})),
                expected,
                "{status} {worker}"
            );
        }
        let sent = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![node("a", json!({"status": "done"}))],
            )],
            json!({}),
        );
        assert!(
            serde_json::to_value(&projected(&sent).items[0].nodes[0]).unwrap()["run"].is_null()
                && serde_json::to_value(&projected(&sent).items[0].nodes[0])
                    .unwrap()
                    .get("run")
                    .is_some(),
            "no worker to name is said, so it is not a core from before the field"
        );
    }

    /// What a worked step's card adds to the frame, at its longest on every
    /// step of an open mission (its model, a plan of the most steps with one
    /// worked, the most checkers), beside titles at theirs, still reaches the
    /// phone whole, since an open mission is never cut. The fields a step had
    /// before (its gate, merge, wait and raise) are not all filled here.
    #[test]
    fn an_open_mission_whose_worked_steps_carry_the_longest_cards_fits_whole() {
        let long = "가".repeat(TEXT_CHARS * 2);
        let plan = json!({
            "pane_id": "w1:p2", "review": "approved", "ask": null,
            "progress": {"current": "s0", "next": "s1", "done": 0, "total": crate::dag::NODE_LIMIT, "finished": false},
            "steps": (0..crate::dag::NODE_LIMIT)
                .map(|at| json!({"key": format!("s{at}"), "title": long, "depends_on": [], "status": "working"}))
                .collect::<Vec<_>>(),
        });
        let checkers: Vec<Value> = (0..crate::mission_criteria::CHECKER_LIMIT)
            .map(|_| json!({"worker": {"agent": "codex"}, "agent_id": "agent-7", "state": "pass", "pane_id": "w1:p2"}))
            .collect();
        let nodes = (0..crate::dag::NODE_LIMIT)
            .map(|at| {
                node(
                    &format!("n{at}"),
                    json!({
                        "title": long, "pane_id": "w1:p2", "status": "working",
                        "launched": {"agent": "claude", "model": long},
                        "worker": {"agent": "claude", "model": long},
                        "started_at_unix_ms": 1_790_000_000_000_u64, "finished_at_unix_ms": 1_790_000_600_000_u64,
                        "plan": plan,
                        "criteria": [
                            {"key": "review", "kind": "review", "state": "open", "checkers": checkers},
                            {"key": "verify", "kind": "verify", "state": "open", "checkers": checkers},
                        ],
                    }),
                )
            })
            .collect();
        let mut full = mission("m1", 10, "running", nodes);
        full["title"] = json!(long);
        let projected = projected(&rest(vec![full], json!({})));
        assert_eq!(projected.omitted, 0);
        let sent = &projected.items[0];
        assert_eq!(sent.nodes.len(), crate::dag::NODE_LIMIT);
        let card = &sent.nodes[0];
        assert!(
            card.step_bar
                .as_ref()
                .is_some_and(|bar| bar.tones.len() == crate::dag::NODE_LIMIT)
        );
        assert_eq!(
            card.checkers.len(),
            2 * crate::mission_criteria::CHECKER_LIMIT
        );
        let chars = |text: Option<&str>| text.map(|text| text.chars().count());
        assert_eq!(
            chars(card.run.as_ref().and_then(|run| run.model.as_deref())),
            Some(CARD_CHARS)
        );
        assert_eq!(
            chars(card.step_bar.as_ref().and_then(|bar| bar.now.as_deref())),
            Some(CARD_CHARS)
        );
        let bytes = wire_len(sent);
        assert!(bytes <= LIST_BUDGET, "{bytes} bytes");
    }

    #[test]
    fn finished_missions_lose_their_steps_oldest_first_before_any_mission_is_left_out() {
        // Two open missions of the longest steps take about half the budget.
        let missions: Vec<Value> = (0..2u64)
            .map(|at| full(&format!("o{at}"), 1_000 + at, "running", 64))
            .chain((0..MAX_CLOSED as u64).map(|at| full(&format!("c{at}"), 100 + at, "done", 64)))
            .collect();
        let projected = projected(&rest(missions, json!({})));
        assert_eq!(projected.omitted, 0, "every mission stays listed");
        assert_eq!(projected.items.len(), 2 + MAX_CLOSED);
        let newest = projected.find(&format!("c{}", MAX_CLOSED - 1)).unwrap();
        let oldest = projected.find("c0").unwrap();
        assert_eq!((newest.nodes.len(), newest.nodes_omitted), (64, 0));
        assert_eq!((oldest.nodes.len(), oldest.nodes_omitted), (0, 64));
        assert!(oldest.landing_order.is_empty());
        assert_eq!(projected.nodes_omitted() % 64, 0);
        assert!(projected.nodes_omitted() > 0);
        let sent = serde_json::to_value(oldest).unwrap();
        assert_eq!(sent["nodes_omitted"], 64);
        assert!(
            serde_json::to_value(newest)
                .unwrap()
                .get("nodes_omitted")
                .is_none()
        );
    }

    #[test]
    fn a_frame_within_the_budget_leaves_nothing_out() {
        let missions: Vec<Value> = (0..3u64)
            .map(|at| full(&format!("c{at}"), 100 + at, "done", 8))
            .collect();
        let projected = projected(&rest(missions, json!({})));
        assert_eq!((projected.omitted, projected.nodes_omitted()), (0, 0));
        assert!(
            projected
                .items
                .iter()
                .all(|mission| mission.nodes.len() == 8)
        );
    }

    #[test]
    fn a_mission_record_the_core_could_not_read_is_failed_and_an_invalid_item_is_skipped() {
        let mut broken = rest(vec![json!({"id": "bad"})], json!({}));
        broken["missions"]["failed"] = json!("unreadable");
        let missions = projected(&broken);
        assert!(missions.failed);
        assert!(missions.items.is_empty());
        assert_eq!(
            projected(&json!({"navigator": {"agents": []}})),
            PhoneMissions::default()
        );
    }

    /// The view rows the core lists for a done node (`linkedView` in
    /// `contracts/hided-ws.schema.json`), as many as `count`, each with a
    /// picture named after its place and a label of `label`.
    fn pictured(count: usize, label: &str) -> Vec<Value> {
        (0..count)
            .map(|at| {
                json!({
                    "device_id": "local", "checkout_path": "/private/never-send/repo-wt",
                    "display_id": format!("d{at}"), "view": format!("v{at}"), "kind": "browser",
                    "label": label, "by": "worker", "still": format!("{at:032x}"),
                })
            })
            .collect()
    }

    /// A done step's kept pictures reach the phone in the order the desktop's
    /// `결과` lists them, the newest last, by name and label only: a View with
    /// no picture, and a name that is not the core's shape, are not carried,
    /// and a step whose Views kept none, like every step from a Mac before
    /// pictures, carries no `pictures` at all, which the phone reads as a row
    /// drawn as before.
    #[test]
    fn a_done_steps_kept_pictures_reach_the_phone_newest_last_and_a_mac_before_them_sends_none() {
        let mut views = pictured(2, "index.html");
        views.insert(
            1,
            json!({"device_id": "local", "checkout_path": "/repo", "display_id": "f", "view": "vf",
                   "kind": "file", "label": "notes.md", "by": "worker"}),
        );
        views.push(json!({"device_id": "local", "checkout_path": "/repo", "display_id": "x", "view": "vx",
                          "kind": "browser", "label": "bad", "by": "worker", "still": "../index.json"}));
        let long = "가".repeat(TEXT_CHARS);
        views.push(json!({"device_id": "local", "checkout_path": "/repo", "display_id": "l", "view": "vl",
                          "kind": "browser", "label": long, "by": "worker", "still": "f".repeat(32)}));
        let rest = rest(
            vec![mission(
                "m1",
                10,
                "running",
                vec![
                    node("a", json!({"status": "done", "views": views})),
                    node("b", json!({"status": "done", "views": []})),
                    node("c", json!({"status": "done"})),
                ],
            )],
            json!({}),
        );
        let sent = &projected(&rest).items[0];
        let names: Vec<(&str, usize)> = sent.nodes[0]
            .pictures
            .iter()
            .map(|picture| (picture.still.as_str(), picture.label.chars().count()))
            .collect();
        let (first, second, newest) =
            (format!("{:032x}", 0), format!("{:032x}", 1), "f".repeat(32));
        assert_eq!(
            names,
            vec![
                (first.as_str(), 10),
                (second.as_str(), 10),
                (newest.as_str(), CARD_CHARS)
            ]
        );
        assert_eq!(sent.nodes[0].pictures[0].label, "index.html");
        let wire = serde_json::to_value(sent).unwrap();
        assert_eq!(
            wire["nodes"][0]["pictures"][2],
            json!({"still": newest, "label": "가".repeat(CARD_CHARS)})
        );
        assert!(!wire.to_string().contains("never-send"), "{wire}");
        for older in [1, 2] {
            assert!(wire["nodes"][older].get("pictures").is_none(), "{wire}");
        }
    }

    /// A mission whose done steps carry the most pictures the phone takes,
    /// each with the longest label, beside done steps' longest cards, still
    /// reaches the phone whole; a record past that cap keeps each step's
    /// newest and leaves out the oldest of the step that went past it.
    #[test]
    fn an_open_mission_with_the_most_pictures_fits_whole_and_past_the_cap_the_oldest_go() {
        let long = "가".repeat(TEXT_CHARS * 2);
        // A count that does not divide the cap, so one step goes past it.
        let per_node = 7;
        assert!(
            !MISSION_PICTURES.is_multiple_of(per_node)
                && per_node * crate::dag::NODE_LIMIT > MISSION_PICTURES
        );
        let checkers: Vec<Value> = (0..crate::mission_criteria::CHECKER_LIMIT)
            .map(|_| json!({"worker": {"agent": "codex"}, "agent_id": "agent-7", "state": "pass", "pane_id": "w1:p2"}))
            .collect();
        let nodes = (0..crate::dag::NODE_LIMIT)
            .map(|at| {
                node(
                    &format!("n{at}"),
                    json!({
                        "title": long, "pane_id": "w1:p2", "status": "done", "kind": "general",
                        "line": long, "launched": {"agent": "claude", "model": long},
                        "worker": {"agent": "claude", "model": long},
                        "started_at_unix_ms": 1_790_000_000_000_u64, "finished_at_unix_ms": 1_790_000_600_000_u64,
                        "criteria": [
                            {"key": "review", "kind": "review", "state": "open", "checkers": checkers},
                            {"key": "verify", "kind": "verify", "state": "open", "checkers": checkers},
                        ],
                        "views": pictured(per_node, &long),
                    }),
                )
            })
            .collect();
        let mut full = mission("m1", 10, "running", nodes);
        full["title"] = json!(long);
        let projected = projected(&rest(vec![full], json!({})));
        assert_eq!(projected.omitted, 0);
        let sent = &projected.items[0];
        let carried: usize = sent.nodes.iter().map(|node| node.pictures.len()).sum();
        assert_eq!(carried, MISSION_PICTURES);
        let bytes = wire_len(sent);
        assert!(bytes <= LIST_BUDGET, "{bytes} bytes");
        // The step that went past the cap kept its newest, the last row.
        let cut = sent
            .nodes
            .iter()
            .find(|node| node.pictures.len() < per_node)
            .unwrap();
        assert_eq!(
            cut.pictures.last().map(|picture| picture.still.clone()),
            Some(format!("{:032x}", per_node - 1))
        );
        assert!(
            sent.nodes
                .iter()
                .skip_while(|node| node.pictures.len() == per_node)
                .skip(1)
                .all(|node| node.pictures.is_empty())
        );
    }

    /// A phone from before the operator's stop reads a stopped mission's
    /// frame by the rules it has (`liveNodes`, `nodePace`,
    /// `web/src/missions.ts`): a step no one moves, drawn stopped, and never
    /// one at work.
    #[test]
    fn a_stopped_missions_resting_step_reads_as_one_no_one_works() {
        let step = |halted: bool, work: &str| {
            let mut value = mission(
                "mission-1",
                1,
                "running",
                vec![node("a", json!({"work": {"state": work}}))],
            );
            if halted {
                value["halt"] = json!({"key": 1, "since_unix_ms": 1,
                    "stage": {"at": "stopped"}, "moving": []});
            }
            let node = projected(&rest(vec![value], json!({}))).items[0].nodes[0].clone();
            (node.agent_runtime.unwrap(), node.work.unwrap().state)
        };
        assert_eq!(step(true, "stopped"), ("asleep".into(), "stopped".into()));
        assert_eq!(step(true, "working"), ("running".into(), "working".into()));
        assert_eq!(step(false, "stopped"), ("running".into(), "stopped".into()));
    }
}
