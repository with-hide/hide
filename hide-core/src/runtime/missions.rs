//! The runtime half of a Conductor's mission (PRD software-factory-conductor):
//! the `hide mission` commands, each applied under the lock as one change;
//! the map's published view; the cap and the approval a mission's spawn is
//! admitted against; the wake a mission's pull request change sends its
//! Conductor; and the record going with its Conductor's archived session.

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Runtime;
use super::mission_criteria::Caller as MissionCaller;
use super::mission_landing::{
    NodeLanding, NodeStack, landing_order, node_landing, node_stack, reads_branch, stack_settled,
    stack_waiting,
};
use crate::delivery::Actor;
use crate::mission_criteria::{CheckKind, Criterion, CriterionKind, CriterionState};
use crate::mission_events::History;
use crate::mission_store::{Restored, Visiting};
use crate::missions::{
    AnswerFailure, AttentionTo, Blocked, CI_FAILED_NAMED, Checks, CiNews, CiResult, Conductor,
    ConductorSettings, Delivery, Mission, MissionBook, MissionCommand, MissionEnd, MissionScope,
    MissionStatus, Node, NodeKind, NodeState, NodeStatus, Owed, PENDING_WAKE_LIMIT, PendingWake,
    PrSeen, Question, RoundWake, Verdict, WaitingOn, WakeEvent, WarningKind, Worker,
};
use crate::model::{PrState, PullRequestBadge, ReviewDecision};
use crate::workspace_control::{Caller, Context, Query};

/// The role Hide wakes a mission's Conductor as (D-39). Like the memory
/// role it is constructed only by the core; unlike it, it sends letters.
pub(crate) const CONDUCTOR_ROLE: &str = "conductor";

/// The missions the shell draws (D-14), each with what its map needs and
/// nothing the shell would have to work out.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct MissionsSnapshot {
    pub items: Vec<MissionView>,
    /// The record could not be read at start; the map says so instead of
    /// drawing a number (B21).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "Mission"))]
pub struct MissionView {
    pub id: String,
    /// The title shown: the one a person gave (`hide mission rename`, the
    /// map), else the plan's.
    pub title: String,
    /// The plan's title while a person's stands instead
    /// (with-hide/hide#3465), so the Conductor reads both.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_title: Option<String>,
    /// A former connection whose agent conducts the mission (PRD
    /// hide-external-control B30, D-15; external-connections D-12): the
    /// mission is the operator's from the start, listed, counted and asking
    /// as theirs, and its row and map head name the connection as where the
    /// work came from, after a disconnect too. Absent for the operator's and
    /// Hide AI's missions (B37).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool: Option<crate::model::ConnectionStarter>,
    /// The bot's name in place of a project for its own folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot_folder_name: Option<String>,
    pub workspace_id: String,
    pub project: String,
    pub checkout_path: String,
    pub device_id: String,
    pub status: MissionStatus,
    pub scope: MissionScope,
    /// The branch the mission's results go to. In the snapshot it is the
    /// branch the core judges the mission against
    /// (`Runtime::judged_destination`): the one it records, else for a
    /// mission that records none the project's default branch, so the map
    /// names the branch the judgment uses; absent only while neither can be
    /// read. A command's answer, `hide mission show` among them, says what
    /// the mission records: absent when it records none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    pub cap: u8,
    /// The mission's repositories, its home first (PRD mission-multi-repo
    /// D-1): `project`, `workspace_id` and `destination` stay the home's.
    pub repos: Vec<MissionRepoView>,
    /// Made before node criteria: its nodes show their sentence only and
    /// nothing is gated (PRD mission-map-git-criteria B23).
    pub exempt: bool,
    /// How strongly the Conductor has the nodes checked; none for a mission
    /// from before verification strength.
    pub strength: Option<crate::missions::Strength>,
    /// What a mission from before verification strength recorded instead,
    /// as it was written; absent for every other.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkers: Option<serde_json::Value>,
    pub conductor: ConductorView,
    pub nodes: Vec<NodeView>,
    pub merge_order: Vec<String>,
    /// The nodes left for the operator to merge or join, in the order to
    /// take them (`mission_landing::landing_order`, B18, B25).
    pub landing_order: Vec<String>,
    /// The stacked pull requests still waiting on the one below
    /// (`mission_landing::stack_waiting`).
    pub stack_waiting: u32,
    pub check: Option<String>,
    pub github: Option<String>,
    pub decision: Option<String>,
    /// What the Conductor said beside its decision (PRD
    /// mission-plan-visibility B25); a decision from before it has key 0
    /// and nothing beside its line.
    pub question: Option<Question>,
    /// The Views linked to that decision that are still open, for the
    /// operator to look at before answering (`mission_views`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decision_views: Vec<super::mission_views::LinkedView>,
    /// The operator's answer from the banner to that decision (B26, B28).
    pub answer: Option<AnswerView>,
    /// Why the last answer did not reach the Conductor (B28).
    pub answer_failed: Option<crate::missions::AnswerFailure>,
    /// The operator asked the Conductor to end the mission and it has not
    /// closed it yet (`미션 종료`).
    pub end_asked: bool,
    /// The operator stopped the whole mission (`모두 멈추기`) and it has not
    /// gone on yet; absent for one that goes on. `status` stays `running`,
    /// which is what a phone from before the stop reads.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub halt: Option<super::mission_halt::HaltView>,
    /// The letters to the Conductor the doorbell holds for something only
    /// the operator can lift (`delivery::held::letters_held`), while the mission
    /// runs: its map's Conductor row and its 내 차례 say how many and what
    /// to do, and the line goes when they are delivered
    /// (with-hide/hide-private#678).
    pub conductor_letters: Option<crate::delivery::held::HeldLetters>,
    pub delay: Option<String>,
    /// When the delay ends by itself (`Mission::delay_until_unix_ms`).
    pub delay_until_unix_ms: Option<u64>,
    pub report: Option<String>,
    /// The mission's one card for the raises its Conductor has not settled
    /// (`mission_health::safety_net`): none while nothing is held, with no
    /// Conductor at once, and with one once the oldest held raise stood 20
    /// minutes. The operator's turn for raised nodes is this and nothing
    /// per node (hide-private docs/missions.md, the principle of
    /// 2026-11-11).
    pub safety_net: Option<SafetyNetView>,
    /// Everything the mission asks of the operator now, the first asked
    /// first (`mission_asks::asks_of`): its one 내 차례 row leads with the
    /// first and counts the rest, the device's Needs You counts the mission
    /// once while it holds any, and the Conductor's own row carries none of
    /// them. Empty while it asks nothing, and sent even then, so a screen
    /// tells it from a core before it.
    pub asks: Vec<super::mission_asks::MissionAskView>,
    /// The lines the Conductor skipped on its own, with no decision of the
    /// operator's, oldest first: what the map's `Conductor가 정한 것` and the
    /// close report list.
    pub skipped_alone: Vec<SkippedAloneView>,
    pub created_at_unix_ms: u64,
    pub started_at_unix_ms: Option<u64>,
    pub closed_at_unix_ms: Option<u64>,
    /// Workers counted against the cap now: started and not ended, or still
    /// being started (D-29).
    pub running: u32,
    /// The device the mission's project is on does not answer, so what the
    /// map shows is the last value (B20).
    pub stale: bool,
    /// The last GitHub read of the project failed; its marks are dimmed with
    /// the time of the read before (B16).
    pub github_stale: bool,
    pub github_read_at_unix_ms: Option<u64>,
}

/// Where the operator's answer is (B26, B28): accepted and not yet tried,
/// waiting for the Conductor's turn, or typed without the engine confirming it
/// arrived, kept until the operator sends it again. A typed answer takes
/// its decision away, so it has no state of its own.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionAnswerState"))]
pub enum AnswerState {
    Sending,
    Waiting,
    Unconfirmed,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionAnswer"))]
pub struct AnswerView {
    pub key: u64,
    pub text: String,
    pub option: Option<u8>,
    /// Where its delivery stands; absent for a Hide Bot thread Conductor's
    /// answer, which its next turn takes and which has no delivery to say
    /// (PRD bot-thread-conductor D-07).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<AnswerState>,
    /// What the answer waits for while it is `waiting`, so the banner says it
    /// and offers `지금 보내기` where pressing could help.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hold: Option<AnswerHold>,
}

/// Why a waiting answer is not typed yet, in the words the operator can act
/// on: the Conductor works, the operator's own typing is in its input, the
/// quiet period after either, or a menu of its own waits; every other wait ends on its own and has no word.
/// `Forced` is the press of `지금 보내기`, until the doorbell types it or
/// finds text in the input and gives the earlier reason back.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionAnswerHold"))]
pub enum AnswerHold {
    Working,
    Typing,
    /// The quiet period after the Conductor's last work or input: the input is
    /// empty, but a press may not be wanted yet, so it says what happened.
    Recent,
    Approval,
    /// The operator stopped the mission: it goes once the mission goes on.
    Halted,
    Other,
    Forced,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionConductor"))]
pub struct ConductorView {
    pub pane_id: String,
    pub name: String,
    pub agent_kind: String,
    pub session: Option<crate::links::ledger::SessionIdentity>,
    /// The Conductor's pane runs its session now; absent shows `Conductor
    /// 없음 · 이어받기` (B43).
    pub present: bool,
    /// Its agent takes an answer typed from the map's banner: the doorbell
    /// types only into the agents it rings (PRD mission-plan-visibility
    /// B26), and the banner sends any other to the conversation.
    pub takes_answers: bool,
    /// Where a press on the Conductor goes: the Hide Bot thread that
    /// conducts, in its bot's room, whose face, name and `#n` the Conductor
    /// wears, when a thread does (PRD bot-thread-conductor D-02, D-15, D-23);
    /// a present Conductor without a thread opens its pane (`pane_id`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<crate::model::BotThreadRef>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNode"))]
pub struct NodeView {
    pub key: String,
    /// The title shown, as `MissionView::title`.
    pub title: String,
    /// The plan's title while a person's stands instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planned_title: Option<String>,
    /// The issues the node works on, the project's own first, as their
    /// hosts name and address them (with-hide/hide#3466).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<crate::mission_issues::NodeIssue>,
    pub kind: NodeKind,
    /// A general node's preset and the icon key its row of `PRESETS` names,
    /// the one table the card, the panel and the phone draw it by (PRD
    /// node-presets D-02, D-08); both absent on a code or outside node, the
    /// icon present on a general node with no preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<crate::missions::Preset>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<&'static str>,
    pub depends_on: Vec<crate::missions::Dependency>,
    pub status: NodeStatus,
    pub blocked: Option<Blocked>,
    pub delivery: Option<Delivery>,
    pub worker: Option<Worker>,
    pub agent_id: Option<String>,
    /// The worker's life as `hide agent show` gives it (`coordination::life`):
    /// a sleeping worker's card reads asleep, not working. None with no
    /// registration.
    pub agent_runtime: Option<crate::delivery::answer::Runtime>,
    /// What the node's current worker was proven launched with; none until
    /// it is proven, and none for a launch proven for an earlier worker.
    pub launched: Option<crate::missions::NodeLaunch>,
    /// The worker's pane, which the node's status mark and `터미널로 이동`
    /// follow, on `machine`.
    pub pane_id: Option<String>,
    pub machine: Option<String>,
    /// The current pull request, the last of `prs`, with its state and
    /// address.
    pub pr: Option<u32>,
    /// Every pull request the node holds, the current one last (PRD
    /// mission-node-simple D-10): the card draws one PR mark each.
    pub prs: Vec<NodePrView>,
    /// The repositories the node works in, its first one first (PRD
    /// mission-multi-repo D-1, D-18), each with where its work there goes;
    /// the node's own `pr`, `base_pr`, `stack` and `landing` stay a summary
    /// of them all, which a phone app from before them reads.
    pub repos: Vec<NodeRepoView>,
    pub base_pr: Option<u32>,
    /// `base_pr` as its host's unit names it (`!12` on gitlab.com); absent
    /// with no base, while the project's repository is not read, and from a
    /// core before it, which a screen reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_reference: Option<crate::code_host::ChangeRequestRef>,
    /// The node it stacks on while that one's work has not reached main
    /// (`mission_landing::node_stack`): its branch starts there and its pull
    /// request takes that branch as its base. Absent for a node not stacked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<NodeStack>,
    pub branch: Option<String>,
    pub pr_state: Option<PrState>,
    pub pr_url: Option<String>,
    /// The current pull request as its host's unit names it, which the
    /// screen compares, names and opens it by: the read's own, else made
    /// from the repository the project's read named; absent while neither
    /// is read.
    pub pr_reference: Option<crate::code_host::ChangeRequestRef>,
    /// The node's four steps (D-42, D-48): work, PR or branch, review, merge
    /// or main; none for a node with no pull request or branch (D-53).
    pub stage: Option<u8>,
    pub attempts: u8,
    pub line: Option<String>,
    /// The first line of its worker's last report to the Conductor
    /// (`NodeState::reported`): a done node's `결과` shows it as the
    /// conclusion while `line` is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reported: Option<String>,
    /// A done node's documents, its `결과` (with-hide/hide#2637): the Views
    /// its worker and the agents under it opened in its current attempt,
    /// open or closed (`mission_views::node_views`); empty for any other.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<super::mission_views::LinkedView>,
    pub change: Option<String>,
    pub review: Option<String>,
    /// The node's finish lines as they stand now: a check command passed on
    /// an older commit shows open (B7, B32).
    pub criteria: Vec<Criterion>,
    /// The steps its Conductor planned for the node, the card's and the
    /// panel's start until the worker's own plan (`plan`) exists.
    pub steps: Vec<String>,
    /// The size of the brief its worker was started on; none until the
    /// Conductor bound a worker. The text is read on request
    /// (`runtime/mission_brief.rs`).
    pub brief_bytes: Option<u32>,
    /// Lines that pass or were skipped, of `criteria`, which is what the
    /// gate counts, and how many were skipped; B28's `기준 n/m ⤳k` shows
    /// `criteria_met - criteria_skipped` as `n`.
    pub criteria_met: u32,
    pub criteria_skipped: u32,
    /// A waiting node's pull request or branch, in the shape an outside
    /// node had (`{"pr": n}`, `{"branch": name}`), which the branch line and
    /// a phone bundle from before read; absent for every other target and
    /// node.
    pub external: Option<crate::waits::WaitTarget>,
    /// What a waiting node waits on (PRD core-wait D-02, D-15); absent on
    /// every other node.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_target: Option<crate::waits::WaitTarget>,
    /// When its wait passes its deadline (D-07, D-15); the card says the
    /// time left only under a day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_until_unix_ms: Option<u64>,
    /// The progress of the mission a waiting node waits on, `끝 2/7` (D-16);
    /// absent for any other target and while the book does not hold it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_progress: Option<crate::waits::WaitProgress>,
    /// How its wait failed (D-17), the card's `· CI 실패`; absent while it
    /// waits and once it is met.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_outcome: Option<crate::waits::WaitFailure>,
    /// The checks a failed CI wait named, at most eight, the card's `CI 실패
    /// · build 외 1`; absent for any other outcome.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wait_checks: Vec<String>,
    /// The value a wait on free memory names that its machine cannot give
    /// now (`unread` is set with it); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_unread: Option<crate::waits::MemoryValue>,
    /// A wait on a command line's last run, while it has one (memory only,
    /// so none after a restart until its first run); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_last_run: Option<crate::waits::RunSeen>,
    /// Where an outside node's work goes, the end of its branch line (PRD
    /// mission-destination D-14, D-52); shown only, its done stays the merge or
    /// landing it waits on (D-07). Absent for a node that is not outside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outside: Option<OutsideView>,
    /// An outside node Hide could not read: it stays waiting, and the
    /// reason is in the diagnostic log (B20 `확인 못 함`).
    pub unread: bool,
    /// How often a later node's defect opened it again (B21 `↻n`).
    pub reopened: u8,
    pub started_at_unix_ms: Option<u64>,
    pub finished_at_unix_ms: Option<u64>,
    pub commit: Option<String>,
    /// Where its work is on its way to main and what is left before it
    /// (`mission_landing`): the card's `머지 남음` or `합치기 남음` and its
    /// `→ main <sha7>` read it; `commit` is what the Conductor recorded.
    pub landing: Option<NodeLanding>,
    pub verdict: Option<Verdict>,
    pub checks: Option<Checks>,
    /// The worker's own plan (PRD hide-plan D-17, D-18): the value its pane's
    /// chip and map draw, for the card's fourth line and the node's detail.
    pub plan: Option<crate::plans::PlanView>,
    /// What waits on someone to look, and who (PRD mission-node-simple D-02).
    pub attention: Option<AttentionView>,
    /// What Hide itself did to the node last (D-07, D-15).
    pub hide: Option<crate::missions::HideMark>,
    /// Its review's or verification's rounds against the mission's limit
    /// (`NodeState::review_line`, `Strength::review_rounds`); none before
    /// a checker answered.
    pub review_rounds: Option<ReviewRounds>,
    /// When it could have started: the mission's start or its last
    /// dependency done, whichever came later (`ready_at`); none while it
    /// cannot. Its 기다림 runs from here to `started_at_unix_ms`.
    pub ready_at_unix_ms: Option<u64>,
    /// When it last went to work (`NodeState::worked_at_unix_ms`): its
    /// start, or when it went back to work from a finish; its 작업 runs from
    /// here. None for a node of a book from before it.
    pub worked_at_unix_ms: Option<u64>,
    /// When the lines its worker answers first all stood met in this run of
    /// its work (`NodeState::own_met_at_unix_ms`): its 작업 runs from
    /// `worked_at_unix_ms` to here, its 리뷰·CI from here to
    /// `finished_at_unix_ms` or now. None before then, and for a node of a
    /// book from before it.
    pub own_met_at_unix_ms: Option<u64>,
    /// When Hide last read a new head on one of its pull requests.
    pub pushed_at_unix_ms: Option<u64>,
    /// The warnings it carries, its Conductor's alone: the card's `⚠`.
    pub warnings: Vec<crate::missions::NodeWarning>,
    /// What it waits on that its Conductor set (`Mission::wait_of`): its
    /// own hold or the mission's delay, why and until when; the map's and
    /// the phone's `기다리는 중 · 이유 · 언제까지`.
    pub wait: Option<crate::missions::NodeWait>,
    /// Who or what it waits on now (`waiting_on`), which `hide mission show`
    /// prints; none for a node that waits on nothing.
    pub waiting_on: Option<WaitingOn>,
    /// Whether a node in progress is being worked now (`node_work`); none
    /// for a node not in progress, an outside one, or one whose worker's
    /// row Hide cannot see.
    pub work: Option<NodeWork>,
    /// The place the operator looks before the node is done, and where it
    /// stands (PRD mission-human-gate D-09); absent for a node without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate: Option<super::mission_gates::GateView>,
    /// Who merges its pull request and where that merge stands (PRD
    /// mission-destination D-10, D-35, D-45): the person before the branch
    /// line's destination, the `머지할 차례` band under the title and the
    /// operator's turn read it (D-53). Absent for a node that is no change
    /// delivered by pull request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge: Option<super::mission_landing::NodeMerge>,
}

/// Whether a node in progress is worked now (with-hide/hide-private#680):
/// its worker works, its worker rests and the node waits on someone
/// (`waiting_on`, said beside it), Hide put its worker to sleep (PRD
/// letters-missions-simplify B23: a sleep, not a wait), its worker stopped with no one to wait
/// on (`mission_health::stopped_worker`), since when and why, or no worker
/// stands for it (`mission_health::worker_gone`), since when a warning
/// judgment first saw it, absent before one did.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionNodeWork"))]
pub enum NodeWork {
    Working,
    Waiting {
        on: WaitingOn,
    },
    Asleep,
    Stopped {
        cause: Option<crate::missions::StopCause>,
        since_unix_ms: u64,
    },
    NoWorker {
        #[serde(skip_serializing_if = "Option::is_none")]
        since_unix_ms: Option<u64>,
    },
}

/// What `view`, a node of a running mission, is doing now: from its
/// worker's registration (none or ended is no worker, since `gone_since`;
/// asleep sleeps) and, for a running one, its agent's turn (working works;
/// resting, waiting or asking is no work, standing stopped when `stopped`
/// says so); a row Hide cannot see, or whose turn it cannot read, says
/// nothing rather than a guess.
fn node_work(
    mission: &Mission,
    view: &NodeView,
    row_activity: Option<crate::model::TurnPhase>,
    own_work_left: bool,
    stopped: Option<&crate::mission_health::WorkerStopped>,
    gone_since: Option<u64>,
) -> Option<NodeWork> {
    use crate::mission_health::WorkerLife;
    let worker = view.agent_runtime.map(WorkerLife::of);
    if crate::mission_health::worker_gone(mission, view.status, view.kind, worker) {
        return Some(NodeWork::NoWorker {
            since_unix_ms: gone_since,
        });
    }
    if !mission.status.open() || view.status != NodeStatus::Working || view.kind == NodeKind::Wait {
        return None;
    }
    let waiting = || view.waiting_on.clone().map(|on| NodeWork::Waiting { on });
    match worker? {
        // Answered above.
        WorkerLife::Ended => None,
        WorkerLife::Asleep => Some(NodeWork::Asleep),
        WorkerLife::Running => match (row_activity?, &mission.halt) {
            (crate::model::TurnPhase::Working, _) => Some(NodeWork::Working),
            (crate::model::TurnPhase::Unknown, _) => None,
            // The operator stopped the mission, and its worker rests, with
            // no work of its own left running.
            (crate::model::TurnPhase::Waiting, Some(_)) if own_work_left => Some(NodeWork::Working),
            (_, Some(halt)) => Some(NodeWork::Stopped {
                cause: None,
                since_unix_ms: halt.since_unix_ms,
            }),
            _ => match stopped {
                Some(stop) => Some(NodeWork::Stopped {
                    cause: stop.cause.clone(),
                    since_unix_ms: stop.since_unix_ms,
                }),
                None => waiting(),
            },
        },
    }
}

/// A node's review or verification rounds as its screens count them: the
/// line, the distinct heads its checkers answered, and the rounds the
/// mission's strength allows.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionReviewRounds"))]
pub struct ReviewRounds {
    pub line: String,
    pub rounds: u32,
    pub limit: u32,
}

/// When `node` could have started: the mission's start, or the moment its
/// last dependency was met (`Mission::dependency_met`: a node done at its
/// finish, a line at its record), whichever came later; none before the
/// mission started or while a dependency is not met, the rule `waiting_on`
/// holds a planned node by.
fn ready_at(mission: &Mission, node: Node<'_>, lines: &[crate::missions::LinesNow]) -> Option<u64> {
    node.plan
        .depends_on
        .iter()
        .try_fold(mission.started_at_unix_ms?, |at, key| {
            mission.dependency_met(key, lines)?.map(|met| at.max(met))
        })
}

/// What `view`, a node of `mission`, waits on (`WaitingOn`): its raise
/// first, then the decision that stopped it, then by its status what it has
/// not met. A planned node waits on the nodes before it, a working one on
/// its first line not met (a failed line is its worker's), then its pull
/// request's merge, and a done one on the merge left before main.
fn waiting_on(
    mission: &Mission,
    view: &NodeView,
    lines: &[crate::missions::LinesNow],
) -> Option<WaitingOn> {
    if let Some(attention) = &view.attention {
        return Some(WaitingOn::Attention {
            to: attention.to,
            reason: attention.reason,
        });
    }
    if mission.deciding_on(&view.key) {
        return Some(WaitingOn::Decision);
    }
    match view.status {
        NodeStatus::Planned => {
            if view.blocked.is_some() {
                return Some(WaitingOn::Blocked);
            }
            // A start gate reached waits on the operator before the node can
            // start, whether or not its question holds the decision yet.
            if view
                .gate
                .as_ref()
                .is_some_and(|gate| gate.state == super::mission_gates::GateState::Open)
            {
                return Some(WaitingOn::Decision);
            }
            let keys: Vec<crate::missions::Dependency> = view
                .depends_on
                .iter()
                .filter(|key| mission.dependency_met(key, lines).is_none())
                .cloned()
                .collect();
            Some(if keys.is_empty() {
                WaitingOn::Start
            } else {
                WaitingOn::Nodes { keys }
            })
        }
        NodeStatus::Working => {
            // A waiting node has no worker and no lines: while its wait is
            // open it waits on its target; one that failed is raised
            // above, and a raise handled leaves it the Conductor's.
            if view.kind == NodeKind::Wait
                && view.wait_outcome.is_none()
                && let Some(target) = &view.wait_target
            {
                return Some(WaitingOn::Target {
                    target: target.clone(),
                });
            }
            if view
                .criteria
                .iter()
                .any(|line| line.state == CriterionState::Fail)
            {
                return Some(WaitingOn::Worker);
            }
            // A gate reached waits on the operator while the CI and the
            // checkers may still run beside it, whether or not its question
            // holds the decision yet.
            if view
                .gate
                .as_ref()
                .is_some_and(|gate| gate.state == super::mission_gates::GateState::Open)
            {
                return Some(WaitingOn::Decision);
            }
            // An unreached gate waits after every other line, on the operator.
            let open = view
                .criteria
                .iter()
                .filter(|line| line.kind != CriterionKind::Human)
                .find(|line| !matches!(line.state, CriterionState::Pass | CriterionState::Skipped))
                .or_else(|| {
                    view.criteria.iter().find(|line| {
                        line.kind == CriterionKind::Human && line.state != CriterionState::Pass
                    })
                });
            Some(match open.map(|line| line.kind) {
                Some(CriterionKind::Human) => WaitingOn::Decision,
                Some(CriterionKind::Review) => WaitingOn::Review,
                Some(CriterionKind::Verify) => WaitingOn::Verify,
                // A CI line open for want of a read waits on no run.
                Some(CriterionKind::Ci) if view.pr_state.is_some() => WaitingOn::Ci,
                Some(CriterionKind::Ci) => WaitingOn::Conductor,
                Some(CriterionKind::Own | CriterionKind::Check | CriterionKind::Defect) => {
                    WaitingOn::Worker
                }
                // A node stacked on another, or on a line of one of another
                // repository's, waits on that one's merge first (PRD
                // mission-multi-repo D-8).
                None if view.pr_state.is_some_and(|state| state != PrState::Merged) => {
                    match mission
                        .node(&view.key)
                        .and_then(|node| super::mission_landing::merges_after_below(mission, node))
                    {
                        Some(below) => WaitingOn::Below {
                            node: below.key.clone(),
                        },
                        None => WaitingOn::Merge,
                    }
                }
                None => WaitingOn::Conductor,
            })
        }
        NodeStatus::Done if matches!(view.landing, Some(NodeLanding::Left { .. })) => {
            Some(WaitingOn::Merge)
        }
        NodeStatus::Done | NodeStatus::Dropped => None,
    }
}

/// Letters `hide mission show <node>` lists of the node's worker, and
/// apart from them, of its checkers to its Conductor: each list keeps its
/// own five, so a busy worker never pushes its reviews off (#668).
const NODE_LETTER_LIMIT: usize = 5;
/// Characters of a letter's first line it keeps.
const NODE_LETTER_LINE: usize = 160;

/// One letter of a node's worker or checker, as `hide mission show <node>`
/// lists it: its id, which `hide letter show` reads, who wrote to whom,
/// its kind, and its first line.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct NodeLetter {
    pub id: String,
    pub at_unix_ms: u64,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub line: String,
}

/// The newest `NODE_LETTER_LIMIT` letters of `ledger` that `pick` takes,
/// newest first, each with its first line cut to `NODE_LETTER_LINE`.
fn newest_letters(
    ledger: &crate::delivery::ledger::Ledger,
    pick: impl Fn(&crate::delivery::ledger::Letter) -> bool,
) -> Vec<NodeLetter> {
    let mut letters: Vec<&crate::delivery::ledger::Letter> = ledger
        .letters
        .iter()
        .filter(|letter| pick(letter))
        .collect();
    letters.sort_by_key(|letter| std::cmp::Reverse(letter.created_at_unix_ms));
    letters
        .into_iter()
        .take(NODE_LETTER_LIMIT)
        .map(|letter| NodeLetter {
            id: letter.id.clone(),
            at_unix_ms: letter.created_at_unix_ms,
            from: letter.sender.name.clone(),
            to: letter.recipient.name.clone(),
            kind: letter.kind.clone(),
            line: letter
                .body
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(NODE_LETTER_LINE)
                .collect(),
        })
        .collect()
}

/// One of a node's pull requests as its card draws it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNodePr"))]
pub struct NodePrView {
    pub number: u32,
    /// The key of the repository it is in (`MissionView::repos`): two
    /// repositories of a mission may each hold a `#12` (D-7).
    pub repo: String,
    pub state: Option<PrState>,
    pub url: Option<String>,
    /// As its host's unit names it, as `NodeView::pr_reference` is made;
    /// absent while the project's repository is not read.
    pub reference: Option<crate::code_host::ChangeRequestRef>,
    /// The branch it merges into, as GitHub last answered (PRD
    /// mission-destination D-14): the destination, the lower pull
    /// request's branch of a stack, or another base. Absent while GitHub
    /// has not answered for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

/// One repository of a mission (`Mission::repositories`) as every screen
/// reads it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionRepo"))]
pub struct MissionRepoView {
    pub key: String,
    /// Its folder's name as it is written (`Web App`), which a screen
    /// shows: the key is Hide's own spelling of it.
    pub label: String,
    /// Its main worktree, or a plain home folder, on the mission's machine.
    pub root: String,
    /// A Git repository; false for a home that is a plain folder.
    pub git: bool,
    /// The branch its results go to: the one it records, else its default
    /// branch as Hide last read it; absent while neither is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// The catalog project of its root, where its pull request cards open;
    /// absent for a repository no project row holds (D-3).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace_id: Option<String>,
    /// A node of the mission works in it.
    pub worked: bool,
}

/// One repository a node works in (`NodeView::repos`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNodeRepo"))]
pub struct NodeRepoView {
    pub key: String,
    /// The branch its work there goes to, as `MissionRepoView::destination`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// Where its work there stands in that branch (`NodeView::landing`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub landing: Option<NodeLanding>,
    /// The node it stacks on there (`NodeView::stack`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stack: Option<NodeStack>,
}

/// Where an outside node's work goes (`NodeView::outside`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionOutside"))]
pub struct OutsideView {
    /// An outside pull request's base as GitHub last answered, or the
    /// project's default branch an outside branch is judged against
    /// (`Runtime::project_default_branch`); absent while neither is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// An outside pull request's state as GitHub last answered; absent for
    /// a branch and before GitHub answered.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<PrState>,
    /// An outside pull request as its host's unit names it (`!12` on
    /// gitlab.com), as `NodeView::pr_reference` is made; absent for a
    /// branch, while the project's repository is not read, and from a core
    /// before it, which a screen reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<crate::code_host::ChangeRequestRef>,
}

/// The mission's safety net as its card draws it (`MissionView::safety_net`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionSafetyNet"))]
pub struct SafetyNetView {
    /// A Conductor holds the mission: the card leads to its terminal;
    /// without one it offers 지휘 다시 열기.
    pub conductor_present: bool,
    /// What the card counts its minutes from: the oldest held raise, or the
    /// Conductor's arrival when that is later.
    pub since_unix_ms: u64,
    /// The held nodes, oldest raise first.
    pub nodes: Vec<HeldNodeView>,
    /// Why the Conductor has not got Hide's notice about a held node, when
    /// the doorbell holds that notice for something the operator lifts
    /// (`Runtime::conductor_notice`): the card then says the Conductor
    /// has not heard, not that it has not settled. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice_held: Option<crate::delivery::held::HeldFor>,
    /// The Conductor's parent Hide told first in this episode, which did not
    /// settle it either (mission-144 D5): the card's lower line names it.
    /// Absent when no parent was told, and from a core before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_told: Option<super::mission_net::ParentToldView>,
    /// The choices on the card as a whole, sent as the `mission_attention`
    /// event with no node and `since_unix_ms` set to this card's
    /// (`hand_back` while a Conductor holds the mission). Empty from a core
    /// before it, which a screen reads as no choice but the terminal.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<crate::missions::OperatorAction>,
}

/// One node the safety net holds: what its unresolved cell is (its raise's
/// reason, or the standing cell's typed fact) and since when it stands.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionHeldNode"))]
pub struct HeldNodeView {
    pub key: String,
    pub title: String,
    pub reason: crate::mission_health::HeldReason,
    pub pr: Option<u32>,
    /// `pr` as its host's unit names it, as `NodeView::pr_reference` is
    /// made; absent with none, while the project's repository is not read
    /// and from a core before it, which a screen reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<crate::code_host::ChangeRequestRef>,
    pub since_unix_ms: u64,
    /// The choices on this node's row (`resume`, `drop`), each sent as the
    /// `mission_attention` event with this node and `since_unix_ms` set to
    /// this row's. Empty from a core before it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<crate::missions::OperatorAction>,
}

/// A line the Conductor skipped on its own (no decision of the
/// operator's): the node, the line, why, who and when.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionSkip"))]
pub struct SkippedAloneView {
    pub node: String,
    pub title: String,
    pub line: String,
    pub kind: CriterionKind,
    /// The line's own words, for a line the plan wrote (`own`, `defect`);
    /// a check, a CI, a review or a verification is named by its kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub reason: String,
    /// The node of the mission that carries what a review or verification
    /// left at its round limit (`Skip::follow_up`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up: Option<String>,
    pub by: String,
    pub at_unix_ms: u64,
}

/// The lines of `mission` its Conductor skipped with no decision of the
/// operator's, oldest first.
pub(crate) fn skipped_alone(mission: &Mission) -> Vec<SkippedAloneView> {
    let mut out: Vec<SkippedAloneView> = mission
        .nodes()
        .flat_map(|node| {
            node.state.criteria.iter().filter_map(move |line| {
                let skip = line.skip.as_ref().filter(|skip| skip.decision.is_none())?;
                let by = line
                    .by
                    .as_ref()
                    .filter(|by| by.role == crate::mission_criteria::Role::Conductor)?;
                (line.state == CriterionState::Skipped).then(|| SkippedAloneView {
                    node: node.state.key.clone(),
                    title: node.title().to_owned(),
                    line: line.key.clone(),
                    kind: line.kind,
                    text: line.text.clone(),
                    reason: skip.reason.clone(),
                    follow_up: skip.follow_up.clone(),
                    by: by.name.clone(),
                    at_unix_ms: by.at_unix_ms,
                })
            })
        })
        .collect();
    out.sort_by_key(|skip| skip.at_unix_ms);
    out
}

/// The `!` a node's card carries and the line its hover says.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionAttention"))]
pub struct AttentionView {
    pub reason: crate::missions::AttentionReason,
    pub pr: Option<u32>,
    /// The key of the repository `pr` is in, with `pr` (D-7).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// `pr` as its host's unit names it, as `NodeView::pr_reference` is
    /// made, so an unplanned change request no node holds reads `!12` on
    /// gitlab.com; absent with none, while the project's repository is not
    /// read and from a core before it, which a screen reads as `#n`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<crate::code_host::ChangeRequestRef>,
    /// The operator only for a reason only they settle
    /// (`AttentionReason::operator_first`); every other raise is the
    /// Conductor's, and the safety net is the mission's.
    pub to: AttentionTo,
    /// When it was raised, which names it in the operator's answer.
    pub since_unix_ms: u64,
    /// The operator's choices for it, in order (`AttentionReason::choices`).
    pub choices: Vec<crate::missions::OperatorAction>,
    /// For a refused close, how many finished nodes have a line empty now,
    /// read from the book the way the close reads it, so the row can say
    /// how much is missing; 0 for every other reason.
    pub unmet_nodes: u32,
}

/// The paths of the repositories a plan names, to be read on the mission's
/// machine off the runtime's lock (`Runtime::plan_repository_asks`).
pub(crate) struct PlanRepositoryAsk {
    node: std::sync::Arc<dyn crate::node_access::NodeLink>,
    paths: Vec<String>,
}

/// The folders on devices a mission's spawns ask to read
/// (`Runtime::mission_folder_reads`); past it the oldest asked goes.
const MISSION_FOLDER_READ_LIMIT: usize = 64;

/// A spawn and its later bind need the clone's identity even after another
/// project takes its host read slot. Only an unlisted clone supplies a name.
pub(super) struct SpawnFolder {
    pub device: String,
    pub root: String,
    pub origin: Option<String>,
    pub read: FolderRead,
}

const NO_DEVICE_REPOSITORY_NAME: &str =
    "no named repository link and no origin that identifies a repository on a supported code host";

/// What Hide read of a device folder's repository
/// (`Runtime::mission_folder_read`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum FolderRead {
    /// The id its code host gives it, which a rename keeps.
    Id(String),
    /// Its read failed: what to fix, in words the Conductor acts on.
    Failed(String),
    /// No read has answered yet.
    Unread,
}

impl FolderRead {
    pub(super) fn of(project: &crate::model::GithubProjectSnapshot) -> Self {
        if let Some(id) = project.repository_id() {
            return FolderRead::Id(id.to_owned());
        }
        match project.status.failure_category {
            Some(category) => FolderRead::Failed(
                crate::code_host::unread_action(project.status.unit(), category).unwrap_or_else(
                    || "Hide could not read its repository on its code host".to_owned(),
                ),
            ),
            None => FolderRead::Unread,
        }
    }
}

/// What a command read off the runtime's lock before it runs under it.
#[derive(Default)]
pub(crate) struct CommandReads {
    /// The paths a plan names (`PlanRepositoryAsk`).
    pub repositories: crate::mission_repos::RepoReads,
    /// The work a worker's record is for (`mission_work::WorkAsk`); none
    /// when nothing was asked.
    pub work: Option<super::mission_work::RecordedWork>,
}

/// How long a plan waits for its machine to read the paths it names.
const PLAN_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

impl PlanRepositoryAsk {
    /// What the machine says of each path (`mission_repos::read_of`); each
    /// is refused as unread when the machine does not answer.
    pub(crate) fn read(self) -> crate::mission_repos::RepoReads {
        let ask = |paths: Vec<String>| {
            let count = paths.len();
            let answer = crate::node_access::call_as::<hide_node_link::catalog::PathFacts>(
                self.node.as_ref(),
                hide_node_link::protocol::Call::PathFacts { paths },
                PLAN_READ_TIMEOUT,
            );
            if let Err(error) = &answer {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.plan_repos_unread",
                    "paths": count, "cause": error.to_string(),
                }));
            }
            answer.ok()
        };
        let answer = ask(self.paths.clone());
        let fact = |path: &str| answer.as_ref().and_then(|facts| facts.paths.get(path));
        // A path in a linked worktree names its repository, whose branch is
        // the one its main worktree has out (PRD mission-multi-repo D-6):
        // that folder is asked too when the plan did not name it.
        let linked = |path: &str| {
            fact(path)
                .and_then(|fact| fact.repository.as_ref())
                .filter(|place| place.root != place.main_root)
        };
        let mains: Vec<String> = self
            .paths
            .iter()
            .filter_map(|path| linked(path))
            .map(|place| place.main_root.clone())
            .filter(|main| fact(main).is_none())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let more = (!mains.is_empty()).then(|| ask(mains)).flatten();
        let main_branch = |main: &str| {
            fact(main)
                .or_else(|| more.as_ref().and_then(|facts| facts.paths.get(main)))
                .and_then(|fact| fact.repository.as_ref())
                .and_then(|place| place.branch.clone())
        };
        self.paths
            .iter()
            .map(|path| {
                let mut read = crate::mission_repos::read_of(fact(path));
                if let crate::mission_repos::RepoRead::Repository {
                    root,
                    branch,
                    remotes,
                } = &mut read
                {
                    if linked(path).is_some() {
                        *branch = main_branch(root);
                    }
                    *remotes = answer
                        .as_ref()
                        .and_then(|facts| facts.remote_addresses.get(root.as_str()))
                        .cloned()
                        .unwrap_or_default();
                }
                (path.clone(), read)
            })
            .collect()
    }
}

/// A spawn admitted as one of a mission's workers: its cap is checked in
/// the ledger, with the workers it already has.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct MissionAdmission {
    pub mission: String,
    pub cap: u8,
    /// The destination of the repository the spawn works in, where a new
    /// worktree of its starts (PRD mission-destination D-04): a node's
    /// worker's node's repository (PRD mission-multi-repo D-9), any other
    /// spawn's the home; none for a repository that records none, which
    /// starts from the branch its own folder has out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// On the mission's machine, the main worktree every node worker must
    /// match, or the home whose destination another spawn may inherit.
    /// The executor compares shared Git directories off the lock, so links
    /// and other worktrees match too (with-hide/hide#2634).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The spawn is a node's worker, which works in its node's repository
    /// only: one sent to another repository is refused
    /// (`mission_other_repository`) rather than started without the
    /// destination.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub node_worker: bool,
    /// Only an own-folder start needs the seat's folder check off the lock.
    #[serde(skip)]
    pub(crate) bot_folder: Option<crate::desk::bots::WorkFolder>,
    /// The id the code host gives the node's repository, for a node's
    /// worker on another machine: the spawn starts it only in a folder whose
    /// repository Hide read there with this id, and asks that read first for
    /// a folder no project there holds (PRD mission-multi-repo D-13, review
    /// S5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The registrations closed now, which Reopen closed holds and which
    /// hold no place under the cap (`closed_registrations.rs`).
    #[serde(default)]
    pub closed: Vec<String>,
}

/// A hand-over that waited for a carry leaves without being made: its
/// mission moved again or was taken (and that hand-over took the former
/// registration), or is no longer in the book (`why`).
fn log_dropped_handover(mission: &str, wait: &WaitingHandover, why: &str) {
    crate::diagnostic!(json!({
        "component": "missions", "kind": "mission.handover_dropped",
        "mission": mission, "pane": wait.pane, "agent_id": wait.former, "reason": why,
    }));
}

/// A hand-over waiting for a carry of `former` to `pane`, since
/// `since_unix_ms` (`hand_over`).
#[derive(Clone, Debug)]
pub(super) struct WaitingHandover {
    pub(super) former: String,
    pub(super) pane: String,
    pub(super) since_unix_ms: u64,
}

/// How long a hand-over waits for a carry before it hands over without it:
/// the hour a woken sleeper gets to bind (`WOKEN_BINDING_LIMIT_MS`), so a
/// carry that never confirms, such as a wake left unknown or a store move
/// the store keeps refusing, does not keep the workers from the pane.
pub(super) const HANDOVER_WAIT_LIMIT_MS: u64 = super::agent_sleep::WOKEN_BINDING_LIMIT_MS;

/// What the move of a mission to the pane its Conductor's conversation came
/// back in did with the former registration's children (`hand_over`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Handover {
    /// The pane holds the former registration itself, carried there.
    Carried,
    /// The pane's own registration took them.
    Adopted,
    /// The pane was registered, and its registration took them.
    Registered,
    /// A carry of the former registration to the pane is on its way.
    Waits,
    /// The pane could not be registered: its observation names no scope or
    /// the engine no session.
    Unregistered,
    /// There was nothing to hand: no former registration, and none of the
    /// pane's own to hand the mission's starts to.
    Nothing,
}

impl Handover {
    fn name(self) -> &'static str {
        match self {
            Self::Carried => "carried",
            Self::Adopted => "adopted",
            Self::Registered => "registered",
            Self::Waits => "waits",
            Self::Unregistered => "unregistered",
            Self::Nothing => "nothing",
        }
    }
}

#[derive(Default)]
pub(crate) struct MissionRuntime {
    pub(crate) book: MissionBook,
    pub(crate) store: Option<crate::mission_store::MissionStore>,
    /// Why the stored record was not used; commands are refused while it
    /// stands so the file is not replaced by an empty book.
    pub(crate) unreadable: Option<String>,
    /// Counts the book's changes; every change is saved, so the save counts
    /// it.
    pub(crate) book_edit: u64,
    /// Counts the GitHub answers and the pull request lists replaced since.
    pub(super) github_edit: u64,
    /// What the published missions were made from, so a snapshot read whose
    /// inputs did not move makes nothing (docs/PERFORMANCE_TESTING.md).
    views: ViewsMadeFrom,
    /// Each mission's events (PRD mission-plan-visibility D-22), saved by
    /// their own store; only the mission the page's detail shows sends them.
    pub(crate) events: HashMap<String, History>,
    pub(crate) event_store: Option<crate::mission_events::MissionEventStore>,
    /// Counts the events' changes, for the published section.
    pub(crate) events_edit: u64,
    /// The missions whose stored record owes their Conductor's origin a
    /// report (`Mission::origin_report`, `mission_report.rs`): read again
    /// from the book at a start, so at most one entry per mission of the
    /// book. Whether a thread sends some now, and when a report that could
    /// not be written yet is tried again.
    pub(crate) reports_owed: Vec<String>,
    pub(crate) reporting: bool,
    pub(crate) reports_again_unix_ms: u64,
    /// Whether the one worker that sends the safety net's owed letters to
    /// Conductors' parents runs now (`mission_net.rs`): at most one at a
    /// time for the whole core.
    pub(crate) net_sending: bool,
    /// The answers the doorbell tried and held, by mission: shown as
    /// waiting for the Conductor's turn (B28). Memory only; a restart shows
    /// an answer as sending until the next pass holds it again.
    pub(crate) answers_held: HashMap<String, AnswerHold>,
    /// The answers the operator pressed `지금 보내기` for, by mission and the
    /// question's key: the doorbell types them past the Conductor's work, the
    /// quiet period and a draft it reads empty. Memory only, and only the
    /// missions whose answer still waits are kept (`mission_answers_due`).
    pub(crate) answers_forced: HashMap<String, u64>,
    /// The answers whose `agent.prompt` the doorbell has asked and not yet
    /// heard back from, by mission: shown as sending. Memory only; the book
    /// already holds them as unconfirmed, so a stop in between never types
    /// one again.
    pub(crate) answers_typing: std::collections::HashSet<String>,
    /// The moves that found a wake, an archive resume, Reopen closed or a
    /// store move carrying the former Conductor's registration to the very
    /// pane the mission moved to, by mission, until the carry is no longer on
    /// its way or an hour has passed, and the workers are handed over
    /// (`settle_waiting_handovers`). Memory only, at most one entry per
    /// mission; a restart forgets it.
    pub(super) waiting_handovers: HashMap<String, WaitingHandover>,
    /// When each mission's Conductor was first seen missing while its
    /// answer waited; only those missions are kept.
    pub(crate) answer_absent_since: HashMap<String, u64>,
    /// The mission and events edit the published events were made from.
    pub(crate) events_made: (Option<String>, u64),
    /// The mission the page's mission screen shows in its detail
    /// (`mission_shown`, PRD mission-screen D-16): page navigation the core
    /// holds only to send that one mission's events, never saved (D-10).
    pub(crate) shown: Option<String>,
    /// The code host reads of every wait and waiting branch (PRD core-wait).
    pub(super) outside: super::mission_outside::Outside,
    /// When the wait clock next runs (`Runtime::tick_waits`). Memory only.
    pub(super) waits_next_tick_unix_ms: u64,
    /// The code hosts whose watch rests at its rate limit's floor, by key,
    /// with the unix second the rest ends, as its last answer said
    /// (`code_host::WatchAnswer::resting_until`): a wait reads no change
    /// request by number there before then (PRD core-wait D-13). Memory
    /// only, one entry per host.
    pub(super) hosts_resting: std::collections::BTreeMap<String, u64>,
    /// When a wait on free memory was last met on each machine, by device id
    /// (this machine's under its node id), which lets the next go a minute
    /// later at the earliest (operator decision D1, mission-151). Memory
    /// only, one entry per machine.
    pub(super) memory_released: HashMap<String, u64>,
    /// When this core started letting waits on free memory go (its first
    /// release pass, right after it starts), which stands for every
    /// machine's last release until it has one of its own: memory only, so a
    /// restart starts every machine's clock again and the first release
    /// after it comes at least a minute after the core started.
    pub(super) memory_released_floor: Option<u64>,
    /// The runs of every open wait on a command line, one state each:
    /// which is due, which is in flight, and its last result
    /// (`runtime/wait_runs.rs`, mission-151). Memory only.
    pub(crate) wait_runs: super::wait_runs::WaitRuns,
    /// The agents whose wait's sleep mark the sleep pass dropped for a
    /// reason that lasts (an agent that cannot sleep, another session in
    /// its pane), which the wait clock does not mark again until the agent
    /// makes another wait (PRD core-wait D-09). Memory only, at most one
    /// entry per agent with an open wait.
    pub(super) wait_marks_refused: std::collections::BTreeSet<String>,
    /// The nodes finished as the book last read, by mission and node, so a
    /// save tells a node that has just finished (PRD mission-worker-sleep
    /// D-17). Set from the book read at start, so a restart sleeps nothing
    /// for a finish it already saw.
    pub(super) finished: std::collections::HashSet<(String, String)>,
    /// The agents a finish asks to put to sleep, in the order they finished
    /// (D-19). Memory only: a restart leaves them to the hours rule.
    pub(super) sleep_marks: Vec<super::agent_sleep::missions::SleepMark>,
    /// What the last health evaluation read (PRD mission-node-simple D-08).
    pub(super) health_made: super::mission_health::HealthMadeFrom,
    /// Since when each stall standing now has stood, by mission, node and
    /// cause, as the minute decision first saw it (`stall_missions`). Memory
    /// only: a restart or an update starts every clock again, so nothing that
    /// rested before it is raised at once; an entry goes once its stall
    /// stops standing. A pull request nobody moves (`idle:<head>`) is counted
    /// beside its stall, so it holds at most two per node standing.
    pub(super) stall_clock: std::collections::HashMap<(String, String, String), u64>,
    /// Since when each node's worker has stood stopped
    /// (`mission_health::stopped_worker`) or gone
    /// (`mission_health::worker_gone`), by mission, node and worker, as a
    /// warning judgment first saw it (`Runtime::warn_missions`): the time
    /// a stop's warning and the map count from. A stop that turns into a
    /// worker gone keeps its time, since its key does not change. The row's own last change cannot
    /// say it: when a long turn's end lands it still holds the turn's start,
    /// and when a Conductor's letter ends the excuse a report gave it holds
    /// the time before the report, so the five minutes were already spent.
    /// Memory only: a restart starts every clock again; an entry goes once
    /// the rule lets go, so it holds at most one per node.
    pub(super) stop_clock: std::collections::HashMap<(String, String, String), u64>,
    /// Since when this daemon has seen each mission's Conductor present
    /// (`Runtime::note_conductors_seen`), which the safety net counts a
    /// Conductor's 20 minutes from when it came after the raise. Memory only,
    /// at most one entry per mission of the book: a restart, a take or a
    /// resume starts it again.
    pub(super) conductor_seen: std::collections::HashMap<String, u64>,
    /// Since when this daemon has seen each open mission's present Conductor
    /// rest (`Runtime::conductor_rests`, `note_conductors_resting`): the
    /// safety net counts its 20 minutes from then too, so a Conductor at work
    /// is never read as stuck. The row's own last change cannot say it, as
    /// for a worker's stop (`stop_clock`). Memory only, at most one entry per
    /// mission of the book: a restart, a take or a resume starts it again.
    pub(super) conductor_rest_seen: std::collections::HashMap<String, u64>,
    /// Hide's resumes of the workers a provider error stopped
    /// (`worker_resume`).
    pub(super) resumes: super::worker_resume::WorkerResumes,
    /// The merged worktrees a done node's evaluation retires (Settings ›
    /// Mission's cleanup switch).
    pub(super) cleanup: super::mission_cleanup::MissionCleanup,
    /// The pulls of the operator's checkout that closes owe
    /// (`mission_pull.rs`).
    pub(super) pulls: super::mission_pull::MissionPulls,
    /// The projects, by device and path, a worker's letter or a Conductor's
    /// node change asked to read again (D-09, B23), kept until that read is
    /// asked. Memory only: a restart reads every project anew.
    pub(super) reads_due: std::collections::BTreeSet<(String, String)>,
    /// Counts the writes to the pane launch records (`ui_state.pane_launches`),
    /// every one of which goes through `runtime/agent_choice.rs`.
    pub(super) launches_edit: u64,
    /// What the last launch proof read (`record_node_launches`), so an agent
    /// pass in which none of it moved reads nothing.
    launch_proof_made: Option<LaunchProofMade>,
    /// The phone's presses that asked a decision's View to open again, and
    /// what became of each (`mission_views.rs`).
    pub(super) reopens: super::mission_views::Reopens,
    /// The pictures wanted of node pages, and the names the links keep
    /// (`mission_stills.rs`).
    pub(super) stills: super::mission_stills::Stills,
}

/// The inputs of a launch proof: the ledger (held weakly, so it is never
/// kept alive by this and its address is never another ledger's), the
/// book's edit and the launch records' edit.
struct LaunchProofMade {
    ledger: std::sync::Weak<crate::delivery::ledger::Ledger>,
    book_edit: u64,
    launches_edit: u64,
}

#[derive(Default)]
struct ViewsMadeFrom {
    book_edit: u64,
    /// The plans' edit, since a node draws its worker's plan.
    plans_edit: u64,
    github_edit: u64,
    /// Held weakly, so the ledger it names is never kept alive by it and its
    /// address is never another ledger's.
    ledger: Option<std::sync::Weak<crate::delivery::ledger::Ledger>>,
    /// Per mission in book order: whether its Conductor is there, for an
    /// open one, and whether its device answers.
    present: Vec<bool>,
    stale: Vec<bool>,
    /// Per mission in book order: whether its Conductor's session cannot be
    /// read, which an answer waiting on it shows.
    unreadable: Vec<bool>,
    /// The earliest time a held letter or notice of a Conductor or a
    /// mission's safety net comes due.
    until: u64,
    /// The runtime's tick announced `until` passing (`tick_mission_views`):
    /// once per made view, so the tick repeats nothing until a snapshot
    /// read rebuilds it, and a made view stays expired until then.
    announced: bool,
    /// The missions' workers Hide holds asleep, which their cards read.
    sleeping: crate::coordination::RegistrationFacts,
    /// While a mission runs: a digest of every agent row's activity, which
    /// a node's `work` reads, and of the doorbell's holds, which its
    /// Conductor's held letters read; zero with none running.
    rows_and_holds: u64,
    /// Per mission in book order: while its open decision or a done node
    /// links Views, the View layouts' and the presses' change count, since
    /// their rows say which are open, closed or seen; zero with none linked
    /// (`mission_views_generation`).
    views_generation: Vec<u64>,
    /// Per mission in book order: its project's default branch as the
    /// catalog lists it, which a mission that records no destination and
    /// an outside branch are drawn with, and which moves without the book.
    defaults: Vec<Option<String>>,
    /// Per mission in book order: the external tool its Conductor works
    /// for, whose keeping a disconnect or a level moves without the book
    /// (B16).
    tools: Vec<Option<crate::model::ConnectionStarter>>,
    /// Per mission in book order: what its waiting nodes on free memory
    /// cannot read now, which a new reading moves without the book
    /// (`memory_unread_of_missions`, mission-151).
    memory_unread: Vec<Vec<Option<crate::waits::MemoryValue>>>,
    /// The count of changes of the waiting nodes' last runs, which an
    /// answer moves without the book (`wait_runs::WaitRuns`, mission-151).
    wait_runs_revision: u64,
    /// The start whose run holds the start line, which counts under its
    /// mission's cap as admission counts it (`coordination::running`); the
    /// line announces when it moves (`executor::StartLine`).
    running: Option<String>,
    made: bool,
}

fn seen_of(pull: &crate::model::PullRequestSnapshot) -> PrSeen {
    PrSeen {
        number: pull.number,
        head: pull.head_oid.clone(),
        merged: pull.badge == PullRequestBadge::Merged,
        changes_requested: pull.review == Some(ReviewDecision::ChangesRequested),
        closed: pull.badge == PullRequestBadge::Closed,
        ci_told: Vec::new(),
        ready_owed: None,
        idle_told: false,
    }
}

/// What an open `pull`'s CI ended as on its head, by the rule its ci line
/// reads too (`PullRequestSnapshot::ci_end`); none while anything on the
/// head still runs, while it has no checks, or while they cannot be read.
fn ci_of(pull: &crate::model::PullRequestSnapshot) -> Option<CiResult> {
    pull.head_oid.as_ref()?;
    if pull.badge.is_settled() {
        return None;
    }
    match pull.ci_end() {
        crate::model::CiEnd::Ended(result) => Some(result),
        _ => None,
    }
}

/// Keeps what `before` told (its CI results, the node's readiness and that
/// nobody moves it)
/// beside what `seen` holds while `seen` is of the same head.
fn keep_told(seen: &mut PrSeen, before: &PrSeen) {
    if seen.head != before.head {
        return;
    }
    if seen.ready_owed.is_none() {
        seen.ready_owed.clone_from(&before.ready_owed);
    }
    seen.idle_told |= before.idle_told;
    for result in &before.ci_told {
        if !seen.ci_told.contains(result) {
            seen.ci_told.push(*result);
        }
    }
}

/// The CI letter of `pull` ending as `result`: a failure names the checks
/// that failed, up to `CI_FAILED_NAMED`, and counts the rest.
fn ci_news(pull: &crate::model::PullRequestSnapshot, result: CiResult) -> CiNews {
    let mut names: Vec<String> = Vec::new();
    if result == CiResult::Failed {
        for name in pull
            .work
            .failed_checks
            .iter()
            .filter_map(|check| check.name.as_deref())
        {
            if !names.iter().any(|known| known == name) {
                names.push(name.to_owned());
            }
        }
    }
    let more = names.len().saturating_sub(CI_FAILED_NAMED);
    names.truncate(CI_FAILED_NAMED);
    CiNews {
        result,
        failed: names,
        more,
    }
}

/// Notes on `node`'s record of pull request `number` that its CI `result`
/// was told on the head it holds, once its letter is recorded.
fn tell_ci(mission: &mut Mission, node: &str, number: u32, result: CiResult) {
    let Some(seen) = mission
        .nodes
        .iter_mut()
        .find(|held| held.key == node)
        .and_then(|node| node.pr_seen.iter_mut().find(|seen| seen.number == number))
    else {
        return;
    };
    if !seen.ci_told.contains(&result) {
        seen.ci_told.push(result);
    }
}

/// Records what `project`'s list says of each of `mission`'s pull requests
/// it holds; whether anything moved.
fn refresh_seen(
    mission: &mut Mission,
    reads: &crate::mission_repos::RepoPulls<'_>,
    now: u64,
) -> bool {
    let mut moved = false;
    let plans = &mission.blueprint.nodes;
    for (at, node) in mission.nodes.iter_mut().enumerate() {
        let Some(project) = plans.get(at).and_then(|plan| reads.of_plan(plan)) else {
            continue;
        };
        for number in node.prs.clone() {
            let Some(pull) = project
                .pull_requests
                .iter()
                .find(|pull| pull.number == number)
            else {
                continue;
            };
            moved |= note_seen(node, seen_of(pull), now);
        }
    }
    moved
}

/// The letter one recorded wake sends, in GitHub's words: what every
/// mission test of this module reads.
#[cfg(test)]
pub(super) fn wake_body(mission: &Mission, wake: &PendingWake) -> String {
    wake_words(mission, wake, &|_| &crate::github::host::GITHUB)
}

/// The host whose words name the change requests of the node of a key
/// (`Runtime::node_unit`): each node's repository's.
pub(super) type UnitFor<'a> = dyn (Fn(&str) -> &'static dyn crate::code_host::CodeHost) + 'a;

/// Change request `number` of repository `repo` in its host's words, after
/// the repository's key once the mission works in more than one (PRD
/// mission-multi-repo D-18, review S3): `PR #12`, `be-a #12`, `lab !7`.
pub(super) fn pull_words(
    mission: &Mission,
    unit: &dyn crate::code_host::CodeHost,
    repo: &str,
    number: u32,
) -> String {
    if mission.names_repositories() {
        format!("{repo} {}", unit.number_label(number))
    } else {
        unit.change_request_name(number)
    }
}

/// The letter one recorded wake sends, naming each change request and its
/// create command as the host of the repository its node works in does
/// (`units`), by its repository too once the mission works in more than one.
pub(super) fn wake_words(mission: &Mission, wake: &PendingWake, units: &UnitFor<'_>) -> String {
    let unit = units(&wake.node);
    let node = mission.nodes().find(|node| node.key == wake.node);
    let repo = wake.repo.clone().unwrap_or_else(|| {
        node.map(|node| super::mission_landing::node_repo_key(mission, node))
            .unwrap_or_default()
    });
    let pr = wake.pr.map_or_else(
        || "The PR".to_owned(),
        |number| pull_words(mission, unit, &repo, number),
    );
    let met = || match node.and_then(|node| node.plan.wait_target.as_ref()) {
        Some(crate::waits::WaitTarget::Branch(branch)) => format!("Branch {branch} is in main"),
        Some(crate::waits::WaitTarget::Pr(number)) => {
            format!("{} is in main", pull_words(mission, unit, &repo, *number))
        }
        // A CI wait names its change request in its host's words by its
        // repository once the mission names them (review S3); a mission in
        // one repository reads as it did.
        Some(crate::waits::WaitTarget::Ci(number)) if mission.names_repositories() => format!(
            "The wait for {} CI is met",
            pull_words(mission, unit, &repo, *number)
        ),
        Some(target) => format!("The wait for {} is met", target.words()),
        None => format!("{pr} is in main"),
    };
    let news = |what: String, act: &str| {
        format!(
            "{what} (mission {} \"{}\", node {}).\nRead the mission with `hide mission show {}` and act on it: {act}.",
            mission.id,
            mission.title(),
            wake.node,
            mission.id
        )
    };
    // A wake about a node's review round or the plan rides `new_head`,
    // which a build before it words as news (`RoundWake`).
    if let Some(round) = wake.round {
        return round_body(mission, wake, node, round, units, &news);
    }
    let body = match wake.event {
        WakeEvent::Merged => news(format!("{pr} was merged"), PR_ACT),
        WakeEvent::ChangesRequested => {
            news(format!("{pr} received a review asking for changes"), PR_ACT)
        }
        WakeEvent::NewHead => news(format!("{pr} has a new commit"), PR_ACT),
        WakeEvent::Ci => {
            let commit = wake
                .head
                .as_deref()
                .map_or("-", |head| head.get(..7).unwrap_or(head));
            let (what, act) = match &wake.ci {
                Some(CiNews {
                    result: CiResult::Passed,
                    ..
                }) => (
                    format!("{pr}: CI passed on commit {commit}"),
                    "go on with what waited on it",
                ),
                Some(CiNews {
                    result: CiResult::Cancelled,
                    ..
                }) => (
                    format!("{pr}: CI was cancelled on commit {commit} and no run replaced it"),
                    "run it again, or find out why it was cancelled",
                ),
                Some(CiNews {
                    result: CiResult::Failed,
                    failed,
                    more,
                }) => {
                    let mut names = failed.join(", ");
                    if *more > 0 {
                        names.push_str(&format!(" and {more} more"));
                    }
                    let names = if names.is_empty() {
                        names
                    } else {
                        format!(": {names}")
                    };
                    (
                        format!("{pr}: CI failed on commit {commit}{names}"),
                        "see that its worker fixes it, or run it again when the failure is not the change's",
                    )
                }
                None => (format!("{pr}: CI ended on commit {commit}"), PR_ACT),
            };
            news(what, act)
        }
        WakeEvent::OutsideDone => news(met(), "start the nodes that waited on it"),
        WakeEvent::Resumed => format!(
            "You conduct mission {} \"{}\" again: your pane had closed, and the operator brought your conversation back.\nRead `hide mission show {}` and `hide inbox`, check each worker's state, and go on from there.",
            mission.id,
            mission.title(),
            mission.id
        ),
        WakeEvent::EndAsked => format!(
            "The operator asked from the map to end mission {} \"{}\".\nTreat it as the operator saying \"cancel\" and follow that item of `hide mission help`: ask about the open pull requests with `hide mission decide`, end the workers, then `hide mission close --as cancelled`.",
            mission.id,
            mission.title()
        ),
        WakeEvent::MaterialAsked => format!(
            "The operator asks for something to look at before answering your decision on mission {} \"{}\": {}\nMake one page that starts with three lines (what changed, the 2-3 things to check, what good looks like), then ask again with `hide mission decide ... --show <page>`: Hide opens the page as a View and lists it on the decision.",
            mission.id,
            mission.title(),
            mission.decision.as_deref().unwrap_or("-")
        ),
        WakeEvent::GatePassed => {
            let line = node.and_then(|node| crate::mission_criteria::gate(&node.state.criteria));
            format!(
                "The operator passed the gate on node {} of mission {} \"{}\" ({}): \"{}\".\nGo on with the node as its lines say, and start the nodes that waited on it.",
                wake.node,
                mission.id,
                mission.title(),
                line.and_then(|line| line.via)
                    .map_or("-", crate::mission_criteria::GateVia::as_str),
                line.and_then(|line| line.evidence.as_deref())
                    .unwrap_or("-"),
            )
        }
        WakeEvent::GateFix => {
            let (defect, words) = node
                .and_then(super::mission_gates::operator_defect)
                .unwrap_or(("-", "-"));
            match &wake.to {
                Some(_) => format!(
                    "The operator looked at your node {} of mission {} \"{}\" and asked for a fix: \"{words}\".\nIt is line {defect} of your node: fix it, record it with `hide mission record {} {defect} --pass --evidence <what shows it>`, and report to your Conductor as before.",
                    wake.node,
                    mission.id,
                    mission.title(),
                    wake.node
                ),
                None if node.is_some_and(|node| node.waits_to_start()) => format!(
                    "The operator answered the start gate on node {} of mission {} \"{}\" with a fix: \"{words}\".\nHide added it as line {defect}; the node has not started, so make the fix and record it with `hide mission record {} {defect} --pass --evidence <what shows it>`, and the start gate asks again.",
                    wake.node,
                    mission.id,
                    mission.title(),
                    wake.node
                ),
                None => format!(
                    "The operator answered the gate on node {} of mission {} \"{}\" with a fix: \"{words}\".\nHide added it as line {defect}, set the node to work and sent the words to its worker; the gate asks again once its lines are met. Read `hide mission show {} --mission {}`, and brief a worker if the node has none.",
                    wake.node,
                    mission.id,
                    mission.title(),
                    wake.node,
                    mission.id
                ),
            }
        }
        WakeEvent::LineMet => {
            let line = wake
                .line
                .as_ref()
                .map_or_else(|| "-".to_owned(), ToString::to_string);
            news(
                format!("Node {} can start: line {line} is met", wake.node),
                &start_words(mission, node, unit),
            )
        }
        WakeEvent::LineReopened => {
            let line = wake
                .line
                .as_ref()
                .map_or_else(|| "-".to_owned(), ToString::to_string);
            let running: Vec<&str> = mission
                .nodes()
                .filter(|other| {
                    other.started()
                        && !other.status.finished()
                        && wake
                            .line
                            .as_ref()
                            .is_some_and(|line| other.plan.depends_on.contains(line))
                })
                .map(|other| other.state.key.as_str())
                .collect();
            let running = if running.is_empty() {
                "none".to_owned()
            } else {
                running.join(", ")
            };
            news(
                format!(
                    "Line {line} opened again after the nodes waiting on it started ({running}); Hide did not stop them"
                ),
                "decide whether they go on, hold or wait for the line, and tell their workers what changed",
            )
        }
        WakeEvent::Attention => {
            // A node that could start but waits on the fix its start gate
            // asked for owes that fix, not a start (PRD node-presets D-14).
            let owed = node
                .and_then(super::mission_gates::start_fix_owed)
                .filter(|_| wake.reason == Some(crate::missions::AttentionReason::NotStarted));
            let apart = node
                .filter(|_| {
                    matches!(
                        wake.reason,
                        Some(
                            crate::missions::AttentionReason::WorkUnlinked
                                | crate::missions::AttentionReason::WorkUnread
                        )
                    )
                })
                .and_then(|node| apart_words(node, &pr));
            let (what, act) = match (owed, apart) {
                (Some(line), _) => fix_owed_words(line),
                (None, Some(words)) => words,
                (None, None) => {
                    attention_words(wake.reason, &pr, &start_words(mission, node, unit))
                }
            };
            news(
                format!("Node {} needs you to look: {what}", wake.node),
                &act,
            )
        }
        WakeEvent::Resolved => {
            let how = match wake.action {
                Some(crate::missions::OperatorAction::Done) => {
                    "marked it done past the lines left open"
                }
                Some(crate::missions::OperatorAction::Drop) => "dropped it from the mission",
                Some(crate::missions::OperatorAction::Attach) => "attached the pull request to it",
                Some(crate::missions::OperatorAction::Leave) => match wake.reason {
                    Some(crate::missions::AttentionReason::UnplannedPr) => {
                        "left the pull request outside the nodes"
                    }
                    _ => "left it to you: judge what it needs",
                },
                Some(crate::missions::OperatorAction::Resume) => "set it to work again",
                Some(crate::missions::OperatorAction::HandBack) => {
                    return handed_back_words(mission, wake);
                }
                None => "settled it",
            };
            format!(
                "The operator settled what waited on node {} of mission {} \"{}\": they {how}.\nRead `hide mission show {}` and go on from there.",
                wake.node,
                mission.id,
                mission.title(),
                mission.id
            )
        }
        WakeEvent::Closed => format!(
            "Hide closed mission {} \"{}\": every node is done or dropped ({}).\nRead `hide mission show {}`; `hide mission reopen` opens it again.",
            mission.id,
            mission.title(),
            match mission.status {
                MissionStatus::MergeWait => "waiting for the operator's merges",
                _ => "done",
            },
            mission.id
        ),
        WakeEvent::Reopened => format!(
            "The operator opened mission {} \"{}\" again from the map.\nRead `hide mission show {}` and `hide inbox`, and go on with what is left.",
            mission.id,
            mission.title(),
            mission.id
        ),
        WakeEvent::Fix => {
            let what = match wake.why {
                Some(crate::missions::FixReason::CiFailed) => "failed its CI",
                Some(crate::missions::FixReason::Conflict) => "conflicts with its base branch",
                Some(crate::missions::FixReason::ChangesRequested) => {
                    "received a review asking for changes"
                }
                None => "needs your work",
            };
            // A conflict stops the pull request's CI, so it is told to a
            // worker at work too (B11).
            let act = match wake.why {
                Some(crate::missions::FixReason::Conflict) => {
                    "Its CI does not run until the conflict is gone: merge the base branch into your branch (never rebase), push, and go on"
                }
                _ => "Fix it on your branch and push, then report to your Conductor as before",
            };
            format!(
                "{pr} {what} (mission {} \"{}\", node {}).\n{act}.",
                mission.id,
                mission.title(),
                wake.node
            )
        }
        WakeEvent::Warning if wake.warning == Some(WarningKind::ReviewFails) && node.is_some() => {
            limit_letter(mission, node.expect("checked above"))
        }
        WakeEvent::Warning => {
            let warning = node.and_then(|node| {
                node.state
                    .warnings
                    .iter()
                    .find(|warning| Some(warning.kind) == wake.warning)
            });
            let minutes = |warning: &crate::missions::NodeWarning| {
                warning.since_unix_ms.saturating_sub(warning.from_unix_ms) / 60_000
            };
            let read = format!(
                "Read it with `hide mission show {} --mission {}`",
                wake.node, mission.id
            );
            let (what, ask) = match (wake.warning, node, warning) {
                (Some(WarningKind::Stopped), _, Some(warning)) => {
                    use crate::missions::StopCause;
                    let why = match &warning.cause {
                        Some(StopCause::Limit { line }) if line.is_empty() => {
                            "on a usage limit".to_owned()
                        }
                        Some(StopCause::Limit { line }) => {
                            format!("on a usage limit: \"{line}\"")
                        }
                        Some(StopCause::Error { line }) => {
                            format!("on an API error: \"{line}\"")
                        }
                        None => "with no report and no error".to_owned(),
                    };
                    (
                        // Raised as its hold ended (`stall_missions`).
                        if warning.since_unix_ms == warning.from_unix_ms {
                            "has a worker Hide put to sleep, and the hold it waited on has ended"
                                .to_owned()
                        } else {
                            format!(
                                "has a worker that has stood stopped {} minutes {why}, and it waits on nothing",
                                minutes(warning)
                            )
                        },
                        match warning.cause {
                            Some(StopCause::Limit { .. }) => {
                                "send it on with a letter once the limit resets (`hide mission delay` until then), `hide agent switch` it to an account the operator agreed to, or give the node a fresh worker on another agent or model"
                            }
                            _ => {
                                "send it on with a letter saying what is left, or give the node a fresh worker"
                            }
                        }
                        .to_owned(),
                    )
                }
                _ => (
                    "shows signs its worker is stuck".to_owned(),
                    "judge whether its worker needs another approach or the node a fresh worker"
                        .to_owned(),
                ),
            };
            // Only a warning the worker's own move takes off is raised again
            // as a stall (`WarningKind::stalls`).
            let stood = match wake.warning {
                Some(kind) if kind.stalls() => format!(
                    "; if the warning still stands in {} minutes it is raised on the node for you to settle",
                    crate::mission_health::WARNING_THAT_STALLS_MS / 60_000
                ),
                _ => String::new(),
            };
            format!(
                "Node {} {what} (mission {} \"{}\").\n{read} and {ask}{stood}.",
                wake.node,
                mission.id,
                mission.title()
            )
        }
    };
    // A worker's one cell about its node keeps a round failure this fact
    // replaced unread, and `tell_worker` leaves this cell standing.
    match (&wake.to, node.map(|node| round_facts(mission, node))) {
        (Some(_), Some((line, true, _))) => format!("{body}\nIts review round: {line}."),
        _ => body,
    }
}

/// The Conductor's one letter about `node` stopped at its review round
/// limit (`NodeState::round_hold`, operator decision 2026-11-28): the
/// node and its choices, worded to fit one cell (`status_cells::CELL_BYTES`,
/// 700 bytes) with the longest node key, so it names the mission by its id
/// alone; the steps in full are `hide mission help review`, Verification strength.
fn limit_letter(mission: &Mission, node: Node<'_>) -> String {
    let limit = crate::mission_health::review_limit(mission);
    let held = node.review_line(limit);
    let line = held.map_or("review", |line| line.key.as_str());
    let rounds = held.map_or(limit, Criterion::budget_rounds);
    let (key, id) = (node.key.as_str(), mission.id.as_str());
    let choices = format!(
        "(1) only ordinary or minor findings left: its worker fixes just the serious ones here, the rest become a follow-up node, then `hide mission skip {key} {line} --follow-up <node>`; (2) a serious one back in the same area: a fresh worker on another model with a handover and a do-not-retry list"
    );
    // Rounds counted before the current worker's budget: the node already
    // had a fresh worker, maybe for this limit.
    let ask = match held.map_or(0, |line| line.budget_from) {
        0 => format!(
            "choose, without the operator: {choices}; (3) a fresh worker failing here too: `hide mission decide`"
        ),
        before => format!(
            "if its earlier worker ({before} rounds) was handed over here, ask the operator with `hide mission decide`; else choose: {choices}"
        ),
    };
    format!(
        "Node {key} of mission {id} hit its review round limit: {line} failed round {rounds} of {limit}; no checker wakes until you choose.\nRead `hide mission show {key} --mission {id}` and {ask}."
    )
}

/// What a not-started stall tells the Conductor when its node waits on the
/// fix its start gate asked for (PRD node-presets D-14): the fix it owes,
/// worded as `attention_words` words a stall.
fn fix_owed_words(line: &str) -> (String, String) {
    let minutes = crate::mission_health::SAFETY_NET_AFTER_MS / 60_000;
    (
        format!("its start gate waits on the fix the operator asked for, line {line}"),
        format!(
            "make the fix and record its line with `hide mission record`, and the start gate asks the operator again; the operator is shown it in {minutes} minutes"
        ),
    )
}

/// What a raise for lines recorded on other work tells the Conductor, each
/// line with its commit (`NodeState::apart`), worded as `attention_words`
/// words a raise; none once no line is, which that words.
fn apart_words(node: Node<'_>, pr: &str) -> Option<(String, String)> {
    let lines: Vec<String> = node
        .apart()
        .map(|work| match &work.commit {
            Some(commit) => format!("{} at {}", work.line, commit.get(..10).unwrap_or(commit)),
            None => format!("{} at a commit Hide could not read", work.line),
        })
        .collect();
    let merged = node
        .current_pr()
        .and_then(|number| node.seen(number))
        .is_none_or(|seen| seen.merged);
    (!lines.is_empty()).then(|| {
        (
            format!(
                "{pr} is {}, but its worker recorded lines on work in none of its pull requests: {}",
                if merged { "merged" } else { "ready" },
                lines.join(", ")
            ),
            format!(
                "attach the pull request that carries it with `hide mission node {key} --pr <n>`, and nothing is recorded again; if there is none, set the node done yourself with `--status done`; record or skip any line still open",
                key = node.key
            ),
        )
    })
}

/// What a raise tells the Conductor, and what it asks of it. A stall ends
/// its ask with when the operator is shown it: one left standing is held in
/// the mission's safety net (`mission_health::SAFETY_NET_AFTER_MS`).
/// `start` is how its worker starts (`start_words`), which a node that
/// could start is asked to do.
fn attention_words(
    reason: Option<crate::missions::AttentionReason>,
    pr: &str,
    start: &str,
) -> (String, String) {
    use crate::missions::AttentionReason as Reason;
    let raise = |what: String, act: &str| (what, act.to_owned());
    let stall = |what: String, act: &str| {
        let minutes = crate::mission_health::SAFETY_NET_AFTER_MS / 60_000;
        (
            what,
            format!("{act}; the operator is shown it in {minutes} minutes"),
        )
    };
    match reason {
        Some(Reason::MergedUnproven) => raise(
            format!("{pr} is merged but a finish line is missing or failed"),
            "record the lines with `hide mission record`, skip one with its reason, or set the node",
        ),
        Some(Reason::WorkerEnded) => raise(
            "its worker ended with work left".to_owned(),
            "start a worker again, set the node, or drop it",
        ),
        Some(Reason::PrClosed) => raise(
            format!("{pr} was closed without a merge"),
            "replan the node or the nodes it blocks, or ask the operator",
        ),
        Some(Reason::UnplannedPr) => raise(
            format!("its worker opened {pr}, which no node holds"),
            "attach it with `hide mission node --pr`, or leave it outside and set the node done yourself when its own work is: Hide does not finish the node past it",
        ),
        Some(Reason::WakeRefused) => raise(
            format!("Hide could not wake its sleeping worker about {pr}"),
            "wake or start the worker yourself",
        ),
        Some(Reason::CloseRefused) => raise(
            "Hide could not close the mission with every node finished".to_owned(),
            "check the node's lines and close the mission",
        ),
        Some(Reason::HumanGate) => raise(
            "its gate waits on the operator".to_owned(),
            "nothing: the operator answers on the decision card",
        ),
        Some(Reason::NotStarted) => stall(
            "it could start and was not started".to_owned(),
            &format!(
                "{start}; or, to hold it, hold the node with `hide mission node <key> --hold <why> --for <30m|2h>`, wait on it with a waiting (`wait`) node, or hold the mission with `hide mission delay --line <why> --for <30m|2h>`"
            ),
        ),
        Some(Reason::WaitStood) => stall(
            format!("{pr} has waited over an hour on CI, a review or the merge"),
            "find what it waits on and move it, or merge it; a merge you put off on purpose is held with `hide mission node <key> --hold <why> --for <30m|2h>`",
        ),
        Some(Reason::WarningStood) => stall(
            "a warning you were told about its worker still stands, with no move from the worker"
                .to_owned(),
            "send its worker on with a letter saying what is left, or give the node a fresh worker; when what is left is the operator's to decide, ask with `hide mission decide --node`",
        ),
        Some(Reason::CiFailed) => raise(
            format!("the CI of {pr} it waits on failed"),
            "read the failed checks on the node's line, then replan the node or the nodes it blocks, or ask the operator",
        ),
        Some(Reason::MissionCancelled) => raise(
            "the mission it waits on was cancelled".to_owned(),
            "replan the node or the nodes it blocks, or ask the operator",
        ),
        Some(Reason::NodeDropped) => raise(
            "the node it waits on was dropped from its plan".to_owned(),
            "replan the node or the nodes it blocks, or ask the operator",
        ),
        Some(Reason::WaitExpired) => raise(
            "its wait passed its deadline".to_owned(),
            "replan the node with a later \"for\", wait on something else, drop it, or ask the operator",
        ),
        Some(Reason::WorkUnlinked | Reason::WorkUnread) => raise(
            "its lines were recorded on work Hide did not find in its pull requests".to_owned(),
            "attach the pull request that carries it with `hide mission node --pr`, or set the node done yourself",
        ),
        Some(Reason::ConductorFailed) | None => raise(
            "the operator is asked to look".to_owned(),
            "nothing unless the operator asks",
        ),
    }
}

/// Keeps `seen` as what GitHub last said of its pull request, read at
/// `now`, with the CI results already told on its head; whether it moved.
/// A head Hide had not read of it is the node's last push
/// (with-hide/hide-private#552), and so is the first head read for a node a
/// book from before push times kept.
pub(super) fn note_seen(node: &mut NodeState, mut seen: PrSeen, now: u64) -> bool {
    let unread = node.pushed_at_unix_ms.is_none();
    let held = node
        .pr_seen
        .iter_mut()
        .find(|held| held.number == seen.number);
    let pushed =
        seen.head.is_some() && (unread || held.as_ref().is_none_or(|held| held.head != seen.head));
    if pushed {
        node.pushed_at_unix_ms = Some(now);
    }
    match held {
        Some(held) => {
            keep_told(&mut seen, held);
            if *held == seen {
                return pushed;
            }
            *held = seen;
            true
        }
        None => {
            node.pr_seen.push(seen);
            true
        }
    }
}

/// How to start `node`: on its own from the destination, or stacked on the
/// node below it while that one's work has not reached main (`node_stack`),
/// its branch cut from that node's branch and its pull request based on it.
fn start_words(
    mission: &Mission,
    node: Option<Node<'_>>,
    unit: &dyn crate::code_host::CodeHost,
) -> String {
    let Some(stack) = node.and_then(|node| node_stack(mission, node)) else {
        return "start its worker".to_owned();
    };
    let branch = stack.branch.as_deref().unwrap_or("<its branch>");
    format!(
        "start its worker stacked on node {}: cut its branch from {branch} and open its pull request with `{}`; it merges after node {}'s pull request, and Hide names the stack in `hide mission show {}`",
        stack.on,
        unit.create_command(branch),
        stack.on,
        node.map_or("-", |node| node.state.key.as_str()),
    )
}

/// The cell of a wake about a node's review round or its place in the
/// plan (PRD mission-speed-2), each ending with the line its receiver acts
/// on at that moment (D-06).
fn round_body(
    mission: &Mission,
    wake: &PendingWake,
    node: Option<Node<'_>>,
    round: RoundWake,
    units: &UnitFor<'_>,
    news: &dyn Fn(String, &str) -> String,
) -> String {
    let short = |commit: &str| commit.get(..7).unwrap_or(commit).to_owned();
    let place = format!(
        "Node {} of mission {} \"{}\"",
        wake.node,
        mission.id,
        mission.title()
    );
    let show = format!("`hide mission show {} --mission {}`", wake.node, mission.id);
    match (round, node) {
        (RoundWake::CheckAsked, Some(node)) => {
            let agent = wake.to.as_deref().unwrap_or("-");
            let mine = |line: &&Criterion| {
                line.checkers
                    .iter()
                    .any(|checker| checker.agent_id.as_deref() == Some(agent))
            };
            let lines: Vec<&str> = node
                .checker_lines()
                .filter(mine)
                .map(|line| line.key.as_str())
                .collect();
            let lines = lines.join(" and ");
            let signal = wake.head.as_deref().map_or_else(
                || "its worker recorded every one of its lines passed".to_owned(),
                |head| format!("its worker recorded its check on commit {}", short(head)),
            );
            // The commit this checker last answered on, if it answered.
            let last = node
                .checker_lines()
                .flat_map(|line| &line.checkers)
                .filter(|checker| checker.agent_id.as_deref() == Some(agent))
                .filter(|checker| checker.at_unix_ms.is_some())
                .max_by_key(|checker| checker.at_unix_ms)
                .map(|checker| checker.commit.as_deref());
            let confirm = "When the worker asks you to confirm its plan for a serious finding, answer only OK or what to change.";
            // The record is the checker's report: its parent's watch ends
            // and it sleeps until the next round (`checker_reported`).
            let answer = "Record every finding, graded, in `--evidence`; your record is your answer, send your Conductor no letter about it.";
            match last {
                None => format!(
                    "{place} is ready for your {lines}: {signal}.\nRead it with {show}, check it and record your result with `hide mission record`.\nGive every finding in this one round, each graded serious, ordinary or minor (docs/CODE_REVIEW.md). {answer} {confirm}"
                ),
                Some(last) => format!(
                    "{place} is ready for your {lines} again: {}, and {signal}.\nRead only your earlier findings and what changed since then; raise a new finding only when it is serious. {answer} {confirm}",
                    last.map_or_else(
                        || "after your last answer".to_owned(),
                        |commit| format!("you last checked commit {}", short(commit))
                    )
                ),
            }
        }
        (RoundWake::CheckerNeeded, _) => {
            let (what, flag) = match wake.line.as_ref().and_then(|line| line.line.as_deref()) {
                Some("verify") => ("verification", "--verifier <agent-id>"),
                Some(_) => ("review", "--reviewer <agent-id>"),
                None => (
                    "review and verification",
                    "--reviewer <agent-id> --verifier <agent-id>",
                ),
            };
            news(
                format!(
                    "Node {} is ready for its {what}, and no live checker holds it",
                    wake.node
                ),
                &format!(
                    "start a checker for it and bind it with `hide mission node {} {flag}`, which takes an ended checker's place",
                    wake.node
                ),
            )
        }
        (RoundWake::Checked, Some(node)) => {
            let (line, failed, running) = round_facts(mission, node);
            let held = node
                .round_hold(crate::mission_health::review_limit(mission))
                .is_some();
            let act = match (failed, running) {
                // The round budget is spent (`Criterion::budget_spent`).
                (true, _) if held => {
                    "That was the last round the mission's strength allows: your next check wakes no checker until your Conductor chooses how the node goes on, so wait for its letter before you fix anything."
                }
                (true, true) => {
                    "Start fixing now; record your next check once both results are in (after 30 minutes without the other, go on)."
                }
                (true, false) => {
                    "Confirm your plan for each serious finding with the checker that raised it (go on with it if no answer comes in 10 minutes, or with the changes it asks for), and fix the rest at once. Look for the same kind of problem elsewhere and fix it together."
                }
                _ => "",
            };
            format!(
                "Your node {} of mission {} \"{}\": {line}.\nRead the findings in {show}. {act}",
                wake.node,
                mission.id,
                mission.title()
            )
        }
        (RoundWake::WholeNodeWait, _) => {
            let waits = mission.whole_node_waits(&wake.node);
            let suggest: Vec<String> = waits
                .iter()
                .map(|other| {
                    let line = mission
                        .node(other)
                        .and_then(|other| {
                            other
                                .state
                                .criteria
                                .iter()
                                .find(|line| line.kind == CriterionKind::Own)
                        })
                        .map_or("<line>", |line| line.key.as_str());
                    format!("`\"{other}:{line}\"`")
                })
                .collect();
            news(
                format!(
                    "Node {} waits for the whole of node {}",
                    wake.node,
                    waits.join(", ")
                ),
                &format!(
                    "if it needs only that node's contract, wait on one of its lines instead ({} in `depends_on`) and it starts as soon as that line passes",
                    suggest.join(", ")
                ),
            )
        }
        (RoundWake::Ready, Some(node)) => {
            // Each pull request in its own node's host's words, by its
            // repository once the mission works in more than one (S3).
            let name_of = |of: Node<'_>, number: Option<u32>| {
                let repo = super::mission_landing::node_repo_key(mission, of);
                number.map_or_else(
                    || "The PR".to_owned(),
                    |number| pull_words(mission, units(&of.key), &repo, number),
                )
            };
            let name = |number: Option<u32>| name_of(node, number);
            let commit = wake.head.as_deref().map_or_else(|| "-".to_owned(), short);
            // What a person still owes, and how the Conductor gets it.
            let (owes, gets): (Vec<&str>, Vec<&str>) = wake
                .owed
                .iter()
                .map(|owe| match owe {
                    Owed::Draft => ("it is still a draft", "take it out of draft"),
                    Owed::Approval => (
                        "its branch rule still asks for an approval",
                        "ask the operator for the approval",
                    ),
                })
                .unzip();
            let mut what = format!(
                "{} is ready on commit {commit}: every line is met and nothing fails on it",
                name(wake.pr)
            );
            if !owes.is_empty() {
                what = format!("{what}, but {}", owes.join(" and "));
            }
            // A stacked pull request merges after the one below it, and so
            // does one on a line of another repository's (D-8).
            let below = mission.merges_after(node).filter(|below| {
                below
                    .current_pr()
                    .and_then(|number| below.seen(number))
                    .is_none_or(|seen| !seen.merged)
            });
            let merge = match below {
                _ if mission.operator_merges(node) => {
                    let report = if mission.blueprint.scope == MissionScope::Pr {
                        ", and report once every node is ready"
                    } else {
                        ""
                    };
                    format!(
                        "it is the operator's to merge, so merge nothing: start what waits on it{report}"
                    )
                }
                Some(below) => format!(
                    "{} of node {} below it merges first, then merge this one",
                    name_of(below, below.current_pr()),
                    below.key
                ),
                None => "merge it".to_owned(),
            };
            let act = if gets.is_empty() {
                merge
            } else {
                format!("{}; then {merge}", gets.join(" and "))
            };
            news(what, &act)
        }
        (RoundWake::Idle, Some(node)) => {
            let repo = super::mission_landing::node_repo_key(mission, node);
            let name = wake.pr.map_or_else(
                || "The PR".to_owned(),
                |number| pull_words(mission, units(&node.key), &repo, number),
            );
            let commit = wake.head.as_deref().map_or_else(|| "-".to_owned(), short);
            let merge = if mission.operator_merges(node) {
                "take the step it still needs"
            } else {
                "merge it, or take the step it still needs"
            };
            news(
                format!(
                    "Nobody moves {name} on commit {commit}: its CI ended, Hide sees it in no merge queue, and its worker, its checkers and you have rested for {} minutes",
                    crate::mission_health::IDLE_THAT_TELLS_MS / 60_000
                ),
                &format!(
                    "{merge} (`hide mission show {key}` says which line is open); if it waits on purpose, say why and until when with `hide mission node {key} --hold <why> --for <30m|2h>`, or ask the operator with `hide mission decide`",
                    key = node.key
                ),
            )
        }
        _ => news(
            format!("Node {} moved", wake.node),
            "read what changed in it",
        ),
    }
}

/// What a node's worker reads of its round (D-09), from the lines the book
/// holds: `review FAIL · verify running · round 2 of 3 · conflicts with its
/// base`, whether a line failed in the round and whether one still runs. A
/// line's state counts once a checker bound to it answered since the
/// node's last check (`NodeState::check_signal`), on its commit when both
/// name one; before that it runs.
pub(super) fn round_facts(mission: &Mission, node: Node<'_>) -> (String, bool, bool) {
    let signal = node.check_signal();
    let in_round = |checker: &crate::mission_criteria::Checker| {
        signal
            .as_ref()
            .is_none_or(|signal| signal.answered_by(checker))
    };
    let (mut failed, mut running) = (false, false);
    let mut parts = Vec::new();
    for line in node.checker_lines() {
        let bound: Vec<_> = line
            .checkers
            .iter()
            .filter(|checker| checker.agent_id.is_some())
            .collect();
        let state = match line.state {
            CriterionState::Skipped => "skipped",
            _ if bound.is_empty() => "no checker",
            _ if !bound.iter().any(|checker| in_round(checker)) => "running",
            CriterionState::Fail => "FAIL",
            CriterionState::Pass => "PASS",
            CriterionState::Open => "running",
        };
        failed |= state == "FAIL";
        running |= state == "running";
        parts.push(format!("{} {state}", line.key));
    }
    let limit = crate::mission_health::review_limit(mission);
    if let Some(line) = node.review_line(limit) {
        parts.push(format!("round {} of {limit}", line.budget_rounds()));
    }
    if node
        .woken
        .iter()
        .any(|woken| woken.why == crate::missions::FixReason::Conflict)
    {
        parts.push(
            "conflicts with its base: merge the base branch into your branch (never rebase)"
                .to_owned(),
        );
    }
    (parts.join(" · "), failed, running)
}

/// The Conductor's news of the operator's hand-back from the safety net's
/// card (mission-144 D4): every node it held, the parent told first, and
/// that the operator is asked again 20 minutes after it rests with them
/// still held.
fn handed_back_words(mission: &Mission, wake: &PendingWake) -> String {
    let (nodes, parent) = wake.handed_back.as_ref().map_or_else(
        || (wake.node.clone(), None),
        |back| (back.nodes.join(", "), back.parent.as_deref()),
    );
    let first = match parent {
        Some(parent) => format!(" {parent} was told first and did not settle them."),
        None => String::new(),
    };
    format!(
        "The operator handed back to you what the safety net held on mission {} \"{}\": node {nodes}; every raise stands.{first}\nRead `hide mission show {}` and settle each; the operator is asked again if they still stand {} minutes after you rest.",
        mission.id,
        mission.title(),
        mission.id,
        crate::mission_health::SAFETY_NET_AFTER_MS / 60_000,
    )
}

/// What a Conductor woken about a pull request of its own does.
const PR_ACT: &str = "move a stacked PR above it onto the change, or answer the review";

/// Records one wake for `mission`'s Conductor and returns its letter's
/// intent; none when `PENDING_WAKE_LIMIT` letters already wait.
pub(super) fn record_wake(
    mission: &mut Mission,
    node: String,
    pr: Option<u32>,
    event: WakeEvent,
    head: Option<String>,
    key: Option<String>,
) -> Option<String> {
    record(mission, wake_about(node, pr, event, head, key))
}

/// Records one wake for `mission`'s Conductor about finish line `line`
/// (`line_met`, `line_reopened`), as `record_wake` does.
pub(super) fn record_line_wake(
    mission: &mut Mission,
    node: String,
    event: WakeEvent,
    line: crate::missions::Dependency,
) -> Option<String> {
    let mut wake = wake_about(node, None, event, None, None);
    wake.line = Some(line);
    record(mission, wake)
}

/// A wake for the Conductor about `event`, numbered when it is recorded.
pub(super) fn wake_about(
    node: String,
    pr: Option<u32>,
    event: WakeEvent,
    head: Option<String>,
    key: Option<String>,
) -> PendingWake {
    PendingWake {
        seq: 0,
        node,
        pr,
        repo: None,
        event,
        head,
        to: None,
        reason: None,
        why: None,
        action: None,
        warning: None,
        ci: None,
        line: None,
        key,
        since_unix_ms: None,
        notified: false,
        opened_seq: None,
        round: None,
        owed: Vec::new(),
        handed_back: None,
    }
}

/// Numbers `wake` as the mission's next and records it (`push_wake`); a
/// refused wake takes no number.
pub(super) fn record(mission: &mut Mission, mut wake: PendingWake) -> Option<String> {
    wake.seq = mission.wake_seq + 1;
    let intent = push_wake(mission, wake)?;
    mission.wake_seq += 1;
    Some(intent)
}

/// Records `wake` as its receiver's cell about its node and returns the
/// cell's key (`runtime::status_cells`, PRD letters-missions-simplify D-16,
/// D-24): a node keeps one standing fact and one piece of news per receiver,
/// so a new fact about the same node updates its cell rather than adding a
/// second one, and nothing is sent. A raise outranks every other standing
/// fact of its node, which waits behind it; a CI that passed or a merge
/// resolves the node's standing CI and review facts. With
/// `PENDING_WAKE_LIMIT` cells already standing for the Conductor a new
/// subject is refused and logged, and every cell keeps its place
/// (engineering #15). A worker's or checker's cells are one per node and
/// receiver, and a cell for an agent the node no longer holds goes first,
/// so a node keeps at most one per agent it holds and the newest. A wake with no key of its own gets one from what
/// it is about.
pub(super) fn push_wake(mission: &mut Mission, mut wake: PendingWake) -> Option<String> {
    if wake.key.is_none() {
        wake.key = Some(wake_key(&wake));
    }
    let intent = wake_intent(mission, &wake);
    let standing = wake.standing();
    if standing
        && wake.event != WakeEvent::Attention
        && mission.wakes.iter().any(|kept| {
            kept.same_cell(&wake) && kept.event == WakeEvent::Attention && kept.standing()
        })
    {
        // The node's raise already asks its Conductor to look at it.
        return Some(intent);
    }
    let resolves =
        matches!(wake.event, WakeEvent::Merged) || (wake.event == WakeEvent::Ci && !standing);
    let fresh = !mission.wakes.iter().any(|kept| kept.same_cell(&wake));
    if fresh && wake.to.is_none() {
        let cells = mission
            .wakes
            .iter()
            .filter(|kept| kept.to.is_none())
            .map(|kept| kept.node.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        if cells >= PENDING_WAKE_LIMIT {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.wake_refused_full",
                "mission": mission.id, "node": wake.node, "event": wake.event.as_str(),
                "round": wake.round.map(RoundWake::as_str),
                "cap": PENDING_WAKE_LIMIT,
            }));
            return None;
        }
    }
    // A worker's or checker's cells are one per node and receiver, so a
    // node holds at most one for its worker and one for each checker its
    // lines can bind (engineering #15).
    if wake.to.is_some() {
        // A cell for an agent the node no longer holds as its worker or a
        // checker is finished: it goes first.
        let held: Vec<String> = mission
            .node(&wake.node)
            .map(|node| {
                node.agent_id
                    .iter()
                    .map(String::as_str)
                    .chain(node.checker_agents())
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        mission.wakes.retain(|kept| {
            kept.node != wake.node
                || kept.to.as_ref().is_none_or(|to| {
                    Some(to) == wake.to.as_ref() || held.iter().any(|agent| agent == to)
                })
        });
    }
    // A standing fact that updates the node's standing cell keeps when the
    // cell began and whether the operator was told of it (D-23).
    if standing {
        let before = mission
            .wakes
            .iter()
            .find(|kept| kept.same_cell(&wake) && kept.standing());
        wake.since_unix_ms = wake
            .since_unix_ms
            .or_else(|| before.and_then(|kept| kept.since_unix_ms))
            .or_else(|| Some(super::unix_milliseconds()));
        wake.notified |= before.is_some_and(|kept| kept.notified);
    }
    // The cell's episode goes on while any fact of it stands; once every
    // one went, this fact begins the next (a recurrence rings again). The
    // operator's hand-back begins its own, so it rings a Conductor that was
    // rung for the raises it hands back (mission-144 D4), and so does news
    // that makes the next move the Conductor's, whatever it was shown about
    // the node before.
    let begins = wake.handed_back.is_some()
        || wake
            .round
            .is_some_and(RoundWake::hands_the_conductor_a_move);
    wake.opened_seq = mission
        .wakes
        .iter()
        .filter(|kept| kept.same_cell(&wake) && !begins)
        .map(|kept| kept.opened_seq.unwrap_or(kept.seq))
        .min()
        .or(Some(wake.seq));
    if resolves {
        resolve_ci(mission, &wake.node);
    }
    mission.wakes.retain(|kept| {
        if !kept.same_cell(&wake) {
            return true;
        }
        if kept.standing() { !standing } else { standing }
    });
    mission.wakes.push(wake);
    Some(intent)
}

/// `view` as the snapshot's missions section carries it: each line's and
/// each checker's evidence past `missions::LINE_LIMIT` bytes cut on a
/// character boundary and ended with "…", so the reader sees it was cut.
/// The section has no generation: it is compared on every read and cloned
/// whole under the lock when any mission moves, so it keeps the bound a
/// record's evidence had before a checker's record held every finding (up
/// to `delivery::BODY_LIMIT`). The whole text is `hide mission show`'s,
/// whose view (`Runtime::mission_view_for`) never passes here.
fn for_snapshot(mut view: MissionView) -> MissionView {
    let cut = |evidence: &mut Option<String>| {
        let Some(text) = evidence
            .as_mut()
            .filter(|text| text.len() > crate::missions::LINE_LIMIT)
        else {
            return;
        };
        let mut end = crate::missions::LINE_LIMIT - '…'.len_utf8();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('…');
    };
    for line in view.nodes.iter_mut().flat_map(|node| &mut node.criteria) {
        cut(&mut line.evidence);
        for checker in &mut line.checkers {
            cut(&mut checker.evidence);
        }
    }
    view
}

/// Takes the Conductor's standing CI and review cells of node `node` out
/// of `mission`'s record, as a merge or a CI that passed resolves them; a
/// pass does so with no news of its own (`Runtime::note_mission_pulls`).
fn resolve_ci(mission: &mut Mission, node: &str) {
    mission.wakes.retain(|kept| {
        kept.node != node
            || kept.to.is_some()
            || !kept.standing()
            || !matches!(kept.event, WakeEvent::Ci | WakeEvent::ChangesRequested)
    });
}

/// Takes every standing cell of node `node` that only its work answers (a
/// CI, a review, an outside pull request) out of `mission`'s record: the
/// Conductor started the node again or gave it to another worker, or the
/// node finished (B10). A raise and a warning go by their own facts
/// (`prune_attention_wakes`, `warn_missions`). Whether one went.
pub(super) fn clear_node_cells(mission: &mut Mission, node: &str) -> bool {
    let before = mission.wakes.len();
    mission.wakes.retain(|wake| {
        wake.node != node
            || wake.to.is_some()
            || !wake.standing()
            || matches!(wake.event, WakeEvent::Attention | WakeEvent::Warning)
    });
    mission.wakes.len() != before
}

/// The key of a wake from what it is about (B27): a pull request's news by
/// its head, an outside node's by its outcome, so the same fact read again
/// is the same letter. A wake no fact names, the operator's or a
/// Conductor's coming back, is its own by when it was made.
fn wake_key(wake: &PendingWake) -> String {
    let head = wake
        .head
        .as_deref()
        .map_or("-", |head| head.get(..12).unwrap_or(head));
    // A pull request of a repository the wake names is that repository's:
    // two repositories' #12 are two facts (review O1). A wake of a node's
    // first repository names none and keeps the key it had.
    let pr = wake.pr.map_or_else(
        || "-".to_owned(),
        |number| crate::missions::pr_key(wake.repo.as_deref(), number),
    );
    let fact = format!("{}:{}:{pr}:{head}", wake.event.as_str(), wake.node);
    match wake.event {
        // One result on one head is one letter, whichever read found it.
        WakeEvent::Ci => format!(
            "{fact}:{}",
            wake.ci.as_ref().map_or("-", |ci| ci.result.as_str())
        ),
        // Each line is its own letter, and each time it moves again.
        WakeEvent::LineMet | WakeEvent::LineReopened => format!(
            "{fact}:{}:{}",
            wake.line
                .as_ref()
                .map_or_else(|| "-".to_owned(), ToString::to_string),
            super::unix_milliseconds()
        ),
        WakeEvent::Merged
        | WakeEvent::ChangesRequested
        | WakeEvent::NewHead
        | WakeEvent::OutsideDone => fact,
        _ => format!(
            "{fact}:{}:{}",
            wake.action
                .map_or("-", crate::missions::OperatorAction::as_str),
            super::unix_milliseconds()
        ),
    }
}

/// The letter intent of one recorded wake to its recipient now: the
/// mission, the wake's key and the recipient. The same facts evaluated
/// again after a restart or a lost save make the same letter, which the
/// letters keep once (engineering #11); a Conductor that took the mission
/// over gets its own letter, since one intent reaches one recipient. A
/// wake recorded before keys names its `seq`; a key too long for an intent
/// is hashed.
pub(super) fn wake_intent(mission: &Mission, wake: &PendingWake) -> String {
    let conductor = &mission.conductor;
    let recipient = wake.to.as_deref().unwrap_or_else(|| {
        conductor
            .agent_id
            .as_deref()
            .unwrap_or(&conductor.actor.pane_id)
    });
    let Some(key) = wake.key.as_deref() else {
        return format!(
            "mission:{}:{}:{}:{}:{}:{}:{recipient}",
            mission.id,
            wake.node,
            wake.pr
                .map_or_else(|| "-".to_owned(), |number| number.to_string()),
            wake.event.as_str(),
            wake.head
                .as_deref()
                .map_or("-", |head| head.get(..12).unwrap_or(head)),
            wake.seq,
        );
    };
    let intent = format!("mission:{}:{key}:{recipient}", mission.id);
    if crate::delivery::valid_key(&intent) {
        return intent;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("mission:{}:{hash:016x}:{recipient}", mission.id)
}

/// A book from before a typed answer took its decision away still holds
/// the decision with that answer marked typed: it is settled now, as typing
/// it would settle it today (B29).
fn settle_typed_answers(book: &mut crate::missions::MissionBook) {
    let now = super::memory::now_ms();
    for mission in &mut book.missions {
        if mission
            .answer
            .as_ref()
            .is_some_and(|answer| answer.delivered)
        {
            super::mission_events::settle_answered(mission, now);
        }
    }
}

/// A book from before every close settled the refused close it passed
/// (with-hide/hide#2518) may hold one on a mission its Conductor closed,
/// where nothing could take it off: it is settled now, as that close
/// settles it today.
/// A delay a build from before `Mission::delay_until_unix_ms` kept has no
/// end: it is given one `DELAY_LIMIT_MINUTES` from `now`, when the book is
/// read, before any view, watch or warning reads the wait (`Mission::wait_of`),
/// so a delayed node is a waiting node from the first judgment (PRD
/// letters-missions-simplify B22). It is written with the mission's next save.
pub(super) fn settle_endless_delays(book: &mut crate::missions::MissionBook, now: u64) {
    let limit = u64::from(crate::missions::DELAY_LIMIT_MINUTES) * 60_000;
    for mission in &mut book.missions {
        if mission.delay.is_some() && mission.delay_until_unix_ms.is_none() {
            mission.delay_until_unix_ms = Some(now + limit);
        }
    }
}

fn settle_closed_refusals(book: &mut crate::missions::MissionBook) {
    for mission in &mut book.missions {
        if !matches!(
            mission.status,
            MissionStatus::Planning | MissionStatus::Running
        ) {
            super::mission_health::settle_refused_close(mission, "hide");
        }
    }
}

/// Why automatic binding must wait. Stable tags in the low three bits of
/// a repository notice revision (status_cells::reason_revision).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum WorkerRepoIssue {
    Ledger = 1,
    Registration = 2,
    Device = 3,
    Folder = 4,
    Full = 5,
}

impl WorkerRepoIssue {
    fn message(self) -> String {
        let reason = match self {
            Self::Ledger => "Hide cannot read the agent ledger yet",
            Self::Registration => "Hide cannot find the worker's registration",
            Self::Device => "the worker is on another device",
            Self::Folder => "Hide cannot find a Git repository for the worker's folder",
            Self::Full => {
                return format!(
                    "repo undecided: the mission has reached its limit of {} repositories including home. Remove an unused repository from the plan or use a separate mission",
                    crate::mission_repos::MISSION_REPO_LIMIT
                );
            }
        };
        format!(
            "repo undecided: {reason}. Name the repository in the node's \"repos\" in `hide mission plan`"
        )
    }
}

impl Runtime {
    pub(crate) fn install_mission_store(
        &mut self,
        store: crate::mission_store::MissionStore,
        restored: Restored,
    ) {
        match restored {
            Restored::Fresh => {}
            Restored::Read(mut book) | Restored::Moving(mut book) => {
                settle_typed_answers(&mut book);
                settle_closed_refusals(&mut book);
                // A raise whose letter an earlier build sent stands as a
                // cell again (`runtime::status_cells`).
                // A standing cell from before cells counts its time from now.
                let now = super::unix_milliseconds();
                settle_endless_delays(&mut book, now);
                super::waits::settle_wait_deadlines(&mut book, now);
                for mission in &mut book.missions {
                    super::mission_health::ensure_raise_cells(mission);
                    for wake in &mut mission.wakes {
                        if wake.standing() && wake.since_unix_ms.is_none() {
                            wake.since_unix_ms = Some(now);
                        }
                    }
                }
                // A close saved before its report's letter still owes it.
                self.missions.reports_owed = book
                    .missions
                    .iter()
                    .filter(|mission| {
                        mission.origin_report == Some(crate::missions::OriginReport::Owed)
                    })
                    .map(|mission| mission.id.clone())
                    .collect();
                self.missions.book = book;
            }
            Restored::Unreadable(reason) => {
                crate::diagnostic!(json!({
                    "component": "missions",
                    "kind": "missions.unreadable",
                    "path": store.path().to_string_lossy(),
                    "message": reason,
                }));
                self.missions.unreadable = Some(reason);
            }
        }
        self.missions.store = Some(store);
        self.missions.book_edit = self.missions.book_edit.wrapping_add(1);
        self.desk_mission_inputs_changed();
        self.missions.finished = super::agent_sleep::missions::finished_nodes(&self.missions.book);
        self.mark_waiting_agents();
        self.follow_successors();
    }

    /// Follows mission `id`'s outside nodes and waiting branches now, for a
    /// command that changed what is followed.
    pub(super) fn follow_mission_outside(&mut self, id: &str) -> bool {
        let Some(mission) = self.missions.book.get(id) else {
            return false;
        };
        let (device, project) = (mission.device_id.clone(), mission.project.clone());
        self.follow_outside_stored(&device, &project)
    }

    /// Closes a mission as its Conductor's `hide mission close` asks, or, as
    /// `cancelled`, as the operator's `미션 종료` does for a mission no
    /// Conductor holds; `by` names which for the log.
    pub(super) fn close_mission(
        &mut self,
        id: &str,
        end: MissionEnd,
        report: Option<String>,
        by: &str,
        now: u64,
    ) -> Result<bool, String> {
        self.close_mission_with(id, end, report, by, now, None, |_| Vec::new())
    }

    /// `close_mission`, with what the closer adds to the closed mission
    /// (`also`, which returns its events) in the same save, and the events
    /// keyed by `key` when an evaluation closes it (B27).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn close_mission_with(
        &mut self,
        id: &str,
        end: MissionEnd,
        report: Option<String>,
        by: &str,
        now: u64,
        key: Option<&str>,
        also: impl FnOnce(&mut Mission) -> Vec<crate::mission_events::MissionEvent>,
    ) -> Result<bool, String> {
        let current = self.missions.book.get(id).ok_or("mission_unknown")?;
        if current.status != MissionStatus::Cancelled {
            self.gate_close(current, end)?;
        }
        let owes = self.owes_origin_report(&current.conductor.actor);
        let target = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        let status = match (target.status, end) {
            (MissionStatus::Cancelled, _) => return Err("mission_cancelled".into()),
            (MissionStatus::Planning, MissionEnd::Done | MissionEnd::MergeWait) => {
                return Err("mission_not_started".into());
            }
            (_, MissionEnd::Done) => MissionStatus::Done,
            // A stack already merged has nothing to wait on (B41).
            (_, MissionEnd::MergeWait) if stack_settled(target) => MissionStatus::Done,
            (_, MissionEnd::MergeWait) => MissionStatus::MergeWait,
            (_, MissionEnd::Cancelled) => MissionStatus::Cancelled,
        };
        let before = target.clone();
        // A started mission's first close: a reopened one closing again, or a
        // waiting one closing as done, was counted when it first closed.
        let first_end = before.status == MissionStatus::Running && before.reopened_on.is_none();
        target.status = status;
        target.end_asked_at_unix_ms = None;
        if report.is_some() {
            target.report = report;
        }
        // Saved with the close itself (`mission_report.rs`).
        target.origin_report = owes.then_some(crate::missions::OriginReport::Owed);
        let ended = if status == MissionStatus::MergeWait {
            Vec::new()
        } else {
            super::mission_events::end_decision(target, now, self.node.as_str())
        };
        target.closed_at_unix_ms = Some(now);
        target.reopened_on = None;
        target.updated_at_unix_ms = now;
        // A closed mission holds no one.
        target.halt = None;
        if status == MissionStatus::Cancelled {
            // A cancelled mission wakes no one (D-51).
            target.wakes.clear();
            target.turn_answers.clear();
        }
        super::mission_health::settle_refused_close(target, by);
        let changed = *target != before;
        let mut events = super::mission_events::close_events(&before, target, now);
        events.extend(ended);
        events.extend(also(target));
        if let Some(key) = key {
            super::mission_health::key_events(key, &mut events);
        }
        if !target.status.open() {
            self.missions.answers_held.remove(id);
        }
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.closed",
            "mission": id, "end": status, "by": by,
        }));
        if first_end && let Some(sink) = &self.product_analytics {
            use crate::product_analytics::{Event, MissionOutcome};
            let outcome = match status {
                MissionStatus::MergeWait => MissionOutcome::MergeWait,
                MissionStatus::Cancelled => MissionOutcome::Cancelled,
                _ => MissionOutcome::Done,
            };
            sink.capture(Event::MissionEnded { outcome });
        }
        let place = (target.device_id.clone(), target.project.clone());
        let closes_work = matches!(
            before.status,
            MissionStatus::Planning | MissionStatus::Running
        );
        // The words a stop held in its agents' panes go now.
        self.show_input_queue();
        self.record_mission_events(id, events);
        // A thread that records the mission stands for it, so its end is
        // the thread's to read (mission-147).
        if closes_work {
            self.desk_note_mission_ended(id);
        }
        // A mission now waiting for its branches reads them at once.
        if status == MissionStatus::MergeWait {
            self.follow_outside_stored(&place.0, &place.1);
        }
        if matches!(status, MissionStatus::Done | MissionStatus::MergeWait) {
            self.owe_folder_pull(id);
        }
        self.owe_mission_report(id);
        Ok(changed)
    }

    /// Closes mission `id`, waiting for its merges, as done once its stack
    /// is in main and every done node's lines still hold (B10, B18, B41);
    /// whether it closed.
    pub(super) fn close_if_landed(&mut self, id: &str, now: u64) -> bool {
        let Some(mission) = self.missions.book.get(id) else {
            return false;
        };
        if mission.status != MissionStatus::MergeWait
            || !stack_settled(mission)
            || self
                .close_held(mission, &self.mission_pulls(mission))
                .is_some()
        {
            return false;
        }
        let owes = self.owes_origin_report(&mission.conductor.actor);
        let Some(mission) = self.missions.book.get_mut(id) else {
            return false;
        };
        mission.status = MissionStatus::Done;
        mission.origin_report = owes.then_some(crate::missions::OriginReport::Owed);
        mission.closed_at_unix_ms = Some(now);
        mission.reopened_on = None;
        mission.updated_at_unix_ms = now;
        let events = super::mission_events::end_decision(mission, now, self.node.as_str());
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.closed_by_branches", "mission": id,
        }));
        self.missions.answers_held.remove(id);
        self.record_mission_events(id, events);
        self.owe_folder_pull(id);
        self.owe_mission_report(id);
        true
    }

    /// The pull request lists the missions' maps read were replaced.
    pub(super) fn mission_pulls_moved(&mut self) {
        self.missions.github_edit = self.missions.github_edit.wrapping_add(1);
    }

    /// Records on each node whose worker's launch is not yet kept the launch
    /// its pane now proves for that worker (`proven_launch`), so the map
    /// still names what ran once the pane is gone. A closed mission's nodes
    /// are proven too, so a mission that closed before its worker's proof
    /// landed (a session reported late, a close on the same pass) still gets
    /// it while the pane's record stands. It runs on the agent pass that
    /// settles the pane launch records, right after the settle, and looks
    /// again only when a launch record (any write, a wake's or a resume's
    /// included), the ledger or the book moved since it last looked; it
    /// compares in memory only and saves through the book's save thread
    /// when one moved.
    pub(super) fn record_node_launches(&mut self) {
        let ledger = self.delivery_state().ok();
        let inputs = (self.missions.book_edit, self.missions.launches_edit);
        let same = |made: &LaunchProofMade| {
            (made.book_edit, made.launches_edit) == inputs
                && ledger
                    .as_ref()
                    .is_some_and(|ledger| std::ptr::eq(made.ledger.as_ptr(), Arc::as_ptr(ledger)))
        };
        if self.missions.launch_proof_made.as_ref().is_some_and(same) {
            return;
        }
        self.missions.launch_proof_made = ledger.as_ref().map(|ledger| LaunchProofMade {
            ledger: Arc::downgrade(ledger),
            book_edit: inputs.0,
            launches_edit: inputs.1,
        });
        let waiting = |node: &NodeState| {
            node.agent_id.as_deref().is_some_and(|id| {
                node.launched
                    .as_ref()
                    .is_none_or(|launch| launch.agent_id != id)
            })
        };
        let missions = &self.missions.book.missions;
        if !missions
            .iter()
            .flat_map(|mission| &mission.nodes)
            .any(waiting)
        {
            return;
        }
        let Some(ledger) = ledger else {
            return;
        };
        let records = worker_records(Some(&ledger), missions.iter());
        let launches = &self.snapshot.ui_state.pane_launches;
        let node_id = self.node.as_str();
        let mut proven = Vec::new();
        for (index, mission) in missions.iter().enumerate() {
            for (at, node) in mission.nodes().enumerate() {
                if !waiting(&node) {
                    continue;
                }
                let launch = node
                    .agent_id
                    .as_deref()
                    .and_then(|id| records.get(id))
                    .and_then(|record| proven_launch(launches, node_id, record));
                if let Some(launch) = launch {
                    proven.push((index, at, launch));
                }
            }
        }
        if proven.is_empty() {
            return;
        }
        for (index, at, launch) in proven {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.node_launch_recorded",
                "mission": self.missions.book.missions[index].id,
                "node": self.missions.book.missions[index].nodes[at].key,
                "agent": launch.agent_id,
            }));
            self.missions.book.missions[index].nodes[at].launched = Some(launch);
        }
        self.save_missions();
        if let Some(made) = &mut self.missions.launch_proof_made {
            made.book_edit = self.missions.book_edit;
        }
    }

    pub(crate) fn save_missions(&mut self) {
        self.missions.book_edit = self.missions.book_edit.wrapping_add(1);
        self.desk_mission_inputs_changed();
        // Who a held letter to a mission's worker is told to (its Conductor)
        // may have moved (`held_letters.rs`).
        self.held_letters.touch();
        // A reopened mission is held open until a node moves (B18); the
        // move is seen here, where every change is saved, so a node that
        // went back to work and finished again has moved even though it
        // looks as it did.
        for mission in &mut self.missions.book.missions {
            if mission
                .reopened_on
                .as_ref()
                .is_some_and(|marks| *marks != mission.node_marks())
            {
                mission.reopened_on = None;
            }
        }
        // A wait on a mission or a node is judged the moment its record
        // moves (PRD core-wait D-11), before the finishes it may make are
        // noted.
        if self.missions.unreadable.is_none() {
            self.judge_book_waits(super::memory::now_ms());
        }
        self.note_mission_finishes();
        // A book that could not be read is kept as it is on disk: the empty
        // one in memory is not the operator's missions.
        if self.missions.unreadable.is_some() {
            return;
        }
        let leaving = self.shelve_missions();
        // Retire capture owners in the same transition that removes a link
        // or changes its node attempt, before the same key can be linked again.
        self.prune_still_asks();
        self.trim_shelved_missions(&leaving);
        if let Some(store) = &self.missions.event_store {
            store.save_book(Arc::new(self.missions.book.clone()), leaving);
        }
    }

    /// Shelves the oldest closed missions that ask no one past
    /// `LOADED_CLOSED_LIMIT` (engineering #15): their lines stay in the
    /// book and their files on disk, and their bodies go to the writer
    /// once, for the last state their files take, with their histories
    /// let go from memory. Returns those bodies.
    fn shelve_missions(&mut self) -> Vec<Mission> {
        let book = &mut self.missions.book;
        let resting = book
            .missions
            .iter()
            .filter(|mission| crate::missions::MissionLine::of(mission).at_rest())
            .count();
        let Some(mut over) = resting.checked_sub(crate::mission_store::LOADED_CLOSED_LIMIT) else {
            return Vec::new();
        };
        if let Some(store) = &self.missions.event_store {
            over = over.min(
                crate::mission_events::PENDING_SHELVED_LIMIT
                    .saturating_sub(store.unsaved_shelved().len()),
            );
        }
        if over == 0 {
            return Vec::new();
        }
        let mut oldest: Vec<(u64, u64)> = book
            .missions
            .iter()
            .map(crate::missions::MissionLine::of)
            .filter(crate::missions::MissionLine::at_rest)
            .map(|line| line.closed_order())
            .collect();
        oldest.sort_unstable();
        let cut = oldest[over - 1];
        let (leaving, kept): (Vec<Mission>, Vec<Mission>) = std::mem::take(&mut book.missions)
            .into_iter()
            .partition(|mission| {
                let line = crate::missions::MissionLine::of(mission);
                line.at_rest() && line.closed_order() <= cut
            });
        book.missions = kept;
        let mut leaving = leaving;
        super::mission_stills::strip_stills(&mut leaving);
        for mission in &leaving {
            book.shelved.push(crate::missions::MissionLine::of(mission));
            self.missions.events.remove(&mission.id);
            if let Some(store) = &self.missions.event_store {
                store.release(&mission.id);
            }
        }
        self.missions.events_edit = self.missions.events_edit.wrapping_add(1);
        crate::diagnostic!(json!({
            "component": "missions", "kind": "missions.shelved",
            "missions": leaving.iter().map(|mission| mission.id.as_str()).collect::<Vec<_>>(),
        }));
        let known: Vec<String> = book
            .missions
            .iter()
            .map(|mission| mission.id.clone())
            .collect();
        if self
            .missions
            .shown
            .as_ref()
            .is_some_and(|shown| !known.contains(shown))
        {
            self.missions.shown = None;
        }
        leaving
    }

    /// Finished records are discarded oldest first, never new work refused
    /// for a full shelf. The writer removes their body/history after index.
    fn trim_shelved_missions(&mut self, leaving: &[Mission]) {
        let lines = &mut self.missions.book.shelved;
        let mut resting = lines.iter().filter(|line| line.at_rest()).count();
        if resting <= crate::mission_store::SHELVED_LIMIT {
            return;
        }
        let mut protected = self
            .missions
            .event_store
            .as_ref()
            .map(|store| store.unsaved_shelved())
            .unwrap_or_default();
        protected.extend(leaving.iter().map(|mission| mission.id.clone()));
        lines.sort_by_key(crate::missions::MissionLine::closed_order);
        let mut gone = Vec::new();
        while resting > crate::mission_store::SHELVED_LIMIT {
            let Some(at) = lines
                .iter()
                .position(|line| line.at_rest() && !protected.contains(&line.id))
            else {
                break;
            };
            gone.push(lines.remove(at));
            resting -= 1;
        }
        for line in gone {
            crate::diagnostic!(
                json!({"component":"missions","kind":"missions.shelved_evicted","mission":line.id})
            );
        }
    }

    /// Runs a `hide mission` command from `caller`'s pane on `device`.
    /// Returns the answer and whether anything changed.
    #[cfg(test)]
    pub(crate) fn mission_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        command: MissionCommand,
    ) -> Result<(Value, bool), String> {
        self.mission_command_with(device, caller, expected, command, None)
    }

    /// `mission_command_read`, with what the command reads first
    /// (`CommandReads`) read here, under the lock, which only a test does: a
    /// start reads them off the lock (`Core::mission_command`).
    #[cfg(test)]
    pub(crate) fn mission_command_with(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        command: MissionCommand,
        visiting: Option<Result<Visiting, String>>,
    ) -> Result<(Value, bool), String> {
        let reads = CommandReads {
            repositories: self
                .plan_repository_asks(device, caller, &command)
                .map(PlanRepositoryAsk::read)
                .unwrap_or_default(),
            work: self
                .record_work_ask(device, caller, &command)
                .map(super::mission_work::WorkAsk::read),
        };
        self.mission_command_read(device, caller, expected, command, visiting, reads)
    }

    /// Who `command` comes from, for a read made before the command is
    /// admitted; none for a caller it would refuse.
    pub(super) fn command_actor(
        &self,
        device: &str,
        caller: &str,
        command: &MissionCommand,
    ) -> Option<Actor> {
        match Caller::parse(caller) {
            broad @ (Caller::Access { .. } | Caller::Desk { .. }) => self
                .broad_authority(device, broad, crate::access::mission_need(command))
                .ok(),
            Caller::Pane(pane) => {
                let pane = crate::address::named_pane_id(self.node.as_str(), device, pane);
                Some(self.delivery_observations.get(&pane)?.actor.clone())
            }
            _ => None,
        }
    }

    /// The repositories a plan names that the mission's machine should read
    /// before it is judged (PRD mission-multi-repo D-3), with that machine's
    /// link, taken under the lock and asked after it is released; none for
    /// any other command, a caller who conducts no mission it could plan, a
    /// plan that names no repository besides the home, or a machine Hide
    /// cannot reach now (the plan is refused as not read then).
    pub(crate) fn plan_repository_asks(
        &mut self,
        device: &str,
        caller: &str,
        command: &MissionCommand,
    ) -> Option<PlanRepositoryAsk> {
        let MissionCommand::Plan { mission, plan } = command else {
            return None;
        };
        let actor = self.command_actor(device, caller, command)?;
        let id = self
            .conducted_mission(&actor, mission.as_deref(), true)
            .ok()?;
        let mission = self.missions.book.get(&id)?;
        let paths = crate::missions::plan_paths(mission, plan);
        if paths.is_empty() {
            return None;
        }
        let machine = mission.device_id.clone();
        let node = self.node_link(&machine).ok()?;
        Some(PlanRepositoryAsk { node, paths })
    }

    /// `mission_command`, with the shelved mission the command names read
    /// back off the lock (`Core::mission_command`), or why it could not be,
    /// and what the command read first (`CommandReads`).
    pub(crate) fn mission_command_read(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        command: MissionCommand,
        visiting: Option<Result<Visiting, String>>,
        reads: CommandReads,
    ) -> Result<(Value, bool), String> {
        // Only a command that can change the record is measured, and only
        // it pays for the copy a refusal puts back.
        let before = command.mutates().then(|| self.missions.book.clone());
        let taken = match &command {
            MissionCommand::Take { mission, .. } => Some(mission.clone()),
            _ => None,
        };
        let answer =
            self.apply_mission_command(device, caller, expected, command, visiting, reads)?;
        let Some(before) = before.filter(|_| answer.1) else {
            return Ok(answer);
        };
        // A change that would make the saved book larger than a start reads
        // back is refused whole, like a full book (engineering #15).
        if !crate::missions::may_keep(&before, &self.missions.book) {
            self.missions.book = before;
            self.save_missions();
            crate::diagnostic!(json!({
                "component": "missions", "kind": "missions.record_full",
            }));
            return Err("mission_full".into());
        }
        if let Some(id) = taken {
            // A take whose workers cannot be handed over is not made, so
            // asking it again tries again. The former Conductor's registration
            // is the ledger's when the mission names none, or the one a wait
            // for its carry holds.
            let waiting = self.missions.waiting_handovers.remove(&id);
            let former = before
                .get(&id)
                .and_then(|mission| self.registration_of(&mission.conductor))
                .or_else(|| waiting.as_ref().map(|wait| wait.former.clone()));
            let conductor = self
                .missions
                .book
                .get(&id)
                .and_then(|mission| mission.conductor.agent_id.clone());
            if let Err(code) =
                self.adopt_mission_workers(&id, conductor.as_deref(), former.as_deref())
            {
                self.missions.book = before;
                self.save_missions();
                if let Some(wait) = waiting {
                    self.missions.waiting_handovers.insert(id.clone(), wait);
                }
                return Err(code);
            }
            if let Some(wait) = waiting {
                log_dropped_handover(&id, &wait, "taken");
            }
            // What waited for a Conductor goes to the one that took it.
        }
        Ok(answer)
    }

    fn apply_mission_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        mut command: MissionCommand,
        visiting: Option<Result<Visiting, String>>,
        reads: CommandReads,
    ) -> Result<(Value, bool), String> {
        if !command.valid() {
            return Err("mission_text_invalid".into());
        }
        if self.missions.unreadable.is_some() {
            return Err("mission_unavailable".into());
        }
        // A direct caller reads missions. Only a Conductor leads one.
        let tool = match Caller::parse(caller) {
            broad @ (Caller::Access { .. } | Caller::Desk { .. }) => {
                Some(self.broad_authority(device, broad, crate::access::mission_need(&command))?)
            }
            _ => None,
        };
        let every_project = tool.is_some();
        // A connection reaches only Show and List, and a Hide Bot seat the
        // commands of its thread's own mission (`access::mission_need`);
        // neither names a pane.
        let (context, actor, pane) = match tool {
            Some(actor) => (expected.clone(), actor.clone(), actor.pane_id),
            None => {
                let context = self
                    .workspace_control_query(device, caller, Query::Info)
                    .map_err(|refusal| refusal.reason.to_owned())?
                    .context;
                if context != *expected {
                    return Err("caller_context_changed".into());
                }
                let Caller::Pane(pane) = Caller::parse(caller) else {
                    return Err("agent_pane_required".into());
                };
                let pane = crate::address::named_pane_id(self.node.as_str(), device, pane);
                let actor = self
                    .delivery_observations
                    .get(&pane)
                    .ok_or("agent_pane_required")?
                    .actor
                    .clone();
                (context, actor, pane)
            }
        };
        actor.require_native_identity()?;
        // A seat's thread commands only the mission it conducts, never a
        // node of another mission whose worker or checker its registration
        // was bound as (PRD bot-thread-conductor B23); a pane agent keeps its
        // worker's and checker's commands. The command then names that
        // mission, so the write lands where the check looked: a done one is
        // refused as closed rather than falling through to an open mission
        // the thread only works in.
        if matches!(Caller::parse(caller), Caller::Desk { .. })
            && let MissionCommand::Node { mission, .. } | MissionCommand::Record { mission, .. } =
                &mut command
        {
            *mission = Some(self.conducted_mission(&actor, mission.as_deref(), false)?);
        }
        let now = super::memory::now_ms();
        // The caller's project: the Git repository the worktree catalog
        // holds the checkout in, else a plain folder its machine read
        // (with-hide/hide#2478), whose project is the folder itself.
        let place = self.mission_project_of(device, &context.checkout_path);
        let project = place.as_ref().map(|(project, _)| project.clone());
        match command {
            MissionCommand::Create {
                title,
                scope,
                cap,
                github,
            } => {
                self.desk_require_work_thread(&actor)?;
                self.refuse_thread_session(&actor)?;
                // One Conductor conducts one open mission, one waiting for
                // its merges too: the refusal names it (PRD
                // bot-thread-conductor D-21, B3).
                if let Some(open) = self.missions.book.conducted_open(&actor) {
                    return Err(crate::coordination::refusal(
                        "mission_already_conducting",
                        &format!("{} ({})", open.id, open.status.as_str()),
                    ));
                }
                if let Some(store) = &self.missions.event_store {
                    let pending = store.unsaved_shelved().len();
                    if pending >= crate::mission_events::PENDING_SHELVED_LIMIT {
                        crate::diagnostic!(
                            json!({"component":"missions","kind":"missions.save_pending_full","pending":pending,"limit":crate::mission_events::PENDING_SHELVED_LIMIT})
                        );
                        return Err(crate::coordination::refusal(
                            "mission_save_pending",
                            "32 shelved mission saves are pending; fix storage and retry",
                        ));
                    }
                }
                // A Hide Bot thread names no checkout: its mission works in
                // the project its spawns go to, kept from now on (PRD
                // bot-thread-conductor D-20, B2).
                let thread = self.conductor_thread(&actor).is_some();
                let (context, place, bot_folder) = if thread {
                    match self.desk_mission_context(&actor) {
                        Some((context, own_folder)) => {
                            let place = if own_folder.is_some() {
                                Some((context.checkout_path.clone(), true))
                            } else {
                                self.mission_project_of(device, &context.checkout_path)
                            };
                            (context, place, own_folder)
                        }
                        None => (context, None, None),
                    }
                } else {
                    (context, place, None)
                };
                let (project, plain_folder) = match place {
                    Some(place) => place,
                    // Before the machine's projects are first read, an unknown checkout says nothing yet.
                    None if self.projects_loading(device) => {
                        return Err("mission_projects_loading".into());
                    }
                    None if thread => return Err("mission_thread_project_unknown".into()),
                    None => return Err("mission_project_unknown".into()),
                };
                let settings = self.snapshot.ui_state.conductor_settings.clone();
                let cap = cap.unwrap_or(settings.concurrency);
                if !(1..=crate::missions::CAP_LIMIT).contains(&cap) {
                    return Err("mission_cap_out_of_range".into());
                }
                let destination = if plain_folder {
                    None
                } else {
                    self.checkout_destination(device, &project, &context.checkout_path)
                };
                let id = self.missions.book.allocate();
                let mission = Mission {
                    id: id.clone(),
                    project,
                    workspace_id: context.workspace_id.clone(),
                    checkout_path: context.checkout_path.clone(),
                    plain_folder,
                    bot_folder,
                    device_id: device.to_owned(),
                    conductor: self.conductor_of(device, &pane, actor),
                    status: MissionStatus::Planning,
                    checkers: None,
                    exempt: false,
                    decided: Vec::new(),
                    blueprint: crate::workflow::Blueprint {
                        title,
                        scope: scope.unwrap_or(settings.default_scope),
                        destination,
                        cap,
                        strength: Some(settings.default_strength),
                        github,
                        check: None,
                        merge_order: Vec::new(),
                        repos: Vec::new(),
                        nodes: Vec::new(),
                    },
                    nodes: Vec::new(),
                    decision: None,
                    question: None,
                    question_seq: 0,
                    conductor_views: Vec::new(),
                    answer: None,
                    turn_answers: Vec::new(),
                    answer_failed: None,
                    delay: None,
                    delay_until_unix_ms: None,
                    put_away_unix_ms: None,
                    report: None,
                    folder_line: None,
                    folder_lines: Vec::new(),
                    origin_report: None,
                    net_parent: None,
                    created_at_unix_ms: now,
                    updated_at_unix_ms: now,
                    started_at_unix_ms: None,
                    closed_at_unix_ms: None,
                    wakes: Vec::new(),
                    wake_seq: 0,
                    round_seq: 0,
                    end_asked_at_unix_ms: None,
                    attention_seq: 0,
                    reopened_on: None,
                    handover: None,
                    given_title: None,
                    halt: None,
                };
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.created",
                    "mission": id, "device": device, "pane": pane,
                }));
                let thread = self.conductor_thread(&mission.conductor.actor);
                self.missions.book.missions.push(mission);
                self.save_missions();
                if let Some(number) = thread {
                    self.desk_record_missions(vec![(number, id.clone())]);
                }
                Ok((
                    json!({"mission": self.mission_view_of(&id), "settings": self.settings_view(device)}),
                    true,
                ))
            }
            MissionCommand::Plan { mission, mut plan } => {
                let id = self.conducted_mission(&actor, mission.as_deref(), true)?;
                let current = self
                    .missions
                    .book
                    .get(&id)
                    .cloned()
                    .ok_or("mission_unknown")?;
                self.plan_profiles(&current, &mut plan)?;
                self.plan_issues(&current, &mut plan, &reads.repositories)?;
                // A plan opens nothing in the lane: the map opens only from
                // the operator's press, and the shell shows a first plan on
                // the Conductor pane's own chip (PRD mission-pane-chip D-02).
                // A gate that asks or that passed is the operator's first
                // (D-19): the plan's own refusal of a change to it (a start
                // gate on a started node, any change on a done one) answers
                // as theirs, with the way to give the work up.
                let mut next = crate::missions::apply_plan_read(
                    &current,
                    &plan,
                    now,
                    self.interface_language(),
                    &reads.repositories,
                )
                .map_err(|code| {
                    match crate::coordination::split_refusal(&code) {
                        ("mission_gate_node_started" | "mission_gate_node_done", Some(key))
                            if current
                                .node(key)
                                .is_some_and(|node| self.gate_held(&current, node)) =>
                        {
                            crate::coordination::refusal("mission_gate_operator_only", key)
                        }
                        _ => code,
                    }
                })?;
                // Judge the main worktree the machine resolved, including
                // linked checkouts and keys relative to the mission home.
                for repo in &next.blueprint.repos {
                    self.check_mission_repository(&next.device_id, &repo.key, &repo.root)?;
                }
                self.keep_operator_gates(&current, &next)?;
                // A replan does not make a node an agent on another machine
                // works or checks one only the project's machine runs. A node
                // that ran on the project's machine alone before bound its
                // agents there already, so only a node this plan takes off
                // another machine is read against the ledger: a replan that
                // names a node's repository works while the ledger does not
                // read (review S8).
                for node in next.nodes().filter(|node| {
                    !node.runs_elsewhere()
                        && current
                            .node(&node.key)
                            .is_none_or(|was| was.runs_elsewhere())
                }) {
                    let checkers = node
                        .criteria
                        .iter()
                        .flat_map(|line| &line.checkers)
                        .filter_map(|checker| checker.agent_id.as_ref());
                    for id in node.agent_id.iter().chain(checkers) {
                        if self.registered_elsewhere(&next, id)?.is_some() {
                            return Err(crate::coordination::refusal(
                                "mission_machine_node_refused",
                                &node.key,
                            ));
                        }
                    }
                }
                let Mission {
                    blueprint,
                    nodes,
                    round_seq,
                    ..
                } = &mut next;
                for (plan, node) in blueprint.nodes.iter().zip(nodes.iter_mut()) {
                    super::mission_outside::begin_round(
                        round_seq,
                        current.node(&node.key),
                        plan,
                        node,
                    );
                }
                self.check_planned_waits(&current, &next)?;
                crate::missions::check_paths_across(&self.missions.book, &next)?;
                // A change node the plan newly makes wait for the whole of
                // another change node gets its Conductor a suggestion to
                // wait on one of that node's lines (PRD mission-speed-2
                // D-07, B14); the plan itself is taken as written.
                let hinted: Vec<(String, Vec<String>)> = next
                    .nodes()
                    .filter_map(|node| {
                        let before = current.whole_node_waits(&node.key);
                        let waits: Vec<String> = next
                            .whole_node_waits(&node.key)
                            .into_iter()
                            .map(str::to_owned)
                            .collect();
                        waits
                            .iter()
                            .any(|other| !before.contains(&other.as_str()))
                            .then(|| (node.key.clone(), waits))
                    })
                    .collect();
                for (node, waits) in hinted {
                    let key = format!("whole_node_wait:{node}:{}", waits.join("+"));
                    let mut wake = wake_about(node, None, WakeEvent::NewHead, None, Some(key));
                    wake.round = Some(RoundWake::WholeNodeWait);
                    record(&mut next, wake);
                }
                let overlaps = crate::missions::overlaps(&self.missions.book, &next);
                let events = super::mission_events::plan_events(
                    &current,
                    &next,
                    plan.strength_why.as_deref(),
                    now,
                );
                *self.missions.book.get_mut(&id).ok_or("mission_unknown")? = next;
                self.record_mission_events(&id, events);
                // The plan's outside nodes are read now, not at the next
                // GitHub read or fetch.
                self.follow_mission_outside(&id);
                Ok((
                    json!({"mission": self.mission_view_of(&id), "overlaps": overlaps}),
                    true,
                ))
            }
            MissionCommand::Node {
                mission,
                node,
                patch,
            } => {
                // A plan sets `planned`; the Conductor moves a node to work,
                // done or dropped (PRD mission-node-simple D-16, B25).
                if let Some(status) = patch.status
                    && !NodeStatus::SET_BY_CONDUCTOR.contains(&status)
                {
                    return Err(crate::coordination::refusal(
                        "mission_status_refused",
                        &NodeStatus::SET_BY_CONDUCTOR
                            .map(NodeStatus::as_str)
                            .join(", "),
                    ));
                }
                let ledger = self.delivery_state().ok();
                let (id, caller) = self.node_mission(
                    &actor,
                    ledger.as_deref(),
                    mission.as_deref(),
                    &node,
                    &patch,
                )?;
                // A worker whose spawn is under way has started the node, so
                // a hold set now could not stop it.
                if matches!(patch.hold, Some(Some(_)))
                    && ledger.as_deref().is_some_and(|ledger| {
                        let intent = format!("{id}:{node}");
                        ledger.spawns.iter().any(|spawn| {
                            !spawn.completed
                                && spawn.mission.as_deref() == Some(id.as_str())
                                && spawn.intent == intent
                        })
                    })
                {
                    return Err(crate::coordination::refusal("mission_node_started", &node));
                }
                let current = self.missions.book.get(&id).ok_or("mission_unknown")?;
                let index = current
                    .nodes()
                    .position(|row| row.key == node)
                    .ok_or("mission_node_unknown")?;
                // A change request written with its host's label or address
                // is the node's repository's, and one written with a
                // repository's key (`be-a#12`) names the node's, or nothing
                // is attached (PRD mission-multi-repo D-7, B-8).
                let node_repo = current.node_repository(current.node_at(index));
                let repo_key = node_repo
                    .as_ref()
                    .map_or_else(|| current.home_key(), |repository| repository.key.clone());
                let repository = node_repo
                    .as_ref()
                    .and_then(|repository| {
                        self.github_project_on(&current.device_id, &repository.root)
                    })
                    .and_then(|project| project.repository.as_ref()?.repository.as_ref());
                for place in [&patch.pr_place, &patch.base_pr_place]
                    .into_iter()
                    .flatten()
                {
                    match &place.repo {
                        Some(key) if *key != repo_key => {
                            return Err(crate::coordination::refusal(
                                "change_request_other_repository",
                                &repo_key,
                            ));
                        }
                        Some(_) => {}
                        None => self.code_hosts.admit_place(place, repository)?,
                    }
                }
                // A new binding is the live registration in the named one's
                // place, found by the lookup that hands every role on
                // (`coordination::live_successor`, `follow_successors`), so an
                // agent whose id moved in its pane is bound as it runs now
                // (with-hide/hide#2811); a line that ended with no agent after
                // it is refused. Existing bindings, including a replan's
                // history, remain valid. Another machine is admitted only
                // where a spawn for this node would start it.
                let mut patch = patch;
                // A direct change's commit written with its repository's key
                // is that repository's commit (D-16).
                if let Some(Some(written)) = &patch.commit {
                    patch.commit = Some(Some(crate::mission_repos::node_commit(
                        written, &node, &repo_key,
                    )?));
                }
                let held = current.node_at(index);
                // `--worker` and `--change` are the plan's: they change the
                // run's copy of the blueprint (D-19), the rest the run.
                let mut plan = held.plan.clone();
                patch.edit_plan(&mut plan);
                for id in [
                    patch.reviewer.as_mut(),
                    patch.verifier.as_mut(),
                    patch.agent_id.as_mut().and_then(Option::as_mut),
                ]
                .into_iter()
                .flatten()
                {
                    if held.agent_id.as_ref() == Some(id) || Self::checks_node(held, id) {
                        continue;
                    }
                    let ledger = self.delivery_state()?;
                    let record = match crate::coordination::live_successor(&ledger, id) {
                        Some(Ok(record)) => record,
                        Some(Err(_)) => return Err("agent_ended".into()),
                        None => return Err("agent_unavailable".into()),
                    };
                    if record.machine != current.device_id {
                        self.admit_elsewhere(
                            current,
                            &record.machine,
                            Some(held),
                            record.project.as_deref(),
                            false,
                        )?;
                    }
                    id.clone_from(&record.id);
                }
                if let Some(Some(agent)) = &patch.agent_id
                    && held.agent_id.as_ref() != Some(agent)
                {
                    self.check_worker_repository_room(current, held, agent)?;
                }
                let mut bound = current.nodes[index].clone();
                for (kind, checker) in [
                    (CheckKind::Review, &patch.reviewer),
                    (CheckKind::Verify, &patch.verifier),
                ] {
                    if let Some(checker) = checker {
                        bound = self.bind_checker(Node::new(&plan, &bound), kind, checker)?;
                    }
                }
                // A node's checker never becomes its worker (B4).
                if let Some(Some(worker)) = &patch.agent_id
                    && Self::checks_node(Node::new(&plan, &bound), worker)
                {
                    return Err(crate::coordination::refusal(
                        "mission_checker_is_worker",
                        &node,
                    ));
                }
                let mut next =
                    self.prospective_node(current, Node::new(&plan, &bound), &patch, now)?;
                // The worker bound now keeps the words it was started on, so
                // the panel still shows them after the ledger lets the letter
                // go; a worker whose spawn kept no brief leaves the last.
                if next.agent_id != bound.agent_id
                    && let Some(brief) = next
                        .agent_id
                        .as_deref()
                        .and_then(|worker| self.worker_brief(worker))
                {
                    next.brief = Some(brief);
                }
                // Done is held against the node as this command leaves it:
                // a done set now, or a done node given another pull request
                // or worker (B9).
                let subject_moved = next.prs != bound.prs || next.agent_id != bound.agent_id;
                if patch.status == Some(NodeStatus::Done) || subject_moved {
                    self.gate_node_done(current, Node::new(&plan, &next))?;
                }
                // A pull request named now starts its wakes from what GitHub
                // says of it now, so its first change after this one wakes.
                for number in next.prs.clone() {
                    if !current.nodes[index].prs.contains(&number)
                        && let Some(seen) = self.pull_seen(current, current.node_at(index), number)
                    {
                        note_seen(&mut next, seen, now);
                    }
                }
                // The Conductor moving the node settles what waited on it
                // (B17), a start by naming its worker included; a cause it
                // settles is not raised again.
                if patch.status.is_some() || next.status != current.nodes[index].status {
                    super::mission_health::settle(&id, &mut next, "conductor");
                }
                // Taken back to work from a finish, it is not finished again
                // by Hide on the pull requests it holds now.
                // The mark names the pull requests it held when it was taken
                // back, so one named in the same command finishes it again.
                if current.nodes[index].status.finished() && next.status == NodeStatus::Working {
                    next.resumed = Some(current.nodes[index].resumed_cause());
                    next.back_to_work(now);
                }
                let reads = reads_branch(current.status, Node::new(&plan, &next));
                let target = self.missions.book.get_mut(&id).ok_or("mission_unknown")?;
                super::mission_outside::begin_round(
                    &mut target.round_seq,
                    Some(Node::new(
                        &target.blueprint.nodes[index],
                        &target.nodes[index],
                    )),
                    &plan,
                    &mut next,
                );
                let changed = target.nodes[index] != next || target.blueprint.nodes[index] != plan;
                let moved = target.nodes[index].status != next.status;
                // Started, given another worker or finished: what only the
                // node's work answered is no longer the Conductor's (B10).
                let worker_changed = next.agent_id != target.nodes[index].agent_id;
                let restarted = worker_changed || (moved && next.status != NodeStatus::Planned);
                let events = super::mission_events::node_events(&target.nodes[index], &next, now);
                target.nodes[index] = next;
                target.blueprint.nodes[index] = plan;
                super::mission_health::prune_attention_wakes(target);
                if restarted {
                    clear_node_cells(target, &node);
                }
                // A waiting mission's node named another branch or finished
                // again, or a direct change finished or moved to another
                // branch while its mission runs: its branches are read now.
                let follow = target.status == MissionStatus::MergeWait || reads;
                if changed {
                    target.updated_at_unix_ms = now;
                    if worker_changed {
                        self.missions.stills.reopen_node(&id, &node);
                    }
                    self.record_mission_events(&id, events);
                    if follow {
                        self.follow_mission_outside(&id);
                    }
                }
                // A node of a plain folder that names no repository works
                // in its worker's (PRD mission-multi-repo D-19).
                let bound = self.bind_worker_repository(&id, &node, now);
                let changed = changed || bound;
                // A node that stopped or went to work again has its gates
                // brought to where it stands now, not at the next health
                // pass: a gate's question of work that was dropped goes with
                // it before the node can work again under it.
                if moved {
                    self.raise_gates(&id, now);
                }
                // A hold set or lifted is the Conductor's move on the node:
                // whatever stood before it is counted again from now.
                if patch.hold.is_some() {
                    self.wait_moved(&id, Some(&node));
                }
                // What the Conductor just did may follow a pull request it
                // pushed: its project is read again within the read's own
                // spacing (D-09, B23).
                self.ask_mission_pulls(&id);
                // A worker's patch binds no agent, so the registrations read
                // for it draw the answer.
                let view = match &caller {
                    Some(caller) => self.mission_view_for(&id, caller),
                    None => self.mission_view_of(&id),
                };
                Ok((json!({"mission": view}), changed))
            }
            MissionCommand::Start { mission } => {
                let id = self.conducted_mission(&actor, mission.as_deref(), true)?;
                let target = self.missions.book.get_mut(&id).ok_or("mission_unknown")?;
                if target.nodes.is_empty() {
                    return Err("mission_no_nodes".into());
                }
                let changed = target.status == MissionStatus::Planning;
                if changed {
                    target.status = MissionStatus::Running;
                    target.started_at_unix_ms = Some(now);
                    target.updated_at_unix_ms = now;
                    let nodes = crate::product_analytics::MissionSize::of(target.nodes.len());
                    let conductor = target.conductor.clone();
                    let from = if self.conductor_thread(&conductor.actor).is_some() {
                        crate::product_analytics::MissionFrom::Bot
                    } else {
                        crate::product_analytics::MissionFrom::Other
                    };
                    if let Some(sink) = &self.product_analytics {
                        sink.capture(crate::product_analytics::Event::MissionStarted {
                            nodes,
                            from,
                        });
                    }
                    self.save_missions();
                    self.follow_mission_outside(&id);
                }
                Ok((json!({"mission": self.mission_view_of(&id)}), changed))
            }
            MissionCommand::Decide {
                mission,
                line,
                why,
                options,
                recommend,
                node,
                nodes,
                show,
            } => {
                let id = self.conducted_mission(&actor, mission.as_deref(), true)?;
                let changed = self.decide_mission(
                    &id,
                    line,
                    (why, options, recommend, node, nodes),
                    Some((&actor, &show)),
                    now,
                )?;
                Ok((json!({"mission": self.mission_view_of(&id)}), changed))
            }
            MissionCommand::Delay {
                mission,
                line,
                for_minutes,
            } => self.set_mission_delay(&actor, mission.as_deref(), line, for_minutes, now),
            MissionCommand::Close {
                mission,
                end,
                report,
            } => {
                let id = self.conducted_mission(&actor, mission.as_deref(), false)?;
                let changed = self.close_mission(&id, end, report, "conductor", now)?;
                Ok((json!({"mission": self.mission_view_of(&id)}), changed))
            }
            MissionCommand::Rename {
                mission,
                node,
                title,
            } => {
                // The Conductor names what the operator asked it to, a closed
                // mission's too; the operator's own rename is the map's event.
                let id = self.conducted_mission(&actor, mission.as_deref(), false)?;
                let changed = self.rename_mission(&id, node.as_deref(), title.as_deref(), now)?;
                Ok((json!({"mission": self.mission_view_of(&id)}), changed))
            }
            MissionCommand::Reopen { mission } => {
                if let Some(id) = mission.as_deref() {
                    self.unshelve_mission(id, &actor, visiting)?;
                }
                let id = self.conducted_mission(&actor, mission.as_deref(), false)?;
                let changed = self.reopen_mission(&id, now)?;
                if changed {
                    self.save_missions();
                    self.follow_mission_outside(&id);
                }
                Ok((json!({"mission": self.mission_view_of(&id)}), changed))
            }
            MissionCommand::Record {
                mission,
                node,
                line,
                pass,
                evidence,
                summary,
                commit,
                rerun,
            } => self.record_criterion(
                &actor,
                mission.as_deref(),
                &node,
                &line,
                (pass, evidence, summary, commit, rerun),
                reads.work,
                now,
            ),
            MissionCommand::Skip {
                mission,
                node,
                line,
                reason,
                decision,
                follow_up,
            } => self.skip_criterion(
                &actor,
                mission.as_deref(),
                &node,
                &line,
                (reason, decision, follow_up),
                now,
            ),
            MissionCommand::Defect {
                mission,
                node,
                found_by,
                line,
            } => {
                let id = self.conducted_mission(&actor, mission.as_deref(), true)?;
                self.add_mission_defect(&actor, &id, &node, (found_by, line), now)
            }
            MissionCommand::Gate {
                mission,
                node,
                pass,
                said,
            } => self.relay_gate(&actor, mission.as_deref(), &node, (pass, said), now),
            MissionCommand::GateShow {
                mission,
                node,
                show,
            } => self.show_gate(&actor, mission.as_deref(), &node, &show, now),
            MissionCommand::Take { mission, handover } => {
                let target = self.missions.book.get(&mission).ok_or("mission_unknown")?;
                if target.status == MissionStatus::Cancelled {
                    return Err("mission_cancelled".into());
                }
                if target.device_id != device || Some(&target.project) != project.as_ref() {
                    return Err("mission_other_project".into());
                }
                if target.conductor.actor.same_identity(&actor) {
                    return Ok((json!({"mission": self.mission_view_of(&mission)}), false));
                }
                self.refuse_thread_session(&actor)?;
                // A Conductor still there is taken over only with the
                // operator's handover made on it, by the session it was
                // made for, once (PRD mission-node-simple B15).
                let handed = target.handover.as_ref().is_some_and(|made| {
                    handover.as_deref() == Some(made.token.as_str())
                        && made.from.same_identity(&target.conductor.actor)
                        && now.saturating_sub(made.at_unix_ms) < crate::missions::HANDOVER_TTL_MS
                });
                let present = self.conductor_present(&target.conductor.actor);
                if !handed && present {
                    // The current Conductor is named so the second session
                    // can tell the operator who holds it (B45).
                    return Err(crate::coordination::refusal(
                        "mission_conducted",
                        &target.conductor.actor.name,
                    ));
                }
                if self.missions.book.conducted_open(&actor).is_some() {
                    return Err("mission_already_conducting".into());
                }
                let conductor = self.conductor_of(device, &pane, actor);
                let target = self
                    .missions
                    .book
                    .get_mut(&mission)
                    .ok_or("mission_unknown")?;
                target.turn_answers.clear();
                target.conductor = conductor;
                target.handover = None;
                // The new Conductor reads every cell standing for the
                // mission's nodes at its next turn, each raise's among them,
                // and its safety-net time starts now.
                super::mission_health::ensure_raise_cells(target);
                target.updated_at_unix_ms = now;
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.taken",
                    "mission": mission, "pane": pane, "handed": handed,
                }));
                self.note_conductor_arrived(&mission, now);
                self.save_missions();
                Ok((json!({"mission": self.mission_view_of(&mission)}), true))
            }
            MissionCommand::Show { mission, node } => {
                let ledger = self.delivery_state().ok();
                let (id, node, caller) = match mission {
                    Some(id) => (
                        self.missions
                            .book
                            .get(&id)
                            .map(|mission| mission.id.clone())
                            .or_else(|| self.missions.book.shelf(&id).map(|line| line.id.clone()))
                            .ok_or("mission_unknown")?,
                        node,
                        None,
                    ),
                    None => {
                        let caller = MissionCaller::of(
                            &actor,
                            ledger.as_deref(),
                            &self.missions.book.missions,
                        );
                        let (id, node) = self.shown_mission(&caller, node)?;
                        (id, node, Some(caller))
                    }
                };
                // Resolve node-key precedence before using an off-lock shelf read.
                let shelved = if self.missions.book.shelf(&id).is_some() {
                    Some(
                        visiting
                            .ok_or("mission_unavailable")?
                            .map_err(|reason| self.shelved_unreadable(&id, &reason))?
                            .mission,
                    )
                } else {
                    None
                };
                // One pass over the ledger's agents serves the view and both
                // letter lists: the one that found the caller's mission, else
                // one for the mission's workers and checkers.
                let mission = self
                    .missions
                    .book
                    .get(&id)
                    .or(shelved.as_ref())
                    .ok_or("mission_unknown")?;
                let agents = match &caller {
                    Some(caller) => caller.records_of(mission),
                    None => worker_records(ledger.as_deref(), std::iter::once(mission)),
                };
                let sleeping = self.sleeping_registrations(agents.values().copied());
                let view = self.view_mission(mission, &agents, &sleeping, ledger.as_deref());
                let repos = view.repos.clone();
                let Some(key) = node else {
                    let mut shown = json!(view);
                    for (node, view) in shown["nodes"]
                        .as_array_mut()
                        .into_iter()
                        .flatten()
                        .zip(&view.nodes)
                    {
                        self.name_worker_items(mission, view, node);
                    }
                    return Ok((json!({"mission": shown}), false));
                };
                let view = view
                    .nodes
                    .into_iter()
                    .find(|node| node.key == key)
                    .ok_or("mission_node_unknown")?;
                let mut shown = json!(view);
                self.name_worker_items(mission, &view, &mut shown);
                let node = mission.node(&key).ok_or("mission_node_unknown")?;
                // Whether the Conductor got Hide's notice about the node,
                // which its warnings' "told" reads; absent with no warning.
                if !view.warnings.is_empty() {
                    shown["conductor_notice"] =
                        json!(self.conductor_notice(mission, &key, ledger.as_deref()));
                }
                let mut answer = json!({
                    "mission_id": id,
                    "node": shown,
                    "letters": ledger.as_deref().map(|ledger| node_letters(ledger, &agents, node)),
                    "checker_letters": ledger
                        .as_deref()
                        .map(|ledger| node_checker_letters(ledger, &agents, mission, node)),
                });
                // Where the node's change goes, which its worker reads here
                // for its pull request's base: its repository's (PRD
                // mission-multi-repo D-6); a repository that records none
                // answers as it did.
                if let Some(destination) = mission
                    .node_repository(node)
                    .and_then(|repository| repository.destination)
                {
                    answer["destination"] = json!(destination);
                }
                // The mission's repositories, which name the node's pull
                // requests once it works in more than one (D-18).
                answer["repos"] = json!(repos);
                // A stacked node's hand-off in its project's host's words:
                // the change request below and the command that opens its
                // own on that branch.
                if let Some(stack) = super::mission_landing::node_stack(mission, node) {
                    let unit = self.node_unit(mission, &node.key);
                    if let Some(pr) = stack.pr {
                        answer["stack_pr"] = json!(unit.change_request_name(pr));
                    }
                    if let Some(branch) = &stack.branch {
                        answer["stack_create"] = json!(unit.create_command(branch));
                    }
                }
                // Why Hide could not read where the node's branch is, such
                // as a destination that is gone; the snapshot says only
                // that it is unread.
                if let Some(reason) = self.missions.outside.unread_reason(&id, &key) {
                    answer["unread_reason"] = json!(reason);
                } else if let Some((_, notice)) = self.worker_repository_notice(mission, node) {
                    answer["unread_reason"] = json!(notice);
                }
                Ok((answer, false))
            }
            MissionCommand::List => {
                let mut lines: Vec<_> = self
                    .missions
                    .book
                    .missions
                    .iter()
                    .map(|mission| (crate::missions::MissionLine::of(mission), false))
                    .chain(
                        self.missions
                            .book
                            .shelved
                            .iter()
                            .cloned()
                            .map(|line| (line, true)),
                    )
                    .filter(|(line, _)| {
                        every_project
                            || project
                                .as_deref()
                                .is_some_and(|project| line.in_project(device, project))
                    })
                    .collect();
                lines.sort_by_key(|(line, _)| crate::missions::mission_number(&line.id));
                let items: Vec<Value> = lines
                    .iter()
                    .map(|(line, shelved)| {
                        json!({
                            "id": line.id,
                            "title": line.title,
                            "project": line.project,
                            "status": line.status,
                            "conductor": line.conductor.actor.name,
                            "present": self.conductor_present(&line.conductor.actor),
                            "yours": line.conductor.actor.same_identity(&actor),
                            "shelved": shelved,
                        })
                    })
                    .collect();
                Ok((json!({"items": items}), false))
            }
            MissionCommand::Settings => {
                Ok((json!({ "settings": self.settings_view(device) }), false))
            }
            // A wait is an agent's: a bot has no turn to wake (PRD core-wait
            // D-21).
            MissionCommand::Wait { .. }
            | MissionCommand::WaitList
            | MissionCommand::WaitCancel { .. }
                if every_project =>
            {
                Err("agent_pane_required".into())
            }
            command @ (MissionCommand::Wait { .. }
            | MissionCommand::WaitList
            | MissionCommand::WaitCancel { .. }) => self.wait_command(
                device,
                &actor,
                project.as_deref(),
                &context.checkout_path,
                command,
                now,
            ),
        }
    }

    /// Refuses a plan whose waiting nodes name what cannot be waited on
    /// (PRD core-wait B10, B12, B19): a mission or node this machine does
    /// not hold, the mission itself or one that waits on it, a pull request
    /// or CI its code host cannot read by number, free memory on a machine
    /// whose memory cannot be read (mission-151), or more open waits than
    /// the machine holds. A wait the plan keeps as it was is not asked again.
    fn check_planned_waits(&self, current: &Mission, next: &Mission) -> Result<(), String> {
        let extra: Vec<(String, String)> = next
            .nodes()
            .filter(|node| super::mission_outside::judged(*node))
            .filter_map(|node| node.plan.wait_target.as_ref()?.mission())
            .map(|target| (next.id.clone(), target.to_owned()))
            .collect();
        for node in next.nodes() {
            let Some(target) = &node.plan.wait_target else {
                continue;
            };
            if current
                .node(&node.key)
                .and_then(|before| before.plan.wait_target.as_ref())
                == Some(target)
            {
                continue;
            }
            // A code-host target is read in the waiting node's repository
            // (PRD mission-multi-repo D-10).
            let root = next
                .node_repository(node)
                .map_or_else(|| next.project.clone(), |repository| repository.root);
            let refused =
                self.wait_refusal(target, Some(&next.id), &next.device_id, Some(&root), &extra);
            let code = match refused {
                None => continue,
                Some("wait_mission_unknown") => "mission_wait_unknown",
                Some("wait_self") => "mission_wait_self",
                Some("wait_memory_unread") => "mission_wait_memory_unread",
                Some("wait_memory_above_total") => "mission_wait_memory_above_total",
                Some(_) => "mission_wait_unsupported",
            };
            return Err(self.memory_refusal(code, &next.device_id, Some(&node.key)));
        }
        // A run runs in the mission's checkout on its machine, which Hide
        // has to read there (mission-151).
        if let Some(node) = next.nodes().find(|node| {
            matches!(
                node.plan.wait_target,
                Some(crate::waits::WaitTarget::Run(_))
            ) && current
                .node(&node.key)
                .and_then(|before| before.plan.wait_target.as_ref())
                != node.plan.wait_target.as_ref()
        }) && self
            .run_folder_refusal(&next.device_id, Some(&next.checkout_path))
            .is_some()
        {
            return Err(crate::coordination::refusal(
                "mission_wait_run_folder_unknown",
                &node.key,
            ));
        }
        let judged = |mission: &Mission| {
            mission
                .nodes()
                .filter(|node| super::mission_outside::judged(*node))
                .count()
        };
        let added = judged(next).saturating_sub(judged(current));
        if added > 0 && self.open_wait_count() + added > crate::waits::MACHINE_WAIT_LIMIT {
            crate::diagnostic!(json!({
                "component": "waits", "kind": "wait.refused_full", "mission": next.id,
                "cap": crate::waits::MACHINE_WAIT_LIMIT,
            }));
            return Err("mission_wait_full".into());
        }
        Ok(())
    }

    fn set_mission_delay(
        &mut self,
        actor: &Actor,
        mission: Option<&str>,
        line: Option<String>,
        for_minutes: Option<u32>,
        now: u64,
    ) -> Result<(Value, bool), String> {
        let id = self.conducted_mission(actor, mission, true)?;
        let target = self.missions.book.get_mut(&id).ok_or("mission_unknown")?;
        let until = for_minutes.map(|minutes| now + u64::from(minutes) * 60_000);
        let changed = target.delay != line || target.delay_until_unix_ms != until;
        target.delay = line;
        target.delay_until_unix_ms = until;
        if changed {
            target.updated_at_unix_ms = now;
            self.wait_moved(&id, None);
            self.save_missions();
        }
        Ok((json!({"mission": self.mission_view_of(&id)}), changed))
    }

    /// What `hide mission show` from `caller` names no mission for: the
    /// mission it means (`mission_meant`, with-hide/hide#2302), and `node`
    /// read in it. A key that is no node of that mission but names a
    /// mission is that whole mission, as Hide's own letters write
    /// `hide mission show <mission id>` (with-hide/hide#2301), even for a
    /// caller whose mission is ambiguous.
    fn shown_mission(
        &self,
        caller: &MissionCaller<'_>,
        node: Option<String>,
    ) -> Result<(String, Option<String>), String> {
        let taken = self.mission_meant(caller);
        if let Some(key) = &node
            && !matches!(&taken, Ok(Some(mission)) if mission.node(key).is_some())
            && (self.missions.book.get(key).is_some() || self.missions.book.shelf(key).is_some())
        {
            return Ok((key.clone(), None));
        }
        let mission = taken?.ok_or("mission_none")?;
        Ok((mission.id.clone(), node))
    }

    /// The mission `hide mission node <node>` from `actor` changes: one it
    /// conducts, or, for what a worker sets on its own node
    /// (`NodePatch::workers_own`), the open mission whose node `node` it
    /// works (with-hide/hide#2302), with the caller its answer is drawn
    /// from. Anything else from an agent of the mission, or about another
    /// node, stays its Conductor's.
    fn node_mission<'a>(
        &self,
        actor: &'a Actor,
        ledger: Option<&'a crate::delivery::ledger::Ledger>,
        named: Option<&str>,
        node: &str,
        patch: &crate::missions::NodePatch,
    ) -> Result<(String, Option<MissionCaller<'a>>), String> {
        let refused = match self.conducted_mission(actor, named, true) {
            Ok(id) => return Ok((id, None)),
            Err(refused) => refused,
        };
        use super::mission_criteria::Part;
        let caller = MissionCaller::of(actor, ledger, &self.missions.book.missions);
        let found = match named {
            Some(id) => self.missions.book.get(id),
            None => self.mission_meant(&caller)?,
        };
        let Some(mission) = found else {
            return Err(refused);
        };
        match (
            Self::part_in(mission, &caller, Some(node)),
            Self::part_in(mission, &caller, None),
        ) {
            (Some(Part::Worker), _) if patch.workers_own() => {}
            (_, Some(Part::Worker | Part::Checker)) => {
                return Err("mission_not_conductor".into());
            }
            _ => return Err(refused),
        }
        match mission.status {
            MissionStatus::Cancelled => Err("mission_cancelled".into()),
            MissionStatus::Done => Err("mission_closed".into()),
            _ => Ok((mission.id.clone(), Some(caller))),
        }
    }

    /// The mission a command from `actor` acts on: the one it names, which
    /// it must conduct, or the one it conducts. `changing` refuses a mission
    /// that is closed, since a plan or a node of one moves only once it is
    /// reopened.
    /// The shelved mission a command needs read back, if it names one:
    /// where its file and, for a reopen, its history are, read off the lock
    /// (`Core::mission_command`).
    pub(crate) fn shelved_files(
        &self,
        command: &MissionCommand,
    ) -> Option<crate::mission_store::ShelfRead> {
        let (id, history) = match command {
            MissionCommand::Show { mission, node } => (mission.as_ref().or(node.as_ref())?, false),
            MissionCommand::Reopen { mission: Some(id) } => (id, true),
            _ => return None,
        };
        self.missions.book.shelf(id)?;
        let dir = self.missions.store.as_ref()?.dir().to_path_buf();
        let events = history
            .then(|| {
                self.missions
                    .event_store
                    .as_ref()
                    .map(|store| store.dir().to_path_buf())
            })
            .flatten();
        Some(crate::mission_store::ShelfRead {
            id: id.clone(),
            dir,
            events,
            barrier: self
                .missions
                .event_store
                .as_ref()
                .map(|store| store.read_barrier()),
        })
    }

    fn shelved_unreadable(&self, id: &str, reason: &str) -> String {
        crate::diagnostic!(json!({
            "component": "missions", "kind": "missions.shelved_unreadable",
            "mission": id, "message": reason,
        }));
        "mission_unavailable".into()
    }

    /// Takes shelved mission `id` back into the book for its Conductor's
    /// reopen, with its history, so the reopen and every later change go on
    /// from what its file held. Refused as the reopen would refuse the
    /// mission, so a refusal leaves it shelved.
    fn unshelve_mission(
        &mut self,
        id: &str,
        actor: &Actor,
        visiting: Option<Result<Visiting, String>>,
    ) -> Result<(), String> {
        if self.missions.book.shelf(id).is_none() {
            return Ok(());
        }
        let Some(read) = visiting else {
            return Err("mission_closed".into());
        };
        let Visiting { mission, history } =
            read.map_err(|reason| self.shelved_unreadable(id, &reason))?;
        if mission.id != id {
            return Err(self.shelved_unreadable(id, "holds another mission"));
        }
        if !mission.conductor.actor.same_identity(actor) {
            return Err("mission_not_conductor".into());
        }
        if mission.status == MissionStatus::Cancelled {
            return Err("mission_cancelled".into());
        }
        if self.missions.book.conducted_open(actor).is_some() {
            return Err("mission_already_conducting".into());
        }
        let book = &mut self.missions.book;
        book.shelved.retain(|line| line.id != id);
        let at = book.missions.partition_point(|kept| {
            crate::missions::mission_number(&kept.id) < crate::missions::mission_number(id)
        });
        book.missions.insert(at, mission);
        if let Some(log) = history {
            self.missions
                .events
                .insert(id.to_owned(), History::from(log.clone()));
            if let Some(store) = &self.missions.event_store {
                store.adopt(id, log);
            }
            self.missions.events_edit = self.missions.events_edit.wrapping_add(1);
        }
        crate::diagnostic!(json!({
            "component": "missions", "kind": "missions.unshelved", "mission": id,
        }));
        Ok(())
    }

    fn conducted_mission(
        &self,
        actor: &Actor,
        named: Option<&str>,
        changing: bool,
    ) -> Result<String, String> {
        let mission = match named {
            Some(id) => match self.missions.book.get(id) {
                Some(mission) => mission,
                // Only `show` and `reopen` read a shelved mission back.
                None => {
                    return Err(match self.missions.book.shelf(id) {
                        Some(line) if line.status == MissionStatus::Cancelled => {
                            "mission_cancelled".into()
                        }
                        Some(_) => "mission_closed".into(),
                        None => "mission_unknown".into(),
                    });
                }
            },
            None => self.missions.book.conducted(actor).ok_or("mission_none")?,
        };
        if !mission.conductor.actor.same_identity(actor) {
            return Err("mission_not_conductor".into());
        }
        if changing {
            match mission.status {
                MissionStatus::Cancelled => return Err("mission_cancelled".into()),
                MissionStatus::Done => return Err("mission_closed".into()),
                _ => {}
            }
        }
        Ok(mission.id.clone())
    }

    /// Mission `id`, or its node `node`, named `title` by a person from the
    /// map or `hide mission rename` (with-hide/hide#3465), `None` going back
    /// to the plan's title. A mission no screen holds any more (shelved) is
    /// refused as `mission_closed`. Whether the shown title changed.
    pub(super) fn rename_mission(
        &mut self,
        id: &str,
        node: Option<&str>,
        title: Option<&str>,
        now: u64,
    ) -> Result<bool, String> {
        let Some(mission) = self.missions.book.get_mut(id) else {
            return Err(if self.missions.book.shelf(id).is_some() {
                "mission_closed".into()
            } else {
                "mission_unknown".into()
            });
        };
        let changed = crate::missions::rename(mission, node, title, now)?;
        if changed {
            self.save_missions();
            self.note_feature_used(crate::product_analytics::Feature::MissionRename);
        }
        Ok(changed)
    }

    /// The map's rename, answered on `status.mission_rename` with the
    /// refusal the field words.
    pub(super) fn mission_rename_event(
        &mut self,
        payload: super::events::MissionRenamePayload,
    ) -> bool {
        let now = super::memory::now_ms();
        let done = self.rename_mission(
            &payload.mission,
            payload.node.as_deref(),
            payload.title.as_deref(),
            now,
        );
        if let Err(code) = &done {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.rename_refused",
                "mission": payload.mission, "node": payload.node, "code": code,
            }));
        }
        self.snapshot.status.mission_rename = Some(crate::model::MissionRenameSnapshot {
            request_id: payload.request_id,
            phase: if done.is_ok() {
                crate::model::RenamePhase::Succeeded
            } else {
                crate::model::RenamePhase::Failed
            },
            reason: done.err(),
        });
        true
    }

    pub(super) fn reopen_mission(&mut self, id: &str, now: u64) -> Result<bool, String> {
        let target = self.missions.book.get(id).ok_or("mission_unknown")?;
        match target.status {
            MissionStatus::Cancelled => return Err("mission_cancelled".into()),
            MissionStatus::Planning | MissionStatus::Running => return Ok(false),
            MissionStatus::Done | MissionStatus::MergeWait => {}
        }
        // Its Conductor's commands and starts name no mission and mean the
        // one open mission it conducts, so it never has two.
        if self
            .missions
            .book
            .conducted_open(&target.conductor.actor)
            .is_some_and(|open| open.id != id)
        {
            return Err("mission_already_conducting".into());
        }
        // Work reopened can go on the same branches, so what was read in
        // main, or is being read now, is read again (B17).
        self.missions.outside.reopened(id, &self.missions.book);
        let target = self.missions.book.get_mut(id).ok_or("mission_unknown")?;
        target.status = MissionStatus::Running;
        target.closed_at_unix_ms = None;
        target.reopened_on = Some(target.node_marks());
        for node in target.nodes.iter_mut() {
            node.in_main = None;
            node.branch_ahead = None;
        }
        target.updated_at_unix_ms = now;
        // Work from the mission's previous incarnation cannot complete into
        // this reopened one, even when every node and display id is reused.
        self.missions.stills.reopen_mission(id);
        // A closed mission's roles stayed on the registrations that ran
        // them; now that it runs again, the ones that moved on in their panes
        // while it was closed (its Conductor's, its workers', its checkers'
        // and its lines' recorders) follow, as an open mission's do on the
        // ledger that hands them over, so its commands judge and wake the
        // agents running now. Every way in (the command, a merge that reopens
        // it, an answered question) reopens here, after the shelf gave the
        // mission back to the book.
        self.follow_successors();
        Ok(true)
    }

    /// Hands the workers of `mission`, and every other child of the
    /// registration `former` that conducted it, to the registration that
    /// took it over, so the heir's retry of a start finds the worker it
    /// made, and the children's reports and watches reach the Conductor
    /// there now. It is queued before the takeover answers, so it lands
    /// before any command the heir sends next. `hide mission take` registers
    /// the heir before it asks (`Command::RegisterSelf`), and a conversation
    /// brought back in a pane with no registration is registered as it moves
    /// (`adopt_mission_workers_as_heir`); a heir with no registration still
    /// is handed the mission's workers when it registers to start one
    /// (`coordination`, the reserve).
    fn adopt_mission_workers(
        &self,
        mission: &str,
        conductor: Option<&str>,
        former: Option<&str>,
    ) -> Result<(), String> {
        let Some(conductor) = conductor else {
            return Ok(());
        };
        self.post_adoption(
            mission,
            crate::coordination::Mutation::AdoptMissionWorkers {
                mission: mission.to_owned(),
                conductor: conductor.to_owned(),
                former: former.map(str::to_owned),
            },
        )
    }

    /// Registers `heir`, the pane a Conductor's conversation came back in
    /// with no registration of its own, and hands it the children of the
    /// registration `former` that conducted `mission`, in one change of the
    /// store queued before any command the pane sends next.
    fn adopt_mission_workers_as_heir(
        &self,
        mission: &str,
        heir: crate::coordination::AgentRecord,
        former: &str,
    ) -> Result<(), String> {
        self.post_adoption(
            mission,
            crate::coordination::Mutation::AdoptMissionWorkersAsHeir {
                mission: mission.to_owned(),
                heir: Box::new(heir),
                former: former.to_owned(),
            },
        )
    }

    fn post_adoption(
        &self,
        mission: &str,
        mutation: crate::coordination::Mutation,
    ) -> Result<(), String> {
        if self.delivery_client.is_none() {
            // A runtime without a store (a test) has no workers to hand.
            return Ok(());
        }
        let (client, authority, actor) = self.hide_delivery(CONDUCTOR_ROLE)?;
        client
            .post(crate::delivery::worker::Effect::Agents {
                authority,
                actor,
                mutation: Box::new(mutation),
            })
            .inspect_err(|code| {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.adopt_failed",
                    "mission": mission, "code": code,
                }));
            })
    }

    /// The registration of the agent the core observes in `pane` of
    /// `device`, in the shape a take or a spawn's parent registers the
    /// caller (`coordination::executor::registration`), from the session
    /// the engine published (`payload`) rather than an engine read under
    /// the lock: none while the observation names no scope or the engine no
    /// session for it.
    pub(super) fn heir_record(
        &self,
        device: &str,
        pane: &str,
        payload: &crate::sidebar::SessionSnapshotPayload,
        project: Option<String>,
    ) -> Option<crate::coordination::AgentRecord> {
        let observation = self.delivery_observations.get(pane)?;
        let agent = payload
            .agents
            .iter()
            .find(|agent| agent.pane_id.as_deref() == Some(observation.raw_pane_id.as_str()))?;
        self.observed_registration(
            device,
            observation,
            agent.agent_session.as_ref(),
            agent.name.clone(),
            project,
        )
    }

    /// Hands each role in the open missions whose registration ended with an
    /// agent after it in its pane (`coordination::succeed`, PRD
    /// letters-missions-simplify B2) to the live registration that runs in
    /// its place now (`coordination::live_successor`): a mission's
    /// Conductor, a node's worker, a line's checker and the recorder of a
    /// line, which a node with no worker bound reads its last worker from. It reads only what
    /// the ledger and the mission book hold, so a role a stop left behind
    /// between the ledger's save and the book's follows on the next start,
    /// whichever of the two loads first. A closed mission keeps who ran it
    /// until it is reopened (`reopen_mission`).
    pub(super) fn follow_successors(&mut self) {
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return;
        };
        let ledger = std::sync::Arc::clone(ledger);
        let mut held = std::collections::BTreeSet::new();
        for mission in self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.status.open())
        {
            held.extend(self.registration_of(&mission.conductor));
            for node in mission.nodes() {
                held.extend(node.agent_id.clone());
                for criterion in &node.criteria {
                    held.extend(criterion.by.as_ref().and_then(|by| by.agent_id.clone()));
                    held.extend(
                        criterion
                            .checkers
                            .iter()
                            .filter_map(|checker| checker.agent_id.clone()),
                    );
                }
            }
        }
        for former in held {
            let successor = match crate::coordination::live_successor(&ledger, &former) {
                Some(Ok(record)) if record.id != former => record.id.clone(),
                _ => continue,
            };
            self.follow_successor(&former, &successor);
        }
    }

    /// Hands the roles registration `former` held in the open missions to
    /// `successor`, the live registration in its place.
    fn follow_successor(&mut self, former: &str, successor: &str) {
        let Some(record) = self.delivery_ledger.as_ref().ok().and_then(|ledger| {
            ledger
                .agents
                .iter()
                .find(|record| record.id == successor && !record.ended)
                .cloned()
        }) else {
            return;
        };
        let now = crate::delivery::worker::now();
        let conducted: Vec<String> = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| {
                mission.status.open()
                    && self.registration_of(&mission.conductor).as_deref() == Some(former)
            })
            .map(|mission| mission.id.clone())
            .collect();
        let mut moved = false;
        for id in &conducted {
            let conductor =
                self.conductor_of(&record.machine, &record.actor.pane_id, record.actor.clone());
            if let Some(mission) = self.missions.book.get_mut(id) {
                mission.turn_answers.clear();
                mission.conductor = conductor;
                mission.updated_at_unix_ms = now;
                moved = true;
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.conductor_succeeded",
                    "mission": id, "agent_id": former, "successor": successor,
                }));
            }
        }
        let bound = |agent: &mut Option<String>| {
            let held = agent.as_deref() == Some(former);
            if held {
                *agent = Some(successor.to_owned());
            }
            held
        };
        for mission in self
            .missions
            .book
            .missions
            .iter_mut()
            .filter(|mission| mission.status.open())
        {
            for node in mission.nodes.iter_mut() {
                moved |= bound(&mut node.agent_id);
                for criterion in &mut node.criteria {
                    // The recorder too: a node with no worker bound reads its
                    // last worker from it (`missions::apply_patch`).
                    if let Some(by) = criterion.by.as_mut() {
                        moved |= bound(&mut by.agent_id);
                    }
                    for checker in &mut criterion.checkers {
                        moved |= bound(&mut checker.agent_id);
                    }
                }
            }
        }
        moved |= self.halt_follow_successor(former, successor);
        if moved {
            self.save_missions();
        }
        for id in conducted {
            self.note_conductor_arrived(&id, now);
        }
    }

    /// The registration `conductor` conducted under: the one the mission
    /// names, else the latest the ledger, the core's copy in memory, holds
    /// for its pane and session, ended or not, since its children still name
    /// it as their parent. A Conductor registers at its first start, after
    /// it made the mission, so the mission often names none.
    pub(super) fn registration_of(&self, conductor: &Conductor) -> Option<String> {
        conductor.agent_id.clone().or_else(|| {
            self.delivery_ledger
                .as_ref()
                .ok()?
                .agents
                .iter()
                .rev()
                .find(|record| record.actor.same_identity(&conductor.actor))
                .map(|record| record.id.clone())
        })
    }

    /// Refuses a mission's create or take from a session a Hide Bot thread
    /// keeps (PRD bot-thread-conductor D-11, B24): its row's owner, as the
    /// core lays it once for every reader (`Runtime::lay_bot_work`,
    /// with-hide/hide#3930), says the thread answers it, which covers a
    /// session the thread started, what that delegated and a start still owed
    /// its registration. The thread conducts the missions it starts directly.
    fn refuse_thread_session(&self, actor: &Actor) -> Result<(), String> {
        let kept = self
            .agent_row(&actor.pane_id)
            .and_then(|row| row.bot_owner.as_ref());
        match kept {
            Some(owner) => Err(crate::coordination::refusal(
                "mission_thread_session",
                &Actor::desk_thread(owner.thread, self.node.as_str()).pane_id,
            )),
            None => Ok(()),
        }
    }

    /// The live registration `actor` holds, as `conductor_of` names it.
    fn live_registration(&self, actor: &Actor) -> Option<String> {
        self.delivery_ledger
            .as_ref()
            .ok()?
            .agents
            .iter()
            .rev()
            .find(|record| !record.ended && record.actor.same_identity(actor))
            .map(|record| record.id.clone())
    }

    /// The open mission Hide Bot thread `thread` conducts names the session
    /// and profile the thread runs now, read again when its seat's session
    /// opens (PRD bot-thread-conductor D-20): a create its process sent
    /// before that (it acts from its bind) recorded the line's, and a seat
    /// whose resume failed runs a new session.
    pub(in crate::runtime) fn follow_thread_conductor(&mut self, thread: u64) {
        let actor = Actor::desk_thread(thread, self.node.as_str());
        let Some(id) = self
            .missions
            .book
            .conducted_open(&actor)
            .map(|mission| mission.id.clone())
        else {
            return;
        };
        let (session, profile, profile_unknown) = self.desk_thread_run(thread);
        let Some(mission) = self.missions.book.get_mut(&id) else {
            return;
        };
        let conductor = &mut mission.conductor;
        if session.is_none()
            || (conductor.session == session
                && conductor.profile == profile
                && conductor.profile_unknown == profile_unknown)
        {
            return;
        }
        conductor.session = session;
        conductor.profile = profile;
        conductor.profile_unknown = profile_unknown;
        mission.updated_at_unix_ms = crate::delivery::worker::now();
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.conductor_session_followed",
            "mission": id, "thread": thread,
        }));
        self.save_missions();
    }

    fn conductor_of(&self, device: &str, pane: &str, actor: Actor) -> Conductor {
        let agent_id = self.live_registration(&actor);
        // A Hide Bot thread conducts as itself: its registration, made
        // before the create (hided's `RegisterSelf`), and its line's session
        // and profile (PRD bot-thread-conductor D-20).
        if let Some(thread) = self.conductor_thread(&actor) {
            let (session, profile, profile_unknown) = self.desk_thread_run(thread);
            return Conductor {
                actor,
                session,
                agent_id,
                profile,
                profile_unknown,
            };
        }
        let session = self
            .machine_agents(device)
            .iter()
            .find(|agent| {
                crate::address::same_pane(self.node.as_str(), device, &agent.pane_id, pane)
            })
            .and_then(|agent| {
                Some(crate::links::ledger::SessionIdentity {
                    device_id: device.to_owned(),
                    agent: hide_session::Agent::from_kind(&agent.agent_kind)?
                        .as_str()
                        .to_owned(),
                    session_id: agent.session_id.clone()?,
                })
            })
            // The pane's row can lag its session; the caller's own native
            // identity, which every mission command requires, names it too,
            // so the mission always has the session it is deleted with.
            .or_else(|| {
                Some(crate::links::ledger::SessionIdentity {
                    device_id: device.to_owned(),
                    agent: hide_session::Agent::from_kind(&actor.kind)?
                        .as_str()
                        .to_owned(),
                    session_id: actor.session.clone()?,
                })
            });
        // The profile its pane's launch record says the session started
        // with, by the rule a child's start reads its parent's.
        let (profile, profile_unknown) = match self.caller_launch_profile(&actor, &actor.kind) {
            crate::launch::Parent::Profile(profile) => (Some(profile), false),
            crate::launch::Parent::Default | crate::launch::Parent::None => (None, false),
            crate::launch::Parent::Unknown => (None, true),
        };
        Conductor {
            actor,
            session,
            agent_id,
            profile,
            profile_unknown,
        }
    }

    /// The profile a resume of the session `payload` names by its id alone
    /// (이어받기, PRD mission-tool D-11) runs with when a mission's
    /// Conductor record names that session on that machine: the one the
    /// record kept, `None` for the built-in default (PRD agent-profiles
    /// D-27); no record that knows its profile names it is `Ok(None)`.
    /// Records that name it with different profiles answer none of them.
    pub(super) fn conductor_resume_profile(
        &self,
        payload: &super::events::AgentStartInCheckoutPayload,
    ) -> Result<Option<Option<crate::launch::LaunchProfile>>, &'static str> {
        let Some(session_id) = payload.resume_session_id.as_deref() else {
            return Ok(None);
        };
        // A resume that names its file is the file's (`SessionAccount`).
        if payload
            .resume_session_path
            .as_deref()
            .is_some_and(|path| !path.is_empty())
        {
            return Ok(None);
        }
        let Some(agent) = hide_session::Agent::from_kind(&payload.provider) else {
            return Ok(None);
        };
        let device = payload
            .device_id
            .as_deref()
            .filter(|device| !device.is_empty())
            .unwrap_or(self.node.as_str());
        let mut found: Option<&Option<crate::launch::LaunchProfile>> = None;
        // A record that does not know its Conductor's profile says nothing
        // of it; the session's machine answers then.
        for conductor in self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| &mission.conductor)
            .filter(|conductor| {
                !conductor.profile_unknown
                    && conductor.session.as_ref().is_some_and(|session| {
                        session.device_id == device
                            && session.agent == agent.as_str()
                            && session.session_id == session_id
                    })
            })
        {
            match found {
                Some(profile) if *profile != conductor.profile => {
                    return Err("agent_start.invalid_resume");
                }
                _ => found = Some(&conductor.profile),
            }
        }
        Ok(found.cloned())
    }

    /// What GitHub says now of pull request `number` in `mission`'s
    /// project, as a node remembers it; none before a current read holds it.
    /// The unit of the host `mission`'s project is read from, whose words
    /// its letters take (`MR !12`, `glab mr create`); GitHub's while no host
    /// has answered for the project.
    #[cfg(test)]
    pub(super) fn mission_unit(
        &self,
        mission: &Mission,
    ) -> &'static dyn crate::code_host::CodeHost {
        self.repo_unit(mission, &mission.project)
    }

    /// The unit of the host of the repository at `root` of `mission`'s
    /// (PRD mission-multi-repo D-20); GitHub's while no host has answered
    /// for it.
    pub(super) fn repo_unit(
        &self,
        mission: &Mission,
        root: &str,
    ) -> &'static dyn crate::code_host::CodeHost {
        self.github_project_on(&mission.device_id, root).map_or(
            &crate::github::host::GITHUB as &dyn crate::code_host::CodeHost,
            |project| project.status.unit(),
        )
    }

    /// The unit of the host of the repository node `key` of `mission` works
    /// in, whose words its letters take; the home's for a key it does not
    /// hold.
    pub(super) fn node_unit(
        &self,
        mission: &Mission,
        key: &str,
    ) -> &'static dyn crate::code_host::CodeHost {
        let root = mission
            .node(key)
            .and_then(|node| mission.node_repository(node))
            .map_or_else(|| mission.project.clone(), |repository| repository.root);
        self.repo_unit(mission, &root)
    }

    /// Pull request `number` of the repository `node` works in as its host's
    /// unit names it: the read's own reference, else the one the unit makes
    /// from the repository the read named (`!12` on gitlab.com).
    pub(super) fn node_reference(
        &self,
        mission: &Mission,
        node: Node<'_>,
        number: u32,
    ) -> Option<crate::code_host::ChangeRequestRef> {
        self.mission_reads(mission)
            .of(node)
            .and_then(|read| {
                read.pull_requests
                    .iter()
                    .find(|pull| pull.number == number)?
                    .reference
                    .clone()
            })
            .or_else(|| {
                let root = mission.node_repository(node)?.root;
                let (host, repository) = self.repo_home(mission, &root)?;
                Some(crate::code_host::change_request(
                    host.unit(),
                    repository.clone(),
                    number,
                ))
            })
    }

    /// What the code host says now of pull request `number` of the
    /// repository `node` works in, as a node remembers it; none before a
    /// current read holds it.
    pub(super) fn pull_seen(
        &self,
        mission: &Mission,
        node: Node<'_>,
        number: u32,
    ) -> Option<PrSeen> {
        self.mission_pulls(mission)
            .of(node)?
            .pull_requests
            .iter()
            .find(|pull| pull.number == number)
            .map(seen_of)
    }

    /// Whether the Conductor `actor` names is there to take the mission's
    /// input (PRD bot-thread-conductor D-02): a pane Conductor while its
    /// pane runs the same identity, a Hide Bot thread while Hide Bot is on
    /// and the thread stands, seat or none (`Runtime::desk_conducts`). The
    /// one presence every reader asks (the safety net, take-over, the
    /// answer's intake, the map's `Conductor 없음`).
    pub(crate) fn conductor_present(&self, actor: &Actor) -> bool {
        if let Some(thread) = self.conductor_thread(actor) {
            return self.desk_conducts(thread);
        }
        self.delivery_observations
            .get(&actor.pane_id)
            .is_some_and(|observation| observation.actor.same_identity(actor))
    }

    /// Whether the Conductor `actor` names takes the operator's answer from
    /// the map, a card or a phone (D-02, D-08): a thread always, as its next
    /// turn's input; a pane only when its agent is one the doorbell types
    /// into, the last step that writes into a pane.
    pub(crate) fn conductor_takes_answers(&self, actor: &Actor) -> bool {
        self.conductor_thread(actor).is_some()
            || crate::delivery::doorbell::rings(
                &actor.kind,
                self.delivery_observations.get(&actor.pane_id),
            )
    }

    /// An open mission whose Conductor's pane is gone and whose Conductor's
    /// conversation now runs in another pane of the same device conducts
    /// from that pane, as `hide mission take` would make it, its workers
    /// handed over and its waiting wakes sent (PRD mission-tool D-11, B14).
    /// The conversation comes back through 이어받기, Reopen closed, a wake
    /// or the operator's own resume alike, so the move follows the session
    /// rather than the button that resumed it. A resumed conversation gets
    /// no prompt of its own, so a `resumed` wake tells it to go on.
    pub(super) fn follow_resumed_conductors(
        &mut self,
        device: &str,
        payload: &crate::sidebar::SessionSnapshotPayload,
    ) {
        self.settle_waiting_handovers(device, payload, crate::delivery::worker::now());
        let moves: Vec<(String, String, Actor)> = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| {
                mission.status.open()
                    && mission.device_id == device
                    && !self.conductor_present(&mission.conductor.actor)
            })
            .filter_map(|mission| {
                let session = mission.conductor.session.as_ref()?;
                let row = self.machine_agents(device).iter().find(|agent| {
                    agent.session_id.as_deref() == Some(session.session_id.as_str())
                        && hide_session::Agent::from_kind(&agent.agent_kind)
                            .is_some_and(|kind| kind.as_str() == session.agent)
                })?;
                // A device row already carries its scoped id, which stands as it is.
                let pane = crate::address::named_pane_id(self.node.as_str(), device, &row.pane_id);
                let actor = self.delivery_observations.get(&pane)?.actor.clone();
                // A pane that already conducts another open mission keeps it.
                self.missions
                    .book
                    .conducted_open(&actor)
                    .is_none()
                    .then(|| (mission.id.clone(), pane, actor))
            })
            .collect();
        if moves.is_empty() {
            return;
        }
        let now = crate::delivery::worker::now();
        let mut moved = false;
        for (id, pane, actor) in moves {
            let mut conductor = self.conductor_of(device, &pane, actor);
            let Some(mission) = self.missions.book.get_mut(&id) else {
                continue;
            };
            // The conversation that came back is the one the record named:
            // a pane whose own record does not say its profile keeps what
            // the mission knew of the one the conversation started with.
            if conductor.profile_unknown && conductor.session == mission.conductor.session {
                conductor.profile = mission.conductor.profile.clone();
                conductor.profile_unknown = mission.conductor.profile_unknown;
            }
            let former = std::mem::replace(&mut mission.conductor, conductor);
            mission.updated_at_unix_ms = now;
            // A move made while the last one still waited for its carry
            // hands over that wait's former registration: the pane it left
            // was never registered, so the ledger names none for it.
            let waiting = self.missions.waiting_handovers.remove(&id);
            let former_registration = self
                .registration_of(&former)
                .or_else(|| waiting.as_ref().map(|wait| wait.former.clone()));
            let handed = self.hand_over(
                &id,
                device,
                &pane,
                payload,
                former_registration.as_deref(),
                (now, true),
            );
            if let Some(wait) = waiting {
                if handed.is_ok() {
                    log_dropped_handover(&id, &wait, "moved");
                } else {
                    self.missions.waiting_handovers.insert(id.clone(), wait);
                }
            }
            if let Ok(outcome) = &handed {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.handover",
                    "mission": id, "pane": pane, "agent_id": former_registration,
                    "outcome": outcome.name(),
                }));
            }
            if let Err(code) = handed {
                // Not moved, so the next sight of the pane tries again.
                if let Some(mission) = self.missions.book.get_mut(&id) {
                    mission.conductor = former;
                }
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.conductor_resume_failed",
                    "mission": id, "pane": pane, "code": code,
                }));
                continue;
            }
            if let Some(mission) = self.missions.book.get_mut(&id) {
                mission.turn_answers.clear();
                record_wake(mission, String::new(), None, WakeEvent::Resumed, None, None);
            }
            self.note_conductor_arrived(&id, now);
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.conductor_resumed",
                "mission": id, "pane": pane,
            }));
            moved = true;
        }
        if moved {
            self.save_missions();
        }
    }

    /// Hands the children of `former`, the registration the mission's last
    /// Conductor conducted under, to `pane` of `device`, where the mission
    /// moved because its Conductor's conversation came back there (B43):
    /// to the pane's own registration when it has one; to `former` itself,
    /// by waiting, while a wake, an archive resume, Reopen closed or a store
    /// move carries `former` to that very pane, since a registration made
    /// first would take the pane and the store would refuse the carry; else
    /// to a registration made for the pane now from the session the engine
    /// published (`payload`), as a take registers its caller, so its first
    /// `hide agent end` already holds, the workers of a mission that closes
    /// later included.
    fn hand_over(
        &mut self,
        mission: &str,
        device: &str,
        pane: &str,
        payload: &crate::sidebar::SessionSnapshotPayload,
        former: Option<&str>,
        (now, may_wait): (u64, bool),
    ) -> Result<Handover, String> {
        let registered = self
            .delivery_observations
            .get(pane)
            .and_then(|observation| self.live_registration(&observation.actor));
        let Some(former) = former else {
            if registered.is_none() {
                return Ok(Handover::Nothing);
            }
            return self
                .adopt_mission_workers(mission, registered.as_deref(), None)
                .map(|()| Handover::Adopted);
        };
        if let Some(registered) = registered {
            if registered == former {
                return Ok(Handover::Carried);
            }
            return self
                .adopt_mission_workers(mission, Some(&registered), Some(former))
                .map(|()| Handover::Adopted);
        }
        if may_wait && self.registration_continues(former, device, pane) {
            // Leaves when the carry is no longer on its way or an hour has
            // passed (`settle_waiting_handovers`), or when the mission moves
            // again or is taken.
            self.missions.waiting_handovers.insert(
                mission.to_owned(),
                WaitingHandover {
                    former: former.to_owned(),
                    pane: pane.to_owned(),
                    since_unix_ms: now,
                },
            );
            return Ok(Handover::Waits);
        }
        // The checkout the mission was made in is the registration's project,
        // as a take's caller registers its own.
        let project = self
            .missions
            .book
            .get(mission)
            .map(|mission| mission.checkout_path.clone());
        match self.heir_record(device, pane, payload, project) {
            Some(heir) => self
                .adopt_mission_workers_as_heir(mission, heir, former)
                .map(|()| Handover::Registered),
            None => Ok(Handover::Unregistered),
        }
    }

    /// A hand-over that waited for a carry to its pane (`hand_over`) is
    /// made once the carry is no longer on its way: the carried registration
    /// holds the pane and the children already (`carried`), or the carry
    /// ended without it and the pane is registered or adopts then; past
    /// `HANDOVER_WAIT_LIMIT_MS` it is made without the carry, as if the carry
    /// had ended (`timed_out`). The entry leaves here, also for a mission no
    /// longer in the book, or when the mission moves again or is taken; a
    /// mission that closes meanwhile keeps it, so its workers are not left
    /// behind. One `is_empty` check while nothing waits; otherwise the
    /// carries are read from the core's own maps, and the ledger only once a
    /// wait ends. `now` is the pass's clock.
    pub(super) fn settle_waiting_handovers(
        &mut self,
        device: &str,
        payload: &crate::sidebar::SessionSnapshotPayload,
        now: u64,
    ) {
        if self.missions.waiting_handovers.is_empty() {
            return;
        }
        let ended: Vec<(String, &'static str)> = self
            .missions
            .waiting_handovers
            .iter()
            .filter_map(|(id, wait)| {
                let Some(mission) = self.missions.book.get(id) else {
                    return Some((id.clone(), "mission_gone"));
                };
                if mission.device_id != device {
                    return None;
                }
                if !self.registration_continues(&wait.former, device, &wait.pane) {
                    return Some((id.clone(), "carry_ended"));
                }
                (now.saturating_sub(wait.since_unix_ms) >= HANDOVER_WAIT_LIMIT_MS)
                    .then(|| (id.clone(), "timed_out"))
            })
            .collect();
        for (id, why) in ended {
            let Some(wait) = self.missions.waiting_handovers.remove(&id) else {
                continue;
            };
            if self.missions.book.get(&id).is_none() {
                log_dropped_handover(&id, &wait, why);
                continue;
            }
            let outcome = self.hand_over(
                &id,
                device,
                &wait.pane,
                payload,
                Some(&wait.former),
                (now, false),
            );
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.handover_settled",
                "mission": id, "pane": wait.pane, "agent_id": wait.former, "reason": why,
                "outcome": outcome.as_ref().map_or("failed", |outcome| outcome.name()),
            }));
            if outcome.is_err() {
                // Asked again at the next pass.
                self.missions.waiting_handovers.insert(id, wait);
            }
        }
    }

    /// The admission of a spawn `actor` asks for (B4, B8, B11, B12): none
    /// when it conducts no open mission, a refusal while its plan is not
    /// approved, when the worker would run on another machine than the
    /// project's that may not run it (`admit_elsewhere`),
    /// and otherwise the mission whose cap the ledger checks.
    /// Why the node `intent` names in `mission` may not start now, if it
    /// may not (`NodeState::start_refusal`): its worker's spawn is refused
    /// at its admission and again where its place is reserved
    /// (`delivery::worker`).
    pub(crate) fn mission_intent_refusal(&self, mission: &str, intent: &str) -> Option<String> {
        self.missions
            .book
            .get(mission)
            .and_then(|mission| mission.intent_node(intent))
            .and_then(|node| node.start_refusal())
    }

    /// The project a mission made in `checkout` on `device` belongs to, and
    /// whether it is a plain folder: the repository root the worktree
    /// catalog holds the checkout under, else the checkout itself when its
    /// machine read it as a plain folder (with-hide/hide#2478); none while
    /// neither is known.
    fn mission_project_of(&self, device: &str, checkout: &str) -> Option<(String, bool)> {
        if let Some(project) = self.catalog_project_of(device, checkout) {
            return Some((project.root_path.clone(), false));
        }
        (self.checkout_kind(device, checkout) == Some(super::projects::CheckoutKind::Folder))
            .then(|| (checkout.to_owned(), true))
    }

    /// The branch a mission made in `checkout` of `project` sends its
    /// results to (PRD mission-destination D-02, D-42): the branch that
    /// checkout has out, as the worktree catalog last read it; for a
    /// detached checkout, or one the catalog does not list, the project's
    /// default branch; none while even that is not read, which stands for
    /// the default branch whenever it is asked.
    fn checkout_destination(&self, device: &str, project: &str, checkout: &str) -> Option<String> {
        let listed = self.project_worktrees_on(device, project)?;
        listed
            .worktrees
            .iter()
            .find(|worktree| worktree.path == checkout)
            .and_then(|worktree| worktree.branch.clone())
            .or_else(|| listed.base_branch.clone())
    }

    /// Desk is private to the core running it. A node can name a Git
    /// repository in its plan or when starting its worker with `--repo`.
    fn check_mission_repository(&self, device: &str, key: &str, root: &str) -> Result<(), String> {
        if device == self.node.as_str() && self.desk_folder_holds(root) {
            return Err(crate::coordination::refusal(
                "mission_repo_unknown",
                &format!("{key} ({root}): inside Hide Bot's folder"),
            ));
        }
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn mission_spawn_admission(
        &self,
        actor: &Actor,
        machine: Option<&str>,
        intent: &str,
        briefed: bool,
    ) -> Result<Option<MissionAdmission>, String> {
        self.mission_spawn_admission_in(actor, machine, intent, briefed, None)
    }

    /// `mission_spawn_admission` of a spawn into `place`, the folder it
    /// names or Hide chose for it: on another machine, a node's worker's
    /// must be a clone of its node's repository (review S5).
    pub(crate) fn mission_spawn_admission_in(
        &self,
        actor: &Actor,
        machine: Option<&str>,
        intent: &str,
        briefed: bool,
        place: Option<&str>,
    ) -> Result<Option<MissionAdmission>, String> {
        let Some(mission) = self.missions.book.conducted_open(actor) else {
            return Ok(None);
        };
        if mission.status == MissionStatus::Planning {
            return Err("mission_not_started".into());
        }
        if let Some(halt) = &mission.halt {
            return Err(crate::mission_halt::start_refusal(halt));
        }
        let node = mission.intent_node(intent);
        // A node's worker starts on its brief, or stands at an empty prompt
        // until a person types: a letter cannot wake a session that has not
        // run its first turn (delivery.md, session_unread).
        if !briefed && node.is_some() {
            return Err("mission_brief_missing".into());
        }
        // A held node's worker waits for the hold to be lifted, and one
        // behind a start gate for the operator's pass, as a start by `hide
        // mission node` does (`apply_patch`).
        if let Some(refused) = node.and_then(|node| node.start_refusal()) {
            return Err(refused);
        }
        let worker_machine = machine.unwrap_or(actor.device_id.as_str());
        if let (Some(node), Some(path)) = (node, place)
            && !(mission.plain_folder
                && worker_machine == mission.device_id
                && path == mission.checkout_path)
        {
            self.check_mission_repository(worker_machine, &node.key, path)?;
        }
        if worker_machine != mission.device_id {
            self.admit_elsewhere(
                mission,
                worker_machine,
                node,
                place.filter(|_| node.is_some()),
                true,
            )?;
        }
        // A node's worker starts in its node's repository, from that
        // repository's destination (PRD mission-multi-repo D-9, B-6); any
        // other spawn of the Conductor's from the home's. A worker on
        // another machine was admitted above as the same GitHub repository;
        // one on the mission's machine is judged by the spawn against the
        // repository itself (`project`), which a path's text cannot answer.
        // A node in a plain folder names no repository yet; its worker's is
        // recorded when it is bound (D-19).
        let repository = match node {
            Some(node) => mission.node_repository(node),
            None => mission.repositories().into_iter().next(),
        }
        .filter(|repository| repository.git);
        // A node's worker's folder on the mission's machine is its node's
        // repository's, whatever the mission: a folder Hide reads as a
        // checkout of another repository is refused here, and one it does not
        // read is judged by the spawn by its Git directory.
        if let (Some(repository), Some(place), Some(node)) = (repository.as_ref(), place, node)
            && worker_machine == mission.device_id
            && match self.folder_repository(&mission.device_id, place) {
                Some(root) => root != repository.root,
                // A plain folder is no checkout of any repository.
                None => {
                    self.checkout_kind(&mission.device_id, place)
                        == Some(super::CheckoutKind::Folder)
                }
            }
        {
            return Err(crate::coordination::refusal(
                "mission_other_repository",
                &format!(
                    "{place} is not a checkout of node {}'s repository {}",
                    node.key, repository.root
                ),
            ));
        }
        // Every node worker must prove its repository before reservation.
        // Other spawns need the comparison only to choose a starting branch.
        let project = repository
            .as_ref()
            .filter(|repository| {
                worker_machine == mission.device_id
                    && (node.is_some() || repository.destination.is_some())
            })
            .map(|repository| repository.root.clone());
        Ok(Some(MissionAdmission {
            mission: mission.id.clone(),
            cap: mission.blueprint.cap,
            destination: repository.and_then(|repository| repository.destination),
            project,
            node_worker: node.is_some(),
            bot_folder: None,
            repository: node
                .filter(|_| worker_machine != mission.device_id)
                .and_then(|node| mission.node_repository(node))
                .and_then(|repository| {
                    self.github_project_on(&mission.device_id, &repository.root)?
                        .repository_id()
                        .map(str::to_owned)
                }),
            closed: self.closed_registration_ids().into_iter().collect(),
        }))
    }

    /// The operator's agent list (Settings › Models by purpose) as `hide agent
    /// catalog` and `hide mission settings` name it for whoever chooses whom
    /// to start on `machine`; nothing is refused for being outside it (PRD
    /// agent-profiles-phase2 B11, B15): each row's agent item as the
    /// operator reads it (`item`, `Claude · work`) and the `--profile` value
    /// that starts it there (`profile`, `default` for the built-in), named
    /// by `machine`'s own profile of that agent and name
    /// (`Runtime::candidate_profile`); a row `machine` has no such profile
    /// for has neither and says `profile_gone`, since no worker there can
    /// start as it.
    /// Settings › Mission as `machine` reads it: every field as kept, and
    /// the agent list named by that machine's profiles (`candidate_items`).
    /// `hide mission settings` and `hide mission create` answer it alike, so
    /// a Conductor on a device's project is never handed the core's ids.
    fn settings_view(&self, machine: &str) -> Value {
        let mut settings = json!(self.snapshot.ui_state.conductor_settings);
        settings["candidates"] = self.candidate_items(machine).into();
        settings
    }

    pub(super) fn candidate_items(&self, machine: &str) -> Vec<Value> {
        self.snapshot
            .ui_state
            .conductor_settings
            .candidates
            .iter()
            .map(|candidate| {
                let mut row = json!({
                    "agent": candidate.agent,
                    "model": candidate.model,
                    "effort": candidate.effort,
                    "purpose": candidate.purpose,
                });
                match self.candidate_profile(candidate, machine) {
                    Some(named) => {
                        let name = named.as_ref().map(|(_, name)| name.clone());
                        row["item"] = crate::launch::Request::new(&candidate.agent, named)
                            .shown()
                            .into();
                        row["profile"] = name.unwrap_or_else(|| "default".to_owned()).into();
                    }
                    None => row["profile_gone"] = true.into(),
                }
                row
            })
            .collect()
    }

    /// The profile a candidate names, as `machine` lists it (with-hide/hide#2589):
    /// Settings › Mission keeps it by its id on the core's machine, where
    /// the operator chose it, and a profile is the same one across machines
    /// by its agent and its name, as `hide agent catalog` and a plan name
    /// it; so it is `machine`'s profile of that agent and name, with its id
    /// there. `Some(None)` for the built-in default; `None` when the core no
    /// longer lists the profile or `machine` has none of its name.
    pub(super) fn candidate_profile(
        &self,
        candidate: &crate::missions::Candidate,
        machine: &str,
    ) -> Option<Option<(hide_agent_adapter::ProfileId, String)>> {
        let Some(id) = &candidate.profile else {
            return Some(None);
        };
        let (core_id, name) = crate::launch::listed(
            &candidate.agent,
            id,
            self.machine_profiles(self.node.as_str()),
        )?;
        if machine == self.node.as_str() {
            return Some(Some((core_id, name)));
        }
        crate::launch::chosen(&candidate.agent, &name, self.machine_profiles(machine))
            .ok()
            .map(Some)
    }

    /// The repository the read of `root`, a repository of `mission`'s,
    /// named and its host (PRD mission-multi-repo D-10, D-20): where a
    /// node's `#12` there is.
    /// The code host and repository a folder's remote addresses name, when
    /// they name one (`CodeHosts::placement_of_checkout`).
    fn place_by_remotes(
        &self,
        root: &str,
        remotes: &[String],
    ) -> Option<(crate::code_host::Host, crate::code_host::RepositoryRef)> {
        use crate::code_host::{CheckoutRemotes, Place, Placement};
        if remotes.is_empty() {
            return None;
        }
        match self.code_hosts.placement_of_checkout(
            std::path::Path::new(root),
            CheckoutRemotes::Addresses(remotes),
        ) {
            Placement::At(Place::Repository {
                host, repository, ..
            }) => Some((host, repository)),
            Placement::At(Place::Checkout { host, remotes, .. }) if remotes.len() == 1 => {
                Some((host, remotes.into_iter().next()?))
            }
            _ => None,
        }
    }

    pub(super) fn repo_home<'a>(
        &'a self,
        mission: &Mission,
        root: &str,
    ) -> Option<(crate::code_host::Host, &'a crate::code_host::RepositoryRef)> {
        let repository = self
            .github_project_on(&mission.device_id, root)?
            .repository
            .as_ref()?
            .repository
            .as_ref()?;
        Some((self.code_hosts.of(repository)?, repository))
    }

    /// The plan `plan` for `mission` with each node's issues placed
    /// (with-hide/hide#3466): the project's own as numbers, another
    /// repository's as the address its host makes, and one no host reads
    /// refused with the node (`mission_issue_invalid`), never its words.
    pub(super) fn plan_issues(
        &self,
        mission: &Mission,
        plan: &mut crate::missions::PlanInput,
        reads: &crate::mission_repos::RepoReads,
    ) -> Result<(), String> {
        let table = &mission.blueprint;
        let inputs = plan.repos.clone();
        for node in &mut plan.nodes {
            // A node's `#12` and `group/repo#12` are placed on the host of
            // the repository it works in by this plan (PRD
            // mission-multi-repo D-10, review S13): its path as this plan
            // writes it, else the table's, else a folder of its key below
            // the home; the home's host never places another repository's.
            let key = crate::workflow::planned_repos(table, node).first().cloned();
            // The path as this plan writes it is the one its read is kept by
            // (`missions::plan_paths`), a linked worktree's included.
            let (path, kept) = match &key {
                None => (None, Some(mission.project.clone())),
                Some(key) if *key == mission.home_key() => (None, Some(mission.project.clone())),
                Some(key) => {
                    let written = inputs.get(key).and_then(|input| input.path.clone());
                    // A path this plan writes is the repository's, else the
                    // table's, else a folder of its key below the home.
                    let kept = written
                        .is_none()
                        .then(|| table.repo(key).map(|repo| repo.root.clone()))
                        .flatten();
                    let path = written
                        .or_else(|| table.repo(key).map(|repo| repo.path.clone()))
                        .unwrap_or_else(|| key.clone());
                    (
                        crate::mission_repos::resolve_path(&mission.project, &path),
                        kept,
                    )
                }
            };
            // That read names the repository by its main worktree, and its
            // remotes place it on its host before any read of the
            // repository has (review S13).
            let read = path.as_deref().and_then(|path| match reads.get(path) {
                Some(crate::mission_repos::RepoRead::Repository { root, remotes, .. }) => {
                    Some((root.clone(), self.place_by_remotes(root, remotes)))
                }
                _ => None,
            });
            let root = read
                .as_ref()
                .map(|(root, _)| root.clone())
                .or(kept)
                .or(path);
            let home = root
                .as_deref()
                .and_then(|root| self.repo_home(mission, root))
                .map(|(host, repository)| (host, repository.clone()))
                .or_else(|| read.and_then(|(_, placed)| placed));
            let home = home
                .as_ref()
                .map(|(host, repository)| crate::mission_issues::Home {
                    host: *host,
                    repository,
                });
            for issue in &mut node.issues {
                *issue = crate::mission_issues::admissible(issue, home, self.code_hosts)
                    .ok_or_else(|| {
                        crate::coordination::refusal("mission_issue_invalid", &node.key)
                    })?;
            }
        }
        Ok(())
    }

    /// The plan `plan` for `mission` with each worker's and checker's
    /// profile, which a plan names by the name `--profile` takes, as its id
    /// on the mission's machine, none for the built-in default (PRD
    /// agent-profiles-phase2 D-08); a name that machine does not list for
    /// that agent is refused with the node and the name
    /// (`mission_profile_unknown`). A node that started keeps the ids its
    /// workers have, and an agent Hide does not start keeps what it names,
    /// for the plan's own check to refuse the agent.
    pub(super) fn plan_profiles(
        &self,
        mission: &Mission,
        plan: &mut crate::missions::PlanInput,
    ) -> Result<(), String> {
        let profiles = self.machine_profiles(&mission.device_id);
        for node in &mut plan.nodes {
            // A node that started keeps the items its workers and checkers
            // started with: each the plan names again, of the same agent, keeps the profile
            // id the book has, so a profile renamed or removed since does not
            // refuse a replan of work that ran.
            let kept = mission.node(&node.key).filter(|kept| kept.started());
            let workers = node
                .worker
                .iter_mut()
                .map(|worker| (worker, kept.and_then(|kept| kept.plan.worker.as_ref())))
                .chain(node.checks.iter_mut().flat_map(|check| {
                    let line = kept.and_then(|kept| {
                        kept.state
                            .criteria
                            .iter()
                            .find(|line| line.kind == check.kind.kind())
                    });
                    check.by.iter_mut().enumerate().map(move |(at, worker)| {
                        (
                            worker,
                            line.and_then(|line| line.checkers.get(at))
                                .map(|checker| &checker.worker),
                        )
                    })
                }));
            for (worker, before) in workers {
                if let Some(before) = before.filter(|before| {
                    hide_agent_adapter::canonical_kind(&before.agent)
                        == hide_agent_adapter::canonical_kind(&worker.agent)
                }) {
                    worker.profile.clone_from(&before.profile);
                    continue;
                }
                let Some(name) = worker.profile.take() else {
                    continue;
                };
                if hide_agent_adapter::start_adapter(&worker.agent).is_none() {
                    worker.profile = Some(name);
                    continue;
                }
                let (id, _) =
                    crate::launch::chosen(&worker.agent, &name.0, profiles).map_err(|_| {
                        crate::coordination::refusal(
                            "mission_profile_unknown",
                            &format!(
                                "{}: {}",
                                node.key,
                                crate::launch::shown(&worker.agent, &name.0)
                            ),
                        )
                    })?;
                worker.profile = Some(id).filter(|id| !id.is_default());
            }
        }
        Ok(())
    }

    /// Names a node's worker items in its view as `hide mission show` reads
    /// it (`shown`, the JSON of `view`): its launched worker and its planned
    /// one each get `item`, the agent with its profile's name now (the name
    /// then for a launch whose profile is gone, `profile_gone` for a planned
    /// one), and `model_label`, the name the agent shows for its model in
    /// that item's list as Hide last read it, where it differs. The screen
    /// names them from the snapshot's own lists, so the published view
    /// carries neither and is never made again for a list's read.
    fn name_worker_items(&self, mission: &Mission, view: &NodeView, shown: &mut Value) {
        let machine = view.machine.as_deref().unwrap_or(&mission.device_id);
        if let Some(launched) = &view.launched {
            let profile = launched.profile.as_ref().map(|profile| {
                crate::launch::listed(&launched.agent, &profile.id, self.machine_profiles(machine))
                    .unwrap_or_else(|| (profile.id.clone(), profile.name.clone()))
            });
            let id = profile
                .as_ref()
                .map_or_else(hide_agent_adapter::ProfileId::default_profile, |(id, _)| {
                    id.clone()
                });
            let row = &mut shown["launched"];
            row["item"] = crate::launch::Request::new(&launched.agent, profile)
                .shown()
                .into();
            if let Some(label) = launched
                .model
                .as_deref()
                .and_then(|model| self.model_label(machine, &launched.agent, &id, model))
            {
                row["model_label"] = label.into();
            }
        }
        if let Some(worker) = &view.worker {
            let profiles = self.machine_profiles(&mission.device_id);
            let target = worker.target();
            let listed = crate::launch::listed(&worker.agent, &target.profile, profiles);
            let row = &mut shown["worker"];
            if listed.is_none() && !target.profile.is_default() {
                row["profile_gone"] = true.into();
            }
            row["item"] = crate::launch::Request::new(&worker.agent, listed)
                .shown()
                .into();
            if let Some(label) = worker.model.as_deref().and_then(|model| {
                self.model_label(&mission.device_id, &worker.agent, &target.profile, model)
            }) {
                row["model_label"] = label.into();
            }
        }
    }

    /// The item a spawn of a node's worker starts with when it names no
    /// `--profile` (PRD agent-profiles-phase2 D-02): the one the plan names
    /// for that node's worker, the built-in default for none, when the spawn
    /// starts that agent on the mission's machine, whose profiles the plan
    /// names; otherwise none, and the start picks as any spawn does. A
    /// profile the machine no longer lists is refused (`profile_gone`), so
    /// the worker never starts in another account than one the plan names.
    pub(crate) fn planned_request(
        &self,
        actor: &Actor,
        machine: Option<&str>,
        kind: &str,
        intent: &str,
    ) -> Result<Option<crate::launch::Request>, String> {
        let Some(mission) = self.missions.book.conducted_open(actor) else {
            return Ok(None);
        };
        let Some(worker) = mission
            .intent_node(intent)
            .and_then(|node| node.plan.worker.as_ref())
        else {
            return Ok(None);
        };
        if hide_agent_adapter::canonical_kind(&worker.agent)
            != hide_agent_adapter::canonical_kind(kind)
            || machine.unwrap_or(&actor.device_id) != mission.device_id
        {
            return Ok(None);
        }
        let target = worker.target();
        if target.profile.is_default() {
            return Ok(Some(crate::launch::Request::new(kind, None)));
        }
        crate::launch::listed(
            kind,
            &target.profile,
            self.machine_profiles(&mission.device_id),
        )
        .map(|named| Some(crate::launch::Request::new(kind, Some(named))))
        .ok_or_else(|| {
            format!(
                "{}: the plan starts this worker with a profile this machine no longer lists; replan the node with a profile hide agent catalog lists",
                crate::launch::PROFILE_GONE
            )
        })
    }

    /// Whether a worker or checker of `mission` may start on `machine`,
    /// another machine than the project's: the node its intent names, when
    /// it names one, is a pull-request change (`NodeState::runs_elsewhere`),
    /// the machine answers, and it holds a project of the mission's GitHub
    /// repository, compared by the id GitHub gives it, which a rename keeps.
    /// A checker's intent names no node of its own; the node is judged when
    /// it is bound (`hide mission node`), which asks this same rule.
    fn admit_elsewhere(
        &self,
        mission: &Mission,
        machine: &str,
        node: Option<Node<'_>>,
        place: Option<&str>,
        spawn: bool,
    ) -> Result<(), String> {
        if let Some(node) = node.filter(|node| !node.runs_elsewhere()) {
            return Err(crate::coordination::refusal(
                "mission_machine_node_refused",
                &node.key,
            ));
        }
        if !self.device_answers(machine) {
            return Err("mission_machine_unavailable".into());
        }
        if self.projects_loading(machine) {
            return Err("mission_projects_loading".into());
        }
        // A spawn whose intent names no node, a checker's, is judged by its
        // machine alone here, and by the repository of the node it is bound
        // to when it is (D-13).
        let Some(root) = node
            .and_then(|node| mission.node_repository(node))
            .map(|repository| repository.root)
        else {
            return Ok(());
        };
        let repository = self
            .github_project_on(&mission.device_id, &root)
            .and_then(crate::model::GithubProjectSnapshot::repository_id);
        // A spawn into a folder no project read there holds is judged by the
        // id its host gives the repository of that folder's origin there,
        // read before anything is made (`MissionAdmission::repository`,
        // `Runtime::mission_folder_read`), whatever the device lists or could
        // read of its own clones, none included (review S5).
        if spawn
            && let Some(place) = place
            && self.device_root_of(machine, place).is_none_or(|root| {
                // A previous request for an unlisted folder may have read
                // another clone. Check its current origin off the lock even
                // when the earlier host read is pending or refused.
                self.mission_folder_asked(machine, root)
                    && self.project_worktrees_on(machine, root).is_none()
            })
            && repository.is_some()
        {
            return Ok(());
        }
        let clones = repository
            .map(|id| self.mission_clones(machine, id))
            .unwrap_or_default();
        // A named folder is judged by its own read below, whatever else the
        // machine holds (review S5).
        if clones.is_empty() && (repository.is_none() || place.is_none()) {
            // A host read that failed says why the repository is unknown,
            // so the agent can tell the operator what to fix rather than
            // wait for a read that keeps failing.
            let unread = self
                .github_project_on(&mission.device_id, &root)
                .into_iter()
                .chain(self.github_projects_on(machine))
                .filter(|project| project.repository_id().is_none())
                .find_map(|project| {
                    crate::code_host::unread_action(
                        project.status.unit(),
                        project.status.failure_category?,
                    )
                });
            return Err(match unread {
                Some(action) => {
                    crate::coordination::refusal("mission_machine_no_repository", &action)
                }
                None => "mission_machine_no_repository".into(),
            });
        }
        // The folder the worker runs in, when one is named (a spawn's
        // `--repo`, a checker's registration): a clone of the node's
        // repository there by the id its host gives it, never another
        // repository's, and never a folder Hide reads nothing of there
        // (D-13, review S5).
        let key = node
            .map(|node| super::mission_landing::node_repo_key(mission, node))
            .unwrap_or_default();
        let choices = if clones.is_empty() {
            String::new()
        } else {
            format!("; give --repo one of {}", clones.join(", "))
        };
        let refused = |why: String| {
            Err(crate::coordination::refusal(
                "mission_machine_no_repository",
                &format!("{key}: {why}{choices}"),
            ))
        };
        match place {
            Some(place) => match self.device_root_of(machine, place) {
                // A project there whose repository has another id; one whose
                // id is not read yet is not known to be another (review S5).
                Some(root) => match self.mission_folder_read(machine, root) {
                    FolderRead::Id(id) if Some(id.as_str()) == repository => {}
                    FolderRead::Id(_) => {
                        return refused(format!("{place} is a clone of another repository"));
                    }
                    FolderRead::Failed(why) => return refused(format!("{place}: {why}")),
                    FolderRead::Unread => return Err("mission_projects_loading".into()),
                },
                // A folder no project read there holds: a spawn reads its
                // repository's id there before anything is made
                // (`MissionAdmission::repository`); a bound registration's
                // whose read a spawn asked waits for it, and any other is
                // refused (S5).
                None if spawn => {}
                None if self.mission_folder_asked(machine, place) => {
                    return Err("mission_projects_loading".into());
                }
                None => return refused(format!("{place} is no project Hide reads there")),
            },
            // No folder named (a checker whose registration names none):
            // its node's one clone there, never one of several.
            None if clones.len() > 1 => return refused("which clone is not named".to_owned()),
            None => {}
        }
        Ok(())
    }

    /// The repository, by its main worktree, that Hide reads the folder
    /// `path` of `device` as a checkout of: its catalog project, else its
    /// path's read; none for a folder it reads nothing of.
    fn folder_repository(&self, device: &str, path: &str) -> Option<String> {
        self.catalog_project_of(device, path)
            .map(|project| project.root_path.clone())
            .or_else(|| {
                (device == self.node.as_str())
                    .then(|| self.catalog_paths.place(path))
                    .flatten()
                    .map(|place| place.main_root.clone())
            })
    }

    /// What Hide read of the repository at `root` on `machine` by its host's
    /// id (PRD mission-multi-repo D-13): the id, a read that failed with
    /// what to fix, or nothing yet (a read pending, or none asked).
    pub(crate) fn mission_folder_read(&self, machine: &str, root: &str) -> FolderRead {
        if let Some(listed) = self.project_worktrees_on(machine, root)
            && self
                .device_repository_name(machine, root, listed.repository.as_deref())
                .is_none()
        {
            return FolderRead::Failed(NO_DEVICE_REPOSITORY_NAME.into());
        }
        if let Some(project) = self.github_project_on(machine, root) {
            return FolderRead::of(project);
        }
        self.spawn_folder(machine, root)
            .map_or(FolderRead::Unread, |folder| folder.read.clone())
    }

    fn spawn_folder(&self, machine: &str, root: &str) -> Option<&SpawnFolder> {
        self.mission_folder_reads
            .iter()
            .find(|folder| folder.device == machine && folder.root == root)
    }

    /// Admission and automatic selection see the same clones. A live
    /// project always owns the answer while it occupies a host slot.
    pub(super) fn mission_clones(&self, machine: &str, id: &str) -> Vec<&str> {
        self.github_projects_on(machine)
            .filter(|project| project.repository_id() == Some(id))
            .map(|project| project.root_path.as_str())
            .chain(self.mission_folder_reads.iter().filter_map(|folder| {
                (folder.device == machine
                    && matches!(&folder.read, FolderRead::Id(held) if held == id)
                    && self.github_project_on(machine, &folder.root).is_none())
                .then_some(folder.root.as_str())
            }))
            .collect()
    }

    fn mission_folder_name(&self, machine: &str, root: &str) -> Option<&str> {
        self.spawn_folder(machine, root)
            .and_then(|folder| folder.origin.as_deref())
    }

    pub(crate) fn mission_folder_asked(&self, machine: &str, root: &str) -> bool {
        self.mission_folder_name(machine, root).is_some()
    }

    /// Reuse an answer only for the name this spawn observed. A project
    /// may have appeared since the last spawn opened a worktree here.
    pub(crate) fn read_spawn_folder(
        &mut self,
        machine: &str,
        root: &str,
        origin: Option<String>,
    ) -> FolderRead {
        let name = origin
            .as_deref()
            .and_then(|url| crate::worktrees::origin_repository(self.code_hosts, url));
        let listed = self.project_worktrees_on(machine, root).is_some();
        let readable = self.observe_device_repository(machine, root, name.as_deref(), listed);
        if let Some(entry) = self.device_worktrees.get_mut(machine)
            && let Some(project) = entry.projects.get_mut(root)
        {
            // The list owns the poll once a worktree has appeared. An
            // older worktree answer cannot restore the previous origin.
            if project.repository != name {
                project.origin_url = origin;
                project.repository = name.clone();
                entry.discard_answer |= entry.in_flight.is_some();
            }
        }
        if !readable {
            return FolderRead::Failed(NO_DEVICE_REPOSITORY_NAME.into());
        }
        let read = self.mission_folder_read(machine, root);
        if !matches!(read, FolderRead::Id(_)) {
            self.ask_mission_folder_read(machine, root, if listed { None } else { name });
        }
        read
    }

    /// Both the device catalog and a spawn can see a replacement clone
    /// first. Retire its predecessor's id before either publishes the new
    /// origin, so a bind never sees the new name beside the old id.
    /// Returns whether the folder has a name the host can read.
    pub(super) fn observe_device_repository(
        &mut self,
        machine: &str,
        root: &str,
        origin: Option<&str>,
        listed: bool,
    ) -> bool {
        let asked = self.mission_folder_name(machine, root);
        let previous = self
            .project_worktrees_on(machine, root)
            .map_or(asked, |project| {
                self.device_repository_name(machine, root, project.repository.as_deref())
            });
        let current = if listed {
            self.device_repository_name(machine, root, origin)
        } else {
            origin
        };
        let changed = previous != current || asked.is_some_and(|old| Some(old) != current);
        let readable = current.is_some();
        if (changed || !readable)
            && (previous.is_some() || self.github_project_on(machine, root).is_some())
        {
            self.reset_device_repository(machine, root);
        }
        // Registration transfers the name to the catalog. A pending read
        // or an answer for that same repository survives the handoff.
        if listed || changed {
            self.mission_folder_reads.retain_mut(|folder| {
                if folder.device != machine || folder.root != root {
                    return true;
                }
                folder.origin = None;
                listed && readable
            });
        }
        readable
    }

    /// A new command can ask again after a failed answer. It does not
    /// advance the host's clock or change an in-flight generation.
    pub(super) fn ask_mission_folder_read(
        &mut self,
        device: &str,
        root: &str,
        origin: Option<String>,
    ) {
        if let Some(folder) = self
            .mission_folder_reads
            .iter_mut()
            .find(|folder| folder.device == device && folder.root == root)
        {
            folder.read = FolderRead::Unread;
            return;
        }
        self.mission_folder_reads.push(SpawnFolder {
            device: device.to_owned(),
            root: root.to_owned(),
            origin,
            read: FolderRead::Unread,
        });
        if self.mission_folder_reads.len() > MISSION_FOLDER_READ_LIMIT {
            let folder = self.mission_folder_reads.remove(0);
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.folder_read_dropped",
                "device": folder.device, "folder": folder.root,
            }));
        }
    }

    /// The project of `machine` that `path` is: its main worktree, or one of
    /// its worktrees as that machine lists them.
    pub(super) fn device_root_of(&self, machine: &str, path: &str) -> Option<&str> {
        let listed = self.device_worktrees.get(machine)?;
        listed
            .projects
            .iter()
            .find(|(root, project)| {
                root.as_str() == path
                    || project
                        .worktrees
                        .iter()
                        .any(|worktree| worktree.path == path)
            })
            .map(|(root, _)| root.as_str())
            .or_else(|| {
                self.github_projects_on(machine)
                    .find(|project| project.root_path == path)
                    .map(|project| project.root_path.as_str())
            })
            .or_else(|| {
                self.spawn_folder(machine, path)
                    .filter(|folder| matches!(folder.read, FolderRead::Id(_)))
                    .map(|folder| folder.root.as_str())
            })
    }

    /// The machine registration `id` runs on, when the ledger has it on
    /// another machine than `mission`'s. A replan retains existing ended
    /// or missing history; only new bindings require a live registration.
    fn registered_elsewhere(&self, mission: &Mission, id: &str) -> Result<Option<String>, String> {
        Ok(self
            .delivery_state()?
            .agents
            .iter()
            .find(|record| record.id == id && record.machine != mission.device_id)
            .map(|record| record.machine.clone()))
    }

    /// The missions whose Conductor's session is one of `sessions`
    /// (`(machine, native session id)`) go with it (D-22, B47).
    pub(crate) fn drop_missions_of(&mut self, sessions: &[(String, String)]) -> bool {
        let before = self.missions.book.missions.len();
        let mut gone = Vec::new();
        self.missions.book.missions.retain(|mission| {
            let keep = !mission.conductor.session.as_ref().is_some_and(|session| {
                sessions
                    .iter()
                    .any(|(machine, id)| session.device_id == *machine && session.session_id == *id)
            });
            if !keep {
                gone.push(mission.id.clone());
            }
            keep
        });
        // Shelved missions keep the same machine/session identity in the index.
        let shelved = self.missions.book.shelved.len();
        self.missions.book.shelved.retain(|line| {
            let keep = !line.conductor.session.as_ref().is_some_and(|session| {
                sessions
                    .iter()
                    .any(|(machine, id)| session.device_id == *machine && session.session_id == *id)
            });
            if !keep {
                gone.push(line.id.clone());
            }
            keep
        });
        let dropped =
            before - self.missions.book.missions.len() + shelved - self.missions.book.shelved.len();
        if dropped == 0 {
            return false;
        }
        // The history goes with its mission (D-22).
        self.forget_mission_events(&gone);
        crate::diagnostic!(json!({
            "component": "missions", "kind": "missions.deleted_with_session", "count": dropped,
        }));
        // The mission screen's detail of a mission that is gone sends
        // nothing; its card keeps its tab (PRD lane-desk-pair-view,
        // conductor decision 3).
        if self
            .missions
            .shown
            .as_ref()
            .is_some_and(|shown| gone.contains(shown))
        {
            self.missions.shown = None;
        }
        self.save_missions();
        true
    }

    fn repository_table_full(mission: &Mission) -> bool {
        mission.blueprint.repos.len() + 1 >= crate::mission_repos::MISSION_REPO_LIMIT
    }

    /// A pending repository can have a notice even when there are no
    /// recorded wakes. Check the plan before looking up any registrations.
    pub(super) fn may_have_repo_notice(mission: &Mission) -> bool {
        mission.plain_folder
            && mission.nodes().any(|node| {
                node.plan.repos.is_empty()
                    && (!node.prs.is_empty()
                        || (node.agent_id.is_some() && Self::repository_table_full(mission)))
            })
    }

    /// A catalog or registration change alone can change a thread's next
    /// input without editing the mission or posting a wake.
    pub(super) fn worker_repository_inputs_changed(&mut self) {
        if self.missions.book.missions.iter().any(|mission| {
            self.conductor_thread(&mission.conductor.actor).is_some()
                && Self::may_have_repo_notice(mission)
        }) {
            self.desk_mission_inputs_changed();
        }
    }

    /// The same decision for admission, a later automatic bind and the
    /// notice. Home takes one slot. A known root needs no new slot.
    fn worker_repository_root<'a>(
        &'a self,
        mission: &Mission,
        agent: &str,
    ) -> Result<&'a str, WorkerRepoIssue> {
        let ledger = self.delivery_state().map_err(|_| WorkerRepoIssue::Ledger)?;
        let row = ledger
            .agents
            .iter()
            .rev()
            .find(|row| row.id == agent)
            .ok_or(WorkerRepoIssue::Registration)?;
        if row.machine != mission.device_id {
            return Err(WorkerRepoIssue::Device);
        }
        let root = row
            .project
            .as_deref()
            .and_then(|path| self.catalog_project_of(&mission.device_id, path))
            .map(|project| project.root_path.as_str())
            .filter(|root| *root != mission.project)
            .ok_or(WorkerRepoIssue::Folder)?;
        if Self::repository_table_full(mission)
            && !mission.blueprint.repos.iter().any(|repo| repo.root == root)
        {
            return Err(WorkerRepoIssue::Full);
        }
        Ok(root)
    }

    /// A plain-folder worker normally needs no repository. A refused
    /// addition matters even before it has a pull request.
    pub(super) fn worker_repository_notice(
        &self,
        mission: &Mission,
        node: Node<'_>,
    ) -> Option<(u64, String)> {
        if !mission.plain_folder || !node.plan.repos.is_empty() {
            return None;
        }
        let undecided = mission.repo_undecided(node);
        if !undecided && !Self::repository_table_full(mission) {
            return None;
        }
        let issue = node
            .agent_id
            .as_deref()
            .ok_or(WorkerRepoIssue::Registration)
            .and_then(|agent| self.worker_repository_root(mission, agent))
            .err()?;
        (undecided || issue == WorkerRepoIssue::Full).then(|| (issue as u64, issue.message()))
    }

    /// A worker bound to a plain folder's node that names no repository
    /// would add its repository to a table already at its limit: refused
    /// before anything is bound (review O2).
    fn check_worker_repository_room(
        &self,
        mission: &Mission,
        node: Node<'_>,
        agent: &str,
    ) -> Result<(), String> {
        if !mission.plain_folder || !node.plan.repos.is_empty() {
            return Ok(());
        }
        if matches!(
            self.worker_repository_root(mission, agent),
            Err(WorkerRepoIssue::Full)
        ) {
            return Err(crate::coordination::refusal(
                "mission_repos_too_many",
                &format!(
                    "{}: the mission: at most {}",
                    node.key,
                    crate::mission_repos::MISSION_REPO_LIMIT
                ),
            ));
        }
        Ok(())
    }

    /// Records the Git repository the worker of node `key` of mission `id`
    /// works in as the node's repository, once (PRD mission-multi-repo
    /// D-19): only for a node of a mission in a plain folder whose plan
    /// names none, where the node's pull requests can only be its worker's
    /// repository's. The repository is found from the worker's registration
    /// on the mission's machine and the catalog; the table keeps one key per
    /// root, and a root it does not hold gets a key Hide makes from its
    /// folder's name (`mission_repos::auto_key`), so a retry or a reload
    /// finds the same. What the node holds becomes that repository's. A
    /// worker whose registration or repository cannot be read yet leaves
    /// the node as it is, for the next read; one written stays, whoever
    /// works the node next. Whether the book changed.
    pub(super) fn bind_worker_repository(&mut self, id: &str, key: &str, now: u64) -> bool {
        let Some(mission) = self.missions.book.get(id) else {
            return false;
        };
        let Some(at) = mission.nodes().position(|node| node.key == key) else {
            return false;
        };
        let node = mission.node_at(at);
        if !mission.plain_folder || !node.plan.repos.is_empty() {
            return false;
        }
        let Some(agent) = node.agent_id.as_deref() else {
            return false;
        };
        let root = match self.worker_repository_root(mission, agent) {
            Ok(root) => root,
            Err(WorkerRepoIssue::Full) => {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.worker_repository_full",
                    "mission": id, "node": key,
                }));
                return false;
            }
            Err(_) => return false,
        };
        let destination = self.checkout_destination(&mission.device_id, root, root);
        let root = root.to_owned();
        let Some(mission) = self.missions.book.get_mut(id) else {
            return false;
        };
        let known = mission
            .blueprint
            .repos
            .iter()
            .find(|repo| repo.root == root)
            .map(|repo| repo.key.clone());
        let repo = match known {
            Some(repo) => repo,
            None => {
                let taken: Vec<String> = mission
                    .repositories()
                    .into_iter()
                    .map(|repository| repository.key)
                    .collect();
                let repo = crate::mission_repos::auto_key(
                    hide_platform::path::wire_name(&root),
                    taken.iter().map(String::as_str),
                );
                mission
                    .blueprint
                    .repos
                    .push(crate::mission_repos::RepoPlan {
                        key: repo.clone(),
                        path: root.clone(),
                        root,
                        destination,
                        check: None,
                    });
                repo
            }
        };
        mission.blueprint.nodes[at].repos = vec![repo.clone()];
        mission.updated_at_unix_ms = now;
        crate::diagnostic!(json!({
            "component": "missions", "kind": "mission.worker_repository",
            "mission": id, "node": key, "repo": repo,
        }));
        let mut event = crate::mission_events::MissionEvent::new(
            now,
            crate::mission_events::EventKind::Replanned,
        )
        .node(key)
        .line(Some(&format!("{key}: {repo}")));
        event.count = Some(1);
        self.record_mission_events(id, vec![event]);
        true
    }

    /// `bind_worker_repository` for every node of the missions on `device`
    /// that waits for it: a node bound before the repository was recorded,
    /// read once (D-19), and one whose registration or repository was not
    /// read when it was bound.
    pub(super) fn bind_worker_repositories(&mut self, device: &str, now: u64) {
        let waiting: Vec<(String, String)> = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.device_id == device && mission.plain_folder)
            .flat_map(|mission| {
                mission
                    .nodes()
                    .filter(|node| node.plan.repos.is_empty() && node.agent_id.is_some())
                    .map(|node| (mission.id.clone(), node.key.clone()))
            })
            .collect();
        for (id, key) in waiting {
            self.bind_worker_repository(&id, &key, now);
        }
    }

    /// Compares a new GitHub answer with the facts each mission's pull
    /// request was last seen with, and records a wake for every change that
    /// is its Conductor's to act on (D-39, B36): a merge, a review asking
    /// for changes, an open one's CI ending on its head, each result once
    /// per head, the first answer's included. A done mission reopens with a
    /// review or a CI result, unless its Conductor conducts another open
    /// mission then, and
    /// its merge wakes no one; a cancelled one is not woken (D-51). A stale
    /// read wakes nothing.
    /// Returns the intents of the wakes it records; each is sent as soon as
    /// the Conductor is there and stays recorded until it is.
    pub(crate) fn note_mission_pulls(
        &mut self,
        device: &str,
        github: &crate::model::GithubSnapshot,
    ) -> Vec<String> {
        self.mission_pulls_moved();
        self.bind_worker_repositories(device, super::memory::now_ms());
        let now = super::memory::now_ms();
        let mut recorded = Vec::new();
        let mut reopened = Vec::new();
        // Missions a merge finished, with what ending their decision records.
        let mut ended = Vec::new();
        let mut changed = false;
        for index in 0..self.missions.book.missions.len() {
            let mission = &self.missions.book.missions[index];
            if mission.device_id != device {
                continue;
            }
            // Each node's pull requests are read in the repository it works
            // in (PRD mission-multi-repo D-9); a mission none of whose
            // repositories this read answers for has nothing new.
            let reads = crate::mission_repos::RepoPulls::new(mission, |root| {
                github
                    .project(root)
                    .filter(|project| project.pulls_current())
            });
            if !reads.any() {
                continue;
            }
            // `pr_seen` is the record every landing reads (`mission_landing`),
            // so it follows each fresh list a cancelled mission's map draws
            // too; a cancelled mission is woken, read for CI and closed by
            // nothing (D-51).
            if mission.status == MissionStatus::Cancelled {
                changed |= refresh_seen(&mut self.missions.book.missions[index], &reads, now);
                continue;
            }
            let (ci_changed, spent) = super::mission_criteria::read_mission_ci(
                &mut self.missions.book.missions[index],
                &reads,
                now,
            );
            if ci_changed {
                changed = true;
                let mission = &mut self.missions.book.missions[index];
                let mut moved = Vec::new();
                for at in spent {
                    // A CI failing again on the head its rerun was for sends
                    // the node back to work (B13).
                    let node = mission.node_at(at);
                    if !super::mission_criteria::back_to_work(node.status) {
                        continue;
                    }
                    let patch = crate::missions::NodePatch {
                        status: Some(NodeStatus::Working),
                        ..crate::missions::NodePatch::default()
                    };
                    if let Ok(next) = crate::missions::apply_patch(node, &patch, now) {
                        moved.extend(super::mission_events::node_events(&node, &next, now));
                        mission.nodes[at] = next;
                    }
                }
                mission.updated_at_unix_ms = now;
                let id = mission.id.clone();
                self.stage_mission_events(&id, moved);
            }
            let mission = &self.missions.book.missions[index];
            let mut events = Vec::new();
            let mut merged = Vec::new();
            let mut seen_updates = Vec::new();
            for (node_index, node) in mission.nodes().enumerate() {
                let Some(project) = reads.of(node) else {
                    continue;
                };
                for &number in &node.prs {
                    let Some(pull) = project
                        .pull_requests
                        .iter()
                        .find(|pull| pull.number == number)
                    else {
                        continue;
                    };
                    let mut now_seen = seen_of(pull);
                    if let Some(before) = node.seen(number) {
                        keep_told(&mut now_seen, before);
                    }
                    match node.seen(number) {
                        // The first answer about a pull request is where its
                        // wakes start from; it reports nothing of its own.
                        None => {}
                        Some(before) => {
                            if now_seen.merged && !before.merged {
                                // Keyed by the fact, so a read again after a
                                // lost save writes it once (B27).
                                let mut event =
                                    super::mission_events::merged_event(node, number, now);
                                event.id =
                                    Some(format!("{}@{}:merged:{number}", node.key, node.round));
                                merged.push(event);
                                events.push(wake_about(
                                    node.key.clone(),
                                    Some(number),
                                    WakeEvent::Merged,
                                    None,
                                    None,
                                ));
                            } else if !now_seen.merged
                                && now_seen.changes_requested
                                && !before.changes_requested
                            {
                                // Changes asked for again on one head are
                                // news again: GitHub's time of the pull
                                // request tells the asks apart.
                                let key = format!(
                                    "changes_requested:{}:{}:{}:{}",
                                    node.key,
                                    crate::missions::pr_key(None, number),
                                    now_seen
                                        .head
                                        .as_deref()
                                        .map_or("-", |head| head.get(..12).unwrap_or(head)),
                                    pull.updated_at_unix_ms.unwrap_or_default()
                                );
                                events.push(wake_about(
                                    node.key.clone(),
                                    Some(number),
                                    WakeEvent::ChangesRequested,
                                    now_seen.head.clone(),
                                    Some(key),
                                ));
                            }
                        }
                    }
                    // An open pull request's CI result not yet told on its
                    // head is told, the first answer's too; a new head is
                    // told by its result, which names its commit. It counts
                    // as told once its letter is recorded (`tell_ci`).
                    if let Some(result) = ci_of(pull)
                        && !now_seen.ci_told.contains(&result)
                    {
                        let mut wake = wake_about(
                            node.key.clone(),
                            Some(number),
                            WakeEvent::Ci,
                            now_seen.head.clone(),
                            None,
                        );
                        wake.ci = Some(ci_news(pull, result));
                        events.push(wake);
                    }
                    // A node a book from before push times kept starts its
                    // push clock on this read.
                    if node.seen(number) != Some(&now_seen)
                        || (node.pushed_at_unix_ms.is_none() && now_seen.head.is_some())
                    {
                        seen_updates.push((node_index, now_seen));
                    }
                }
            }
            // With nothing new from GitHub, the last answers still decide a
            // waiting stack, as when it was merged before the wait began.
            let closes = |runtime: &Self, mission: &Mission| {
                mission.status == MissionStatus::MergeWait
                    && stack_settled(mission)
                    && runtime.close_held(mission, &reads).is_none()
            };
            if seen_updates.is_empty() && events.is_empty() && !closes(self, mission) {
                continue;
            }
            changed = true;
            let id = mission.id.clone();
            self.stage_mission_events(&id, merged);
            let mission = &self.missions.book.missions[index];
            let done = mission.status == MissionStatus::Done;
            // A done mission's merge is the end it was waiting for, not work
            // for its Conductor (B41).
            if done {
                events.retain(|wake| wake.event != WakeEvent::Merged);
            }
            // A Conductor conducts one open mission at a time, so a change
            // to a done one while it conducts another wakes it with the
            // news and leaves the mission done. A CI pass is no news and
            // opens nothing.
            let reopen =
                done && events.iter().any(|wake| {
                    wake.ci
                        .as_ref()
                        .is_none_or(|ci| ci.result != CiResult::Passed)
                }) && self
                    .missions
                    .book
                    .conducted_open(&mission.conductor.actor)
                    .is_none();
            let mission = &mut self.missions.book.missions[index];
            for (node_index, seen) in seen_updates {
                note_seen(&mut mission.nodes[node_index], seen, now);
            }
            // A mission waiting on the operator's merges is done once every
            // pull request of its stack is merged, whether or not a Conductor
            // is there to say so (B41), and only while every done node's
            // lines still hold (B10): a commit no check ran on keeps it
            // waiting, for its Conductor to see.
            let closes = closes(self, &self.missions.book.missions[index]);
            let mission = &mut self.missions.book.missions[index];
            if closes {
                mission.status = MissionStatus::Done;
                mission.closed_at_unix_ms = Some(now);
                mission.reopened_on = None;
                mission.updated_at_unix_ms = now;
                ended.push((
                    mission.id.clone(),
                    super::mission_events::end_decision(mission, now, self.node.as_str()),
                ));
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.closed_by_merge", "mission": mission.id,
                }));
            }
            if events.is_empty() {
                continue;
            }
            if reopen {
                reopened.push(mission.id.clone());
            }
            for wake in events {
                let told = wake
                    .ci
                    .as_ref()
                    .map(|ci| (wake.node.clone(), wake.pr, ci.result));
                // A CI that passed is no news of its own: it resolves the
                // node's standing CI and review cells and counts as told,
                // and the node's readiness is what the Conductor hears
                // (`RoundWake::Ready`).
                if let Some((node, Some(number), CiResult::Passed)) = &told {
                    resolve_ci(mission, node);
                    tell_ci(mission, node, *number, CiResult::Passed);
                    continue;
                }
                // A letter the full queue refused is not told, so the next
                // answer with room records it (engineering #15).
                let Some(intent) = record(mission, wake) else {
                    continue;
                };
                recorded.push(intent);
                if let Some((node, Some(number), result)) = told {
                    tell_ci(mission, &node, number, result);
                }
            }
        }
        let mut closed = Vec::with_capacity(ended.len());
        for (id, events) in ended {
            self.missions.answers_held.remove(&id);
            self.stage_mission_events(&id, events);
            closed.push(id);
        }
        for id in reopened {
            // Two done missions of one Conductor changed in one read: the
            // first opens and the second stays done.
            if self.reopen_mission(&id, now) == Ok(true) {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.reopened_by_pull", "mission": id,
                }));
            }
        }
        // One save keeps every change of this read with its events (B27).
        if changed {
            self.save_missions();
        }
        for id in closed {
            self.owe_folder_pull(&id);
        }
        // The outside nodes follow the same answer (B19, B20).
        for project in self.outside_projects(device) {
            self.follow_outside_listed(device, &project, github.project(&project));
        }
        recorded
    }

    /// Settings › Mission and the agent list (D-31, B48): a value checked
    /// before it is kept; a mission already planned keeps its own values.
    /// The cleanup switch applies to every mission: turned on, the merged
    /// worktrees are looked at now.
    pub(super) fn set_conductor_settings(&mut self, settings: ConductorSettings) -> bool {
        let settings = match settings.edited() {
            Ok(settings) => settings,
            Err(code) => {
                self.set_error(&code, "Mission settings were not saved", false);
                return true;
            }
        };
        if self.snapshot.ui_state.conductor_settings == settings {
            return false;
        }
        if settings.clean_merged && !self.snapshot.ui_state.conductor_settings.clean_merged {
            self.missions.cleanup.again = true;
        }
        self.snapshot.ui_state.conductor_settings = settings;
        self.persist_ui_state();
        true
    }

    /// The view of one mission as the map draws it.
    pub(super) fn mission_view_of(&self, id: &str) -> Option<MissionView> {
        let mission = self.missions.book.get(id)?;
        let ledger = self.delivery_state().ok();
        let agents = worker_records(ledger.as_deref(), std::iter::once(mission));
        let sleeping = self.sleeping_registrations(agents.values().copied());
        Some(self.view_mission(mission, &agents, &sleeping, ledger.as_deref()))
    }

    /// The view of mission `id` drawn from the registrations `caller` read
    /// (`MissionCaller::of`), so a command that read them for its caller answers
    /// with no second pass over the ledger's agents.
    pub(super) fn mission_view_for(
        &self,
        id: &str,
        caller: &MissionCaller<'_>,
    ) -> Option<MissionView> {
        let mission = self.missions.book.get(id)?;
        let agents = caller.records_of(mission);
        let sleeping = self.sleeping_registrations(agents.values().copied());
        Some(self.view_mission(mission, &agents, &sleeping, caller.ledger))
    }

    /// The letters to an open mission's Conductor that only the operator can
    /// let through (`delivery::held::letters_held`), and when the next one held
    /// for that comes of age.
    fn conductor_letters(
        &self,
        mission: &Mission,
        ledger: Option<&crate::delivery::ledger::Ledger>,
        now: u64,
    ) -> (Option<crate::delivery::held::HeldLetters>, Option<u64>) {
        match ledger {
            Some(ledger) if mission.status.open() => crate::delivery::held::letters_held(
                ledger,
                &self.delivery_holds,
                &mission.conductor.actor,
                now,
            ),
            _ => (None, None),
        }
    }

    /// What `ViewsMadeFrom::rows_and_holds` compares while a mission runs,
    /// zero with none running: each open mission's workers' and checkers'
    /// rows as a node's `work` reads them, their activity
    /// (`worker_row`) and what they say of a stop
    /// (`worker_row_stopped`) and what they ask the operator
    /// (`mission_asks::worker_raise`), with when a warning judgment first saw
    /// each stop (`stop_clock`), and the doorbell's holds by the operator's
    /// part in them, which a Conductor's held letters read. Rows no mission
    /// holds are not read, so an unrelated agent's turn rebuilds no mission.
    /// It runs on every snapshot read: one pass over the missions'
    /// registrations and the holds, both bounded by the ledger, with one
    /// search of the agent rows per registration (`worker_row`) whose facts
    /// are hashed borrowed, so an unchanged snapshot copies nothing.
    pub(super) fn rows_and_holds_digest(
        &self,
        ledger: Option<&crate::delivery::ledger::Ledger>,
    ) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut open = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.status.open())
            .peekable();
        if open.peek().is_none() {
            return 0;
        }
        let records = worker_records(ledger, open);
        // One row lookup per registration, its facts borrowed from the row:
        // the turn, a stop and what it asks the operator (the mission's ask).
        let mut workers: Vec<_> = records
            .iter()
            .map(|(id, record)| {
                let row = self.worker_row(record);
                (
                    *id,
                    row.map(|row| row.turn.phase),
                    row.and_then(|row| super::mission_health::stopped_on(record, row)),
                    row.and_then(super::mission_asks::worker_raise),
                )
            })
            .collect();
        workers.sort_unstable();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        workers.hash(&mut hasher);
        // A stop the warning judgment first saw is drawn from then.
        let mut stops: Vec<_> = self.missions.stop_clock.iter().collect();
        stops.sort_unstable();
        stops.hash(&mut hasher);
        // A Conductor's rest decides when its safety net may come up.
        let mut rests: Vec<_> = self.missions.conductor_rest_seen.iter().collect();
        rests.sort_unstable();
        rests.hash(&mut hasher);
        // A Conductor's held letters and notices, and which of its nodes it
        // was not told of, by the one reading a publish announces on.
        self.delivery_holds.hash_operator_part(&mut hasher);
        // A stopped mission names who is not at rest and what its going on
        // waits on, which rows no node reads decide too.
        for (id, halt) in self.halt_views() {
            (id, halt).hash(&mut hasher);
        }
        hasher.finish()
    }

    /// A mission registration's agent row: none while its machine does not
    /// answer, since a device that dropped keeps its last rows and they no
    /// longer say what the agent does. One search of the agent rows.
    pub(super) fn worker_row(
        &self,
        record: &crate::coordination::AgentRecord,
    ) -> Option<&crate::model::SidebarAgentSnapshot> {
        if !self.device_answers(&record.machine) {
            return None;
        }
        self.agent_row(&record.pane_on(self.node.as_str()))
    }

    /// The mission's device does not answer, so its map shows the last
    /// value (B20).
    pub(super) fn mission_stale(&self, mission: &Mission) -> bool {
        !self.device_answers(&mission.device_id)
    }

    fn view_mission(
        &self,
        mission: &Mission,
        agents: &HashMap<&str, &crate::coordination::AgentRecord>,
        sleeping: &crate::coordination::RegistrationFacts,
        ledger: Option<&crate::delivery::ledger::Ledger>,
    ) -> MissionView {
        self.view_mission_at(
            mission,
            agents,
            sleeping,
            ledger,
            crate::delivery::worker::now(),
        )
    }

    /// The view of `mission` as it stands at `now`: when a held letter or
    /// notice comes of age and a safety net comes up.
    fn view_mission_at(
        &self,
        mission: &Mission,
        agents: &HashMap<&str, &crate::coordination::AgentRecord>,
        sleeping: &crate::coordination::RegistrationFacts,
        ledger: Option<&crate::delivery::ledger::Ledger>,
        now: u64,
    ) -> MissionView {
        // Each node's pull requests are drawn from the read of the
        // repository it works in (PRD mission-multi-repo D-9), stale ones
        // dimmed (B16).
        let reads = self.mission_reads(mission);
        let pulls = self.mission_pulls(mission);
        let blocked = mission.blocked();
        let conductor_present = self.conductor_present(&mission.conductor.actor);
        let thread_conducts = self.conductor_thread(&mission.conductor.actor).is_some();
        let operator_waits = self.operator_waits(mission);
        let lines = self.lines_now(mission);
        let repositories = mission.repositories();
        // Each repository's destination as the map names it: the one it
        // records, else its default branch as Hide last read it.
        let destination_of = |repo: &crate::mission_repos::Repository| {
            repo.destination
                .clone()
                .or_else(|| self.project_default_branch(&mission.device_id, &repo.root))
        };
        let nodes: Vec<NodeView> = mission
            .nodes()
            .map(|node| {
                let record = node.agent_id.as_deref().and_then(|id| agents.get(id));
                let repo = super::mission_landing::node_repo_key(mission, node);
                let landing = node_landing(
                    mission,
                    node,
                    self.missions.outside.unread(&mission.id, &node.key),
                );
                let stack = node_stack(mission, node);
                let read = reads.of(node);
                let project = mission
                    .node_repository(node)
                    .and_then(|repository| self.repo_home(mission, &repository.root));
                let pull_of = |number: u32| {
                    read?
                        .pull_requests
                        .iter()
                        .find(|pull| pull.number == number)
                };
                // A number of the node's repository as its host's unit names
                // it: the read's own reference, else the one the unit makes
                // from the repository the read named, so a change request the
                // list does not hold (one no longer listed, an outside one, a
                // stack's base, an unplanned one) reads `!12` on gitlab.com too.
                let reference_of = |number: u32| {
                    pull_of(number)
                        .and_then(|pull| pull.reference.clone())
                        .or_else(|| {
                            let (host, repository) = project?;
                            Some(crate::code_host::change_request(
                                host.unit(),
                                repository.clone(),
                                number,
                            ))
                        })
                };
                let pull = node.current_pr().and_then(pull_of);
                let prs: Vec<_> = node
                    .prs
                    .iter()
                    .map(|&number| {
                        let pull = pull_of(number);
                        // A finished node keeps the terminal state its host
                        // reported, even after that repository leaves the read.
                        let state = match node
                            .seen(number)
                            .filter(|_| node.finished_in(mission.status))
                        {
                            Some(seen) if seen.merged => Some(PrState::Merged),
                            Some(seen) if seen.closed => Some(PrState::Closed),
                            _ => pull.map(|pull| pull.state()),
                        };
                        NodePrView {
                            number,
                            repo: repo.clone(),
                            state,
                            url: pull.map(|pull| pull.url.clone()),
                            reference: reference_of(number),
                            base: pull.map(|pull| pull.base_branch.clone()),
                        }
                    })
                    .collect();
                let pr_state = prs.last().and_then(|pr| pr.state);
                let mut criteria: Vec<Criterion> = if node.criteria.is_empty() {
                    Vec::new()
                } else {
                    self.shown_criteria(mission, node)
                };
                for checker in criteria.iter_mut().flat_map(|line| &mut line.checkers) {
                    let record = checker.agent_id.as_deref().and_then(|id| agents.get(id));
                    checker.pane_id = record.map(|record| record.pane_on(self.node.as_str()));
                    checker.machine = record.map(|record| record.machine.clone());
                }
                let count = |pick: fn(CriterionState) -> bool| {
                    u32::try_from(criteria.iter().filter(|line| pick(line.state)).count())
                        .unwrap_or(u32::MAX)
                };
                let criteria_met =
                    count(|state| matches!(state, CriterionState::Pass | CriterionState::Skipped));
                let criteria_skipped = count(|state| state == CriterionState::Skipped);
                // A wait on free memory whose machine cannot give a value it
                // names waits on, and says which (mission-151).
                let wait_unread = match &node.plan.wait_target {
                    Some(crate::waits::WaitTarget::Memory(ask))
                        if super::mission_outside::judged(node) =>
                    {
                        self.memory_unread_on(&mission.device_id, *ask)
                    }
                    _ => None,
                };
                let mut view = NodeView {
                    key: node.key.clone(),
                    title: node.title().to_owned(),
                    planned_title: node.given_title.is_some().then(|| node.plan.title.clone()),
                    issues: crate::mission_issues::node_issues(
                        &node.plan.issues,
                        &node.plan.other_issues,
                        project.map(|(host, repository)| crate::mission_issues::Home {
                            host,
                            repository,
                        }),
                        self.code_hosts,
                    ),
                    kind: node.plan.kind,
                    preset: node.plan.preset,
                    icon: (node.plan.kind == NodeKind::General)
                        .then(|| crate::missions::preset_row(node.plan.preset).icon),
                    depends_on: node.plan.depends_on.clone(),
                    status: node.status,
                    blocked: blocked.get(&node.key).copied(),
                    delivery: node.plan.delivery,
                    worker: node.plan.worker.clone(),
                    agent_id: node.agent_id.clone(),
                    agent_runtime: record.map(|record| worker_life(record, sleeping)),
                    launched: node.launched.clone().filter(|launch| {
                        node.agent_id.as_deref() == Some(launch.agent_id.as_str())
                    }),
                    pane_id: record.map(|record| record.pane_on(self.node.as_str())),
                    machine: record.map(|record| record.machine.clone()),
                    pr: node.current_pr(),
                    prs,
                    repos: vec![NodeRepoView {
                        destination: repositories
                            .iter()
                            .find(|known| known.key == repo)
                            .and_then(destination_of),
                        key: repo.clone(),
                        landing: landing.clone(),
                        stack: stack.clone(),
                    }],
                    base_pr: node.base_pr,
                    base_reference: node.base_pr.and_then(reference_of),
                    stack,
                    branch: node.branch.clone(),
                    pr_state,
                    pr_url: pull.map(|pull| pull.url.clone()),
                    pr_reference: node.current_pr().and_then(reference_of),
                    stage: node_stage(node, pr_state),
                    attempts: node.attempts,
                    line: node.line.clone(),
                    reported: node.reported.clone(),
                    views: self.node_views(mission, node),
                    change: node.plan.change.clone(),
                    review: node.review.clone(),
                    criteria,
                    steps: node.plan.steps.clone(),
                    brief_bytes: node
                        .brief
                        .as_ref()
                        .map(|brief| u32::try_from(brief.len()).unwrap_or(u32::MAX)),
                    criteria_met,
                    criteria_skipped,
                    external: node.plan.wait_target.clone().filter(|target| {
                        matches!(
                            target,
                            crate::waits::WaitTarget::Pr(_) | crate::waits::WaitTarget::Branch(_)
                        )
                    }),
                    wait_target: node.plan.wait_target.clone(),
                    wait_until_unix_ms: node.plan.wait_until_unix_ms,
                    wait_progress: node
                        .plan
                        .wait_target
                        .as_ref()
                        .and_then(|target| match target {
                            crate::waits::WaitTarget::Mission(id) => Some(id),
                            _ => None,
                        })
                        .and_then(|id| crate::waits::progress(&self.missions.book, id)),
                    wait_outcome: node
                        .wait_outcome
                        .as_ref()
                        .and_then(crate::waits::WaitOutcome::failure),
                    wait_checks: match &node.wait_outcome {
                        Some(crate::waits::WaitOutcome::CiFailed { checks }) => checks.clone(),
                        _ => Vec::new(),
                    },
                    outside: node
                        .plan
                        .wait_target
                        .as_ref()
                        .and_then(|target| match target {
                            crate::waits::WaitTarget::Pr(number)
                            | crate::waits::WaitTarget::Ci(number) => {
                                let pull = pull_of(*number);
                                Some(OutsideView {
                                    base: pull.map(|pull| pull.base_branch.clone()),
                                    state: pull.map(|pull| {
                                        PrState::of(
                                            pull.badge,
                                            pull.is_draft,
                                            pull.checks,
                                            pull.review,
                                        )
                                    }),
                                    reference: reference_of(*number),
                                })
                            }
                            crate::waits::WaitTarget::Branch(_) => Some(OutsideView {
                                base: mission.node_repository(node).and_then(|repository| {
                                    self.project_default_branch(
                                        &mission.device_id,
                                        &repository.root,
                                    )
                                }),
                                state: None,
                                reference: None,
                            }),
                            crate::waits::WaitTarget::Mission(_)
                            | crate::waits::WaitTarget::Node { .. }
                            | crate::waits::WaitTarget::Memory(_)
                            | crate::waits::WaitTarget::Run(_) => None,
                        }),
                    unread: self.missions.outside.unread(&mission.id, &node.key)
                        || wait_unread.is_some(),
                    wait_unread,
                    wait_last_run: match &node.plan.wait_target {
                        Some(crate::waits::WaitTarget::Run(_)) => {
                            self.node_last_run(&mission.id, &node.key)
                        }
                        _ => None,
                    },
                    reopened: node.reopened,
                    started_at_unix_ms: node.started_at_unix_ms,
                    finished_at_unix_ms: node.finished_at_unix_ms,
                    commit: node.commit.clone(),
                    landing,
                    verdict: node.verdict,
                    checks: node.checks,
                    plan: record.and_then(|record| self.worker_plan(record)),
                    attention: node.attention.as_ref().map(|attention| {
                        let operator = attention.reason.operator_first();
                        AttentionView {
                            reason: attention.reason,
                            pr: attention.pr,
                            repo: attention
                                .pr
                                .map(|_| attention.repo.clone().unwrap_or_else(|| repo.clone())),
                            reference: attention.pr.and_then(reference_of),
                            to: if operator {
                                AttentionTo::Operator
                            } else {
                                AttentionTo::Conductor
                            },
                            since_unix_ms: attention.since_unix_ms,
                            choices: attention.reason.choices(conductor_present),
                            unmet_nodes: if attention.reason
                                == crate::missions::AttentionReason::CloseRefused
                            {
                                u32::try_from(self.unmet_done_nodes(mission).len())
                                    .unwrap_or(u32::MAX)
                            } else {
                                0
                            },
                        }
                    }),
                    hide: node.hide.clone(),
                    review_rounds: node
                        .review_line(crate::mission_health::review_limit(mission))
                        .map(|line| ReviewRounds {
                            line: line.key.clone(),
                            rounds: line.budget_rounds(),
                            limit: crate::mission_health::review_limit(mission),
                        }),
                    ready_at_unix_ms: ready_at(mission, node, &lines),
                    worked_at_unix_ms: node.worked_at_unix_ms,
                    own_met_at_unix_ms: node.own_met_at_unix_ms,
                    pushed_at_unix_ms: node.pushed_at_unix_ms,
                    warnings: node.warnings.clone(),
                    wait: mission.wait_of(node),
                    waiting_on: None,
                    work: None,
                    gate: None,
                    merge: super::mission_landing::node_merge(
                        mission,
                        node,
                        read.is_some_and(|pulls| crate::mission_health::merge_ready(node, pulls)),
                    ),
                };
                view.gate = self.gate_view(mission, node, view.plan.as_ref());
                view.waiting_on = waiting_on(mission, &view, &lines);
                let row = record.and_then(|record| self.worker_row(record));
                let activity = row.map(|row| row.turn.phase);
                let own_work_left =
                    row.is_some_and(|row| super::mission_halt::own_work_left(row.turn.waits_on));
                // The map draws a stop, and a worker gone, from when a
                // warning judgment first saw it (`stop_clock`), so not
                // before one did.
                let clock = self
                    .missions
                    .stop_clock
                    .get(&super::mission_health::stop_key(mission, node))
                    .copied();
                let fact = crate::mission_health::NodeFacts {
                    worker: Some(crate::mission_health::WorkerLife::Running),
                    stopped: record
                        .and_then(|record| {
                            self.worker_stopped(record, ledger, &mission.conductor.actor)
                        })
                        .and_then(|stop| {
                            clock.map(|since| crate::mission_health::WorkerStopped {
                                since_unix_ms: since,
                                ..stop
                            })
                        }),
                    ..Default::default()
                };
                let stopped = crate::mission_health::stopped_worker(
                    mission,
                    node,
                    &fact,
                    pulls.of(node),
                    &operator_waits,
                );
                view.work = node_work(mission, &view, activity, own_work_left, stopped, clock);
                view
            })
            .collect();
        let closed = sleeping.closed.iter().cloned().collect::<Vec<_>>();
        // Under the operator's stop, the ones still at work; else the ones the
        // cap counts.
        let running = self.halt_running(mission).unwrap_or_else(|| {
            ledger.map_or(0, |ledger| {
                crate::coordination::mission_workers(
                    ledger,
                    &mission.id,
                    &closed,
                    crate::coordination::running().as_deref(),
                )
            })
        });
        // An answer waits for a stop however the doorbell last held it.
        let answer_halted = self.halt_holds_bell(&mission.conductor.actor);
        let mut view = MissionView {
            id: mission.id.clone(),
            title: mission.title().to_owned(),
            planned_title: mission
                .given_title
                .is_some()
                .then(|| mission.blueprint.title.clone()),
            tool: self.mission_tool(mission),
            bot_folder_name: self
                .desk_mission_uses_bot_folder(mission)
                .then(|| self.desk_folder_label(mission.bot_folder.as_deref())),
            workspace_id: mission.workspace_id.clone(),
            project: mission.project.clone(),
            checkout_path: mission.checkout_path.clone(),
            device_id: mission.device_id.clone(),
            status: mission.status,
            scope: mission.blueprint.scope,
            destination: mission.blueprint.destination.clone(),
            cap: mission.blueprint.cap,
            repos: repositories
                .iter()
                .map(|repo| MissionRepoView {
                    key: repo.key.clone(),
                    label: hide_platform::path::wire_name(&repo.root).to_owned(),
                    root: repo.root.clone(),
                    git: repo.git,
                    destination: destination_of(repo),
                    workspace_id: if repo.home {
                        Some(mission.workspace_id.clone()).filter(|id| !id.is_empty())
                    } else {
                        self.snapshot
                            .navigator
                            .workspaces
                            .iter()
                            .find(|workspace| {
                                workspace.device_id == mission.device_id
                                    && workspace.path == repo.root
                            })
                            .map(|workspace| workspace.id.clone())
                    },
                    worked: nodes
                        .iter()
                        .any(|node| node.repos.iter().any(|worked| worked.key == repo.key)),
                })
                .collect(),
            exempt: mission.exempt,
            strength: mission.blueprint.strength,
            checkers: mission.checkers.clone(),
            conductor: ConductorView {
                pane_id: mission.conductor.actor.pane_id.clone(),
                name: mission.conductor.actor.name.clone(),
                agent_kind: mission.conductor.actor.kind.clone(),
                session: mission.conductor.session.clone(),
                present: conductor_present,
                takes_answers: self.conductor_takes_answers(&mission.conductor.actor),
                thread: self
                    .conductor_thread(&mission.conductor.actor)
                    .and_then(|number| self.conductor_thread_ref(number)),
            },
            nodes,
            landing_order: landing_order(mission, |node| {
                node_landing(
                    mission,
                    node,
                    self.missions.outside.unread(&mission.id, &node.key),
                )
            }),
            stack_waiting: stack_waiting(mission),
            merge_order: mission.blueprint.merge_order.clone(),
            check: mission.blueprint.check.clone(),
            github: mission.blueprint.github.clone(),
            decision: mission.decision.clone(),
            // A decision from before questions has nothing beside its line
            // and no time it was asked (answered under key 0).
            question: mission.decision.as_ref().and(mission.question.clone()).map(
                |mut question| {
                    // The links are the book's; the map draws `decision_views`.
                    question.views.clear();
                    question
                },
            ),
            decision_views: self.decision_views(mission),
            answer: mission.answer.as_ref().map(|answer| AnswerView {
                key: answer.key,
                text: answer.text.clone(),
                option: answer.option,
                // A thread Conductor's answer is its next turn's input and
                // settles when that turn ends done: nothing is typed, so
                // there is no delivery to say (D-07, B17).
                state: (!thread_conducts).then(|| {
                    if self.missions.answers_typing.contains(&mission.id) {
                        AnswerState::Sending
                    } else if answer.unconfirmed {
                        AnswerState::Unconfirmed
                    } else if answer_halted || self.missions.answers_held.contains_key(&mission.id)
                    {
                        AnswerState::Waiting
                    } else {
                        AnswerState::Sending
                    }
                }),
                hold: (!thread_conducts
                    && !answer.unconfirmed
                    && !self.missions.answers_typing.contains(&mission.id))
                .then(|| {
                    if answer_halted {
                        Some(AnswerHold::Halted)
                    } else if self.missions.answers_forced.get(&mission.id) == Some(&answer.key) {
                        Some(AnswerHold::Forced)
                    } else {
                        self.missions.answers_held.get(&mission.id).copied()
                    }
                })
                .flatten(),
            }),
            // A reason holds only while its cause does: a Conductor that took
            // the mission over, or a device back, can be answered again (B39).
            answer_failed: mission
                .answer_failed
                .filter(|failure| match failure {
                    AnswerFailure::ConductorGone => {
                        !self.conductor_present(&mission.conductor.actor)
                    }
                    AnswerFailure::DeviceDisconnected => self.mission_stale(mission),
                    AnswerFailure::AnswersPending => self
                        .conductor_thread(&mission.conductor.actor)
                        .is_some_and(|thread| self.thread_answers_full(thread)),
                    AnswerFailure::SendFailed => true,
                    AnswerFailure::SessionUnreadable => false,
                })
                .or_else(|| {
                    // An answer the doorbell holds on a session it cannot
                    // read says so, for as long as the read refuses.
                    (mission.answer.is_some()
                        && self.missions.answers_held.contains_key(&mission.id)
                        && self.delivery_unreadable(&mission.conductor.actor).is_some())
                    .then_some(AnswerFailure::SessionUnreadable)
                }),
            end_asked: mission.end_asked_at_unix_ms.is_some(),
            halt: self.halt_view(mission),
            conductor_letters: self.conductor_letters(mission, ledger, now).0,
            delay: mission.delay.clone(),
            delay_until_unix_ms: mission.delay.as_ref().and(mission.delay_until_unix_ms),
            report: mission.report.clone(),
            safety_net: self
                .operator_safety_net(mission, ledger, now)
                .map(|(net, told)| SafetyNetView {
                    parent_told: told.map(Into::into),
                    choices: net
                        .conductor_present
                        .then_some(crate::missions::OperatorAction::HandBack)
                        .into_iter()
                        .collect(),
                    notice_held: net.nodes.iter().find_map(|&at| {
                        match self.conductor_notice(mission, &mission.node_at(at).key, ledger) {
                            super::status_cells::ConductorNotice::Held { reason, .. } => {
                                Some(reason)
                            }
                            _ => None,
                        }
                    }),
                    conductor_present: net.conductor_present,
                    since_unix_ms: net.since_unix_ms,
                    nodes: net
                        .nodes
                        .iter()
                        .filter_map(|&at| {
                            let node = mission.node_at(at);
                            let (reason, since_unix_ms, pr) =
                                crate::mission_health::held_of(mission, node)?;
                            Some(HeldNodeView {
                                key: node.key.clone(),
                                title: node.title().to_owned(),
                                reason,
                                pr,
                                reference: pr.and_then(|pr| self.node_reference(mission, node, pr)),
                                since_unix_ms,
                                choices: super::mission_net::held_choices(
                                    reason,
                                    net.conductor_present,
                                ),
                            })
                        })
                        .collect(),
                }),
            skipped_alone: skipped_alone(mission),
            created_at_unix_ms: mission.created_at_unix_ms,
            started_at_unix_ms: mission.started_at_unix_ms,
            closed_at_unix_ms: mission.closed_at_unix_ms,
            running: u32::try_from(running).unwrap_or(u32::MAX),
            stale: self.mission_stale(mission),
            // The oldest of the mission's repositories' reads: one stale
            // read dims the marks it drew (B16).
            github_stale: reads.all().any(|github| github.status.stale),
            github_read_at_unix_ms: reads
                .all()
                .filter_map(|github| github.status.last_success_at_unix_ms)
                .min(),
            asks: Vec::new(),
        };
        view.asks = super::mission_asks::asks_of(&view, |node| {
            let record = node.agent_id.as_deref().and_then(|id| agents.get(id))?;
            super::mission_asks::worker_raise(self.worker_row(record)?)
                .map(super::mission_asks::WorkerRaise::owned)
        });
        view
    }

    /// The panes of the workers of open missions' nodes in progress, whose
    /// escalation is their mission's ask (`mission_asks::asks_of`) and is
    /// never lifted onto their Conductor's row (`escalation::lift`). Empty
    /// with no open mission, without reading the ledger. Built once per
    /// session projection, which already copies every row: one pass over
    /// the open missions' nodes and their registrations, bounded by the book
    /// and the ledger.
    pub(super) fn mission_worker_panes(
        &self,
        ledger: Option<&crate::delivery::ledger::Ledger>,
    ) -> std::collections::HashSet<String> {
        let mut open = self
            .missions
            .book
            .missions
            .iter()
            .filter(|mission| mission.status.open())
            .peekable();
        if open.peek().is_none() {
            return std::collections::HashSet::new();
        }
        let missions: Vec<&Mission> = open.collect();
        let records = worker_records(ledger, missions.iter().copied());
        missions
            .iter()
            .flat_map(|mission| mission.nodes())
            .filter(|node| node.status.asks_for_its_worker())
            .filter_map(|node| records.get(node.agent_id.as_deref()?))
            .map(|record| record.pane_on(self.node.as_str()))
            .collect()
    }

    /// Makes the published missions what the record and the facts beside
    /// it say now; the snapshot sends them again only when they moved.
    ///
    /// It runs on every snapshot read, under the lock. With no mission it
    /// does nothing; otherwise it compares two counters, one ledger pointer,
    /// two bits per mission and the workers asleep, and makes views again
    /// only when one moved or a worker being made stops counting. While any
    /// agent sleeps, reading the workers asleep looks each mission's worker
    /// registrations up in the ledger. A closed mission's view is made again
    /// only when the book, its pull requests, its device's answer or a
    /// worker's sleep moved: its Conductor's presence and its workers' count no
    /// longer show, and a worker pane that moves after the close is followed
    /// on the next of those.
    pub(super) fn refresh_missions(&mut self) {
        self.refresh_missions_at(crate::delivery::worker::now());
    }

    /// `refresh_missions` at `now`.
    pub(super) fn refresh_missions_at(&mut self, now: u64) {
        let failed = self
            .missions
            .unreadable
            .as_ref()
            .map(|_| "unreadable".to_owned());
        if self.missions.book.missions.is_empty() {
            if !self.snapshot.missions.items.is_empty() || self.snapshot.missions.failed != failed {
                self.snapshot.missions = MissionsSnapshot {
                    items: Vec::new(),
                    failed,
                };
                self.publish_project_tasks();
            }
            self.missions.views = ViewsMadeFrom::default();
            return;
        }
        let ledger = self.delivery_state().ok();
        let present: Vec<bool> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| {
                mission.status.open() && self.conductor_present(&mission.conductor.actor)
            })
            .collect();
        let stale: Vec<bool> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| self.mission_stale(mission))
            .collect();
        let unreadable: Vec<bool> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| self.delivery_unreadable(&mission.conductor.actor).is_some())
            .collect();
        // A worker falls asleep or wakes with no other input moving, so which
        // workers sleep is an input of its own, a closed mission's as much as
        // an open one's; with no sleep record the workers are never looked up
        // (the records are read lazily).
        let sleeping = self.sleeping_registrations(std::iter::once(()).flat_map(|()| {
            worker_records(ledger.as_deref(), self.missions.book.missions.iter()).into_values()
        }));
        let rows_and_holds = self.rows_and_holds_digest(ledger.as_deref());
        let views_generation: Vec<u64> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| self.mission_views_generation(mission))
            .collect();
        let defaults: Vec<Option<String>> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| self.project_default_branch(&mission.device_id, &mission.project))
            .collect();
        let tools: Vec<_> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| self.mission_tool(mission))
            .collect();
        let running = crate::coordination::running();
        let memory_unread = self.memory_unread_of_missions();
        let wait_runs_revision = self.missions.wait_runs.nodes_revision;
        let before = &self.missions.views;
        let same_ledger = match (&before.ledger, &ledger) {
            (Some(weak), Some(ledger)) => std::ptr::eq(weak.as_ptr(), Arc::as_ptr(ledger)),
            (None, None) => true,
            _ => false,
        };
        let closed_kept = before.made
            && before.book_edit == self.missions.book_edit
            && before.plans_edit == self.plans.edit
            && before.github_edit == self.missions.github_edit
            && before.stale == stale
            && before.sleeping == sleeping
            && before.defaults == defaults
            && before.tools == tools
            && before.running == running;
        if closed_kept
            && same_ledger
            && before.present == present
            && before.unreadable == unreadable
            && before.memory_unread == memory_unread
            && before.wait_runs_revision == wait_runs_revision
            && before.rows_and_holds == rows_and_holds
            && before.views_generation == views_generation
            && now < before.until
            && self.snapshot.missions.failed == failed
        {
            return;
        }
        // A closed mission whose node waits on the operator is drawn again
        // with the rows, which decide where it shows in Needs You (B14), and
        // one whose done nodes' Views moved with its rows of them.
        let kept: Vec<bool> = self
            .missions
            .book
            .missions
            .iter()
            .enumerate()
            .map(|(index, mission)| {
                closed_kept
                    && !mission.status.open()
                    && !operator_waits(mission)
                    && before.views_generation.get(index) == views_generation.get(index)
            })
            .collect();
        let made: Vec<&Mission> = self
            .missions
            .book
            .missions
            .iter()
            .zip(&kept)
            .filter(|(_, kept)| !**kept)
            .map(|(mission, _)| mission)
            .collect();
        let agents = worker_records(ledger.as_deref(), made.iter().copied());
        let items = self
            .missions
            .book
            .missions
            .iter()
            .zip(&kept)
            .map(|(mission, kept)| {
                let kept = kept
                    .then(|| {
                        self.snapshot
                            .missions
                            .items
                            .iter()
                            .find(|view| view.id == mission.id)
                    })
                    .flatten();
                match kept {
                    Some(view) => view.clone(),
                    None => for_snapshot(MissionView {
                        destination: self.judged_destination(mission),
                        ..self.view_mission_at(mission, &agents, &sleeping, ledger.as_deref(), now)
                    }),
                }
            })
            .collect();
        let held_due = self
            .missions
            .book
            .missions
            .iter()
            .filter_map(|mission| self.conductor_letters(mission, ledger.as_deref(), now).1)
            .min()
            .unwrap_or(u64::MAX);
        // A safety net that comes up with nothing else moving is drawn when
        // its 20 minutes pass.
        let net_due = self
            .missions
            .book
            .missions
            .iter()
            .filter_map(|mission| {
                let net = self.mission_safety_net_due(mission, now);
                let told = self.net_parent_due(mission, now);
                net.into_iter().chain(told).min()
            })
            .min()
            .unwrap_or(u64::MAX);
        let until = held_due.min(net_due);
        let next = MissionsSnapshot { items, failed };
        if self.snapshot.missions != next {
            self.snapshot.missions = next;
            // The 작업 비용 tasks read the missions' nodes and PRs, and a
            // bot's week which of its missions ended.
            self.publish_project_tasks();
            self.publish_bot_weeks();
        }
        self.missions.views = ViewsMadeFrom {
            running,
            book_edit: self.missions.book_edit,
            plans_edit: self.plans.edit,
            github_edit: self.missions.github_edit,
            ledger: ledger.as_ref().map(Arc::downgrade),
            present,
            stale,
            unreadable,
            until,
            sleeping,
            rows_and_holds,
            views_generation,
            defaults,
            tools,
            memory_unread,
            wait_runs_revision,
            made: true,
            announced: false,
        };
    }

    /// Announces once that the published missions' next due time passed (a
    /// Conductor's held letter or notice coming of age, a safety net coming
    /// up) with nothing else moving, so an idle Mission screen pulls a
    /// snapshot whose read rebuilds them (`refresh_missions`). The
    /// runtime's existing tick calls it; it starts no timer of its own.
    pub(super) fn tick_mission_views(&mut self, now: u64) -> bool {
        let views = &mut self.missions.views;
        if !views.made || views.announced || now < views.until {
            return false;
        }
        views.announced = true;
        true
    }
}

impl Runtime {
    /// Whether the operator put away the row of `mission` and nothing asked
    /// since: it stays out of 내 차례 until a newer raise asks them, as its
    /// own line and as its thread's.
    pub(super) fn mission_put_away(&self, mission: &MissionView) -> bool {
        let put_away = self
            .missions
            .book
            .get(&mission.id)
            .and_then(|record| record.put_away_unix_ms);
        put_away.is_some_and(|at| {
            super::mission_asks::newest_ask_since(mission).is_some_and(|newest| newest <= at)
        })
    }

    /// Lays each device's missions that ask the operator anything
    /// (`MissionView::asks`) on that device's scope, by their first ask,
    /// oldest first, so its Needs You number counts each once however much
    /// it asks: the mission's one 내 차례 row, never the Conductor's row as
    /// well. Run after the mission views, which decide the asks.
    pub(super) fn publish_mission_asks(&mut self) -> bool {
        let mut waiting: std::collections::BTreeMap<String, Vec<(u64, String)>> =
            std::collections::BTreeMap::new();
        // A mission a Hide Bot thread's session conducts calls as that
        // thread's line while Hide Bot calls (with-hide/hide#3802): never as
        // its own line as well. Off, its own line stands again.
        let called = self.desk_thread_called_missions();
        for mission in &self.snapshot.missions.items {
            // Oldest first, as the view orders them.
            let Some(since) = mission.asks.first().map(|ask| ask.since_unix_ms) else {
                continue;
            };
            if self.mission_put_away(mission) || called.contains(mission.id.as_str()) {
                continue;
            }
            waiting
                .entry(mission.device_id.clone())
                .or_default()
                .push((since, mission.id.clone()));
        }
        let oldest_first = |asks: std::collections::BTreeMap<String, Vec<(u64, String)>>| {
            asks.into_iter()
                .map(|(owner, mut missions)| {
                    missions.sort();
                    (owner, missions.into_iter().map(|(_, id)| id).collect())
                })
                .collect()
        };
        self.agent_scope_cache
            .note_mission_asks(oldest_first(waiting))
            && self.refresh_agent_scopes()
    }
}

/// Whether a node of a closed `mission` may wait on the operator: any raise
/// it holds, since its Conductor has finished with it and the safety net
/// holds it at once.
fn operator_waits(mission: &Mission) -> bool {
    mission.nodes().any(|node| node.attention.is_some())
}

/// The newest letters `node`'s worker sent or got, newest first, at most
/// `NODE_LETTER_LIMIT` (with-hide/hide-private#552), its registration read
/// from the mission's `agents` (`worker_records`): none for a node with no
/// worker.
fn node_letters(
    ledger: &crate::delivery::ledger::Ledger,
    agents: &HashMap<&str, &crate::coordination::AgentRecord>,
    node: Node<'_>,
) -> Vec<NodeLetter> {
    let Some(worker) = node.agent_id.as_deref().and_then(|agent| agents.get(agent)) else {
        return Vec::new();
    };
    newest_letters(ledger, |letter| {
        letter.sender.same_identity(&worker.actor) || letter.recipient.same_identity(&worker.actor)
    })
}

/// The newest letters `node`'s checkers wrote to its Conductor, newest
/// first, at most `NODE_LETTER_LIMIT`: the letters its worker may read
/// (`Mission::checker_letters`), listed with their ids so the worker finds
/// them without being told (with-hide/hide-private#668), each checker's
/// registration read from the mission's `agents`.
fn node_checker_letters(
    ledger: &crate::delivery::ledger::Ledger,
    agents: &HashMap<&str, &crate::coordination::AgentRecord>,
    mission: &Mission,
    node: Node<'_>,
) -> Vec<NodeLetter> {
    let pairs: Vec<(&crate::delivery::Actor, &crate::delivery::Actor)> = mission
        .checker_letters(node)
        .filter_map(|(checker, conductor)| Some((&agents.get(checker)?.actor, conductor)))
        .collect();
    newest_letters(ledger, |letter| {
        pairs.iter().any(|(checker, conductor)| {
            letter.sender.same_identity(checker) && letter.recipient.same_identity(conductor)
        })
    })
}

/// A worker's life as its mission reads it (`coordination::life`): a
/// worker whose pane was closed is no worker to the mission, as when its
/// registration ended, until a reopen brings it back; one whose agent moved
/// its conversation to its own background session still works there, so the
/// mission starts no other worker for it (a letter to it is refused
/// `target_in_background`).
pub(super) fn worker_life(
    record: &crate::coordination::AgentRecord,
    sleeping: &crate::coordination::RegistrationFacts,
) -> crate::delivery::answer::Runtime {
    use crate::delivery::answer::Runtime as Life;
    match crate::coordination::life(record, sleeping) {
        Life::Closed => Life::Ended,
        Life::Background => Life::Running,
        life => life,
    }
}

impl Runtime {
    /// What the open missions still need from the delivery ledger: their
    /// Conductors, and their nodes' workers and bound checkers, whose
    /// health and letters are read from their registrations. Before the
    /// book is read, or while it cannot be, every registration is held:
    /// a Conductor or a directly bound worker need not have a mission spawn.
    pub(super) fn mission_holds(
        &self,
        ledger: Option<&crate::delivery::ledger::Ledger>,
        held: &mut crate::coordination::Held,
    ) {
        if self.missions.store.is_none() || self.missions.unreadable.is_some() {
            held.agents.extend(
                ledger
                    .into_iter()
                    .flat_map(|ledger| &ledger.agents)
                    .map(|agent| agent.id.clone()),
            );
            for spawn in ledger
                .into_iter()
                .flat_map(|ledger| &ledger.spawns)
                .filter(|spawn| spawn.mission.is_some())
            {
                held.spawns.insert(spawn.id.clone());
                held.agents.extend(spawn.child.clone());
            }
            return;
        }
        let open = || {
            self.missions
                .book
                .missions
                .iter()
                .filter(|mission| mission.status.open())
        };
        held.agents.extend(
            open()
                .filter_map(|mission| mission.conductor.agent_id.clone())
                .chain(named_agents(open()).into_iter().map(str::to_owned)),
        );
    }
}

/// The registrations `missions` name: their nodes' workers and bound
/// checkers (B29).
pub(super) fn named_agents<'m>(
    missions: impl Iterator<Item = &'m Mission>,
) -> std::collections::HashSet<&'m str> {
    missions
        .flat_map(|mission| &mission.nodes)
        .flat_map(|node| {
            node.agent_id.as_deref().into_iter().chain(
                node.criteria
                    .iter()
                    .flat_map(|line| &line.checkers)
                    .filter_map(|checker| checker.agent_id.as_deref()),
            )
        })
        .collect()
}

/// The registrations of the workers and checkers `missions` name, read in
/// one pass.
fn worker_records<'a, 'm>(
    ledger: Option<&'a crate::delivery::ledger::Ledger>,
    missions: impl Iterator<Item = &'m Mission>,
) -> HashMap<&'a str, &'a crate::coordination::AgentRecord> {
    let wanted = named_agents(missions);
    let Some(ledger) = ledger.filter(|_| !wanted.is_empty()) else {
        return HashMap::new();
    };
    ledger
        .agents
        .iter()
        .filter(|record| wanted.contains(record.id.as_str()))
        .map(|record| (record.id.as_str(), record))
        .collect()
}

/// The launch `record`'s pane says Hide started the registration's own
/// conversation with: the pane's record names that conversation, so a later
/// session in the same pane, or the same pane id on another machine, is
/// never taken for it.
fn proven_launch(
    launches: &std::collections::BTreeMap<String, crate::model::PaneLaunch>,
    node: &str,
    record: &crate::coordination::AgentRecord,
) -> Option<crate::missions::NodeLaunch> {
    let launch = launches
        .get(&record.pane_on(node))
        .filter(|launch| launch.session.as_deref() == Some(record.session.as_str()))?;
    Some(crate::missions::NodeLaunch {
        agent_id: record.id.clone(),
        agent: launch.kind.clone(),
        profile: launch
            .profile
            .as_ref()
            .map(|profile| crate::missions::NodeProfile {
                id: profile.id.clone(),
                name: profile.name.clone(),
            }),
        model: launch.choice.model.clone(),
        effort: launch.choice.effort.clone(),
    })
}

/// The node's step on its four-step bar (D-42, D-48): a pull request's is
/// the task stage the core gives every task; a direct change's follows its
/// branch and review; a node that changes no code has none (D-53).
fn node_stage(node: Node<'_>, pr_state: Option<PrState>) -> Option<u8> {
    if node.plan.kind != NodeKind::Change {
        return None;
    }
    if let Some(state) = pr_state {
        return Some(crate::agent_state::tally::tasks::stage_of(state));
    }
    match (node.plan.delivery, node.status) {
        (_, NodeStatus::Planned) => None,
        (Some(Delivery::Direct), NodeStatus::Done) => Some(4),
        (Some(Delivery::Direct), _) if node.branch.is_some() => Some(2),
        _ => Some(1),
    }
}
