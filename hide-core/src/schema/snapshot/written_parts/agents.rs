//! An agent's row and the answer to its turn.

use crate::model::SubagentRowSnapshot;

use super::missions::connection_starter;
use super::pulls::{change_request_ref, issue_reference, session_identity, session_pulls};
use super::views::look_snapshot;
use super::workspaces::{
    agent_sleep_snapshot, descendant_counts_snapshot, fork_source_snapshot, raised_ask, tone,
};
use super::{Written, assert_described, text, value};
use crate::agent_state::escalation::{Cause, DescendantMark, Escalation, MarkKind, Verb};
use crate::agent_state::sessions::{Group, Resolution, ResolveSource, Revisit, Row};
use crate::agent_state::tally::RowMark;
use crate::agent_state::turn::{
    Ask, Bucket, LineMode, LinkState, RequestVerb, RowLine, RowState, SearchTone, SubtreeState,
};
use crate::coordination::human_turn::HumanKind;
use crate::coordination::{SpawnTask, TaskHome, TaskKind};
use crate::delivery::correspondence::{
    LetterDirection, LetterLineSnapshot, LetterMark, LettersSinceSnapshot, PeerLineSnapshot,
};
use crate::delivery::held::HeldFor;
use crate::delivery::typed::InputKind;
use crate::labels::analysis::LabelEnd;
use crate::labels::record::RecordConnection;
use crate::missions::AttentionReason;
use crate::model::{
    AgentStatusCode, AgentTurnSnapshot, AgentWait, AskSubject, BotOwner, DeclaredHumanTurn,
    Derived, HideAiSnapshot, HomeTurn, HumanTurnLead, OpenAskSnapshot, OpenAsksSnapshot,
    PullRequestBadge, PullRequestChecks, ReadPhase, ReviewDecision, SidebarAgentSnapshot,
    ThreadCapability, TurnAsk, TurnEnd, TurnPhase, TurnWait, WaitingAnswersSnapshot, WorkLeft,
};
use crate::request_view::{
    AgentPullRequestSnapshot, AgentRequestSnapshot, RequestLineSnapshot, RequestSender,
    TurnAnswerSnapshot, TurnSnapshot,
};
use crate::runtime::turn_answer::TurnAnswerReadSnapshot;
use hide_agent_hooks::report::HookAsked;
use hide_screen_rules::Asks;
use hide_session::turns::{UserTurnContent, UserTurnFact, UserTurnKind};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("AgentRow", value(sidebar_agent_snapshot())),
        ("TurnAnswerRead", value(turn_answer_read_snapshot())),
        ("TurnAnswerRead", value(TurnAnswerReadSnapshot::default())),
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
        ("HomeTurn", value(HomeTurn::PrReview { pr_number: 1 })),
        ("HomeTurn", value(HomeTurn::CiFailed { pr_number: 1 })),
        ("HomeTurn", value(HomeTurn::BranchReady)),
        ("RequestSender", value(RequestSender::Operator)),
        ("RequestSender", value(RequestSender::Named(text("named")))),
        ("RequestSender", value(RequestSender::Agent)),
    ]
}

fn row_line() -> RowLine {
    RowLine {
        text: text("text"),
        mode: LineMode::Request,
        tone: tone(),
        pull_request: Some(1),
        subject: Some(AskSubject::PlanReview { steps: 1 }),
    }
}

fn ask() -> Ask {
    Ask {
        verb: Verb::Approval,
        what: Some(text("what")),
        more: 1,
        subject: Some(AskSubject::PlanReview { steps: 1 }),
        key: Default::default(),
    }
}

fn row_state() -> RowState {
    RowState {
        session: Row {
            group: Group::NeedsYou,
            line: Some(text("line")),
            unfinished: true,
        },
        attention: true,
        needs_you: true,
        root: true,
        title_emphasized: true,
        selection_emphasizes_title: true,
        asking: true,
        working: true,
        waits_on_children: true,
        chip_tone: tone(),
        mark_tone: tone(),
        line: Some(row_line()),
        branch_badge: Some(text("branch_badge")),
        bucket: Bucket::Turn,
        attention_rank: 1,
        search_tone: SearchTone::Attention,
        subtree: SubtreeState::Working,
        link: LinkState::Question,
        link_rank: 1,
        verb: RequestVerb::Answer,
        request_todo: true,
        descendant_asking: 1,
        request_since: Some(1),
        ask: Some(ask()),
        ask_keys: vec![text("ask_keys")],
        hushed_keys: vec![text("hushed_keys")],
        quiet: true,
        tree_rank: 1,
    }
}

pub(super) fn resolution() -> Resolution {
    Resolution {
        at_unix_ms: 1,
        source: ResolveSource::Operator,
        session: Some(text("session")),
        activity: text("activity"),
    }
}

fn revisit() -> Revisit {
    Revisit {
        starred: true,
        read_ask: true,
        since_unix_ms: 1,
    }
}

fn escalation() -> Escalation {
    Escalation {
        cause: Cause::ParentBlocked,
        letter_id: Some(text("letter_id")),
        since_unix_ms: Some(1),
    }
}

fn declared_human_turn() -> DeclaredHumanTurn {
    DeclaredHumanTurn {
        id: text("id"),
        kind: HumanKind::Auth,
        place: text("place"),
        device: Some(text("device")),
        since_unix_ms: 1,
    }
}

fn human_turn_lead() -> HumanTurnLead {
    HumanTurnLead {
        id: text("id"),
        kind: HumanKind::Auth,
        place: text("place"),
        pane_id: text("pane_id"),
        title: text("title"),
        device_id: Some(text("device_id")),
        since_unix_ms: Some(1),
        own: true,
    }
}

fn descendant_mark() -> DescendantMark {
    DescendantMark {
        kind: MarkKind::Raised,
        count: 1,
    }
}

fn work_left() -> WorkLeft {
    WorkLeft {
        background: 1,
        children: 1,
        subagents: 1,
    }
}

fn agent_turn_snapshot() -> AgentTurnSnapshot {
    AgentTurnSnapshot {
        phase: TurnPhase::Working,
        asks: Some(TurnAsk::Permission),
        waits_on: Some(TurnWait::Background),
        started_at_unix_ms: Some(1),
        rested_start_unix_ms: Some(1),
        ended: Some(TurnEnd::Done),
        left: work_left(),
        number: 1,
        since_unix_ms: 0,
    }
}

fn user_turn_fact() -> UserTurnFact {
    UserTurnFact {
        kind: UserTurnKind::PlanApproval,
        content: Some(UserTurnContent::new("text", ["choice"])),
    }
}

fn hook_asked() -> HookAsked {
    HookAsked {
        command: text("command"),
        cut: true,
        patch: true,
    }
}

fn open_ask_snapshot() -> OpenAskSnapshot {
    OpenAskSnapshot {
        id: text("id"),
        first_id: Some(text("first_id")),
        text: text("text"),
        at_unix_ms: 1,
        quote: Some(text("quote")),
        quoted_at_unix_ms: Some(1),
        operator_only: Some(true),
    }
}

fn open_asks_snapshot() -> OpenAsksSnapshot {
    OpenAsksSnapshot {
        session: session_identity(),
        items: vec![open_ask_snapshot()],
        waiting: vec![WaitingAnswersSnapshot {
            line: 1,
            text: text("text"),
            session_id: Some(text("session_id")),
            paused: true,
            typing: true,
            resumes: true,
            over_words: true,
            failure: Some(crate::input_queue::Failure::Uncertain),
        }],
    }
}

pub(super) fn spawn_task() -> SpawnTask {
    SpawnTask {
        kind: TaskKind::Unknown(text("unknown")),
        target: Some(text("target")),
    }
}

fn hide_ai_snapshot() -> HideAiSnapshot {
    HideAiSnapshot {
        task: Some(spawn_task()),
        home: Some(TaskHome::Suggestions),
        workspace_id: Some(text("workspace_id")),
        turn: Some(HomeTurn::PrReview { pr_number: 1 }),
        once: true,
    }
}

fn bot_owner() -> BotOwner {
    BotOwner {
        thread: 1,
        bot: Some(text("bot")),
    }
}

fn request_line_snapshot() -> RequestLineSnapshot {
    RequestLineSnapshot {
        text: text("text"),
        cut: true,
        images: 1,
        at_unix_ms: 1,
        sender: RequestSender::Named(text("named")),
    }
}

fn turn_snapshot() -> TurnSnapshot {
    TurnSnapshot {
        request: Some(text("request")),
        end: Some(LabelEnd::Working),
        line: Some(text("line")),
        at_unix_ms: 1,
    }
}

fn agent_pull_request_snapshot() -> AgentPullRequestSnapshot {
    AgentPullRequestSnapshot {
        number: 1,
        reference: Some(change_request_ref()),
        title: text("title"),
        url: text("url"),
        badge: PullRequestBadge::Merged,
        checks: PullRequestChecks::Unknown,
        review: Some(ReviewDecision::ReviewRequired),
        is_draft: Default::default(),
        head_branch: text("head_branch"),
        closing_issues: vec![issue_reference()],
        live: true,
        duty: true,
        provisional: Default::default(),
        created: true,
        settled_at_unix_ms: Some(1),
    }
}

fn turn_answer_snapshot() -> TurnAnswerSnapshot {
    TurnAnswerSnapshot {
        offset: 1,
        end: Some(LabelEnd::Working),
        line: Some(text("line")),
        head: Some(text("head")),
        whole: true,
        at_unix_ms: 1,
    }
}

fn letter_line_snapshot() -> LetterLineSnapshot {
    LetterLineSnapshot {
        direction: LetterDirection::Sent,
        peer: RequestSender::Named(text("named")),
        titled_by: Default::default(),
        mark: Some(LetterMark::WaitingAnswer),
        line: Some(text("line")),
        at_unix_ms: 1,
        peer_key: Default::default(),
        block: Default::default(),
    }
}

fn peer_line_snapshot() -> PeerLineSnapshot {
    PeerLineSnapshot {
        peer: RequestSender::Named(text("named")),
        titled_by: Default::default(),
        mark: Some(LetterMark::WaitingAnswer),
        line: Some(text("line")),
        at_unix_ms: 1,
        blocks: 1,
        started: true,
    }
}

fn letters_since_snapshot() -> LettersSinceSnapshot {
    LettersSinceSnapshot {
        total: 1,
        progress: 1,
        letters: 1,
        recent: vec![letter_line_snapshot()],
        peers: vec![peer_line_snapshot()],
        more_peers: 1,
    }
}

fn agent_request_snapshot() -> AgentRequestSnapshot {
    AgentRequestSnapshot {
        verb: RequestVerb::Answer,
        verb_since_unix_ms: 1,
        line: Some(text("line")),
        end: Some(LabelEnd::Working),
        request: Some(request_line_snapshot()),
        request_summary: Some(text("request_summary")),
        recent_turns: vec![turn_snapshot()],
        later_by: Some(RequestSender::Named(text("named"))),
        pull_requests: vec![agent_pull_request_snapshot()],
        answer: Some(turn_answer_snapshot()),
        letters: Some(letters_since_snapshot()),
    }
}

pub(super) fn sidebar_agent_snapshot() -> SidebarAgentSnapshot {
    SidebarAgentSnapshot {
        thread_capability: ThreadCapability::None,
        thread_identity: Some(text("thread_identity")),
        device_id: Derived(text("value")),
        device_pane_id: Derived(text("value")),
        record_connection: Some(RecordConnection::Checking),
        record_summary: Some(text("record_summary")),
        record_metadata: Default::default(),
        telemetry_stale: Default::default(),
        start: Default::default(),
        close_session: Default::default(),
        state: row_state(),
        resolved: Some(resolution()),
        resolved_recent: true,
        pinned_at_unix_ms: Some(1),
        revisit: Some(revisit()),
        escalation: Some(escalation()),
        mission_carried: Default::default(),
        todo: Default::default(),
        letters_waiting: Some(1),
        notices_waiting: Some(1),
        letters_reason: Some(HeldFor::Approval),
        raised: vec![raised_ask()],
        human_below: Default::default(),
        declared_human_turn: Some(declared_human_turn()),
        human_turn: Some(human_turn_lead()),
        pulls: Some(session_pulls()),
        descendant_mark: Some(descendant_mark()),
        descendant_line: Default::default(),
        id: text("id"),
        given_name: Some(text("given_name")),
        started_name: Default::default(),
        declared_fork: Default::default(),
        forked_from: Some(fork_source_snapshot()),
        pane_id: text("pane_id"),
        workspace_label: text("workspace_label"),
        checkout_label: Some(text("checkout_label")),
        agent_kind: text("agent_kind"),
        demand: text("demand"),
        activity: text("activity"),
        turn: agent_turn_snapshot(),
        completed: Default::default(),
        unread: true,
        blocked: true,
        group: text("group"),
        mark: RowMark::Turn,
        emphasized: true,
        status_code: AgentStatusCode::Error,
        requires_close_confirmation: true,
        requires_close_status_check: true,
        identity_label: text("identity_label"),
        profile: Some(text("profile")),
        progress: Default::default(),
        expected_reply: Default::default(),
        detail: Some(text("detail")),
        message: Some(text("message")),
        user_turn: Some(user_turn_fact()),
        asked: Some(hook_asked()),
        ask_subject: Some(AskSubject::PlanReview { steps: 1 }),
        laid_since_unix_ms: Default::default(),
        laid_lead: Default::default(),
        blocked_since_unix_ms: Default::default(),
        laid_more: Default::default(),
        laid_asks: Default::default(),
        held_asks: Default::default(),
        own_asks: Default::default(),
        out_of_reach: false,
        laid_read: Default::default(),
        views_unread: Default::default(),
        asks_read: Default::default(),
        asks_behind: 1,
        open_asks: Some(open_asks_snapshot()),
        status_word_visible: true,
        changed_at_unix_ms: Some(1),
        last_prompt_at_unix_ms: Some(1),
        last_conversation_at_unix_ms: Default::default(),
        last_activity: text("last_activity"),
        state_change_seq: Default::default(),
        session_id: Some(text("session_id")),
        own_find: true,
        spawned_from_pane_id: Default::default(),
        declared_parent_pane_id: Default::default(),
        spawned_from_machine_id: Default::default(),
        declared_parent_session: Default::default(),
        lineage_session: Default::default(),
        refused: Default::default(),
        server_mark: Default::default(),
        delegated: true,
        lineage_parent_pane_id: Some(text("lineage_parent_pane_id")),
        lineage_path_pane_ids: vec![text("lineage_path_pane_ids")],
        lineage_sibling_pane_ids: vec![text("lineage_sibling_pane_ids")],
        descendant_counts: descendant_counts_snapshot(),
        direct_child_counts: descendant_counts_snapshot(),
        wait: Some(AgentWait::Children),
        checks_wait: Default::default(),
        checks_ended: Default::default(),
        background_left: 1,
        children_left: 1,
        subagents: 1,
        subagent_rows: vec![SubagentRowSnapshot {
            id: text("id"),
            kind: Some(text("kind")),
            task: Some(text("task")),
            started_unix_ms: Some(1),
        }],
        subagents_left: 1,
        wait_count: 1,
        wait_subagents: 1,
        replies_in_progress: Default::default(),
        children_moving: Default::default(),
        rests_on_work: Default::default(),
        own_wait: Default::default(),
        own_unread: Default::default(),
        answer_unread: Default::default(),
        descendant_signals: Default::default(),
        lineage_depth: 1,
        lineage_child_pane_ids: vec![text("lineage_child_pane_ids")],
        close_descendant_pane_ids: vec![text("close_descendant_pane_ids")],
        lineage_root_checkout_id: Some(text("lineage_root_checkout_id")),
        lineage_worktree_badge: Some(text("lineage_worktree_badge")),
        lineage_orphan: true,
        lineage_hint: Some(text("lineage_hint")),
        raised_hint: Some(text("raised_hint")),
        spawn_origin_pane_id: Some(text("spawn_origin_pane_id")),
        lineage_collapsed: true,
        at_limit: Default::default(),
        menu_after_turn: Default::default(),
        before_move: Default::default(),
        limit_stop: Some(crate::model::LimitStopSnapshot {
            current: Some(text("current")),
            elsewhere: vec![text("elsewhere")],
            known: vec![text("known")],
            known_agents: vec![text("known_agents")],
            failed: Some(crate::model::AgentSwitchFailedSnapshot {
                agent: Some(text("agent")),
                to: Some(text("to")),
                code: text("code"),
            }),
            moving: Some(crate::model::AccountMoveSnapshot {
                agent: Some(text("agent")),
                to: Some(text("to")),
            }),
            spent: true,
        }),
        sleep: Some(agent_sleep_snapshot()),
        row_facts: Default::default(),
        hook: Default::default(),
        notification_pending: true,
        notification_finalized: true,
        awaited_replies: Default::default(),
        hide_ai: Some(hide_ai_snapshot()),
        tool: Some(connection_starter()),
        bot_owner: Some(bot_owner()),
        unlisted: true,
        request: Some(agent_request_snapshot()),
        unseen_views: Default::default(),
        look: Some(look_snapshot()),
    }
}

fn turn_answer_read_snapshot() -> TurnAnswerReadSnapshot {
    TurnAnswerReadSnapshot {
        pane_id: Some(text("pane_id")),
        offset: Some(1),
        ask: Some(text("ask")),
        phase: Some(ReadPhase::Reading),
        text: Some(text("text")),
        quote: Some(text("quote")),
    }
}
