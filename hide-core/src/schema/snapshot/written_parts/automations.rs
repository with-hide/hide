//! Automations, their runs and what they are asked.

use crate::automations::schedule::Day;
use hide_desk::AdapterId;

use super::missions::{memory_ask, run_ask};
use super::{Written, assert_described, text, value};
use crate::automations::schedule::{Clock, Schedule, Weekday};
use crate::automations::{
    AgentChoice, AutomationQuestion, AutomationSnapshot, AutomationThread, AutomationsSnapshot,
    BotRun, Folder, Method, MissedReason, Notify, Origin, Outcome, Outcomes, Pause, PauseReason,
    RecentSpend, RecordSnapshot, Report, ResultSnapshot, RunSnapshot, RunState, RunThread,
    SkipReason, Spend, Trigger, Unreadable, Until, Woke,
};
use crate::model::{DeskSelection, DeskThreadState};
use crate::view_layout::DisplayKind;
use crate::waits::{WaitOutcome, WaitTarget};

#[test]
fn every_value_is_what_the_contract_describes() {
    assert_described(written());
}

pub(super) fn written() -> Vec<Written> {
    vec![
        ("AutomationsSection", value(automations_snapshot())),
        ("AutomationsSection", value(AutomationsSnapshot::default())),
        (
            "AutomationSchedule",
            value(Schedule::Daily { time: clock() }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::Weekdays { time: clock() }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::Weekly {
                days: vec![Weekday::Sun],
                time: clock(),
            }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::EveryMinutes { minutes: 1 }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::EveryHours {
                hours: 1,
                time: clock(),
            }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::Cron { expr: text("expr") }),
        ),
        (
            "AutomationSchedule",
            value(Schedule::Once {
                date: Day::parse("2026-12-23").unwrap(),
                time: clock(),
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
        (
            "AutomationSchedule",
            value(Schedule::Wait {
                target: WaitTarget::Pr(1),
                repeat: true,
            }),
        ),
        (
            "AutomationRecord",
            value(RecordSnapshot::Run(Box::new(run_snapshot()))),
        ),
        ("AutomationSkipReason", value(SkipReason::PreviousRunning)),
        (
            "AutomationSkipReason",
            value(SkipReason::UsageLimit {
                agent: text("agent"),
            }),
        ),
        ("AutomationSkipReason", value(SkipReason::BotOff)),
        ("AutomationSkipReason", value(SkipReason::SeatsFull)),
        (
            "AutomationRecord",
            value(RecordSnapshot::Skipped {
                at_unix_ms: 1,
                last_unix_ms: 1,
                count: 1,
                reason: SkipReason::UsageLimit {
                    agent: text("agent"),
                },
            }),
        ),
        (
            "AutomationRecord",
            value(RecordSnapshot::Missed {
                first_unix_ms: 1,
                last_unix_ms: 1,
                count: 1,
                reason: MissedReason::CoreOff,
            }),
        ),
        (
            "AutomationUntil",
            value(Until::Date(Day::parse("2026-12-23").unwrap())),
        ),
        ("AutomationUntil", value(Until::Done(text("done")))),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::Merged,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::ClosedUnmerged,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::CiPassed,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::CiFailed {
                    checks: vec![text("checks")],
                },
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::MissionDone,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::MissionCancelled,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::NodeDone,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::NodeDropped,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::MemoryFree,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::RunSucceeded,
                ..woke()
            }),
        ),
        (
            "AutomationWoke",
            value(Woke {
                outcome: WaitOutcome::Expired,
                ..woke()
            }),
        ),
    ]
}

pub(super) fn clock() -> Clock {
    Clock { hour: 1, minute: 1 }
}

fn agent_choice() -> AgentChoice {
    AgentChoice {
        kind: text("kind"),
        profile: Some(text("profile")),
        model: Some(text("model")),
        effort: Some(text("effort")),
    }
}

fn folder() -> Folder {
    Folder {
        path: text("path"),
        default: true,
        worktree: true,
    }
}

pub(super) fn desk_selection() -> DeskSelection {
    DeskSelection {
        agent: Some(AdapterId::CLAUDE),
        model: Some(text("model")),
        effort: Some(text("effort")),
        profile: Some(text("profile")),
    }
}

pub(super) fn bot_run() -> BotRun {
    BotRun {
        id: text("id"),
        agent: Some(desk_selection()),
        project: Some(text("project")),
    }
}

fn pause() -> Pause {
    Pause {
        reason: PauseReason::Operator,
        at_unix_ms: 1,
    }
}

fn spend() -> Spend {
    Spend {
        tokens: 1,
        micro_usd: 1,
        unpriced: true,
    }
}

fn recent_spend() -> RecentSpend {
    RecentSpend {
        spend: spend(),
        runs: 1,
    }
}

fn result_snapshot() -> ResultSnapshot {
    ResultSnapshot {
        key: text("key"),
        kind: DisplayKind::File,
        label: text("label"),
    }
}

fn run_thread() -> RunThread {
    RunThread {
        number: 1,
        bot: text("bot"),
        state: Some(DeskThreadState::Asking),
        item: Some(1),
    }
}

fn run_snapshot() -> RunSnapshot {
    RunSnapshot {
        number: 1,
        trigger: Trigger::Scheduled,
        due_unix_ms: Some(1),
        started_at_unix_ms: 1,
        ended_at_unix_ms: Some(1),
        state: RunState::Starting,
        attempt: 1,
        reason: Some(text("reason")),
        pane_id: Some(text("pane_id")),
        opened: true,
        resumable: true,
        conversation_missing: true,
        branch: Some(text("branch")),
        seen: true,
        spend: Some(spend()),
        answer: Some(text("answer")),
        results: vec![result_snapshot()],
        has_results: true,
        thread: Some(run_thread()),
        outcome: Some(Outcome::Found),
        note: Some(text("note")),
    }
}

fn automation_question() -> AutomationQuestion {
    AutomationQuestion {
        id: Some(text("id")),
        item: Some(1),
        question: text("question"),
        choices: vec![text("choices")],
        at_ms: 1,
        call: true,
    }
}

fn automation_thread() -> AutomationThread {
    AutomationThread {
        number: 1,
        bot: text("bot"),
        state: Some(DeskThreadState::Asking),
        ask: Some(automation_question()),
    }
}

fn origin() -> Origin {
    Origin {
        thread: 1,
        item: 1,
        draft: Some(1),
    }
}

pub(super) fn method() -> Method {
    Method {
        line: text("line"),
        steps: vec![text("steps")],
        miss: Some(text("miss")),
    }
}

fn report() -> Report {
    Report {
        at_unix_ms: 1,
        outcome: Outcome::Found,
        note: Some(text("note")),
        due_unix_ms: Some(1),
    }
}

fn outcomes() -> Outcomes {
    Outcomes {
        last: Some(report()),
        quiet: 1,
        found_at_unix_ms: Some(1),
        unchecked: 1,
        quiet_told: true,
    }
}

fn woke() -> Woke {
    Woke {
        at_unix_ms: 1,
        outcome: WaitOutcome::CiFailed {
            checks: vec![text("checks")],
        },
        head: Some(text("head")),
    }
}

fn automation_snapshot() -> AutomationSnapshot {
    AutomationSnapshot {
        id: text("id"),
        name: text("name"),
        task: text("task"),
        schedule: Schedule::Daily { time: clock() },
        reads_as: Schedule::Daily { time: clock() },
        next_run_at_unix_ms: Some(1),
        agent: agent_choice(),
        folder: Some(folder()),
        bot: Some(bot_run()),
        paused: Some(pause()),
        running: true,
        done: true,
        look_run: Some(1),
        unseen: 1,
        recent_spend: Some(recent_spend()),
        records: vec![RecordSnapshot::Run(Box::new(run_snapshot()))],
        thread: Some(automation_thread()),
        origin: Some(origin()),
        notify: Notify::Call,
        until: Some(Until::Date(Day::parse("2026-12-23").unwrap())),
        method: Some(method()),
        outcomes: outcomes(),
        ended_at_unix_ms: Some(1),
        again_at_unix_ms: Some(1),
        woke: Some(woke()),
    }
}

fn unreadable() -> Unreadable {
    Unreadable {
        file: text("file"),
        at_unix_ms: 1,
    }
}

fn automations_snapshot() -> AutomationsSnapshot {
    AutomationsSnapshot {
        items: vec![automation_snapshot()],
        unseen: 1,
        last_choice: Some(agent_choice()),
        zone: Some(text("zone")),
        own_folder_root: Some(text("own_folder_root")),
        unreadable: Some(unreadable()),
    }
}
