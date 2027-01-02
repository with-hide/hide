//! Projects, checkouts, tabs and panes, and who works in them.

use std::collections::BTreeMap;

use super::disk::{cleanup_snapshot, disk_usage_snapshot, project_disk_snapshot};
use super::kit::agent_update;
use super::missions::{memory_ask, run_ask, run_seen};
use super::pulls::{
    change_request_ref, github_status_snapshot, issue_snapshot, project_issues_snapshot,
    project_tasks_snapshot, pull_request_snapshot, session_identity,
};
use super::{Written, assert_described, text, value};
use crate::agent_groups::GroupRole;
use crate::agent_sleep::SleepCause;
use crate::agent_state::escalation::{RaisedAsk, Verb};
use crate::agent_state::header::{Action, Band, BandKind, Header, Notice, NoticeTone, TurnRequest};
use crate::agent_state::tally::RowMark;
use crate::agent_state::tally::close::{
    Consequence, Counts, Decision, Row as CloseRow, StopRow, StopState, StopWork, Subtree,
};
use crate::agent_state::tally::lineage::{Folded, Line, Tree, TreeRow as LineageTreeRow, TurnKind};
use crate::agent_state::tally::project_status::{
    CheckoutMark, Dot, GitCounts, PrCounts, ProjectStatus, Stray,
};
use crate::agent_state::tally::relations::{Group, RelationTag, Row};
use crate::agent_state::tally::scope::{
    Buckets, GroupCounts, GroupRows, Listed, Member, OwnGroups, PeerUpdateLine, Place, PlaceKind,
    Raised, RequestGroup, RequestRow, Requests, RowRef, Scope, Section, TreeRow, TurnCounts,
};
use crate::agent_state::tally::tasks::{
    Card, Incoming, OutDevice, OutProject, TaskGroup, TaskState, Tasks,
};
use crate::agent_state::turn::{AgentGroup, RequestVerb, SubtreeState, TabState, Tone, ToneKind};
use crate::agent_state::work::board::{
    Board, Group as BoardGroup, Issue, PrFold, PrGroupId, PrReasonKind, Reason, Row as BoardRow,
};
use crate::coordination::human_turn::HumanKind;
use crate::delivery::typed::InputKind;
use crate::input_queue::{Failure, QueueRefusal};
use crate::issues::IssueLinkSnapshot;
use crate::missions::AttentionReason;
use crate::model::{
    AgentActionRefusal, AgentChipSnapshot, AgentGroupSnapshot, AgentGroupThreadSnapshot,
    AgentGroupsSnapshot, AgentSleepActionSnapshot, AgentSleepSnapshot, AgentStartReceiptSnapshot,
    AgentStatusCode, AgentWait, AskSubject, AsyncOperationSnapshot, CheckoutAgentSummary,
    CheckoutPurposeOrigin, CheckoutPurposeSnapshot, CheckoutSnapshot, Derived,
    DescendantCountsSnapshot, DetailItem, ForkSourceSnapshot, HandOffState,
    InactiveCheckoutGroupSnapshot, InactiveProjectGroupSnapshot, InputQueueCleared, InputQueueLine,
    InputQueueSnapshot, InputQueueState, InputRequestSnapshot, InputRequestState,
    LineageStepSnapshot, MarkCountsSnapshot, PaneChildrenSnapshot, PaneConnectionReason,
    PaneConnectionSnapshot, PaneFloorRefusal, PaneFloorSnapshot, PaneFocusRequestSnapshot,
    PaneForkSnapshot, PaneLayoutDirection, PaneLayoutNodeSnapshot, PaneLayoutSnapshot,
    PaneReopenFailure, PaneReopenSnapshot, PaneSnapshot, ProjectAgentPresenceSnapshot,
    ProjectAsleepSnapshot, RecentCheckout, RecentClosedNoticeSnapshot, RecentClosedPendingSnapshot,
    RecentClosedSnapshot, RecentPlace, RunningProgram, ServerEndpointSnapshot,
    SessionCheckoutFolds, SidebarLens, SidebarProject, SidebarSection, SidebarSections, SleepState,
    StrayHandOffSnapshot, StripTabKind, StripTabSnapshot, SubagentCountsSnapshot, TabAgentSnapshot,
    TabNaming, TabSnapshot, TemporaryProject, TerminalPaneSnapshot, UnpushedSnapshot,
    WorkspaceRegistration, WorkspaceRemovalGateSnapshot, WorkspaceSnapshot,
    WorktreeAgentLineSnapshot, WorktreeBranchLoss, WorktreeDeletionBlock,
    WorktreeDeletionGateSnapshot, WorktreeDeletionWarning, WorktreeDiscard, WorktreeRemovalNotice,
    WorktreeRemovalSnapshot, WorktreeSnapshot,
};
use crate::peer_machines::PeerUpdate;
use crate::runtime::group_starts::StartState;
use crate::waits::{WaitLine, WaitTarget};
use hide_node_link::worktrees::{RemovalBranch, RemovalStop};
use hide_screen_rules::Asks;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("Workspace", value(workspace_snapshot())),
        (
            "InactiveProjectGroup",
            value(inactive_project_group_snapshot()),
        ),
        (
            "InactiveProjectGroup",
            value(InactiveProjectGroupSnapshot::default()),
        ),
        ("AgentScope", value(scope())),
        ("AgentScope", value(Scope::default())),
        ("PaneHeader", value(header())),
        ("PaneHeader", value(Header::default())),
        ("PaneLayout", value(pane_layout_snapshot())),
        ("PaneFloor", value(pane_floor_snapshot())),
        ("PaneFloor", value(PaneFloorSnapshot::default())),
        ("PaneFocusRequest", value(pane_focus_request_snapshot())),
        ("TerminalPane", value(terminal_pane_snapshot())),
        ("TerminalPane", value(TerminalPaneSnapshot::default())),
        ("InputRequest", value(input_request_snapshot())),
        ("AsyncOperation", value(async_operation_snapshot())),
        ("InputQueue", value(input_queue_snapshot())),
        ("RecentClosed", value(recent_closed_snapshot())),
        ("RecentClosed", value(RecentClosedSnapshot::default())),
        ("RecentCheckout", value(recent_checkout())),
        ("WorkspaceRegistration", value(workspace_registration())),
        (
            "WorkspaceRegistration",
            value(WorkspaceRegistration::default()),
        ),
        ("SidebarLens", value(SidebarLens::Projects)),
        ("SidebarSections", value(sidebar_sections())),
        ("SidebarProject", value(sidebar_project())),
        ("StrayHandOff", value(stray_hand_off_snapshot())),
        ("WorktreeRemoval", value(worktree_removal_snapshot())),
        (
            "CloseDecision",
            value(Decision::StatusUnknown {
                label: text("label"),
            }),
        ),
        ("CloseDecision", value(Decision::Confirm)),
        ("CloseDecision", value(Decision::Close)),
        ("DeletionBlock", value(WorktreeDeletionBlock::Main)),
        (
            "DeletionBlock",
            value(WorktreeDeletionBlock::Locked {
                name: text("name"),
                reason: text("reason"),
            }),
        ),
        (
            "DeletionBlock",
            value(WorktreeDeletionBlock::IgnoredScanUnavailable),
        ),
        (
            "DeletionWarning",
            value(WorktreeDeletionWarning::Uncommitted { files: 1 }),
        ),
        ("DeletionWarning", value(WorktreeDeletionWarning::Nested)),
        ("DeletionWarning", value(WorktreeDeletionWarning::Base)),
        (
            "DeletionWarning",
            value(WorktreeDeletionWarning::StatusUnknown),
        ),
        (
            "DeletionWarning",
            value(WorktreeDeletionWarning::Unmerged { ahead: 1 }),
        ),
        ("DeletionWarning", value(WorktreeDeletionWarning::NotPushed)),
        (
            "DeletionWarning",
            value(WorktreeDeletionWarning::IgnoredRepositories { count: 1 }),
        ),
        (
            "BranchLoss",
            value(WorktreeBranchLoss::Commits {
                count: 1,
                base: Some(text("base")),
            }),
        ),
        ("BranchLoss", value(WorktreeBranchLoss::NotMerged)),
        ("BranchLoss", value(WorktreeBranchLoss::Unknown)),
        ("PaneReopenSnapshot", value(PaneReopenSnapshot::Pending)),
        (
            "PaneReopenSnapshot",
            value(PaneReopenSnapshot::Failed {
                reason: PaneReopenFailure::StartRefused,
            }),
        ),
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
        ("MissionWaitTarget", value(WaitTarget::Run(run_ask()))),
        ("AskSubject", value(AskSubject::PlanReview { steps: 1 })),
        (
            "AskSubject",
            value(AskSubject::MissionDecision {
                line: text("line"),
                views: 1,
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::MissionAttention {
                node: text("node"),
                reason: AttentionReason::MergedUnproven,
                unmet: 1,
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::InputUnconfirmed {
                input: InputKind::Brief,
                spent: true,
                held: true,
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::HumanTurn {
                id: text("id"),
                kind: HumanKind::Auth,
                place: text("place"),
                device: Some(text("device")),
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::OpenAsk {
                id: text("id"),
                line: text("line"),
                quote: Some(text("quote")),
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::ChildUnanswered {
                child: text("child"),
                answer_here: true,
            }),
        ),
        (
            "AskSubject",
            value(AskSubject::Screen {
                asks: Asks::FolderTrust,
            }),
        ),
        (
            "LayoutNode",
            value(PaneLayoutNodeSnapshot::Pane {
                pane_id: text("pane_id"),
            }),
        ),
        (
            "LayoutNode",
            value(PaneLayoutNodeSnapshot::Split {
                direction: PaneLayoutDirection::Right,
                ratio: 1.0,
                first: Box::new(PaneLayoutNodeSnapshot::Pane {
                    pane_id: text("pane_id"),
                }),
                second: Box::new(PaneLayoutNodeSnapshot::Pane {
                    pane_id: text("pane_id"),
                }),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Pane {
                pane_id: text("pane_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Mission {
                mission_id: text("mission_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Automation {
                automation_id: text("automation_id"),
            }),
        ),
        (
            "RecentPlace",
            value(RecentPlace::Desk {
                bot: text("bot"),
                thread: Some(1),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::PullRequest {
                workspace_id: text("workspace_id"),
                number: 1,
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Record {
                session: session_identity(),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Session {
                device_id: text("device_id"),
                terminal_id: text("terminal_id"),
                session: Some(session_identity()),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Mission {
                mission: text("mission"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Plan {
                session: session_identity(),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Worktrees {
                workspace_id: text("workspace_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Cost {
                workspace_id: text("workspace_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Remains {
                workspace_id: text("workspace_id"),
                checkout_id: text("checkout_id"),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::Branch {
                workspace_id: text("workspace_id"),
                row: text("row"),
                path: Some(text("path")),
            }),
        ),
        (
            "DetailItem",
            value(DetailItem::AutomationRun {
                automation: text("automation"),
                run: 1,
            }),
        ),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::Removed {
                branch: RemovalBranch::Kept,
            }),
        ),
        (
            "RemovalStop",
            value(RemovalStop::RegistrationUnreadable {
                reason: text("reason"),
            }),
        ),
        ("RemovalStop", value(RemovalStop::NotRegistered)),
        ("RemovalStop", value(RemovalStop::Main)),
        (
            "RemovalStop",
            value(RemovalStop::Locked {
                name: text("name"),
                reason: text("reason"),
            }),
        ),
        ("RemovalStop", value(RemovalStop::IdentityChanged)),
        ("RemovalStop", value(RemovalStop::HoldsBase)),
        ("RemovalStop", value(RemovalStop::Nested)),
        (
            "RemovalStop",
            value(RemovalStop::StateUnreadable {
                reason: text("reason"),
            }),
        ),
        ("RemovalStop", value(RemovalStop::Changed { files: 1 })),
        (
            "RemovalStop",
            value(RemovalStop::IgnoredRepositories {
                names: vec![text("names")],
            }),
        ),
        ("RemovalStop", value(RemovalStop::IgnoredListChanged)),
        (
            "RemovalStop",
            value(RemovalStop::NotMovedBack { path: text("path") }),
        ),
        ("RemovalStop", value(RemovalStop::GitRefused)),
        ("RemovalStop", value(RemovalStop::StillThere)),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::Stopped {
                stop: RemovalStop::Locked {
                    name: text("name"),
                    reason: text("reason"),
                },
                panes_closed: true,
            }),
        ),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::StillRunning {
                programs: vec![running_program()],
            }),
        ),
        ("RemovalNotice", value(WorktreeRemovalNotice::PaneAppeared)),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::ChangedWhileClosing),
        ),
        ("RemovalNotice", value(WorktreeRemovalNotice::CloseFailed)),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::HostFailed {
                panes_closed: true,
                reason: Some(text("reason")),
            }),
        ),
        ("RemovalNotice", value(WorktreeRemovalNotice::ResultUnknown)),
        (
            "RemovalNotice",
            value(WorktreeRemovalNotice::WorkerUnavailable),
        ),
    ]
}

fn row() -> Row {
    Row {
        pane_id: text("pane_id"),
        occurrence: 1,
        depth: 1,
        tag: Some(RelationTag::Here),
        caption_parent: Some(text("caption_parent")),
    }
}

fn group() -> Group {
    Group {
        issues: vec![text("issues")],
        project_id: text("project_id"),
        checkout_id: text("checkout_id"),
        rows: vec![row()],
    }
}

fn listed() -> Listed {
    Listed {
        pane_id: text("pane_id"),
        device_id: text("device_id"),
        device_label: Some(text("device_label")),
        remote: true,
        index: 1,
    }
}

fn place() -> Place {
    Place {
        project_id: text("project_id"),
        checkout_id: text("checkout_id"),
        kind: PlaceKind::Folder,
    }
}

fn out_device() -> OutDevice {
    OutDevice {
        device_id: text("device_id"),
        label: Some(text("label")),
        project_id: text("project_id"),
        pane_ids: vec![text("pane_ids")],
    }
}

fn out_project() -> OutProject {
    OutProject {
        project_id: text("project_id"),
        label: text("label"),
    }
}

fn card() -> Card {
    Card {
        root: text("root"),
        state: TaskState::NeedsYou,
        group: TaskGroup::NeedsYou,
        read: true,
        since_unix_ms: Some(1),
        stage: Some(1),
        members: vec![text("members")],
        checkouts: vec![text("checkouts")],
        out_devices: vec![out_device()],
        out_projects: vec![out_project()],
        recency: text("recency"),
    }
}

fn incoming() -> Incoming {
    Incoming {
        root: text("root"),
        root_device_id: text("root_device_id"),
        root_device_label: Some(text("root_device_label")),
        root_project_id: text("root_project_id"),
        pane_ids: vec![text("pane_ids")],
    }
}

fn tasks() -> Tasks {
    Tasks {
        cards: vec![card()],
        incoming: vec![incoming()],
        needs_you: 1,
        recency: text("recency"),
    }
}

fn stop_row() -> StopRow {
    StopRow {
        pane_id: text("pane_id"),
        agent: true,
        label: text("label"),
        state: StopState::Active,
    }
}

fn stop_work() -> StopWork {
    StopWork {
        rows: vec![stop_row()],
        unknown: Some(1),
    }
}

fn close_row() -> CloseRow {
    CloseRow {
        pane_id: text("pane_id"),
        depth: 1,
        target: true,
        state: SubtreeState::Working,
    }
}

fn counts() -> Counts {
    Counts {
        working: 1,
        waiting: 1,
        unread: 1,
        unknown: 1,
    }
}

fn subtree() -> Subtree {
    Subtree {
        ids: vec![text("ids")],
        rows: vec![close_row()],
        counts: counts(),
        unknown: true,
        target_unknown: true,
    }
}

fn consequence() -> Consequence {
    Consequence {
        decision: Decision::StatusUnknown {
            label: text("label"),
        },
        stop_work: stop_work(),
        subtree: Some(subtree()),
        subtree_all: Some(subtree()),
    }
}

fn reason() -> Reason {
    Reason {
        kind: PrReasonKind::Merge,
        name: Some(text("name")),
        text: Some(text("text")),
        count: Some(1),
        since_unix_ms: Some(1),
        base: Some(text("base")),
    }
}

fn row_ref() -> RowRef {
    RowRef {
        pane_id: text("pane_id"),
        occurrence: 1,
    }
}

fn issue() -> Issue {
    Issue {
        key: text("key"),
        label: text("label"),
        url: Some(text("url")),
        task_key: Some(text("task_key")),
    }
}

fn board_row() -> BoardRow {
    BoardRow {
        number: 1,
        group: PrGroupId::NeedsYou,
        fold: Some(PrFold::Team),
        reason: reason(),
        agents: vec![row_ref()],
        by_agent: true,
        agent_pane: Some(text("agent_pane")),
        checkout_id: Some(text("checkout_id")),
        checkout_ids: vec![text("checkout_ids")],
        issue: Some(issue()),
    }
}

fn board_group() -> BoardGroup {
    BoardGroup {
        group: PrGroupId::NeedsYou,
        numbers: vec![1],
    }
}

fn board() -> Board {
    Board {
        rows: vec![board_row()],
        groups: vec![board_group()],
        needs_you: 1,
    }
}

fn pr_counts() -> PrCounts {
    PrCounts {
        open: 1,
        mergeable: 1,
        failed: 1,
        review: 1,
        checking: 1,
    }
}

fn dot() -> Dot {
    Dot {
        checkout_id: text("checkout_id"),
        state: CheckoutMark::Changed,
    }
}

fn git_counts() -> GitCounts {
    GitCounts {
        worktrees: 1,
        behind: Some(1),
        changed: 1,
        unpushed: 1,
        removable: 1,
        dots: vec![dot()],
    }
}

fn stray() -> Stray {
    Stray {
        checkout_id: text("checkout_id"),
        branch: Some(text("branch")),
        name: Some(text("name")),
        pane_id: Some(text("pane_id")),
        agent: Default::default(),
        changed_files: 1,
        unpushed: 1,
        failed_pr: Some(1),
        since_unix_ms: Some(1),
        head: Default::default(),
    }
}

fn project_status() -> ProjectStatus {
    ProjectStatus {
        projected: true,
        prs: pr_counts(),
        git: git_counts(),
        strays: vec![stray()],
        strays_total: 1,
    }
}

fn raised() -> Raised {
    Raised {
        group: AgentGroup::NeedsYou,
        shown: vec![row_ref()],
        more: vec![row_ref()],
    }
}

fn peer_update_line() -> PeerUpdateLine {
    PeerUpdateLine {
        device_id: text("device_id"),
        name: text("name"),
        update: PeerUpdate::Here,
        since_unix_ms: 1,
    }
}

fn own_groups() -> OwnGroups {
    OwnGroups {
        mission_asks: AgentGroup::NeedsYou,
        automation_asks: AgentGroup::NeedsYou,
        automation_looks: AgentGroup::NeedsYou,
        desk_asks: AgentGroup::NeedsYou,
        desk_reads: AgentGroup::NeedsYou,
        connection_requests: AgentGroup::NeedsYou,
        peer_updates: AgentGroup::NeedsYou,
    }
}

fn group_counts() -> GroupCounts {
    GroupCounts {
        needs_you: 1,
        done: 1,
        working: 1,
        seen: 1,
    }
}

fn group_rows() -> GroupRows {
    GroupRows {
        group: text("group"),
        rows: vec![row_ref()],
    }
}

fn mark_counts_snapshot() -> MarkCountsSnapshot {
    MarkCountsSnapshot {
        turn: 1,
        going: 1,
        done: 1,
        unread: 1,
    }
}

fn tree_row() -> TreeRow {
    TreeRow {
        pane_id: text("pane_id"),
        occurrence: 1,
        depth: 1,
        descendants: 1,
    }
}

fn section() -> Section {
    Section {
        group: text("group"),
        rows: vec![tree_row()],
        count: 1,
    }
}

fn member() -> Member {
    Member {
        pane_id: text("pane_id"),
        project_id: text("project_id"),
        checkout_id: text("checkout_id"),
    }
}

fn buckets() -> Buckets {
    Buckets {
        turn: 1,
        working: 1,
        delegating: 1,
        resting: 1,
    }
}

fn turn_counts() -> TurnCounts {
    TurnCounts {
        question: 1,
        approval: 1,
        error: 1,
        done: 1,
    }
}

fn request_row() -> RequestRow {
    RequestRow {
        member: 1,
        children: vec![text("children")],
    }
}

fn request_group() -> RequestGroup {
    RequestGroup {
        verb: RequestVerb::Answer,
        rows: vec![1],
    }
}

fn requests() -> Requests {
    Requests {
        rows: vec![request_row()],
        groups: vec![request_group()],
        counts: BTreeMap::from([(RequestVerb::Answer, 1)]),
        todo: 1,
        answer: 1,
    }
}

fn line() -> Line {
    Line {
        key: text("key"),
        candidates: vec![text("candidates")],
        branch: Some(text("branch")),
        pull_request: Some(1),
        device_id: Some(text("device_id")),
    }
}

pub(super) fn descendant_counts_snapshot() -> DescendantCountsSnapshot {
    DescendantCountsSnapshot {
        error: 1,
        approval: 1,
        question: 1,
        working: 1,
        done: 1,
        unknown: Default::default(),
    }
}

fn folded() -> Folded {
    Folded {
        tiers: vec![vec![line()]],
        overflow: 1,
        badge_descendants: 1,
        badge_counts: descendant_counts_snapshot(),
        badge_children: vec![text("badge_children")],
    }
}

fn lineage_tree_row() -> LineageTreeRow {
    LineageTreeRow {
        pane_id: text("pane_id"),
        occurrence: 1,
        depth: 1,
    }
}

fn tree() -> Tree {
    Tree {
        rows: vec![lineage_tree_row()],
        visible_rows: vec![lineage_tree_row()],
        shown: vec![text("shown")],
        more: 1,
        needs_you: true,
        turn_kind: Some(TurnKind::Question),
    }
}

pub(super) fn scope() -> Scope {
    Scope {
        overview_needs_you: 1,
        has_working: true,
        relations: BTreeMap::from([(text("relations"), vec![group()])]),
        listed: vec![listed()],
        places: BTreeMap::from([(text("places"), place())]),
        places_live: true,
        tasks: tasks(),
        closes: BTreeMap::from([(text("closes"), consequence())]),
        prs: board(),
        status: project_status(),
        git_mark: Some(CheckoutMark::Changed),
        raised: vec![raised()],
        mission_asks: vec![text("mission_asks")],
        automation_asks: vec![text("automation_asks")],
        automation_looks: vec![text("automation_looks")],
        desk_asks: vec![1],
        desk_reads: vec![1],
        connection_requests: [(); 0],
        peer_updates: vec![peer_update_line()],
        own_groups: own_groups(),
        needs_you_lines: 1,
        owners: BTreeMap::from([(text("owners"), text("owners"))]),
        badge_total: 1,
        rows: vec![row_ref()],
        total: 1,
        overview_total: 1,
        roots: vec![row_ref()],
        groups: group_counts(),
        group_rows: vec![group_rows()],
        descendants: BTreeMap::from([(text("descendants"), 1)]),
        children: BTreeMap::from([(text("children"), vec![text("children")])]),
        marks: mark_counts_snapshot(),
        sections: vec![section()],
        members: vec![member()],
        buckets: buckets(),
        turns: turn_counts(),
        requests: requests(),
        folded: BTreeMap::from([(text("folded"), folded())]),
        tree: tree(),
        sidebar_tree: tree(),
        global_tree: tree(),
    }
}

fn agent_group_thread_snapshot() -> AgentGroupThreadSnapshot {
    AgentGroupThreadSnapshot {
        thread: 1,
        tab_id: text("tab_id"),
        title: Some(text("title")),
    }
}

pub(super) fn agent_group_snapshot() -> AgentGroupSnapshot {
    AgentGroupSnapshot {
        id: Some(text("id")),
        name: Some(text("name")),
        tabs: vec![text("tabs")],
        role: Some(GroupRole::Desk),
        bot: Some(text("bot")),
        threads: vec![agent_group_thread_snapshot()],
    }
}

pub(super) fn agent_start_receipt_snapshot() -> AgentStartReceiptSnapshot {
    AgentStartReceiptSnapshot {
        request_id: text("request_id"),
        group_id: Some(text("group_id")),
        area_id: text("area_id"),
        draft_tab_id: Some(text("draft_tab_id")),
        live_tab_id: Some(text("live_tab_id")),
        pane_id: Some(text("pane_id")),
        add_pane: true,
        state: StartState::Pending,
        agent_kind: Some(text("agent_kind")),
        agent_phase: Some(text("agent_phase")),
    }
}

fn agent_groups_snapshot() -> AgentGroupsSnapshot {
    AgentGroupsSnapshot {
        selected: Some(text("selected")),
        groups: vec![agent_group_snapshot()],
        drafts: vec![text("drafts")],
        start_receipts: vec![agent_start_receipt_snapshot()],
    }
}

fn issue_link_snapshot() -> IssueLinkSnapshot {
    IssueLinkSnapshot {
        issue: issue_snapshot(),
        source: text("source"),
    }
}

fn checkout_agent_summary() -> CheckoutAgentSummary {
    CheckoutAgentSummary {
        representative_pane_id: Some(text("representative_pane_id")),
        needs_you: 1,
        done: 1,
        working: 1,
        seen: 1,
        unknown: 1,
        marks: mark_counts_snapshot(),
    }
}

fn checkout_purpose_snapshot() -> CheckoutPurposeSnapshot {
    CheckoutPurposeSnapshot {
        text: text("text"),
        origin: CheckoutPurposeOrigin::Token,
    }
}

fn unpushed_snapshot() -> UnpushedSnapshot {
    UnpushedSnapshot {
        remote: text("remote"),
        count: 1,
    }
}

pub(super) fn tone() -> Tone {
    Tone {
        kind: ToneKind::Subtle,
        read: true,
    }
}

fn agent_chip_snapshot() -> AgentChipSnapshot {
    AgentChipSnapshot {
        tone: tone(),
        pane_id: text("pane_id"),
        label: text("label"),
        checkout_label: Some(text("checkout_label")),
        detail: Some(text("detail")),
        status_word_visible: true,
        agent_kind: text("agent_kind"),
        demand: text("demand"),
        activity: text("activity"),
        emphasized: true,
        mark: RowMark::Turn,
        status_code: AgentStatusCode::Error,
        delegated: true,
    }
}

fn worktree_agent_line_snapshot() -> WorktreeAgentLineSnapshot {
    WorktreeAgentLineSnapshot {
        agents: vec![agent_chip_snapshot()],
        uninstrumented_reason: Some(text("uninstrumented_reason")),
        uninstrumented_label: Some(text("uninstrumented_label")),
        uninstrumented_code: Some(text("uninstrumented_code")),
    }
}

fn worktree_discard() -> WorktreeDiscard {
    WorktreeDiscard {
        changed_files: Some(1),
        nested: true,
        status_unknown: true,
        ignored_repositories: vec![text("ignored_repositories")],
    }
}

pub(super) fn worktree_deletion_gate_snapshot() -> WorktreeDeletionGateSnapshot {
    WorktreeDeletionGateSnapshot {
        blocked: Some(WorktreeDeletionBlock::Locked {
            name: text("name"),
            reason: text("reason"),
        }),
        warnings: vec![WorktreeDeletionWarning::Uncommitted { files: 1 }],
        pane_count: 1,
        can_delete_branch: true,
        branch_loss: Some(WorktreeBranchLoss::Commits {
            count: 1,
            base: Some(text("base")),
        }),
        discard: Some(worktree_discard()),
    }
}

pub(super) fn worktree_snapshot() -> WorktreeSnapshot {
    WorktreeSnapshot {
        lock_reason: Some(text("lock_reason")),
        ignored_repositories: vec![text("ignored_repositories")],
        ignored_scan_unavailable: Some(text("ignored_scan_unavailable")),
        head_sha: Some(text("head_sha")),
        last_commit_subject: Some(text("last_commit_subject")),
        last_commit_unix_seconds: Some(1),
        nested: true,
        in_base: Default::default(),
        merged: Some(true),
        upstream_state: text("upstream_state"),
        behind_upstream: Some(1),
        created_at_unix_ms: Some(1),
        unavailable_reason: Some(text("unavailable_reason")),
        last_fetch_at_unix_ms: Some(1),
        measured_at_unix_ms: Some(1),
        pane_count: 1,
        agent_line: worktree_agent_line_snapshot(),
        disk: disk_usage_snapshot(),
        pull_request: Some(pull_request_snapshot()),
        github: github_status_snapshot(),
        deletion_gate: worktree_deletion_gate_snapshot(),
        open_error: Some(text("open_error")),
        path: text("path"),
        branch: Some(text("branch")),
        missing: true,
        is_main: true,
        dirty: true,
        changed_file_count: 1,
        base_branch: Some(text("base_branch")),
        ahead: 1,
        behind: 1,
        added_lines: 1,
        removed_lines: 1,
        unpushed: Some(unpushed_snapshot()),
    }
}

fn tab_state() -> TabState {
    TabState { mark_tone: tone() }
}

fn tab_agent_snapshot() -> TabAgentSnapshot {
    TabAgentSnapshot {
        state: tab_state(),
        agent_kind: text("agent_kind"),
        mark: RowMark::Turn,
        demand: text("demand"),
        activity: text("activity"),
        emphasized: true,
        wait: Some(AgentWait::Children),
        status_code: AgentStatusCode::Error,
        profile: Some(text("profile")),
    }
}

pub(super) fn fork_source_snapshot() -> ForkSourceSnapshot {
    ForkSourceSnapshot {
        pane_id: Some(text("pane_id")),
        label: Some(text("label")),
    }
}

fn pane_fork_snapshot() -> PaneForkSnapshot {
    PaneForkSnapshot {
        available: true,
        reason: Some(AgentActionRefusal::Unsupported),
        forked_from: Some(fork_source_snapshot()),
    }
}

fn server_endpoint_snapshot() -> ServerEndpointSnapshot {
    ServerEndpointSnapshot {
        host: text("host"),
        port: 1,
    }
}

fn pane_connection_snapshot() -> PaneConnectionSnapshot {
    PaneConnectionSnapshot {
        connected: true,
        can_reopen: true,
        reason: Some(PaneConnectionReason::CodexSharedServer),
        reopen: Some(PaneReopenSnapshot::Failed {
            reason: PaneReopenFailure::StartRefused,
        }),
        update: Some(agent_update()),
    }
}

fn subagent_counts_snapshot() -> SubagentCountsSnapshot {
    SubagentCountsSnapshot {
        working: Some(1),
        done: Some(1),
        blocked: Some(1),
    }
}

fn pane_children_snapshot() -> PaneChildrenSnapshot {
    PaneChildrenSnapshot {
        instrumented: true,
        uninstrumented_reason: Some(text("uninstrumented_reason")),
        uninstrumented_label: Some(text("uninstrumented_label")),
        uninstrumented_code: Some(text("uninstrumented_code")),
        chips: vec![agent_chip_snapshot()],
        connection: Some(pane_connection_snapshot()),
        representative: Some(agent_chip_snapshot()),
        subagents: subagent_counts_snapshot(),
    }
}

fn lineage_step_snapshot() -> LineageStepSnapshot {
    LineageStepSnapshot {
        pane_id: text("pane_id"),
        label: text("label"),
        siblings: vec![agent_chip_snapshot()],
    }
}

pub(super) fn wait_line() -> WaitLine {
    WaitLine {
        target: WaitTarget::Pr(1),
        until_unix_ms: 1,
        reference: Some(change_request_ref()),
        unread: Some(crate::waits::MemoryValue::Level),
        last_run: Some(run_seen()),
        run_short: Some(text("run_short")),
    }
}

pub(super) fn agent_sleep_snapshot() -> AgentSleepSnapshot {
    AgentSleepSnapshot {
        state: SleepState::Sleeping,
        reason: Some(text("reason")),
        since_unix_ms: 1,
        progress: Some(text("progress")),
        cause: Some(SleepCause::MemoryPressure),
        wait: Some(wait_line()),
    }
}

fn agent_sleep_action_snapshot() -> AgentSleepActionSnapshot {
    AgentSleepActionSnapshot {
        available: true,
        reason: Some(AgentActionRefusal::Unsupported),
    }
}

fn pane_snapshot() -> PaneSnapshot {
    PaneSnapshot {
        device_id: Derived(text("value")),
        device_pane_id: Derived(text("value")),
        start_claim: Default::default(),
        terminal_id: Some(text("terminal_id")),
        failed_terminal_id: Some(text("failed_terminal_id")),
        conversation_kept: true,
        id: text("id"),
        engine_label: Some(text("engine_label")),
        terminal_title: Some(text("terminal_title")),
        cwd: text("cwd"),
        status_code: AgentStatusCode::Error,
        requires_close_confirmation: true,
        requires_close_status_check: true,
        identity_label: Some(text("identity_label")),
        activity_at_unix_ms: Some(1),
        fork: pane_fork_snapshot(),
        ports: vec![1],
        servers: vec![server_endpoint_snapshot()],
        children: Some(pane_children_snapshot()),
        lineage_path: vec![lineage_step_snapshot()],
        sleep: Some(agent_sleep_snapshot()),
        sleep_action: Some(agent_sleep_action_snapshot()),
    }
}

fn tab_naming() -> TabNaming {
    TabNaming {
        focused_pane_id: text("focused_pane_id"),
        number: 1,
        processes: BTreeMap::from([(text("focused_pane_id"), text("program"))]),
        raw: text("raw"),
        automatic: text("automatic"),
        by_operator: true,
    }
}

fn tab_snapshot() -> TabSnapshot {
    TabSnapshot {
        naming: tab_naming(),
        agent: Some(tab_agent_snapshot()),
        id: Some(text("id")),
        workspace_id: Some(text("workspace_id")),
        checkout_id: Some(text("checkout_id")),
        label: Some(text("label")),
        empty: true,
        delegated: true,
        automation: true,
        panes: vec![pane_snapshot()],
    }
}

fn strip_tab_snapshot() -> StripTabSnapshot {
    StripTabSnapshot {
        id: text("id"),
        kind: StripTabKind::Engine,
        source_id: text("source_id"),
        label: text("label"),
        preview: true,
        agent_identity: Some(agent_chip_snapshot()),
    }
}

fn checkout_snapshot() -> CheckoutSnapshot {
    CheckoutSnapshot {
        agent_groups: Some(agent_groups_snapshot()),
        agent_scope: scope(),
        issue: Some(issue_link_snapshot()),
        task_key: Some(text("task_key")),
        closes_task_keys: vec![text("closes_task_keys")],
        branch_issue: Default::default(),
        head_oid: Default::default(),
        engine_repo_root: Default::default(),
        github: github_status_snapshot(),
        agent_summary: checkout_agent_summary(),
        id: text("id"),
        workspace_id: text("workspace_id"),
        label: text("label"),
        path: text("path"),
        branch: Some(text("branch")),
        purpose: Some(checkout_purpose_snapshot()),
        is_worktree: true,
        is_primary: true,
        exists: true,
        temporary: true,
        has_panes: true,
        dirty: true,
        changed_file_count: 1,
        base_branch: Some(text("base_branch")),
        ahead: 1,
        behind: 1,
        added_lines: 1,
        removed_lines: 1,
        unpushed: Some(unpushed_snapshot()),
        pull_request: Some(pull_request_snapshot()),
        worktree: Some(worktree_snapshot()),
        landed: true,
        tabs: vec![tab_snapshot()],
        active_tab_id: Some(text("active_tab_id")),
        strip: vec![strip_tab_snapshot()],
        next_tab_label: text("next_tab_label"),
        owner_workspace_id: Default::default(),
        owner_mark: Default::default(),
        unconfirmed: Default::default(),
    }
}

fn inactive_checkout_group_snapshot() -> InactiveCheckoutGroupSnapshot {
    InactiveCheckoutGroupSnapshot {
        expanded: true,
        checkout_ids: vec![text("checkout_ids")],
    }
}

fn session_checkout_folds() -> SessionCheckoutFolds {
    SessionCheckoutFolds {
        empty: vec![text("empty")],
        child_only: vec![text("child_only")],
        cleanup: vec![text("cleanup")],
        empty_open: true,
        cleanup_open: true,
        open_prs: 1,
    }
}

fn project_asleep_snapshot() -> ProjectAsleepSnapshot {
    ProjectAsleepSnapshot {
        since_unix_ms: 1,
        expanded: true,
    }
}

fn project_agent_presence_snapshot() -> ProjectAgentPresenceSnapshot {
    ProjectAgentPresenceSnapshot {
        working: true,
        asleep: Some(project_asleep_snapshot()),
    }
}

fn workspace_removal_gate_snapshot() -> WorkspaceRemovalGateSnapshot {
    WorkspaceRemovalGateSnapshot {
        pane_count: 1,
        running_agent_count: 1,
    }
}

pub(super) fn workspace_snapshot() -> WorkspaceSnapshot {
    WorkspaceSnapshot {
        agent_scope: scope(),
        home_issues: project_issues_snapshot(),
        tasks: project_tasks_snapshot(),
        pull_requests: vec![pull_request_snapshot()],
        id: text("id"),
        label: text("label"),
        path: text("path"),
        remote_target_id: Some(text("remote_target_id")),
        expanded: true,
        device_id: text("device_id"),
        repo_name: text("repo_name"),
        is_git: true,
        default_branch: Some(text("default_branch")),
        start_base: None,
        branches: vec![text("branches")],
        registered: true,
        temporary: true,
        session_workspace_ids: vec![text("session_workspace_ids")],
        last_activity_unix_ms: Some(1),
        pinned: true,
        unlisted: true,
        checkouts: vec![checkout_snapshot()],
        inactive_checkouts: inactive_checkout_group_snapshot(),
        session_folds: session_checkout_folds(),
        agent_presence: project_agent_presence_snapshot(),
        removal: workspace_removal_gate_snapshot(),
        disk: project_disk_snapshot(),
        cleanup: Some(cleanup_snapshot()),
    }
}

fn inactive_project_group_snapshot() -> InactiveProjectGroupSnapshot {
    InactiveProjectGroupSnapshot {
        device_id: text("device_id"),
        expanded: true,
        project_ids: vec![text("project_ids")],
    }
}

pub(super) fn notice() -> Notice {
    Notice {
        kind: text("kind"),
        tone: NoticeTone::Error,
        reason: Some(text("reason")),
        since_unix_ms: Some(1),
        exit_code: Some(1),
    }
}

fn action() -> Action {
    Action {
        pane_id: text("pane_id"),
        label: text("label"),
    }
}

pub(super) fn raised_ask() -> RaisedAsk {
    RaisedAsk {
        verb: Verb::Approval,
        what: Some(text("what")),
        subject: Some(AskSubject::PlanReview { steps: 1 }),
        raised_pane_id: text("raised_pane_id"),
        origin_title: text("origin_title"),
        pane_id: text("pane_id"),
        title: text("title"),
        agent_kind: text("agent_kind"),
        open_pane_id: text("open_pane_id"),
        open_device_id: Some(text("open_device_id")),
        since_unix_ms: Some(1),
        unreceived_by: Some(text("unreceived_by")),
        path: vec![text("path")],
        checkout: Some(text("checkout")),
    }
}

fn band() -> Band {
    Band {
        kind: BandKind::Approval,
        reason: Some(text("reason")),
        since_unix_ms: Some(1),
        action: Some(action()),
        more: 1,
        raised: Some(raised_ask()),
        subject: Some(AskSubject::PlanReview { steps: 1 }),
    }
}

fn turn_request() -> TurnRequest {
    TurnRequest {
        text: Some(text("text")),
        images: 1,
    }
}

fn header() -> Header {
    Header {
        notice: Some(notice()),
        band: Some(band()),
        progress: Some(text("progress")),
        working: true,
        request: Some(turn_request()),
        finished: true,
        waiting_on_children: Some(1),
        waiting_on_subagents: Some(1),
        waiting_on_background: Some(1),
    }
}

fn pane_layout_snapshot() -> PaneLayoutSnapshot {
    PaneLayoutSnapshot {
        workspace_id: text("workspace_id"),
        tab_id: text("tab_id"),
        focused_pane_id: text("focused_pane_id"),
        zoomed: true,
        root: PaneLayoutNodeSnapshot::Pane {
            pane_id: text("pane_id"),
        },
    }
}

fn pane_floor_snapshot() -> PaneFloorSnapshot {
    PaneFloorSnapshot {
        split_right: BTreeMap::from([(text("split_right"), PaneFloorRefusal::TooNarrow)]),
        min_width_px: BTreeMap::from([(text("min_width_px"), 1.0)]),
    }
}

fn pane_focus_request_snapshot() -> PaneFocusRequestSnapshot {
    PaneFocusRequestSnapshot {
        request_id: text("request_id"),
        target_pane_id: text("target_pane_id"),
        phase: text("phase"),
        message: Some(text("message")),
        retryable: true,
    }
}

fn terminal_pane_snapshot() -> TerminalPaneSnapshot {
    TerminalPaneSnapshot {
        pane_id: text("pane_id"),
        closed: true,
        exit_code: Some(1),
        transport_state: text("transport_state"),
        transport_message: Some(text("transport_message")),
        transport_generation: 1,
        transport_attempt: 1,
        transport_last_attempt_at_unix_ms: Some(1),
        transport_exit_category: Some(text("transport_exit_category")),
        transport_retry_decision: text("transport_retry_decision"),
        retrying: true,
        retry_error: Some(text("retry_error")),
    }
}

fn input_request_snapshot() -> InputRequestSnapshot {
    InputRequestSnapshot {
        request_id: text("request_id"),
        state: InputRequestState::Pending,
        held_for: Some(text("held_for")),
    }
}

fn async_operation_snapshot() -> AsyncOperationSnapshot {
    AsyncOperationSnapshot {
        related_scope_ids: vec![text("related_scope_ids")],
        id: text("id"),
        kind: text("kind"),
        target_id: text("target_id"),
        scope_id: text("scope_id"),
        phase: text("phase"),
        stage: text("stage"),
        started_at_unix_ms: 1,
        deadline_at_unix_ms: Some(1),
        message: Some(text("message")),
        retryable: true,
    }
}

fn input_queue_line() -> InputQueueLine {
    InputQueueLine {
        id: 1,
        text: text("text"),
        files: vec![text("files")],
        sending: true,
        failure: Some(Failure::Uncertain),
    }
}

pub(super) fn input_queue_cleared() -> InputQueueCleared {
    InputQueueCleared {
        count: 1,
        until_unix_ms: 1,
        refused: Some(QueueRefusal::QueueFull),
    }
}

pub(super) fn input_queue_snapshot() -> InputQueueSnapshot {
    InputQueueSnapshot {
        state: InputQueueState::Waiting,
        lines: vec![input_queue_line()],
        max: 1,
        full: true,
        stalled: true,
        halted: true,
        cleared: Some(input_queue_cleared()),
    }
}

fn recent_closed_notice_snapshot() -> RecentClosedNoticeSnapshot {
    RecentClosedNoticeSnapshot {
        pane_id: Some(text("pane_id")),
        message: text("message"),
    }
}

fn recent_closed_pending_snapshot() -> RecentClosedPendingSnapshot {
    RecentClosedPendingSnapshot {
        key: text("key"),
        target_id: text("target_id"),
        label: text("label"),
        phase: text("phase"),
        checking: true,
        message: Some(text("message")),
        retryable: true,
    }
}

fn recent_closed_snapshot() -> RecentClosedSnapshot {
    RecentClosedSnapshot {
        count: 1,
        top_label: Some(text("top_label")),
        restoring: true,
        notices: vec![recent_closed_notice_snapshot()],
        pending: vec![recent_closed_pending_snapshot()],
        can_reopen: true,
        reopen_blocked_reason: Some(text("reopen_blocked_reason")),
    }
}

pub(super) fn recent_checkout() -> RecentCheckout {
    RecentCheckout {
        device_id: text("device_id"),
        checkout_id: text("checkout_id"),
        project_name: text("project_name"),
        branch: text("branch"),
    }
}

fn temporary_project() -> TemporaryProject {
    TemporaryProject {
        opener: Some(text("opener")),
    }
}

pub(super) fn workspace_registration() -> WorkspaceRegistration {
    WorkspaceRegistration {
        primary_checkout_id: Some(text("primary_checkout_id")),
        id: text("id"),
        label: text("label"),
        path: text("path"),
        device_id: text("device_id"),
        pinned: true,
        temporary: Some(temporary_project()),
    }
}

pub(super) fn sidebar_sections() -> SidebarSections {
    SidebarSections {
        order: vec![SidebarSection::Shortcuts],
        folded: vec![SidebarSection::Shortcuts],
        hidden: vec![SidebarSection::Shortcuts],
    }
}

pub(super) fn sidebar_project() -> SidebarProject {
    SidebarProject {
        device_id: text("device_id"),
        workspace_id: text("workspace_id"),
    }
}

fn stray_hand_off_snapshot() -> StrayHandOffSnapshot {
    StrayHandOffSnapshot {
        request_id: text("request_id"),
        checkout_id: text("checkout_id"),
        state: HandOffState::Sending,
    }
}

fn running_program() -> RunningProgram {
    RunningProgram {
        name: text("name"),
        pid: 1,
    }
}

fn worktree_removal_snapshot() -> WorktreeRemovalSnapshot {
    WorktreeRemovalSnapshot {
        id: 1,
        device_id: Some(text("device_id")),
        repository_root: text("repository_root"),
        checkout_path: text("checkout_path"),
        expected_head_sha: Some(text("expected_head_sha")),
        expected_branch: Some(text("expected_branch")),
        protected_base_branch: Some(text("protected_base_branch")),
        branch: Some(text("branch")),
        delete_branch: true,
        force_delete_branch: true,
        discard_changes: true,
        expected_ignored_repositories: vec![text("expected_ignored_repositories")],
        phase: text("phase"),
        notice: Some(WorktreeRemovalNotice::Removed {
            branch: RemovalBranch::Kept,
        }),
    }
}
