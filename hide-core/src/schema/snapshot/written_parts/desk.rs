//! Hide Bot: its bots, its threads and their pages, and the sessions it started.

use crate::automations::schedule::Day;
use crate::model::{DeskOption, DeskOptionKind, OldSteps, SubagentRowSnapshot};
use hide_desk::AdapterId;
use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::json;

use super::automations::{bot_run, clock, desk_selection, method};
use super::pulls::{session_identity, session_pull};
use super::session_threads::thread_choice;
use super::workspaces::input_queue_cleared;
use super::{Written, assert_described, text, value};
use crate::agent_state::tally::RowMark;
use crate::automations::schedule::Schedule;
use crate::automations::{DraftCard, Notify, Outcome, PauseReason, RunMark, Until};
use crate::missions::MissionStatus;
use crate::model::{
    AskSubject, DeskAgentProfileSnapshot, DeskAgentSnapshot, DeskAgentState, DeskAnswered,
    DeskApprovalState, DeskAskAnswer, DeskAskKind, DeskAskSession, DeskAttachment,
    DeskAutomationMention, DeskBotAnimal, DeskBotColor, DeskBotFilter, DeskBotLook,
    DeskBotMemoryProblem, DeskBotPart, DeskBotProject, DeskBotSide, DeskBotSnapshot,
    DeskBotThreads, DeskBotUnreachable, DeskCall, DeskCardKind, DeskCheck, DeskCheckKind,
    DeskChoiceSnapshot, DeskCommandsSnapshot, DeskCommandsUnread, DeskCompaction, DeskContextUsage,
    DeskDeviceBot, DeskGlanceFile, DeskGlanceSnapshot, DeskHotkeyAsk, DeskItem, DeskJobActivity,
    DeskJobFailure, DeskJobLocation, DeskJobLocationKind, DeskJobMission, DeskJobOutput,
    DeskJobPlan, DeskJobProject, DeskJobReason, DeskJobSnapshot, DeskJobState, DeskJobsSnapshot,
    DeskLane, DeskLimit, DeskLiveSnapshot, DeskLiveTurn, DeskLocation, DeskLostWork, DeskMention,
    DeskMentionKind, DeskMentionProject, DeskMentionSession, DeskMentionThread,
    DeskMentionsSnapshot, DeskMissionMention, DeskMissionTurn, DeskMovedSnapshot, DeskNotice,
    DeskOpenedCounts, DeskOpening, DeskOutputKind, DeskOutsidePlace, DeskPartThread,
    DeskParticipantRole, DeskPicked, DeskProfileRefusal, DeskPullRequest, DeskQueuedMessage,
    DeskReconnecting, DeskRecordSnapshot, DeskReplyEnd, DeskReplyFile, DeskReplyState,
    DeskRoomAnswer, DeskRunningWork, DeskSessionChip, DeskSettings, DeskSnapshot,
    DeskStartingMessage, DeskStepKind, DeskThreadAsk, DeskThreadAskKind, DeskThreadAskMenu,
    DeskThreadAskedIn, DeskThreadBlocked, DeskThreadCancelled, DeskThreadChildSession,
    DeskThreadChildWork, DeskThreadCounts, DeskThreadEnding, DeskThreadEndingSession,
    DeskThreadHeadSnapshot, DeskThreadHit, DeskThreadInRoom, DeskThreadListPage, DeskThreadMade,
    DeskThreadOpenedBy, DeskThreadOpener, DeskThreadOrigin, DeskThreadOutput, DeskThreadPage,
    DeskThreadParticipant, DeskThreadPreview, DeskThreadProject, DeskThreadPull, DeskThreadRow,
    DeskThreadSource, DeskThreadSpawnedSnapshot, DeskThreadSpot, DeskThreadState,
    DeskThreadStopped, DeskThreadTalk, DeskThreadsOpened, DeskThreadsPage, DeskThreadsSection,
    DeskTurnLine, DeskWaitEnd, DeskWaitingMessage, GlanceFolds, GlanceTab, PanelTab, PrState,
    SessionCardsSnapshot, SessionEnd,
};
use hide_desk::commands::Command;

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("DeskSection", value(desk_snapshot())),
        ("DeskLive", value(desk_live_snapshot())),
        ("DeskLive", value(DeskLiveSnapshot::default())),
        ("DeskCommands", value(desk_commands_snapshot())),
        ("DeskCommands", value(DeskCommandsSnapshot::default())),
        ("DeskMentions", value(desk_mentions_snapshot())),
        ("DeskMentions", value(DeskMentionsSnapshot::default())),
        ("DeskJobsSection", value(desk_jobs_snapshot())),
        ("SessionCardsSection", value(session_cards_snapshot())),
        ("DeskThreadsSection", value(desk_threads_section())),
        ("DeskThreadsSection", value(DeskThreadsSection::default())),
        ("DeskThreadPage", value(desk_thread_page())),
        ("DeskThreadListPage", value(desk_thread_list_page())),
        ("DeskThreadsPage", value(desk_threads_page())),
        ("DeskThreadsPage", value(DeskThreadsPage::default())),
        ("DeskThreadCancelled", value(desk_thread_cancelled())),
        ("DeskThreadStopped", value(desk_thread_stopped())),
        ("DeskThreadStopped", value(DeskThreadStopped::default())),
        (
            "DeskBotFilter",
            value(DeskBotFilter::Project { id: text("id") }),
        ),
        ("DeskBotFilter", value(DeskBotFilter::NoProject)),
        ("DeskThreadsOpened", value(DeskThreadsOpened::Room)),
        ("DeskThreadsOpened", value(DeskThreadsOpened::Automation)),
        ("DeskThreadsOpened", value(DeskThreadsOpened::Outside)),
        (
            "DeskThreadsOpened",
            value(DeskThreadsOpened::Place {
                place: DeskThreadSource::Hotkey,
                id: Some(text("id")),
                name: Some(text("name")),
            }),
        ),
        (
            "DeskTurnLine",
            value(DeskTurnLine::Tool {
                at: 1,
                call: json!({"sessionUpdate": "tool_call", "toolCallId": "call"}),
            }),
        ),
        (
            "DeskTurnLine",
            value(DeskTurnLine::Thought {
                at: 1,
                text: text("text"),
            }),
        ),
        ("DeskTurnLine", value(DeskTurnLine::Item { at: 1, id: 1 })),
        (
            "DeskThreadOpener",
            value(DeskThreadOpener::Operator {
                from: Some(text("from")),
            }),
        ),
        (
            "DeskThreadOpener",
            value(DeskThreadOpener::Automation {
                id: text("id"),
                name: text("name"),
                day: text("day"),
                run: Some(run_mark()),
            }),
        ),
        (
            "DeskThreadOpener",
            value(DeskThreadOpener::Connection {
                id: text("id"),
                name: text("name"),
            }),
        ),
        (
            "DeskThreadOpener",
            value(DeskThreadOpener::Bot {
                id: text("id"),
                name: text("name"),
            }),
        ),
        (
            "DeskThreadPreview",
            value(DeskThreadPreview::Text { text: text("text") }),
        ),
        (
            "DeskThreadPreview",
            value(DeskThreadPreview::Job {
                job_id: text("job_id"),
            }),
        ),
        (
            "DeskThreadPreview",
            value(DeskThreadPreview::Handed {
                name: text("name"),
                line: text("line"),
            }),
        ),
        (
            "DeskThreadAskKind",
            value(DeskThreadAskKind::Approval {
                card: DeskCardKind::Command,
            }),
        ),
        (
            "DeskThreadAskKind",
            value(DeskThreadAskKind::Question { line: text("line") }),
        ),
        (
            "DeskThreadAskKind",
            value(DeskThreadAskKind::Bot { line: text("line") }),
        ),
        (
            "DeskThreadAskKind",
            value(DeskThreadAskKind::Session {
                name: text("name"),
                pane_id: text("pane_id"),
                line: text("line"),
                subject: Some(AskSubject::PlanReview { steps: 1 }),
                asks: Some(DeskAskKind::Question),
            }),
        ),
        (
            "DeskThreadAskKind",
            value(DeskThreadAskKind::Mission {
                mission: text("mission"),
                title: text("title"),
                line: Some(text("line")),
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Question {
                question: text("question"),
                choices: vec![text("choices")],
                item: Some(1),
                writes: true,
                more: true,
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Approval {
                card: DeskCardKind::Command,
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Session {
                name: text("name"),
                pane_id: text("pane_id"),
                line: text("line"),
                subject: Some(AskSubject::PlanReview { steps: 1 }),
                asks: Some(DeskAskKind::Question),
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Mission {
                mission: text("mission"),
                title: text("title"),
                line: Some(text("line")),
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Blocked { line: text("line") }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::Stopped {
                limit: Some(desk_limit()),
            }),
        ),
        (
            "DeskCheckKind",
            value(DeskCheckKind::AutomationStopped {
                id: text("id"),
                reason: PauseReason::Operator,
                note: Some(text("note")),
            }),
        ),
        ("DeskBotPanelTab", value(PanelTab::Overview)),
        ("DeskGlanceTab", value(GlanceTab::Sessions)),
        ("DeskItem", value(DeskItem::Topic { id: 1, at_ms: 1 })),
        (
            "DeskItem",
            value(DeskItem::User {
                id: 1,
                text: text("text"),
                at_ms: 1,
                mentions: vec![desk_mention()],
                attachments: vec![desk_attachment()],
                author: DeskThreadOpener::Operator {
                    from: Some(text("from")),
                },
                intent: Some(text("intent")),
                call: Some(desk_call()),
                spoken: true,
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Reply {
                id: 1,
                agent: AdapterId::CLAUDE,
                text: text("text"),
                at_ms: 1,
                state: DeskReplyState::Done,
                bot: Some(text("bot")),
                wake: true,
                thought_ms: Some(1),
                end: Some(desk_reply_end()),
                lines: vec![DeskTurnLine::Tool {
                    at: 1,
                    call: json!({"sessionUpdate": "tool_call", "toolCallId": "call"}),
                }],
                lines_cut: 1,
                compactions: vec![desk_compaction()],
                steps: OldSteps,
                mentions: vec![desk_session_chip()],
                missions: vec![desk_mission_mention()],
                automations: vec![desk_automation_mention()],
                files: vec![desk_reply_file()],
                automation_drafts: vec![draft_card()],
                told_threads: vec![1],
                changed_automations: vec![text("changed_automations")],
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Handed {
                id: 1,
                thread: Some(1),
                agent_id: text("agent_id"),
                pane_id: text("pane_id"),
                name: text("name"),
                project: Some(text("project")),
                letter_kind: text("letter_kind"),
                line: text("line"),
                body: text("body"),
                letter_id: Some(text("letter_id")),
                read: true,
                agent_kind: Some(text("agent_kind")),
                mark: Some(RowMark::Turn),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Letter {
                id: 1,
                thread: Some(1),
                agent_id: text("agent_id"),
                pane_id: text("pane_id"),
                name: text("name"),
                letter_kind: text("letter_kind"),
                line: text("line"),
                body: text("body"),
                letter_id: text("letter_id"),
                at_ms: 1,
                agent_kind: Some(text("agent_kind")),
                mark: Some(RowMark::Turn),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Answered {
                id: 1,
                agent_id: Some(text("agent_id")),
                pane_id: text("pane_id"),
                name: text("name"),
                sent: text("sent"),
                answer: Some(DeskAnswered::Typed),
                words: Some(text("words")),
                at_ms: 1,
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::SessionEnd {
                id: 1,
                agent_id: text("agent_id"),
                pane_id: text("pane_id"),
                name: text("name"),
                end: SessionEnd::Done,
                turn: 1,
                at_ms: 1,
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::MissionAnswer {
                id: 1,
                mission: text("mission"),
                question: text("question"),
                answer: text("answer"),
                option: Some(1),
                key: 1,
                node: Some(text("node")),
                at_ms: 1,
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Ask {
                id: 1,
                question: text("question"),
                choices: vec![text("choices")],
                session: Some(desk_ask_session()),
                at_ms: 1,
                answer: Some(desk_ask_answer()),
                replaced: true,
                screen: Some(text("screen")),
                bot: Some(text("bot")),
                lost: Some(desk_lost_work()),
                no_result: true,
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Job {
                id: 1,
                job_id: text("job_id"),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Model {
                id: 1,
                model: Some(text("model")),
                effort: Some(text("effort")),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Profile {
                id: 1,
                name: Some(text("name")),
                agent: Some(AdapterId::CLAUDE),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Approval {
                id: 1,
                card: DeskCardKind::Command,
                command: text("command"),
                folder: Some(text("folder")),
                reason: Some(text("reason")),
                runs: vec![text("runs")],
                plan_runs: vec![text("plan_runs")],
                options: vec![DeskOption {
                    id: text("id"),
                    kind: DeskOptionKind::AllowOnce,
                    name: text("name"),
                }],
                state: DeskApprovalState::Waiting,
                chosen: Some(DeskOptionKind::AllowOnce),
                answer: Some(text("answer")),
                refusal: Some(text("refusal")),
                bot: Some(text("bot")),
            }),
        ),
        (
            "DeskItem",
            value(DeskItem::Notice {
                id: 1,
                notice: DeskNotice::Preparing,
                agent: Some(AdapterId::CLAUDE),
                detail: Some(text("detail")),
                bot: Some(text("bot")),
                limit: Some(desk_limit()),
            }),
        ),
    ]
}

fn desk_choice_snapshot() -> DeskChoiceSnapshot {
    DeskChoiceSnapshot {
        id: text("id"),
        label: text("label"),
        runs: Some(text("runs")),
        cli_default: true,
        default_effort: Some(text("default_effort")),
    }
}

fn desk_agent_profile_snapshot() -> DeskAgentProfileSnapshot {
    DeskAgentProfileSnapshot {
        model_list: Some(crate::model::DeskModelList::Loading),
        models: vec![desk_choice_snapshot()],
        efforts: vec![desk_choice_snapshot()],
        signed_in: Default::default(),
        id: text("id"),
        name: text("name"),
        refused: Some(DeskProfileRefusal::Gone),
        login_blocked: true,
        cli_default_model: Some(text("cli_default_model")),
        default_efforts: BTreeMap::from([(text("model"), text("effort"))]),
    }
}

fn desk_agent_snapshot() -> DeskAgentSnapshot {
    DeskAgentSnapshot {
        model_list: Some(crate::model::DeskModelList::Idle),
        id: AdapterId::CLAUDE,
        label: text("label"),
        state: DeskAgentState::Checking,
        detail: Some(text("detail")),
        signed_in: Some(true),
        login_command: text("login_command"),
        models: vec![desk_choice_snapshot()],
        efforts: vec![desk_choice_snapshot()],
        profiles: Some(vec![desk_agent_profile_snapshot()]),
        who: Some(text("who")),
    }
}

fn desk_settings() -> DeskSettings {
    DeskSettings {
        enabled: true,
        default_agent: Default::default(),
        location: DeskLocation::Desk,
        threads_cap: Some(1),
    }
}

fn glance_folds() -> GlanceFolds {
    GlanceFolds {
        turn: true,
        working: true,
        ended: true,
    }
}

fn desk_bot_side() -> DeskBotSide {
    DeskBotSide {
        thread: Some(1),
        session: Some(text("session")),
        from: Some(1),
        tab: PanelTab::Overview,
        glance_folded: true,
        checks_folded: true,
    }
}

fn desk_lane() -> DeskLane {
    DeskLane {
        view_width: Some(1),
        session_width: Some(1),
        list_width: Some(1),
        list_folded: true,
        shared_glance_folded: Default::default(),
        glance_tab: GlanceTab::Sessions,
        glance_groups: glance_folds(),
        bots_folded: Default::default(),
        bot_filters: BTreeMap::from([(
            text("bot_filters"),
            DeskBotFilter::Project { id: text("id") },
        )]),
        bot_opened: BTreeMap::from([(
            text("bot_opened"),
            DeskThreadsOpened::Place {
                place: DeskThreadSource::Hotkey,
                id: Some(text("id")),
                name: Some(text("name")),
            },
        )]),
        bot_sides: BTreeMap::from([(text("bot_sides"), desk_bot_side())]),
    }
}

fn desk_bot_look() -> DeskBotLook {
    DeskBotLook {
        animal: DeskBotAnimal::Fox,
        color: DeskBotColor::Slate,
    }
}

fn desk_attachment() -> DeskAttachment {
    DeskAttachment {
        name: text("name"),
        bytes: 1,
        path: text("path"),
    }
}

fn desk_bot_project() -> DeskBotProject {
    DeskBotProject {
        id: text("id"),
        name: text("name"),
        gone: true,
    }
}

fn desk_bot_snapshot() -> DeskBotSnapshot {
    DeskBotSnapshot {
        id: text("id"),
        name: text("name"),
        default: true,
        look: Some(desk_bot_look()),
        look_picked: true,
        photo: Some(desk_attachment()),
        agent: Some(AdapterId::CLAUDE),
        model: Some(text("model")),
        effort: Some(text("effort")),
        profile: Some(text("profile")),
        selection: desk_selection(),
        project: Some(desk_bot_project()),
        words: text("words"),
        role: Some(text("role")),
        answer_style: text("answer_style"),
        talk_limit: 1,
        memory: true,
        memory_problem: Some(DeskBotMemoryProblem::NotOwn),
        threads: 1,
        running: 1,
    }
}

fn desk_device_bot() -> DeskDeviceBot {
    DeskDeviceBot {
        id: text("id"),
        device_id: text("device_id"),
        device: text("device"),
        name: text("name"),
        look: Some(desk_bot_look()),
        role: Some(text("role")),
        unreachable: Some(DeskBotUnreachable::NotConnected),
    }
}

fn desk_snapshot() -> DeskSnapshot {
    DeskSnapshot {
        selection: desk_selection(),
        agents: vec![desk_agent_snapshot()],
        settings: desk_settings(),
        lane: desk_lane(),
        bots: vec![desk_bot_snapshot()],
        spoken_posts: true,
        bot_talk: true,
        thread_bots: crate::model::DESK_THREAD_BOTS_MAX,
        device_bots: vec![desk_device_bot()],
    }
}

fn desk_compaction() -> DeskCompaction {
    DeskCompaction {
        at: 1,
        before: 1,
        at_ms: Some(1),
    }
}

fn desk_session_chip() -> DeskSessionChip {
    DeskSessionChip {
        pane_id: text("pane_id"),
        name: text("name"),
        agent_kind: Some(text("agent_kind")),
        mark: Some(RowMark::Turn),
    }
}

fn desk_mission_mention() -> DeskMissionMention {
    DeskMissionMention {
        id: text("id"),
        title: text("title"),
    }
}

fn desk_automation_mention() -> DeskAutomationMention {
    DeskAutomationMention {
        id: text("id"),
        name: text("name"),
    }
}

fn desk_context_usage() -> DeskContextUsage {
    DeskContextUsage { used: 1, size: 1 }
}

fn desk_live_turn() -> DeskLiveTurn {
    DeskLiveTurn {
        text: text("text"),
        started_at_ms: 1,
        sent_at_ms: 1,
        loading: true,
        step: Some(DeskStepKind::Sessions),
        lines: Arc::new(vec![DeskTurnLine::Tool {
            at: 1,
            call: json!({"sessionUpdate": "tool_call", "toolCallId": "call"}),
        }]),
        lines_cut: 1,
        compactions: vec![desk_compaction()],
        mentions: vec![desk_session_chip()],
        missions: vec![desk_mission_mention()],
        automations: vec![desk_automation_mention()],
        context: Some(desk_context_usage()),
    }
}

fn desk_opening() -> DeskOpening {
    DeskOpening {
        threads: vec![1],
        bots: vec![text("bots")],
    }
}

fn desk_live_snapshot() -> DeskLiveSnapshot {
    DeskLiveSnapshot {
        threads: BTreeMap::from([(1, desk_live_turn())]),
        opening: desk_opening(),
    }
}

fn command() -> Command {
    Command {
        name: text("name"),
        description: text("description"),
        hint: Some(text("hint")),
    }
}

fn desk_commands_snapshot() -> DeskCommandsSnapshot {
    DeskCommandsSnapshot {
        lists: BTreeMap::from([(AdapterId::CLAUDE, vec![command()])]),
        unread: BTreeMap::from([(AdapterId::CLAUDE, DeskCommandsUnread::Reading)]),
    }
}

fn desk_mention_session() -> DeskMentionSession {
    DeskMentionSession {
        id: text("id"),
        name: text("name"),
        agent_kind: text("agent_kind"),
        mark: RowMark::Turn,
        detail: Some(text("detail")),
        parent: Some(text("parent")),
        project: text("project"),
        branch: Some(text("branch")),
        last_prompt_at_unix_ms: Some(1),
    }
}

fn desk_mention_project() -> DeskMentionProject {
    DeskMentionProject {
        id: text("id"),
        name: text("name"),
        sessions: vec![text("sessions")],
    }
}

fn desk_mention_thread() -> DeskMentionThread {
    DeskMentionThread {
        number: 1,
        bot: text("bot"),
        title: text("title"),
        text: text("text"),
        state: DeskThreadState::Asking,
    }
}

fn desk_mentions_snapshot() -> DeskMentionsSnapshot {
    DeskMentionsSnapshot {
        sessions: vec![desk_mention_session()],
        projects: vec![desk_mention_project()],
        threads: vec![desk_mention_thread()],
    }
}

fn desk_job_project() -> DeskJobProject {
    DeskJobProject {
        workspace_id: Some(text("workspace_id")),
        label: text("label"),
    }
}

fn desk_job_location() -> DeskJobLocation {
    DeskJobLocation {
        kind: DeskJobLocationKind::Checkout,
        label: text("label"),
    }
}

fn desk_job_plan() -> DeskJobPlan {
    DeskJobPlan { done: 1, total: 1 }
}

fn desk_pull_request() -> DeskPullRequest {
    DeskPullRequest {
        number: 1,
        state: PrState::Failed,
    }
}

fn desk_job_output() -> DeskJobOutput {
    DeskJobOutput {
        id: text("id"),
        kind: DeskOutputKind::Image,
        label: text("label"),
        thumb: Some(text("thumb")),
        seen: true,
        pr_state: Some(PrState::Failed),
        device_id: Some(text("device_id")),
        checkout: Some(text("checkout")),
        path: Some(text("path")),
        url: Some(text("url")),
    }
}

fn desk_job_mission() -> DeskJobMission {
    DeskJobMission {
        id: text("id"),
        title: text("title"),
        status: MissionStatus::Planning,
        done: 1,
        total: 1,
        turn: Some(DeskMissionTurn::Decision),
        delay: Some(text("delay")),
        delay_until_unix_ms: Some(1),
    }
}

fn desk_job_snapshot() -> DeskJobSnapshot {
    DeskJobSnapshot {
        id: text("id"),
        agent_id: Some(text("agent_id")),
        pane_id: Some(text("pane_id")),
        title: text("title"),
        agent_kind: text("agent_kind"),
        project: desk_job_project(),
        location: desk_job_location(),
        state: DeskJobState::Queued,
        activity: Some(DeskJobActivity::Working),
        queue_position: Some(1),
        now: Some(text("now")),
        plan: Some(desk_job_plan()),
        question: Some(text("question")),
        subject: Some(AskSubject::PlanReview { steps: 1 }),
        summary: Some(text("summary")),
        pull_requests: vec![desk_pull_request()],
        outputs: vec![desk_job_output()],
        outputs_more: true,
        joined: true,
        reason: Some(DeskJobReason::SpawnFailed),
        failure: Some(DeskJobFailure::DeviceUnavailable),
        ask: Some(DeskAskKind::Question),
        mark: Some(RowMark::Turn),
        mark_read: true,
        machine: Some(text("machine")),
        disconnected: true,
        changed_at_unix_ms: 1,
        read: true,
        mission: Some(desk_job_mission()),
        workers: vec![text("workers")],
        no_retry: true,
        thread: Some(1),
        bot: Some(text("bot")),
    }
}

fn desk_record_snapshot() -> DeskRecordSnapshot {
    DeskRecordSnapshot {
        pane_id: text("pane_id"),
        session: session_identity(),
        agent_kind: text("agent_kind"),
        title: text("title"),
        started_at_unix_ms: Some(1),
        ended_at_unix_ms: Some(1),
        line: Some(text("line")),
        pull_requests: vec![desk_pull_request()],
        cwd: Some(text("cwd")),
        path: Some(text("path")),
        project: Some(text("project")),
        thread: true,
    }
}

fn desk_moved_snapshot() -> DeskMovedSnapshot {
    DeskMovedSnapshot {
        pane_id: text("pane_id"),
        live_pane_id: text("live_pane_id"),
    }
}

fn desk_glance_file() -> DeskGlanceFile {
    DeskGlanceFile {
        output: desk_job_output(),
        pane_id: Some(text("pane_id")),
        thread: Some(1),
        bot: Some(text("bot")),
        opened_at_unix_ms: Some(1),
    }
}

fn desk_glance_snapshot() -> DeskGlanceSnapshot {
    DeskGlanceSnapshot {
        sessions: vec![text("sessions")],
        files: vec![desk_glance_file()],
        bot_files_more: BTreeMap::from([(text("bot_files_more"), 1)]),
    }
}

fn desk_jobs_snapshot() -> DeskJobsSnapshot {
    DeskJobsSnapshot {
        jobs: vec![desk_job_snapshot()],
        workers: vec![desk_job_snapshot()],
        named: vec![desk_job_snapshot()],
        records: vec![desk_record_snapshot()],
        moved: vec![desk_moved_snapshot()],
        glance: desk_glance_snapshot(),
    }
}

fn session_cards_snapshot() -> SessionCardsSnapshot {
    SessionCardsSnapshot {
        cards: vec![desk_job_snapshot()],
    }
}

fn run_mark() -> RunMark {
    RunMark {
        number: 1,
        outcome: Some(Outcome::Found),
        note: Some(text("note")),
    }
}

fn desk_thread_origin() -> DeskThreadOrigin {
    DeskThreadOrigin {
        conversation: 1,
        item: 1,
        opened_by: DeskThreadOpenedBy::Operator,
        asked_in: DeskThreadAskedIn::Conversation,
    }
}

fn desk_thread_project() -> DeskThreadProject {
    DeskThreadProject {
        id: text("id"),
        label: text("label"),
        gone: true,
    }
}

fn desk_thread_ending_session() -> DeskThreadEndingSession {
    DeskThreadEndingSession {
        pane_id: text("pane_id"),
        title: text("title"),
        mark: RowMark::Turn,
        project: text("project"),
        working: true,
    }
}

fn desk_thread_ending() -> DeskThreadEnding {
    DeskThreadEnding {
        sessions: vec![desk_thread_ending_session()],
    }
}

fn desk_running_work() -> DeskRunningWork {
    DeskRunningWork {
        subagents: 1,
        subagent_rows: vec![subagent_row()],
        background: 1,
        background_rows: vec![subagent_row()],
    }
}

fn desk_limit() -> DeskLimit {
    DeskLimit {
        agent: AdapterId::CLAUDE,
        opens_at_unix_ms: Some(1),
        rolling_hours: Some(1),
        said: Some(text("said")),
        fixed: true,
    }
}

fn desk_thread_output() -> DeskThreadOutput {
    DeskThreadOutput {
        output: desk_job_output(),
        project: Some(text("project")),
    }
}

fn desk_thread_pull() -> DeskThreadPull {
    DeskThreadPull {
        pull: session_pull(),
        pane: text("pane"),
    }
}

fn desk_thread_made() -> DeskThreadMade {
    DeskThreadMade {
        outputs: vec![desk_thread_output()],
        more: true,
        missions: vec![text("missions")],
        pulls: vec![desk_thread_pull()],
        cut: true,
    }
}

fn desk_thread_child_session() -> DeskThreadChildSession {
    DeskThreadChildSession {
        job: text("job"),
        pane_id: Some(text("pane_id")),
        title: text("title"),
        agent_kind: text("agent_kind"),
        mark: Some(RowMark::Turn),
        ask: Some(DeskAskKind::Question),
        started_at_unix_ms: 1,
    }
}

fn desk_thread_child_work() -> DeskThreadChildWork {
    DeskThreadChildWork {
        missions: vec![text("missions")],
        sessions: vec![desk_thread_child_session()],
    }
}

fn desk_thread_participant() -> DeskThreadParticipant {
    DeskThreadParticipant {
        bot: text("bot"),
        role: DeskParticipantRole::Lead,
        state: DeskThreadState::Asking,
    }
}

fn desk_thread_talk() -> DeskThreadTalk {
    DeskThreadTalk {
        used: 1,
        total: 1,
        expect: Some(text("expect")),
        starter: Some(text("starter")),
        held: Some(1),
        out: true,
        more: true,
        ended: Some(1),
    }
}

fn desk_reconnecting() -> DeskReconnecting {
    DeskReconnecting {
        device_id: text("device_id"),
        device: text("device"),
    }
}

fn desk_thread_row() -> DeskThreadRow {
    DeskThreadRow {
        number: 1,
        bot: text("bot"),
        opener: DeskThreadOpener::Operator {
            from: Some(text("from")),
        },
        source: Some(DeskThreadSource::Hotkey),
        origin: Some(desk_thread_origin()),
        at_unix_ms: 1,
        last_at_unix_ms: 1,
        operator_at_unix_ms: Some(1),
        last_reply_at_unix_ms: Some(1),
        agent: Some(AdapterId::CLAUDE),
        title: text("title"),
        text: text("text"),
        text_cut: true,
        working_line: Some(text("working_line")),
        files: 1,
        attachments: vec![desk_attachment()],
        preview: Some(DeskThreadPreview::Text { text: text("text") }),
        summary: Some(text("summary")),
        replies: 1,
        projects: vec![desk_thread_project()],
        projects_cut: true,
        sessions: 1,
        running: 1,
        ending: Some(desk_thread_ending()),
        work: desk_running_work(),
        state: DeskThreadState::Asking,
        answering: true,
        wait: Some(1),
        waiting_since_unix_ms: Some(1),
        unread: true,
        mark: RowMark::Turn,
        mark_read: true,
        blocked: Some(DeskThreadBlocked::AgentOff),
        limit: Some(desk_limit()),
        stop_settled: true,
        made: desk_thread_made(),
        asking_missions: vec![text("asking_missions")],
        missions: vec![text("missions")],
        row_missions: vec![text("row_missions")],
        moved_at_unix_ms: 1,
        ended_at_unix_ms: Some(1),
        child_work: desk_thread_child_work(),
        lead: Some(text("lead")),
        in_room: Some(DeskThreadInRoom {
            answers: vec![DeskRoomAnswer { item: 1, reply: 1 }],
            current: true,
        }),
        participants: vec![desk_thread_participant()],
        talk: Some(desk_thread_talk()),
        device_bots: vec![desk_device_bot()],
        reconnecting: Some(desk_reconnecting()),
        stand: text("stand"),
        rev: 1,
    }
}

fn desk_thread_counts() -> DeskThreadCounts {
    DeskThreadCounts {
        asking: 1,
        reads: 1,
        active: 1,
    }
}

fn desk_thread_ask_menu() -> DeskThreadAskMenu {
    DeskThreadAskMenu {
        replies: 1,
        unread: true,
        running: 1,
        ending: Some(desk_thread_ending()),
    }
}

fn desk_lost_work() -> DeskLostWork {
    DeskLostWork { at_unix_ms: 1 }
}

fn desk_thread_ask() -> DeskThreadAsk {
    DeskThreadAsk {
        id: text("id"),
        thread: 1,
        bot: text("bot"),
        title: text("title"),
        since_unix_ms: 1,
        ask: DeskThreadAskKind::Approval {
            card: DeskCardKind::Command,
        },
        menu: desk_thread_ask_menu(),
        missions: vec![text("missions")],
        screen: Some(text("screen")),
        more: true,
        asker: Some(text("asker")),
        in_thread: Some(1),
        device_bot: Some(desk_device_bot()),
        lost: Some(desk_lost_work()),
    }
}

fn desk_check() -> DeskCheck {
    DeskCheck {
        id: text("id"),
        thread: Some(1),
        in_thread: Some(1),
        title: text("title"),
        since_unix_ms: 1,
        what: DeskCheckKind::Question {
            question: text("question"),
            choices: vec![text("choices")],
            item: Some(1),
            writes: true,
            more: true,
        },
        folds: true,
        automation: true,
        asker: Some(text("asker")),
        device_bot: Some(desk_device_bot()),
        lost: Some(desk_lost_work()),
    }
}

fn desk_part_thread() -> DeskPartThread {
    DeskPartThread {
        number: 1,
        title: text("title"),
        replies: 1,
        last_at_unix_ms: 1,
    }
}

fn desk_bot_part() -> DeskBotPart {
    DeskBotPart {
        project: Some(desk_thread_project()),
        start: true,
        threads: 1,
        recent: vec![desk_part_thread()],
    }
}

fn desk_opened_counts() -> DeskOpenedCounts {
    DeskOpenedCounts {
        room: 1,
        automation: 1,
        outside: 1,
    }
}

fn desk_outside_place() -> DeskOutsidePlace {
    DeskOutsidePlace {
        place: DeskThreadSource::Hotkey,
        id: Some(text("id")),
        name: Some(text("name")),
        threads: 1,
        last_at_unix_ms: 1,
        last_words: Some(text("last_words")),
    }
}

fn desk_bot_threads() -> DeskBotThreads {
    DeskBotThreads {
        bot: text("bot"),
        desk: 1,
        conversation: Some(desk_thread_row()),
        rows_rev: 1,
        unread: true,
        turn: true,
        checks: vec![desk_check()],
        counts: desk_thread_counts(),
        more: true,
        parts: vec![desk_bot_part()],
        parts_more: 1,
        listed: 1,
        opened: desk_opened_counts(),
        outside: vec![desk_outside_place()],
        outside_more: 1,
        outside_unread: true,
    }
}

fn desk_threads_section() -> DeskThreadsSection {
    DeskThreadsSection {
        rows: vec![desk_thread_row()],
        more: true,
        live_rows: vec![desk_thread_row()],
        live_more: 1,
        sources: vec![desk_thread_row()],
        sources_more: BTreeMap::from([(text("sources_more"), 1)]),
        sweep_rev: 1,
        counts: desk_thread_counts(),
        asking: vec![1],
        active: vec![1],
        unread: true,
        asks: vec![desk_thread_ask()],
        resting: vec![desk_thread_ask()],
        reads: vec![1],
        unreadable: true,
        bots: vec![desk_bot_threads()],
    }
}

fn desk_mention() -> DeskMention {
    DeskMention {
        kind: DeskMentionKind::Session,
        id: text("id"),
        name: text("name"),
    }
}

fn desk_thread_head_snapshot() -> DeskThreadHeadSnapshot {
    DeskThreadHeadSnapshot {
        author: DeskThreadOpener::Operator {
            from: Some(text("from")),
        },
        is_start: true,
        item: 1,
        text: text("text"),
        mentions: vec![desk_mention()],
        attachments: vec![desk_attachment()],
        at_unix_ms: 1,
    }
}

fn desk_starting_message() -> DeskStartingMessage {
    DeskStartingMessage {
        item: 1,
        author: DeskThreadOpener::Operator {
            from: Some(text("from")),
        },
        agent: Some(AdapterId::CLAUDE),
        text: text("text"),
        mentions: vec![desk_mention()],
        attachments: vec![desk_attachment()],
        at_unix_ms: 1,
    }
}

fn desk_call() -> DeskCall {
    DeskCall {
        to: text("to"),
        n: 1,
    }
}

fn desk_reply_end() -> DeskReplyEnd {
    DeskReplyEnd {
        reason: SessionEnd::Done,
        worked_ms: 1,
    }
}

fn desk_reply_file() -> DeskReplyFile {
    DeskReplyFile {
        device: text("device"),
        root: text("root"),
        path: text("path"),
    }
}

fn draft_card() -> DraftCard {
    DraftCard {
        name: text("name"),
        task: text("task"),
        bot: bot_run(),
        schedule: Some(Schedule::Daily { time: clock() }),
        notify: Notify::Found,
        until: Some(Until::Date(Day::parse("2026-12-23").unwrap())),
        method: Some(method()),
    }
}

fn desk_ask_session() -> DeskAskSession {
    DeskAskSession {
        agent_id: Some(text("agent_id")),
        pane_id: text("pane_id"),
        name: text("name"),
    }
}

fn desk_ask_answer() -> DeskAskAnswer {
    DeskAskAnswer {
        choice: Some(1),
        text: text("text"),
        at_ms: 1,
        message: 1,
        author: DeskThreadOpener::Operator {
            from: Some(text("from")),
        },
    }
}

fn desk_picked() -> DeskPicked {
    DeskPicked {
        app: text("app"),
        pid: 1,
        window_id: text("window_id"),
        title: text("title"),
    }
}

fn desk_hotkey_ask() -> DeskHotkeyAsk {
    DeskHotkeyAsk {
        picked: Some(desk_picked()),
        pick: Some(desk_selection()),
    }
}

fn desk_queued_message() -> DeskQueuedMessage {
    DeskQueuedMessage {
        id: 1,
        text: text("text"),
        at_ms: 1,
        mentions: vec![desk_mention()],
        attachments: vec![desk_attachment()],
        once: true,
        to_agent: Some(text("to_agent")),
        author: DeskThreadOpener::Operator {
            from: Some(text("from")),
        },
        intent: Some(text("intent")),
        hotkey: Some(desk_hotkey_ask()),
        turn: Some(1),
        spoken: true,
        call: Some(desk_call()),
        placed: true,
        handing: true,
    }
}

fn desk_waiting_message() -> DeskWaitingMessage {
    DeskWaitingMessage {
        message: desk_queued_message(),
        deliverable: true,
        delivering: true,
        failure: Some(crate::input_queue::Failure::Uncertain),
    }
}

fn desk_thread_spawned_snapshot() -> DeskThreadSpawnedSnapshot {
    DeskThreadSpawnedSnapshot {
        job_id: text("job_id"),
        pane_id: Some(text("pane_id")),
        card: Some(desk_job_snapshot()),
    }
}

fn desk_thread_page() -> DeskThreadPage {
    DeskThreadPage {
        row: desk_thread_row(),
        agent: Some(AdapterId::CLAUDE),
        model: Some(text("model")),
        effort: Some(text("effort")),
        profile: Some(text("profile")),
        next: Some(desk_selection()),
        switch: Some(desk_selection()),
        topic_due: true,
        choice: thread_choice(),
        head: desk_thread_head_snapshot(),
        start: Some(desk_starting_message()),
        threads: vec![desk_thread_row()],
        threads_more: true,
        items: vec![DeskItem::Topic { id: 1, at_ms: 1 }],
        more: true,
        queued: vec![desk_waiting_message()],
        queued_max: 1,
        queued_paused: true,
        queued_held: true,
        queued_cleared: Some(input_queue_cleared()),
        spawned: vec![desk_thread_spawned_snapshot()],
        cards: vec![desk_job_snapshot()],
        records: vec![desk_record_snapshot()],
        gone_threads: vec![1],
        question: Some(desk_thread_ask()),
        question_folds: true,
        held_question: Some(desk_thread_ask()),
        folded_asks: vec![1],
        context: Some(desk_context_usage()),
        newer: true,
        ended: Some(DeskWaitEnd::Replied),
    }
}

fn desk_thread_list_page() -> DeskThreadListPage {
    DeskThreadListPage {
        rows: vec![desk_thread_row()],
        more: true,
    }
}

fn desk_thread_hit() -> DeskThreadHit {
    DeskThreadHit {
        thread: 1,
        item: Some(1),
        text: text("text"),
    }
}

fn desk_thread_spot() -> DeskThreadSpot {
    DeskThreadSpot {
        at_unix_ms: 1,
        thread: 1,
        part: Some(1),
    }
}

fn desk_threads_page() -> DeskThreadsPage {
    DeskThreadsPage {
        rows: vec![desk_thread_row()],
        hits: vec![desk_thread_hit()],
        next: Some(desk_thread_spot()),
        rev: 1,
        unreadable: vec![1],
        total: Some(1),
    }
}

fn desk_thread_cancelled() -> DeskThreadCancelled {
    DeskThreadCancelled {
        text: text("text"),
        mentions: vec![desk_mention()],
        kept: vec![desk_attachment()],
    }
}

fn desk_thread_stopped() -> DeskThreadStopped {
    DeskThreadStopped {
        back: Some(desk_thread_cancelled()),
        item: Some(1),
        thread_leaves: true,
    }
}

fn subagent_row() -> SubagentRowSnapshot {
    SubagentRowSnapshot {
        id: text("id"),
        kind: Some(text("kind")),
        task: Some(text("task")),
        started_unix_ms: Some(1),
    }
}
