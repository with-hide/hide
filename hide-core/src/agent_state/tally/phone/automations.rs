//! What a phone sees of the automations (PRD automations B34, B35, D-20):
//! the core's `automations` section, trimmed to the list and each
//! automation's run records the phone's pages draw, each run's dot the
//! core's (`automations::run_unseen`). Which automations stand in 내 차례 or
//! 읽을 것 is the notice list's (`PhoneNotices`), which names them by id.
//! It carries no folder, no agent's answer, no pane and no branch, and a
//! task only for a bot automation, whose card draws it (round-3), cut to
//! [`TASK_CHARS`]; of the agent it carries only the kind a usage-limit skip
//! names. Only the structs below reach the wire, so a
//! field the core adds to an automation stays on the Mac until it is named
//! here.
//!
//! How a schedule, a next run or a record reads is the web's own rule
//! (`web/src/automationWords.ts`, shared with the desktop), run on the phone
//! over this value.

use serde::Serialize;

use super::{LIST_BUDGET, wire_len};
use crate::automations::{
    AutomationSnapshot, AutomationsSnapshot, MissedReason, Pause, RecordSnapshot, RunSnapshot,
    RunState, Schedule, SkipReason, Trigger,
};

/// How many automations one frame carries, in the core's order; the rest are
/// counted in `omitted` (engineering #15).
pub const MAX_AUTOMATIONS: usize = 64;
/// How many records of one automation the phone lists, the newest first; the
/// rest are counted in its `records_omitted` and stay on the desktop.
pub const MAX_RECORDS: usize = 20;
/// The longest name kept, in characters.
const NAME_CHARS: usize = 200;
/// The most of a bot automation's task the phone's card draws, in
/// characters; a longer one is cut and says so (`task_cut`).
pub const TASK_CHARS: usize = 1_000;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct PhoneAutomations {
    pub items: Vec<PhoneAutomation>,
    /// Automations past the caps, which no frame carries.
    #[serde(skip_serializing_if = "is_zero")]
    pub omitted: usize,
    /// The zone the schedules run in, by its IANA name: the phone words a
    /// time in it, as the schedule reads (B6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zone: Option<String>,
    /// The book before could not be read and was set aside: one line above
    /// the list. The file it was set aside under stays on the Mac.
    #[serde(skip_serializing_if = "is_false")]
    pub unreadable: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneAutomation {
    pub id: String,
    pub name: String,
    /// The bot a bot automation writes to, by its id, whose face the phone
    /// draws from its bots (PRD bot-automation B20); absent for an agent
    /// automation, and an older bundle passes it by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// The choice its schedule reads as (B6), which the phone words.
    pub schedule: Schedule,
    /// None while it is paused.
    pub next_run_at_unix_ms: Option<u64>,
    /// Why it does not run on schedule, and since when; none while it is on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paused: Option<Pause>,
    /// A run goes now: [지금 실행] is off (B19).
    pub running: bool,
    /// A once automation whose one time came and whose run for it ended
    /// (mission-104 O-3).
    pub done: bool,
    /// The run whose end waits in Needs You (mission-104 O-4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look_run: Option<u64>,
    pub unseen: usize,
    /// What the runs its records keep spent together (B39).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent_spend: Option<crate::automations::RecentSpend>,
    /// Newest first.
    pub records: Vec<PhoneRecord>,
    /// Older records the phone does not list.
    #[serde(skip_serializing_if = "is_zero")]
    pub records_omitted: usize,
    /// A bot automation's thread and the question it puts to the operator,
    /// its notify, end, what its runs reported, and when it ended or calls
    /// again (round-3), each absent where unused so a phone from before
    /// them passes them by (decision 18).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<crate::automations::AutomationThread>,
    /// A bot automation's task (its card's 할 일), cut to [`TASK_CHARS`],
    /// and `task_cut` when it was; its check method (확인 and 자세히).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub task_cut: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<crate::automations::Method>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<crate::automations::Origin>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notify: Option<crate::automations::Notify>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<crate::automations::Until>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcomes: Option<crate::automations::Outcomes>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub again_at_unix_ms: Option<u64>,
    /// When its wait last woke its thread (`마지막으로 깨운 때`, mission-169).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub woke: Option<crate::automations::Woke>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhoneRecord {
    Run(PhoneRun),
    /// From `at_unix_ms` to `last_unix_ms`, `count` times in a row.
    Skipped {
        at_unix_ms: u64,
        last_unix_ms: u64,
        count: u32,
        reason: SkipReason,
    },
    Missed {
        first_unix_ms: u64,
        last_unix_ms: u64,
        count: u32,
        reason: MissedReason,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PhoneRun {
    pub number: u64,
    pub trigger: Trigger,
    pub started_at_unix_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at_unix_ms: Option<u64>,
    pub state: RunState,
    pub attempt: u32,
    /// Why the last attempt failed or the run ended, as the core's code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// It ended and no window opened it since (`automations::run_unseen`),
    /// the dot its row draws.
    pub unseen: bool,
    /// What its conversation spent (B39); absent until the ledger read it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spend: Option<crate::automations::Spend>,
    /// A bot automation's run's thread and its state now, which a press
    /// opens in the bot tab (PRD bot-automation B20).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<crate::automations::RunThread>,
    /// What a bot run's agent reported (round-3 decision 4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<crate::automations::Outcome>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_zero(value: &usize) -> bool {
    *value == 0
}

impl PhoneAutomations {
    /// The phone's automations from the core's section; none before the
    /// core restored its book. Which of them stand in 내 차례 or 읽을 것 is
    /// the notice list's (`PhoneNotices`).
    pub fn project(section: Option<&AutomationsSnapshot>) -> Self {
        let Some(section) = section else {
            return Self::default();
        };
        let mut omitted = section.items.len().saturating_sub(MAX_AUTOMATIONS);
        let mut items: Vec<PhoneAutomation> = section
            .items
            .iter()
            .take(MAX_AUTOMATIONS)
            .map(phone_automation)
            .collect();
        omitted += fit(&mut items, LIST_BUDGET);
        Self {
            items,
            omitted,
            zone: section.zone.clone(),
            unreadable: section.unreadable.is_some(),
        }
    }

    pub fn find(&self, id: &str) -> Option<&PhoneAutomation> {
        self.items.iter().find(|automation| automation.id == id)
    }
}

/// Keeps the items within `budget` bytes of JSON, dropping the last ones
/// first, and answers how many it dropped.
fn fit(items: &mut Vec<PhoneAutomation>, budget: usize) -> usize {
    let mut total = 0;
    let kept = items
        .iter()
        .take_while(|item| {
            total += wire_len(item) + 1;
            total <= budget
        })
        .count();
    let dropped = items.len() - kept;
    items.truncate(kept);
    dropped
}

fn phone_automation(automation: &AutomationSnapshot) -> PhoneAutomation {
    PhoneAutomation {
        id: automation.id.clone(),
        name: automation.name.chars().take(NAME_CHARS).collect(),
        bot: automation.bot.as_ref().map(|bot| bot.id.clone()),
        schedule: automation.reads_as.clone(),
        next_run_at_unix_ms: automation.next_run_at_unix_ms,
        paused: automation.paused,
        running: automation.running,
        done: automation.done,
        look_run: automation.look_run,
        unseen: automation.unseen,
        recent_spend: automation.recent_spend,
        records: automation
            .records
            .iter()
            .take(MAX_RECORDS)
            .map(phone_record)
            .collect(),
        records_omitted: automation.records.len().saturating_sub(MAX_RECORDS),
        thread: automation.thread.clone(),
        task: automation
            .bot
            .is_some()
            .then(|| automation.task.chars().take(TASK_CHARS).collect()),
        task_cut: automation.bot.is_some() && automation.task.chars().count() > TASK_CHARS,
        method: automation.method.clone(),
        origin: automation.origin,
        notify: (automation.notify != crate::automations::Notify::Found)
            .then_some(automation.notify),
        until: automation.until.clone(),
        outcomes: (automation.outcomes != crate::automations::Outcomes::default())
            .then(|| automation.outcomes.clone()),
        ended_at_unix_ms: automation.ended_at_unix_ms,
        again_at_unix_ms: automation.again_at_unix_ms,
        woke: automation.woke.clone(),
    }
}

fn phone_record(record: &RecordSnapshot) -> PhoneRecord {
    match record {
        RecordSnapshot::Run(run) => PhoneRecord::Run(phone_run(run)),
        RecordSnapshot::Skipped {
            at_unix_ms,
            last_unix_ms,
            count,
            reason,
        } => PhoneRecord::Skipped {
            at_unix_ms: *at_unix_ms,
            last_unix_ms: *last_unix_ms,
            count: *count,
            reason: reason.clone(),
        },
        RecordSnapshot::Missed {
            first_unix_ms,
            last_unix_ms,
            count,
            reason,
        } => PhoneRecord::Missed {
            first_unix_ms: *first_unix_ms,
            last_unix_ms: *last_unix_ms,
            count: *count,
            reason: *reason,
        },
    }
}

pub(crate) fn phone_run(run: &RunSnapshot) -> PhoneRun {
    PhoneRun {
        number: run.number,
        trigger: run.trigger,
        started_at_unix_ms: run.started_at_unix_ms,
        ended_at_unix_ms: run.ended_at_unix_ms,
        state: run.state,
        attempt: run.attempt,
        reason: run.reason.clone(),
        unseen: crate::automations::run_unseen(run.state, run.seen),
        spend: run.spend,
        thread: run.thread.clone(),
        outcome: run.outcome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automations::{AgentChoice, Folder, PauseReason, Unreadable};
    use serde_json::json;

    fn schedule() -> Schedule {
        serde_json::from_value(json!({"kind": "weekdays", "time": "09:00"})).unwrap()
    }

    fn run(number: u64) -> RecordSnapshot {
        RecordSnapshot::Run(Box::new(RunSnapshot {
            number,
            trigger: Trigger::Manual,
            due_unix_ms: None,
            started_at_unix_ms: number * 1000,
            ended_at_unix_ms: Some(number * 1000 + 500),
            state: RunState::Succeeded,
            attempt: 1,
            reason: None,
            pane_id: Some("secret-pane".into()),
            opened: false,
            resumable: true,
            conversation_missing: false,
            branch: Some("secret-branch".into()),
            seen: false,
            spend: None,
            answer: None,
            results: Vec::new(),
            has_results: false,
            thread: None,
            outcome: None,
            note: None,
        }))
    }

    fn automation(id: &str, records: usize) -> AutomationSnapshot {
        AutomationSnapshot {
            id: id.into(),
            name: format!("automation {id}"),
            task: "secret task words".into(),
            schedule: serde_json::from_value(json!({"kind": "cron", "expr": "0 9 * * 1-5"}))
                .unwrap(),
            reads_as: schedule(),
            next_run_at_unix_ms: Some(42),
            agent: AgentChoice {
                kind: "claude".into(),
                profile: None,
                model: None,
                effort: None,
            },
            folder: Some(Folder {
                path: "/srv/secret/hide/automations/a".into(),
                default: true,
                worktree: false,
            }),
            bot: None,
            paused: None,
            running: false,
            done: false,
            look_run: None,
            unseen: 1,
            recent_spend: None,
            records: (0..records as u64).rev().map(run).collect(),
            thread: None,
            origin: None,
            notify: Default::default(),
            until: None,
            method: None,
            outcomes: Default::default(),
            ended_at_unix_ms: None,
            again_at_unix_ms: None,
            woke: None,
        }
    }

    fn section(items: Vec<AutomationSnapshot>) -> AutomationsSnapshot {
        AutomationsSnapshot {
            items,
            unseen: 0,
            last_choice: None,
            zone: Some("Asia/Seoul".into()),
            own_folder_root: Some("/srv/secret/hide/automations".into()),
            unreadable: None,
        }
    }

    /// The phone gets the list, the records and the asks, read as the core
    /// decided, and none of the folder, the task, a pane or a branch; of the
    /// agent only the kind a usage-limit skip names.
    #[test]
    fn the_phone_gets_the_list_and_records_and_nothing_private() {
        let mut paused = automation("b", 1);
        paused.records.insert(
            0,
            RecordSnapshot::Skipped {
                at_unix_ms: 9,
                last_unix_ms: 9,
                count: 1,
                reason: SkipReason::UsageLimit {
                    agent: "claude".into(),
                },
            },
        );
        paused.paused = Some(Pause {
            reason: PauseReason::LoginExpired,
            at_unix_ms: 7,
        });
        paused.next_run_at_unix_ms = None;
        let mut book = section(vec![automation("a", 2), paused]);
        book.unreadable = Some(Unreadable {
            file: "secret-book.json".into(),
            at_unix_ms: 3,
        });
        let projected = PhoneAutomations::project(Some(&book));
        assert!(
            projected.unreadable,
            "the line above the list, without its file"
        );
        assert_eq!(projected.omitted, 0);
        assert_eq!(projected.items.len(), 2);
        let first = &projected.items[0];
        assert_eq!(first.schedule, schedule(), "the schedule as it reads");
        assert_eq!(first.next_run_at_unix_ms, Some(42));
        assert_eq!(first.records.len(), 2);
        assert!(matches!(&first.records[0], PhoneRecord::Run(run) if run.number == 1));
        assert_eq!(
            projected
                .find("b")
                .unwrap()
                .paused
                .map(|pause| pause.reason),
            Some(PauseReason::LoginExpired)
        );
        assert_eq!(projected.zone.as_deref(), Some("Asia/Seoul"));
        assert!(matches!(
            &projected.find("b").unwrap().records[0],
            PhoneRecord::Skipped { reason: SkipReason::UsageLimit { agent }, .. } if agent == "claude"
        ));
        let sent = serde_json::to_string(&projected).unwrap();
        for private in ["secret", "folder", "task", "pane", "branch"] {
            assert!(
                !sent.contains(private),
                "{private} reached the phone: {sent}"
            );
        }
    }

    /// A run's dot is the core's: one that ended and was not looked at,
    /// never one still going or one a window opened.
    #[test]
    fn each_run_carries_the_cores_unseen_dot() {
        let mut item = automation("a", 3);
        let mut set = |at: usize, state: RunState, seen: bool| {
            if let RecordSnapshot::Run(run) = &mut item.records[at] {
                run.state = state;
                run.seen = seen;
            }
        };
        set(0, RunState::Running, false);
        set(1, RunState::Succeeded, false);
        set(2, RunState::Succeeded, true);
        let projected = PhoneAutomations::project(Some(&section(vec![item])));
        let dots: Vec<bool> = projected.items[0]
            .records
            .iter()
            .map(|record| matches!(record, PhoneRecord::Run(run) if run.unseen))
            .collect();
        assert_eq!(dots, [false, true, false]);
    }

    #[test]
    fn records_past_the_phone_cap_are_counted_and_the_newest_kept() {
        let projected = PhoneAutomations::project(Some(&section(vec![automation("a", 50)])));
        let item = &projected.items[0];
        assert_eq!(item.records.len(), MAX_RECORDS);
        assert_eq!(item.records_omitted, 50 - MAX_RECORDS);
        assert!(matches!(&item.records[0], PhoneRecord::Run(run) if run.number == 49));
    }

    #[test]
    fn automations_past_the_count_or_the_bytes_are_counted() {
        let many = (0..MAX_AUTOMATIONS + 3)
            .map(|index| automation(&index.to_string(), 0))
            .collect();
        let projected = PhoneAutomations::project(Some(&section(many)));
        assert_eq!(projected.items.len(), MAX_AUTOMATIONS);
        assert_eq!(projected.omitted, 3);
        let mut items = vec![phone_automation(&automation("a", 20)); 4];
        let one = wire_len(&items[0]) + 1;
        assert_eq!(fit(&mut items, one * 2 + 1), 2);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn no_section_is_an_empty_list() {
        assert_eq!(PhoneAutomations::project(None), PhoneAutomations::default());
    }

    /// B39: the phone's run rows and automation carry what the runs spent,
    /// as the core read it.
    #[test]
    fn the_phone_gets_what_each_run_spent() {
        let spend = crate::automations::Spend {
            tokens: 12_300,
            micro_usd: 420_000,
            unpriced: false,
        };
        let mut item = automation("a", 2);
        if let RecordSnapshot::Run(run) = &mut item.records[0] {
            run.spend = Some(spend);
        }
        item.recent_spend = Some(crate::automations::RecentSpend { spend, runs: 1 });
        let phone =
            serde_json::to_value(PhoneAutomations::project(Some(&section(vec![item])))).unwrap();
        let item = &phone["items"][0];
        assert_eq!(
            item["records"][0]["spend"],
            json!({"tokens": 12_300, "micro_usd": 420_000, "unpriced": false})
        );
        assert_eq!(item["records"][1].get("spend"), None);
        assert_eq!(item["recent_spend"]["runs"], 1);
    }

    /// mission-169: a bot automation whose 언제 is a wait reaches the phone
    /// as its wait, with when it last woke its thread; one that never woke
    /// sends no `woke`.
    #[test]
    fn a_wait_and_when_it_last_woke_reach_the_phone() {
        let wait: Schedule =
            serde_json::from_value(json!({"kind": "wait", "target": {"pr": 4139}})).unwrap();
        let mut woken = automation("w", 0);
        woken.schedule = wait.clone();
        woken.reads_as = wait.clone();
        woken.woke = Some(crate::automations::Woke {
            at_unix_ms: 7,
            outcome: crate::waits::WaitOutcome::Merged,
            head: None,
        });
        let projected = PhoneAutomations::project(Some(&section(vec![woken, automation("a", 0)])));
        let sent = serde_json::to_value(&projected).unwrap();
        let item = |id: &str| {
            sent["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["id"] == id)
                .unwrap()
                .clone()
        };
        assert_eq!(
            item("w")["schedule"],
            json!({"kind": "wait", "target": {"pr": 4139}})
        );
        assert_eq!(
            item("w")["woke"],
            json!({"at_unix_ms": 7, "outcome": "merged"})
        );
        assert!(item("a").get("woke").is_none());
    }
}
