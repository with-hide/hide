//! Missions, and the events and the brief of the one that is open.

use std::sync::Arc;

use serde_json::json;

use super::plans::plan_view;
use super::pulls::{change_request_ref, repo_pr, session_identity};
use super::{Written, assert_described, text, value};
use crate::agent_state::escalation::Cause;
use crate::coordination::human_turn::HumanKind;
use crate::delivery::answer::Runtime;
use crate::delivery::held::{HeldFor, HeldLetters};
use crate::launch::LaunchProfile;
use crate::mission_criteria::{
    Checker, Criterion, CriterionKind, CriterionState, GateVia, Recorded, Role, Rule, Skip, Tally,
};
use crate::mission_events::{AnswerSource, EventKind, MissionEvent};
use crate::mission_health::{CellReason, HeldReason};
use crate::mission_issues::NodeIssue;
use crate::missions::{
    AnswerFailure, AttentionReason, AttentionTo, Blocked, Checks, Delivery, Dependency, FixReason,
    GateWhen, HideAction, HideMark, MissionScope, MissionStatus, NodeKind, NodeLaunch, NodeProfile,
    NodeStatus, NodeWait, NodeWarning, OperatorAction, PageStill, Preset, Question, StopCause,
    Strength, Verdict, ViewLink, WaitingOn, WarningKind, Worker,
};
use crate::model::{BotThreadRef, ConnectionStarter, PrState};
use crate::runtime::mission_asks::{AskHuman, MissionAskKind, MissionAskView};
use crate::runtime::mission_brief::MissionBriefSnapshot;
use crate::runtime::mission_events::MissionEventsSnapshot;
use crate::runtime::mission_gates::{GateState, GateView};
use crate::runtime::mission_halt::{HaltMoving, HaltMovingView, HaltPlan, HaltStageView, HaltView};
use crate::runtime::mission_landing::{
    LandingAction, LandingProof, MergeBy, MergeStep, NodeLanding, NodeMerge, NodeStack,
};
use crate::runtime::mission_net::ParentToldView;
use crate::runtime::mission_views::{LinkedView, LinkedViewBy, ViewReopen};
use crate::runtime::missions::{
    AnswerHold, AnswerState, AnswerView, AttentionView, ConductorView, HeldNodeView,
    MissionRepoView, MissionView, MissionsSnapshot, NodePrView, NodeRepoView, NodeView, NodeWork,
    OutsideView, ReviewRounds, SafetyNetView, SkippedAloneView,
};
use crate::view_feedback::Opener;
use crate::view_layout::{DisplayKind, KeptView};
use crate::waits::MemoryAsk;
use crate::waits::run::{RunAsk, RunResult, RunSeen};
use crate::waits::{WaitFailure, WaitProgress, WaitTarget};
use hide_agent_adapter::account::{AccountKey, ProfileId};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("MissionsSnapshot", value(missions_snapshot())),
        ("MissionsSnapshot", value(MissionsSnapshot::default())),
        ("MissionEventsSnapshot", value(mission_events_snapshot())),
        (
            "MissionEventsSnapshot",
            value(MissionEventsSnapshot::default()),
        ),
        ("MissionBriefSnapshot", value(mission_brief_snapshot())),
        (
            "MissionHaltStage",
            value(HaltStageView::Planning {
                waits_on: HaltPlan::Conductor,
            }),
        ),
        (
            "MissionBriefSnapshot",
            value(MissionBriefSnapshot::default()),
        ),
        ("LandingProof", value(LandingProof::Merged)),
        (
            "LandingProof",
            value(LandingProof::InMain {
                commit: text("commit"),
            }),
        ),
        ("LandingProof", value(LandingProof::Outside)),
        (
            "MissionLanding",
            value(NodeLanding::Landed {
                proof: LandingProof::InMain {
                    commit: text("commit"),
                },
            }),
        ),
        (
            "MissionLanding",
            value(NodeLanding::Left {
                action: LandingAction::Merge,
            }),
        ),
        (
            "MissionLanding",
            value(NodeLanding::Unread {
                action: LandingAction::Merge,
            }),
        ),
        ("AccountKey", value(AccountKey::Default)),
        ("AccountKey", value(AccountKey::Folder(text("folder")))),
        ("AccountKey", value(AccountKey::Name(text("name")))),
        ("MissionWaitTarget", value(WaitTarget::Pr(1))),
        (
            "MissionWaitTarget",
            value(WaitTarget::Branch(text("branch"))),
        ),
        ("MissionWaitTarget", value(WaitTarget::Ci(1))),
        (
            "MissionWaitTarget",
            value(WaitTarget::Mission(text("mission"))),
        ),
        (
            "MissionWaitTarget",
            value(WaitTarget::Node {
                mission: text("mission"),
                node: text("node"),
            }),
        ),
        ("MissionWaitTarget", value(WaitTarget::Memory(memory_ask()))),
        // No size: the ask is written `true`.
        (
            "MissionWaitTarget",
            value(WaitTarget::Memory(MemoryAsk::default())),
        ),
        ("MissionWaitTarget", value(WaitTarget::Run(run_ask()))),
        (
            "MissionStopCause",
            value(StopCause::Limit { line: text("line") }),
        ),
        (
            "MissionStopCause",
            value(StopCause::Error { line: text("line") }),
        ),
        (
            "MissionWaitingOn",
            value(WaitingOn::Attention {
                to: AttentionTo::Conductor,
                reason: AttentionReason::MergedUnproven,
            }),
        ),
        ("MissionWaitingOn", value(WaitingOn::Decision)),
        ("MissionWaitingOn", value(WaitingOn::Blocked)),
        (
            "MissionWaitingOn",
            value(WaitingOn::Nodes {
                keys: vec![dependency()],
            }),
        ),
        ("MissionWaitingOn", value(WaitingOn::Start)),
        ("MissionWaitingOn", value(WaitingOn::Worker)),
        ("MissionWaitingOn", value(WaitingOn::Review)),
        ("MissionWaitingOn", value(WaitingOn::Verify)),
        ("MissionWaitingOn", value(WaitingOn::Ci)),
        ("MissionWaitingOn", value(WaitingOn::Merge)),
        (
            "MissionWaitingOn",
            value(WaitingOn::Below { node: text("node") }),
        ),
        (
            "MissionWaitingOn",
            value(WaitingOn::Target {
                target: WaitTarget::Pr(1),
            }),
        ),
        ("MissionWaitingOn", value(WaitingOn::Conductor)),
        ("MissionNodeWork", value(NodeWork::Working)),
        (
            "MissionNodeWork",
            value(NodeWork::Waiting {
                on: WaitingOn::Attention {
                    to: AttentionTo::Conductor,
                    reason: AttentionReason::MergedUnproven,
                },
            }),
        ),
        ("MissionNodeWork", value(NodeWork::Asleep)),
        (
            "MissionNodeWork",
            value(NodeWork::Stopped {
                cause: Some(StopCause::Limit { line: text("line") }),
                since_unix_ms: 1,
            }),
        ),
        (
            "MissionNodeWork",
            value(NodeWork::NoWorker {
                since_unix_ms: Some(1),
            }),
        ),
        (
            "HeldReason",
            value(HeldReason::Raise(AttentionReason::MergedUnproven)),
        ),
        (
            "HeldReason",
            value(HeldReason::Cell(CellReason::WarningReviewFails)),
        ),
    ]
}

pub(super) fn connection_starter() -> ConnectionStarter {
    ConnectionStarter {
        connection: text("connection"),
        name: text("name"),
    }
}

fn mission_repo_view() -> MissionRepoView {
    MissionRepoView {
        key: text("key"),
        label: text("label"),
        root: text("root"),
        git: true,
        destination: Some(text("destination")),
        workspace_id: Some(text("workspace_id")),
        worked: true,
    }
}

fn bot_thread_ref() -> BotThreadRef {
    BotThreadRef {
        bot: Some(text("bot")),
        thread: 1,
    }
}

fn conductor_view() -> ConductorView {
    ConductorView {
        pane_id: text("pane_id"),
        name: text("name"),
        agent_kind: text("agent_kind"),
        session: Some(session_identity()),
        present: true,
        takes_answers: true,
        thread: Some(bot_thread_ref()),
    }
}

fn node_issue() -> NodeIssue {
    NodeIssue {
        label: text("label"),
        repository: Some(text("repository")),
        url: Some(text("url")),
    }
}

fn dependency() -> Dependency {
    Dependency {
        node: text("node"),
        line: Some(text("line")),
    }
}

fn worker() -> Worker {
    Worker {
        agent: text("agent"),
        profile: Some(ProfileId(text("value"))),
        model: Some(text("model")),
        effort: Some(text("effort")),
        effort_auto: true,
    }
}

fn node_profile() -> NodeProfile {
    NodeProfile {
        id: ProfileId(text("value")),
        name: text("name"),
    }
}

fn node_launch() -> NodeLaunch {
    NodeLaunch {
        agent_id: text("agent_id"),
        agent: text("agent"),
        profile: Some(node_profile()),
        model: Some(text("model")),
        effort: Some(text("effort")),
    }
}

fn node_pr_view() -> NodePrView {
    NodePrView {
        number: 1,
        repo: text("repo"),
        state: Some(PrState::Failed),
        url: Some(text("url")),
        reference: Some(change_request_ref()),
        base: Some(text("base")),
    }
}

fn node_stack() -> NodeStack {
    NodeStack {
        on: text("on"),
        branch: Some(text("branch")),
        pr: Some(1),
    }
}

fn node_repo_view() -> NodeRepoView {
    NodeRepoView {
        key: text("key"),
        destination: Some(text("destination")),
        landing: Some(NodeLanding::Landed {
            proof: LandingProof::InMain {
                commit: text("commit"),
            },
        }),
        stack: Some(node_stack()),
    }
}

fn view_reopen() -> ViewReopen {
    ViewReopen {
        request_id: text("request_id"),
        refused: true,
    }
}

fn linked_view() -> LinkedView {
    LinkedView {
        device_id: text("device_id"),
        checkout_path: text("checkout_path"),
        display_id: text("display_id"),
        view: text("view"),
        kind: DisplayKind::File,
        label: text("label"),
        unseen: true,
        closed: true,
        by: LinkedViewBy::Conductor,
        pane_id: Some(text("pane_id")),
        reopens: vec![view_reopen()],
        still: Some(text("still")),
    }
}

fn recorded() -> Recorded {
    Recorded {
        role: Role::Worker,
        name: text("name"),
        agent_id: Some(text("agent_id")),
        at_unix_ms: 1,
    }
}

fn skip() -> Skip {
    Skip {
        reason: text("reason"),
        decision: Some(1),
        follow_up: Some(text("follow_up")),
    }
}

fn checker() -> Checker {
    Checker {
        worker: worker(),
        agent_id: Some(text("agent_id")),
        state: CriterionState::Open,
        evidence: Some(text("evidence")),
        summary: Some(text("summary")),
        at_unix_ms: Some(1),
        commit: Some(text("commit")),
        rounds: 1,
        pane_id: Some(text("pane_id")),
        machine: Some(text("machine")),
    }
}

fn tally() -> Tally {
    Tally {
        passed: 1,
        total: 1,
    }
}

fn launch_profile() -> LaunchProfile {
    LaunchProfile {
        id: ProfileId(text("value")),
        name: text("name"),
        account: AccountKey::Folder(text("folder")),
    }
}

fn opener() -> Opener {
    Opener {
        device_id: text("device_id"),
        terminal_id: text("terminal_id"),
        session: Some(text("session")),
        resume: Some(text("resume")),
        resume_path: Some(text("resume_path")),
        provider: text("provider"),
        name: text("name"),
        profile: Some(launch_profile()),
        thread: Some(1),
        proved_terminal: Some(text("proved_terminal")),
    }
}

fn kept_view() -> KeptView {
    KeptView {
        kind: DisplayKind::File,
        label: text("label"),
        address: text("address"),
        committed: true,
        opener: Some(opener()),
    }
}

fn page_still() -> PageStill {
    PageStill {
        name: text("name"),
        at_unix_ms: 1,
    }
}

fn view_link() -> ViewLink {
    ViewLink {
        device_id: text("device_id"),
        checkout_path: text("checkout_path"),
        display_id: text("display_id"),
        attempt: 1,
        at_unix_ms: 1,
        worker: true,
        kept: Some(kept_view()),
        still: Some(page_still()),
    }
}

fn criterion() -> Criterion {
    Criterion {
        key: text("key"),
        kind: CriterionKind::Own,
        text: Some(text("text")),
        state: CriterionState::Open,
        by: Some(recorded()),
        evidence: Some(text("evidence")),
        summary: Some(text("summary")),
        commit: Some(text("commit")),
        reruns: 1,
        rerunning: true,
        sent_back: true,
        skip: Some(skip()),
        rule: Some(Rule::All),
        checkers: vec![checker()],
        tally: Some(tally()),
        found_by: Some(text("found_by")),
        rounds: 1,
        budget_from: 1,
        via: Some(GateVia::Card),
        asked: Some(1),
        shown: vec![view_link()],
        when: GateWhen::Start,
        after: Some(1),
    }
}

pub(super) fn memory_ask() -> MemoryAsk {
    serde_json::from_value(json!("4GB")).expect("a size a wait asks for")
}

pub(super) fn run_ask() -> RunAsk {
    RunAsk {
        command: text("command"),
        every_secs: 1,
        timeout_secs: 1,
    }
}

fn wait_progress() -> WaitProgress {
    WaitProgress { done: 1, total: 1 }
}

pub(super) fn run_seen() -> RunSeen {
    RunSeen {
        at_unix_ms: 1,
        result: RunResult::Exited { code: Some(1) },
    }
}

fn outside_view() -> OutsideView {
    OutsideView {
        base: Some(text("base")),
        state: Some(PrState::Failed),
        reference: Some(change_request_ref()),
    }
}

fn checks() -> Checks {
    Checks {
        passed: 1,
        total: 1,
    }
}

fn attention_view() -> AttentionView {
    AttentionView {
        reason: AttentionReason::MergedUnproven,
        pr: Some(1),
        repo: Some(text("repo")),
        reference: Some(change_request_ref()),
        to: AttentionTo::Conductor,
        since_unix_ms: 1,
        choices: vec![OperatorAction::Done],
        unmet_nodes: 1,
    }
}

fn hide_mark() -> HideMark {
    HideMark {
        action: HideAction::Done,
        pr: Some(1),
        why: Some(FixReason::CiFailed),
        at_unix_ms: 1,
    }
}

fn review_rounds() -> ReviewRounds {
    ReviewRounds {
        line: text("line"),
        rounds: 1,
        limit: 1,
    }
}

fn node_warning() -> NodeWarning {
    NodeWarning {
        kind: WarningKind::ReviewFails,
        from_unix_ms: 1,
        since_unix_ms: 1,
        told_unix_ms: Some(1),
        cause: Some(StopCause::Limit { line: text("line") }),
    }
}

fn node_wait() -> NodeWait {
    NodeWait {
        why: text("why"),
        until_unix_ms: 1,
        mission: true,
    }
}

fn gate_view() -> GateView {
    GateView {
        state: GateState::Ahead,
        look: text("look"),
        when: GateWhen::Start,
        ask: Some(1),
        since_unix_ms: Some(1),
        long_wait_at_unix_ms: Some(1),
        via: Some(GateVia::Card),
        said: Some(text("said")),
        pin: Some(1),
    }
}

fn node_merge() -> NodeMerge {
    NodeMerge {
        by: MergeBy::Operator,
        why: Some(text("why")),
        state: MergeStep::Ahead,
        prs: vec![1],
        pulls: vec![repo_pr()],
    }
}

fn node_view() -> NodeView {
    NodeView {
        key: text("key"),
        title: text("title"),
        planned_title: Some(text("planned_title")),
        issues: vec![node_issue()],
        kind: NodeKind::Change,
        preset: Some(Preset::Research),
        icon: Some("icon"),
        depends_on: vec![dependency()],
        status: NodeStatus::Planned,
        blocked: Some(Blocked::UpstreamDropped),
        delivery: Some(Delivery::Pr),
        worker: Some(worker()),
        agent_id: Some(text("agent_id")),
        agent_runtime: Some(Runtime::Running),
        launched: Some(node_launch()),
        pane_id: Some(text("pane_id")),
        machine: Some(text("machine")),
        pr: Some(1),
        prs: vec![node_pr_view()],
        repos: vec![node_repo_view()],
        base_pr: Some(1),
        base_reference: Some(change_request_ref()),
        stack: Some(node_stack()),
        branch: Some(text("branch")),
        pr_state: Some(PrState::Failed),
        pr_url: Some(text("pr_url")),
        pr_reference: Some(change_request_ref()),
        stage: Some(1),
        attempts: 1,
        line: Some(text("line")),
        reported: Some(text("reported")),
        views: vec![linked_view()],
        change: Some(text("change")),
        review: Some(text("review")),
        criteria: vec![criterion()],
        steps: vec![text("steps")],
        brief_bytes: Some(1),
        criteria_met: 1,
        criteria_skipped: 1,
        external: Some(WaitTarget::Pr(1)),
        wait_target: Some(WaitTarget::Pr(1)),
        wait_until_unix_ms: Some(1),
        wait_progress: Some(wait_progress()),
        wait_outcome: Some(WaitFailure::ClosedUnmerged),
        wait_checks: vec![text("wait_checks")],
        wait_unread: Some(crate::waits::MemoryValue::Level),
        wait_last_run: Some(run_seen()),
        outside: Some(outside_view()),
        unread: true,
        reopened: 1,
        started_at_unix_ms: Some(1),
        finished_at_unix_ms: Some(1),
        commit: Some(text("commit")),
        landing: Some(NodeLanding::Landed {
            proof: LandingProof::InMain {
                commit: text("commit"),
            },
        }),
        verdict: Some(Verdict::Pass),
        checks: Some(checks()),
        plan: Some(plan_view()),
        attention: Some(attention_view()),
        hide: Some(hide_mark()),
        review_rounds: Some(review_rounds()),
        ready_at_unix_ms: Some(1),
        worked_at_unix_ms: Some(1),
        own_met_at_unix_ms: Some(1),
        pushed_at_unix_ms: Some(1),
        warnings: vec![node_warning()],
        wait: Some(node_wait()),
        waiting_on: Some(WaitingOn::Attention {
            to: AttentionTo::Conductor,
            reason: AttentionReason::MergedUnproven,
        }),
        work: Some(NodeWork::Waiting {
            on: WaitingOn::Attention {
                to: AttentionTo::Conductor,
                reason: AttentionReason::MergedUnproven,
            },
        }),
        gate: Some(gate_view()),
        merge: Some(node_merge()),
    }
}

fn question() -> Question {
    Question {
        key: 1,
        why: Some(text("why")),
        options: vec![text("options")],
        recommend: Some(1),
        node: Some(text("node")),
        nodes: vec![text("nodes")],
        asked_at_unix_ms: 1,
        views: vec![view_link()],
        material_asked: true,
    }
}

fn answer_view() -> AnswerView {
    AnswerView {
        key: 1,
        text: text("text"),
        option: Some(1),
        state: Some(AnswerState::Sending),
        hold: Some(AnswerHold::Working),
    }
}

fn held_letters() -> HeldLetters {
    HeldLetters {
        count: 1,
        notices: 1,
        reason: HeldFor::Approval,
        since_unix_ms: 1,
    }
}

fn held_node_view() -> HeldNodeView {
    HeldNodeView {
        key: text("key"),
        title: text("title"),
        reason: HeldReason::Raise(AttentionReason::MergedUnproven),
        pr: Some(1),
        reference: Some(change_request_ref()),
        since_unix_ms: 1,
        choices: vec![OperatorAction::Done],
    }
}

fn parent_told_view() -> ParentToldView {
    ParentToldView {
        agent_id: text("agent_id"),
        name: text("name"),
        thread: Some(1),
        told_at_unix_ms: 1,
    }
}

fn safety_net_view() -> SafetyNetView {
    SafetyNetView {
        conductor_present: true,
        since_unix_ms: 1,
        nodes: vec![held_node_view()],
        notice_held: Some(HeldFor::Approval),
        parent_told: Some(parent_told_view()),
        choices: vec![OperatorAction::Done],
    }
}

fn ask_human() -> AskHuman {
    AskHuman {
        kind: HumanKind::Auth,
        place: text("place"),
    }
}

fn mission_ask_view() -> MissionAskView {
    MissionAskView {
        kind: MissionAskKind::Decision,
        node: Some(text("node")),
        nodes: vec![text("nodes")],
        cause: Some(Cause::ParentBlocked),
        line: Some(text("line")),
        human: Some(ask_human()),
        since_unix_ms: 1,
    }
}

fn skipped_alone_view() -> SkippedAloneView {
    SkippedAloneView {
        node: text("node"),
        title: text("title"),
        line: text("line"),
        kind: CriterionKind::Own,
        text: Some(text("text")),
        reason: text("reason"),
        follow_up: Some(text("follow_up")),
        by: text("by"),
        at_unix_ms: 1,
    }
}

fn halt_view() -> HaltView {
    HaltView {
        key: 1,
        since_unix_ms: 1,
        stage: HaltStageView::Telling {
            words: text("words"),
            state: Some(AnswerState::Sending),
            hold: Some(AnswerHold::Working),
        },
        failed: Some(AnswerFailure::ConductorGone),
        unsent: Some(text("unsent")),
        moving: vec![HaltMovingView {
            agent_id: text("agent_id"),
            name: text("name"),
            pane_id: text("pane_id"),
            conductor: true,
            why: HaltMoving::DeviceDisconnected,
        }],
    }
}

fn mission_view() -> MissionView {
    MissionView {
        id: text("id"),
        title: text("title"),
        planned_title: Some(text("planned_title")),
        tool: Some(connection_starter()),
        bot_folder_name: Some(text("bot_folder_name")),
        workspace_id: text("workspace_id"),
        project: text("project"),
        checkout_path: text("checkout_path"),
        device_id: text("device_id"),
        status: MissionStatus::Planning,
        scope: MissionScope::Pr,
        destination: Some(text("destination")),
        cap: 1,
        repos: vec![mission_repo_view()],
        exempt: true,
        strength: Some(Strength::Fast),
        checkers: Some(json!({"any": 1})),
        conductor: conductor_view(),
        nodes: vec![node_view()],
        merge_order: vec![text("merge_order")],
        landing_order: vec![text("landing_order")],
        stack_waiting: 1,
        check: Some(text("check")),
        github: Some(text("unread")),
        decision: Some(text("decision")),
        question: Some(question()),
        decision_views: vec![linked_view()],
        answer: Some(answer_view()),
        answer_failed: Some(AnswerFailure::ConductorGone),
        end_asked: true,
        halt: Some(halt_view()),
        conductor_letters: Some(held_letters()),
        delay: Some(text("delay")),
        delay_until_unix_ms: Some(1),
        report: Some(text("report")),
        safety_net: Some(safety_net_view()),
        asks: vec![mission_ask_view()],
        skipped_alone: vec![skipped_alone_view()],
        created_at_unix_ms: 1,
        started_at_unix_ms: Some(1),
        closed_at_unix_ms: Some(1),
        running: 1,
        stale: true,
        github_stale: true,
        github_read_at_unix_ms: Some(1),
    }
}

fn missions_snapshot() -> MissionsSnapshot {
    MissionsSnapshot {
        items: vec![mission_view()],
        failed: Some(text("failed")),
    }
}

fn mission_event() -> MissionEvent {
    MissionEvent {
        at_unix_ms: 1,
        kind: EventKind::Planned,
        node: Some(text("node")),
        status: Some(NodeStatus::Planned),
        line: Some(text("line")),
        options: vec![text("options")],
        count: Some(1),
        pr: Some(1),
        repo: Some(text("repo")),
        source: Some(AnswerSource::Banner),
        criterion: Some(text("criterion")),
        strength: Some(Strength::Fast),
        hide: Some(HideAction::Done),
        why: Some(FixReason::CiFailed),
        reason: Some(AttentionReason::MergedUnproven),
        action: Some(OperatorAction::Done),
        id: Some(text("id")),
    }
}

fn mission_events_snapshot() -> MissionEventsSnapshot {
    MissionEventsSnapshot {
        mission: Some(text("mission")),
        events: Arc::new(vec![Arc::new(mission_event())]),
        dropped: 1,
    }
}

fn mission_brief_snapshot() -> MissionBriefSnapshot {
    MissionBriefSnapshot {
        mission: Some(text("mission")),
        node: Some(text("node")),
        text: Some(text("text")),
    }
}
