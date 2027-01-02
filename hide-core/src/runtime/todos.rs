//! The operator's to-dos on the task board (`docs/ui-behavior/task-board.md`).
//!
//! A to-do is a Local issue (`local_issues.rs`), of a project or of none
//! (`내 일`), and `tasks::task_board` stands them in the board's order. This
//! module owns when that is done: the board's switch, each change of the
//! store, and this machine's midnight; and the place an event names a to-do
//! of no project by, which is no project's id.
//!
//! It also owns the hand over. A start is one event carried through here to
//! the same two starts every surface uses, and its run is kept on the to-do.
//! Nothing says a run stopped: what the core sees of it is read again with
//! the agents' rows ([`Runtime::follow_todo_runs`]), so an agent that closes,
//! comes back in another pane or starts a new conversation moves its card
//! with no event of its own, and a restart finds it where it was.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::*;
use crate::agent_state::AgentStart;
use crate::agent_state::sessions::ResolveSource;
use crate::local_issues::{Criterion, Ender, Ending, LocalIssue, Run, RunPlace, Told};
use crate::model::{CodedFailure, PrState, RequestPhase, TodoHold, TodoStartSnapshot};
use crate::tasks::TodoRunNow;

/// The `workspace_id` an event names a to-do of no project with.
pub(super) const NO_PROJECT_ID: &str = "";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TaskBoardPayload {
    pub(super) on: bool,
}

/// `todo_start`: a to-do handed to an agent. One press is one event: the
/// core makes the folder, starts the agent with its first words and keeps the
/// run, and answers in `issue_work.start` by `request_id`. The same request
/// sent again starts nothing, and neither does another press, since the
/// to-do is held by then (`todo_at_work`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TodoStartPayload {
    pub(super) request_id: String,
    pub(super) workspace_id: String,
    pub(super) task_key: String,
    pub(super) agent_kind: String,
    #[serde(default)]
    pub(super) model: Option<String>,
    #[serde(default)]
    pub(super) effort: Option<String>,
    /// The words for this time only.
    #[serde(default)]
    pub(super) words: String,
    /// A new working folder from the project's base, or the project's own
    /// folder as it is.
    pub(super) worktree: bool,
}

/// `todo_take_back` and `todo_tell`: the to-do a press is about.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TodoPayload {
    pub(super) workspace_id: String,
    pub(super) task_key: String,
}

/// A to-do by where the store keeps it; `machine` is none for the core's own.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct TodoId {
    pub(super) machine: Option<String>,
    pub(super) path: String,
    pub(super) number: u32,
}

impl TodoId {
    pub(super) fn key(&self) -> String {
        crate::tasks::local_key(&self.path, self.number)
    }
}

/// How a hand over starts its agent.
pub(super) struct HandOver {
    pub(super) request_id: String,
    pub(super) kind: String,
    pub(super) profile: Option<String>,
    pub(super) model: Option<String>,
    pub(super) effort: Option<String>,
    pub(super) words: String,
    pub(super) worktree: bool,
}

/// The start a to-do's newest run waits on: from its task's beginning to the
/// first read of its machine's agents after the task answered that the agent
/// started. Until that read a missing row says nothing; after it, the agent
/// is gone.
pub(super) struct TodoStarting {
    id: TodoId,
    task: u64,
    answered: bool,
}

/// A start that waits for the task slot. Its to-do holds the run already,
/// with neither a place nor a failure, so its card stands as one being
/// started and a Hide that ends meanwhile leaves one that did not start.
struct TodoInLine {
    id: TodoId,
    /// When the run was pressed, which tells it from the to-do's others.
    pressed_at: u64,
    hand: HandOver,
}

/// The to-dos' runs as the core follows them, none of it saved.
#[derive(Default)]
pub(super) struct TodoRuns {
    /// The to-dos whose newest run is followed, made again with each change
    /// of the store, so an agent's row costs nothing while none is.
    followed: Vec<TodoId>,
    /// What was seen of each by the last pass over the rows.
    seen: BTreeMap<(String, String), TodoRunNow>,
    /// The same with the groups their cards stand in, as the board has them.
    stood: BTreeMap<(String, String), TodoRunNow>,
    /// The titles laid on the rows of each machine, by pane.
    titles: BTreeMap<String, BTreeMap<String, String>>,
    starting: Vec<TodoStarting>,
    /// The starts pressed while the task slot had another, in order.
    line: VecDeque<TodoInLine>,
}

/// The starts that may wait in line. Each takes the slot for half a second or so,
/// so a person's presses never reach it and a command's loop is told to wait.
pub(super) const LINE_LIMIT: usize = 16;

/// How long the store is given to keep the letter of a `지금 알리기`.
const TELL_CALL: std::time::Duration = std::time::Duration::from_secs(15);

/// The one reason every door refuses with while the board is off.
pub(super) const BOARD_OFF: &str = "todo_board_off";

/// This machine's last midnight while the board is `on`; none while it is
/// off, which publishes nothing of it.
pub(super) fn day_start(on: bool, now_unix_ms: u64) -> Option<u64> {
    on.then(|| day_start_in(&jiff::tz::TimeZone::system(), now_unix_ms))
}

fn day_start_in(zone: &jiff::tz::TimeZone, now_unix_ms: u64) -> u64 {
    i64::try_from(now_unix_ms)
        .ok()
        .and_then(|at| jiff::Timestamp::from_millisecond(at).ok())
        .and_then(|at| at.to_zoned(zone.clone()).start_of_day().ok())
        .and_then(|start| u64::try_from(start.timestamp().as_millisecond()).ok())
        // A time no calendar holds is no day's; nothing ended today then.
        .unwrap_or(now_unix_ms)
}

impl Runtime {
    /// Settings › Labs' switch for the task board.
    pub(super) fn set_task_board(&mut self, payload: TaskBoardPayload) -> bool {
        if self.snapshot.ui_state.task_board == payload.on {
            return false;
        }
        self.snapshot.ui_state.task_board = payload.on;
        self.persist_ui_state();
        let waited = !self.todo_runs.line.is_empty();
        self.roll_todo_day(unix_milliseconds());
        if waited {
            // The starts in line went with the board, and their runs too.
            self.persist_local_issues();
        }
        self.refresh_todos();
        true
    }

    /// Stands the ended to-dos by the day `now` is in; true when it turned.
    /// Called by the board's switch and once a minute by the work clock.
    pub(super) fn roll_todo_day(&mut self, now_unix_ms: u64) -> bool {
        let day = day_start(self.snapshot.ui_state.task_board, now_unix_ms);
        if self.todo_day == day {
            return false;
        }
        self.todo_day = day;
        self.sync_task_board();
        true
    }

    /// Stands the to-dos again from the store, in memory; nothing while the
    /// board is off.
    pub(super) fn sync_task_board(&mut self) {
        self.leave_todo_line();
        self.todo_runs.followed = self
            .local_issues
            .as_ref()
            .map(followed_runs)
            .unwrap_or_default();
        self.take_back_told();
        self.stand_task_board();
    }

    fn stand_task_board(&mut self) {
        self.snapshot.navigator.task_board = self.todo_day.map(|day| {
            crate::tasks::task_board(
                self.local_issues.as_ref(),
                self.node.as_str(),
                day,
                &self.todo_runs.stood,
            )
        });
    }

    /// Reads the rows, the lists and the board again after a to-do changed
    /// hands.
    pub(super) fn refresh_todos(&mut self) -> bool {
        self.sync_session_state() | self.refresh_agent_scopes()
    }

    pub(super) fn todo(&self, id: &TodoId) -> Option<&LocalIssue> {
        self.local_issues
            .as_ref()
            .ok()?
            .issue(id.machine.as_deref(), &id.path, id.number)
    }

    pub(super) fn todo_mut(&mut self, id: &TodoId) -> Option<&mut LocalIssue> {
        self.local_issues
            .as_mut()
            .ok()?
            .issue_mut(id.machine.as_deref(), &id.path, id.number)
    }

    fn todo_device(&self, id: &TodoId) -> String {
        id.machine
            .clone()
            .unwrap_or_else(|| self.node.as_str().to_owned())
    }

    /// What the last pass saw of `id`'s run.
    pub(super) fn todo_seen(&self, id: &TodoId) -> TodoRunNow {
        self.todo_runs
            .stood
            .get(&(self.todo_device(id), id.key()))
            .cloned()
            .unwrap_or_default()
    }

    /// The open to-do the agent in `pane` was handed and works on, as the last
    /// pass saw it: one started by hand where that agent closed has none.
    pub(super) fn todo_in(&self, pane: &str) -> Option<TodoId> {
        self.todo_runs
            .followed
            .iter()
            .find(|id| {
                self.todo(id).is_some_and(|todo| todo.open)
                    && self.todo_seen(id).pane_id.as_deref() == Some(pane)
            })
            .cloned()
    }

    /// Follows each run to its agent's row and lays on that row that it works
    /// on an open to-do. Called with every machine's rows before their groups
    /// are decided; what only the core saw (the conversation moved, the agent
    /// began) is kept on the run.
    pub(super) fn follow_todo_runs(&mut self, rows: &mut [SidebarAgentSnapshot]) {
        for row in &mut *rows {
            row.todo = None;
        }
        self.todo_runs.seen.clear();
        if self.todo_day.is_none() || self.todo_runs.followed.is_empty() {
            self.lay_todo_titles_again(BTreeMap::new());
            return;
        }
        let by_pane: HashMap<String, usize> = rows
            .iter()
            .enumerate()
            .map(|(index, row)| (row.pane_id.clone(), index))
            .collect();
        let mut moved = false;
        let mut titles: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        for id in self.todo_runs.followed.clone() {
            let Some(todo) = self.todo(&id) else { continue };
            let Some(run) = todo.run() else { continue };
            let device = self.todo_device(&id);
            let start = self.todo_runs.starting.iter().find(|start| start.id == id);
            let Some(place) = &run.place else {
                let starting =
                    start.is_some() || self.todo_runs.line.iter().any(|start| start.id == id);
                let now = TodoRunNow {
                    starting: starting && todo.open,
                    ..TodoRunNow::default()
                };
                self.todo_runs.seen.insert((device, id.key()), now);
                continue;
            };
            let found = by_pane
                .get(&place.pane_id)
                .copied()
                .filter(|&index| self.is_runs_agent(run, place, start.is_some(), &rows[index]))
                .or_else(|| {
                    // Its conversation goes on in another pane: reopened,
                    // resumed or moved there.
                    let session = place.session_id.as_deref()?;
                    rows.iter().position(|row| {
                        crate::address::pane_device(&row.pane_id).unwrap_or(self.node.as_str())
                            == device
                            && row.session_id.as_deref() == Some(session)
                            && same_kind(&run.agent, &row.agent_kind)
                    })
                });
            let Some(index) = found else {
                // Missing while its start is under way it is not listed yet;
                // afterwards it closed, its first dialog answered or not.
                let making = todo.open && start.is_some();
                let now = TodoRunNow {
                    starting: making,
                    ..TodoRunNow::default()
                };
                self.todo_runs.seen.insert((device, id.key()), now);
                continue;
            };
            let row = &mut rows[index];
            let asks = row.demand != "none" || row.declared_human_turn.is_some();
            // An agent that is up rests as one that never ran until it takes
            // its first words, and the engine holds its start open meanwhile.
            let begun = run.begun
                || crate::agent_state::is_running(row)
                || row
                    .turn
                    .ended
                    .is_some_and(|end| end != crate::model::TurnEnd::NeverRan);
            // Words given after it spoke started another turn, which takes
            // its word back.
            let said = run
                .said
                .as_ref()
                .filter(|said| !turned_after(row, said.at_unix_ms))
                .cloned();
            let starting = todo.open
                && !begun
                && !asks
                && run.failure.is_none()
                && row.start != AgentStart::Settled;
            // Past its end the agent is this to-do's until it is given other
            // work or asks something.
            let over = !todo.open
                && (asks
                    || todo
                        .closed_at_unix_ms
                        .is_none_or(|closed| turned_after(row, closed)));
            if !over {
                titles
                    .entry(device.clone())
                    .or_default()
                    .insert(row.pane_id.clone(), todo.title.clone());
            }
            let now = TodoRunNow {
                starting,
                pane_id: (!over).then(|| row.pane_id.clone()),
                asks,
                said: said.is_some(),
                put_away: row.resolved.is_some(),
                group: None,
            };
            if todo.open && !starting && row.resolved.is_none() {
                row.todo = Some(TodoHold { said });
            }
            let place = RunPlace {
                pane_id: row.pane_id.clone(),
                session_id: row.session_id.clone().or_else(|| place.session_id.clone()),
            };
            self.todo_runs.seen.insert((device, id.key()), now);
            if let Some(run) = self.todo_mut(&id).and_then(LocalIssue::run_mut)
                && (run.place.as_ref() != Some(&place) || run.begun != begun)
            {
                run.place = Some(place);
                run.begun = begun;
                if begun {
                    // It works whatever its start answered.
                    run.failure = None;
                }
                moved = true;
            }
        }
        self.lay_todo_titles_again(titles);
        if moved {
            self.persist_local_issues();
        }
    }

    /// Whether `row`, in the pane `run`'s agent was last seen in, is that
    /// agent: the same conversation, or the one Hide started or restarted
    /// there, which its launch record follows through `/clear`. While its
    /// start is under way, or nothing else names it, the first of its kind
    /// there is it; one started by hand where it ended is another.
    fn is_runs_agent(
        &self,
        run: &Run,
        place: &RunPlace,
        starting: bool,
        row: &SidebarAgentSnapshot,
    ) -> bool {
        if !same_kind(&run.agent, &row.agent_kind) {
            return false;
        }
        let launched = self
            .snapshot
            .ui_state
            .pane_launches
            .get(&row.pane_id)
            .is_some_and(|launch| {
                agent_choice::launch_describes(
                    launch,
                    &row.agent_kind,
                    row.started_name.as_deref(),
                    row.session_id.as_deref(),
                )
            });
        launched
            || match &place.session_id {
                Some(session) => row.session_id.as_ref() == Some(session),
                None => starting || run.begun || run.failure.is_some(),
            }
    }

    /// Stands the followed to-dos by the groups their agents' cards are in,
    /// once the lists were made; true when a card moved.
    pub(super) fn stand_followed_todos(&mut self) -> bool {
        let mut stood = self.todo_runs.seen.clone();
        if stood.values().any(|now| now.pane_id.is_some()) {
            let groups: HashMap<&str, crate::agent_state::tasks::TaskGroup> = self
                .snapshot
                .navigator
                .devices
                .iter()
                .flat_map(|device| &device.agent_scope.tasks.cards)
                .map(|card| (card.root.as_str(), card.group))
                .collect();
            for now in stood.values_mut() {
                now.group = now
                    .pane_id
                    .as_deref()
                    .and_then(|pane| groups.get(pane).copied());
            }
        }
        if stood == self.todo_runs.stood {
            return false;
        }
        self.todo_runs.stood = stood;
        self.stand_task_board();
        true
    }

    /// Ends each to-do whose run's pull request merged (`PR이 합쳐지면`); true
    /// when one did. The pull requests are those Hide reads already: the ones
    /// its agent's session holds, and the one of the folder made for this
    /// run, which outlives the agent. An earlier run's is never one of them.
    pub(super) fn end_merged_todos(&mut self, now_unix_ms: u64) -> bool {
        if self.todo_day.is_none() {
            return false;
        }
        let waits: Vec<TodoId> = self
            .todo_runs
            .followed
            .iter()
            .filter(|id| {
                self.todo(id)
                    .is_some_and(|todo| todo.open && todo.criterion == Some(Criterion::Merge))
            })
            .cloned()
            .collect();
        let mut ended = false;
        for id in waits {
            let Some((label, merged)) = self.merged_pulls(&id) else {
                continue;
            };
            if let Some(run) = self.todo_mut(&id).and_then(LocalIssue::run_mut) {
                run.merged = merged;
            }
            let ending = Ending {
                by: Ender::Merge,
                text: Some(label),
            };
            ended |= self.end_todo(&id, ending, now_unix_ms);
        }
        ended
    }

    /// How the newest merged pull request of `id`'s run is written and every
    /// merged one's address, once one it has not ended by merged and none is
    /// still open.
    fn merged_pulls(&self, id: &TodoId) -> Option<(String, Vec<String>)> {
        let run = self.todo(id)?.run()?;
        let device = self.todo_device(id);
        let seen = self.todo_runs.seen.get(&(device.clone(), id.key()));
        let row = seen
            .and_then(|now| now.pane_id.as_deref())
            .and_then(|pane| self.session_rows().find(|row| row.pane_id == pane));
        let held = row
            .and_then(|row| row.pulls.as_ref())
            .into_iter()
            .flat_map(|pulls| &pulls.pulls)
            .filter(|pull| !pull.stale)
            .map(|pull| {
                let label = match &pull.reference {
                    Some(reference) if !reference.label.is_empty() => reference.label.clone(),
                    _ => format!("#{}", pull.number),
                };
                (pull.url.clone(), pull.number, label, pull.state)
            });
        let project = || {
            self.catalog_workspaces()
                .filter(|workspace| workspace.device_id == device && workspace.path == id.path)
        };
        let folder = project()
            .flat_map(|workspace| &workspace.checkouts)
            .filter(|checkout| {
                !checkout.is_primary && run.folder.as_deref() == Some(checkout.path.as_str())
            })
            .filter_map(|checkout| checkout.pull_request.as_ref())
            .map(|pull| {
                let label = match &pull.reference {
                    Some(reference) if !reference.label.is_empty() => reference.label.clone(),
                    _ => format!("#{}", pull.number),
                };
                (pull.url.clone(), pull.number, label, pull.state())
            });
        // What had merged when the run began is never its end, in a folder or
        // on a branch name it took over too.
        let earlier: HashSet<&str> = project()
            .flat_map(|project| {
                let shown = project.checkouts.iter();
                let shown = shown.filter_map(|checkout| checkout.pull_request.as_ref());
                project.pull_requests.iter().chain(shown)
            })
            .filter(|pull| {
                pull.merged_at_unix_ms
                    .is_some_and(|at| at <= run.started_at_unix_ms)
            })
            .map(|pull| pull.url.as_str())
            .collect();
        let pulls: BTreeMap<String, (u32, String, PrState)> = held
            .chain(folder)
            .filter(|(url, ..)| !earlier.contains(url.as_str()))
            .map(|(url, number, label, state)| (url, (number, label, state)))
            .collect();
        if pulls
            .values()
            .any(|(.., state)| !matches!(state, PrState::Merged | PrState::Closed))
        {
            return None;
        }
        let merged: Vec<(&String, &(u32, String, PrState))> = pulls
            .iter()
            .filter(|(_, (.., state))| *state == PrState::Merged)
            .collect();
        let (_, (_, label, _)) = merged
            .iter()
            .filter(|(url, _)| !run.merged.contains(url))
            .max_by_key(|(_, (number, ..))| *number)?;
        Some((
            label.clone(),
            merged.iter().map(|(url, _)| (*url).clone()).collect(),
        ))
    }

    /// Ends an open to-do; true when it was open. The caller reads the rows
    /// again.
    pub(super) fn end_todo(&mut self, id: &TodoId, ending: Ending, now_unix_ms: u64) -> bool {
        let Ok(store) = self.local_issues.as_mut() else {
            return false;
        };
        let by = ending.by.clone();
        if !store.end(
            id.machine.as_deref(),
            &id.path,
            id.number,
            ending,
            now_unix_ms,
        ) {
            return false;
        }
        crate::diagnostic!(serde_json::json!({
            "component": "todos", "kind": "todo.ended", "todo": crate::local_issues::display_id(id.number), "by": serde_json::json!(by)["kind"],
        }));
        self.persist_local_issues();
        self.refresh_issue_rows(id.machine.as_deref());
        true
    }

    /// A press on a to-do that answers nothing of its own: what refuses it is
    /// the one reason the screen shows.
    pub(super) fn press_todo(
        &mut self,
        payload: TodoPayload,
        press: impl FnOnce(&mut Self, &TodoId) -> Result<(), String>,
    ) -> bool {
        let pressed = match self.todo_id(&payload.workspace_id, &payload.task_key) {
            Some(id) => press(self, &id),
            None => Err("local_issue.missing".into()),
        };
        if let Err(code) = pressed {
            self.set_error(code.clone(), format!("A to-do's press: {code}"), false);
        }
        true
    }

    /// The to-do an event names: its project has to be the one its key names.
    pub(super) fn todo_id(&self, workspace_id: &str, task_key: &str) -> Option<TodoId> {
        let (path, number) = crate::tasks::parse_local_key(task_key)?;
        let machine = self.local_issue_project(workspace_id, path).ok()?;
        let id = TodoId {
            machine,
            path: path.to_owned(),
            number,
        };
        self.todo(&id).is_some().then_some(id)
    }

    /// `todo_start`, answered in `issue_work.start`.
    pub(super) fn start_todo(&mut self, payload: TodoStartPayload) -> bool {
        let running = self.snapshot.issue_work.start.as_ref().is_some_and(|last| {
            last.request_id == payload.request_id && last.phase != RequestPhase::Failed
        });
        if running {
            return false;
        }
        let started = match self.todo_id(&payload.workspace_id, &payload.task_key) {
            None => Err("local_issue.missing".to_owned()),
            Some(id) => self.hand_todo_over(
                &id,
                HandOver {
                    request_id: payload.request_id.clone(),
                    kind: payload.agent_kind,
                    profile: None,
                    model: payload.model,
                    effort: payload.effort,
                    words: payload.words,
                    worktree: payload.worktree,
                },
            ),
        };
        // A start that failed on the spot answered the slot already.
        let answered = self
            .snapshot
            .issue_work
            .start
            .as_ref()
            .is_some_and(|last| last.request_id == payload.request_id && started.is_ok());
        if !answered {
            self.snapshot.issue_work.start = Some(TodoStartSnapshot {
                request_id: payload.request_id,
                task_key: payload.task_key,
                phase: if started.is_ok() {
                    RequestPhase::Working
                } else {
                    RequestPhase::Failed
                },
                failure: started.err().map(|code| CodedFailure::new(&code)),
            });
        }
        true
    }

    /// Hands `id` to an agent, at once or behind the starts pressed before it.
    /// `Err` names why, with nothing made; what fails after this is the run's
    /// (`settle_todo_start`, `start_next_todo`).
    pub(super) fn hand_todo_over(&mut self, id: &TodoId, hand: HandOver) -> Result<(), String> {
        let words = crate::local_issues::validated_words(&hand.words)
            .map_err(|error| CodedFailure::from(error).code)?;
        let hand = HandOver { words, ..hand };
        let spec = self.todo_to_start(id)?.spec();
        if self.todo_seen(id).at_work() {
            return Err("todo_at_work".into());
        }
        if !self.task_slot_taken() && self.todo_runs.line.is_empty() {
            return self.start_todo_now(id, hand);
        }
        if self.todo_runs.line.len() >= LINE_LIMIT {
            return Err("todo_line_full".into());
        }
        let pressed_at = unix_milliseconds();
        let run = Run {
            agent: hand.kind.clone(),
            model: hand.model.clone(),
            effort: hand.effort.clone(),
            words: hand.words.clone(),
            started_at_unix_ms: pressed_at,
            read: spec,
            ..Run::default()
        };
        if let Ok(store) = self.local_issues.as_mut() {
            store.begin_run(id.machine.as_deref(), &id.path, id.number, run);
        }
        self.todo_runs.line.push_back(TodoInLine {
            id: id.clone(),
            pressed_at,
            hand,
        });
        self.persist_local_issues();
        self.refresh_todos();
        Ok(())
    }

    /// Starts the first to-do in line once the task slot is free, as the
    /// archive's resumes do; true when it left the line. One that is refused
    /// then goes back to 할 일 with why, and the next one follows.
    pub(super) fn start_next_todo(&mut self) -> bool {
        if self.todo_runs.line.is_empty() || self.task_slot_taken() || self.pending_start_focus() {
            return false;
        }
        let Some(next) = self.todo_runs.line.pop_front() else {
            return false;
        };
        let (key, request_id) = (next.id.key(), next.hand.request_id.clone());
        // The start keeps a run of its own.
        let run = self.take_waiting_run(&next.id, next.pressed_at);
        if let Err(code) = self.start_todo_now(&next.id, next.hand) {
            if let (Some(run), Ok(store)) = (run, self.local_issues.as_mut()) {
                let failed = Run {
                    failure: Some(code.clone()),
                    ..run
                };
                let id = &next.id;
                store.begin_run(id.machine.as_deref(), &id.path, id.number, failed);
            }
            self.snapshot.issue_work.start = Some(TodoStartSnapshot {
                request_id,
                task_key: key,
                phase: RequestPhase::Failed,
                failure: Some(CodedFailure::new(&code)),
            });
            self.persist_local_issues();
            self.refresh_todos();
        }
        true
    }

    fn take_waiting_run(&mut self, id: &TodoId, pressed_at: u64) -> Option<Run> {
        let runs = &mut self.todo_mut(id)?.runs;
        let at = runs
            .iter()
            .position(|run| run.started_at_unix_ms == pressed_at)?;
        Some(runs.remove(at))
    }

    /// Takes out of the line each start whose to-do was taken back, ended or
    /// removed, or that the board was turned off under: nothing was made, so
    /// nothing of it stays.
    fn leave_todo_line(&mut self) {
        let waits = |runtime: &Self, start: &TodoInLine| {
            runtime.todo_day.is_some()
                && runtime.todo(&start.id).is_some_and(|todo| {
                    todo.open
                        && todo
                            .run()
                            .is_some_and(|run| run.started_at_unix_ms == start.pressed_at)
                })
        };
        let line = std::mem::take(&mut self.todo_runs.line);
        let (stand, left): (VecDeque<_>, VecDeque<_>) =
            line.into_iter().partition(|start| waits(self, start));
        self.todo_runs.line = stand;
        for start in left {
            self.take_waiting_run(&start.id, start.pressed_at);
            self.snapshot.issue_work.start = Some(TodoStartSnapshot {
                request_id: start.hand.request_id,
                task_key: start.id.key(),
                phase: RequestPhase::Ready,
                failure: None,
            });
        }
    }

    /// The to-do `id` if an agent can be started on it, else why not.
    fn todo_to_start(&self, id: &TodoId) -> Result<&LocalIssue, String> {
        if self.todo_day.is_none() {
            return Err(BOARD_OFF.to_owned());
        }
        let todo = self.todo(id).ok_or("local_issue.missing")?;
        if !todo.open {
            return Err("todo_ended".into());
        }
        if id.path == crate::local_issues::NO_PROJECT {
            return Err("todo_project_needed".into());
        }
        Ok(todo)
    }

    /// Starts `hand`'s agent on `id`: the spec and the words for this time as
    /// its first words, in a new folder of the to-do's own or in the
    /// project's.
    fn start_todo_now(&mut self, id: &TodoId, hand: HandOver) -> Result<(), String> {
        let todo = self.todo_to_start(id)?.clone();
        let words = hand.words;
        let device = self.todo_device(id);
        let project = self
            .catalog_workspaces()
            .find(|project| project.device_id == device && project.path == id.path)
            .ok_or("local_issue.project_unknown")?
            .clone();
        let key = id.key();
        let prompt = Some(crate::todos::brief(&todo, &words));
        // The folder a start that then failed made for it is used, not
        // another made beside it.
        let left = project.checkouts.iter().find(|checkout| {
            checkout.task_key.as_deref() == Some(key.as_str())
                && checkout.exists
                && todo.run().is_some_and(|run| run.failure.is_some())
                && !self.agent_in(checkout)
        });
        let folder = if hand.worktree && project.is_git {
            left.map(|checkout| checkout.path.clone())
        } else {
            let own = project
                .checkouts
                .iter()
                .find(|checkout| checkout.is_primary);
            Some(own.map_or_else(|| project.path.clone(), |checkout| checkout.path.clone()))
        };
        let before = self.snapshot.task_operation.as_ref().map(|task| task.id);
        let error = self.snapshot.status.last_error.take();
        let request_id = Some(hand.request_id.clone());
        match folder {
            Some(path) => self.agent_start_in_checkout(AgentStartInCheckoutPayload {
                confirm_only: false,
                target: None,
                checkout_path: Some(path),
                device_id: id.machine.clone(),
                provider: hand.kind,
                prompt,
                model: hand.model,
                effort: hand.effort,
                request_id,
                resume_session_id: None,
                resume_session_path: None,
                // The board stays in front of the operator.
                stay_behind: true,
                profile: hand.profile,
                task_key: Some(key),
            }),
            None => {
                let base = project.start_base.clone();
                self.create_project_worktree(CreateWorktreePayload {
                    request_id,
                    device_id: id.machine.clone(),
                    repository_root: project.path.clone(),
                    branch: folder_branch(&todo, &project.branches),
                    base_branch: base,
                    agent_kind: Some(hand.kind),
                    purpose: None,
                    task_key: Some(key),
                    prompt,
                    model: hand.model,
                    effort: hand.effort,
                    stay_behind: true,
                    profile: hand.profile,
                })
            }
        };
        let began = self.snapshot.task_operation.as_ref().map(|task| task.id) != before;
        let refused = std::mem::replace(&mut self.snapshot.status.last_error, error);
        if !began {
            return Err(refused.map_or_else(|| "todo_unavailable".to_owned(), |error| error.kind));
        }
        if let Some(run) = self.todo_mut(id).and_then(LocalIssue::run_mut) {
            run.words = words;
        }
        self.persist_local_issues();
        self.refresh_todos();
        Ok(())
    }

    fn agent_in(&self, checkout: &CheckoutSnapshot) -> bool {
        let panes: HashSet<&str> = checkout
            .tabs
            .iter()
            .flat_map(|tab| &tab.panes)
            .map(|pane| pane.id.as_str())
            .collect();
        self.session_rows()
            .any(|row| panes.contains(row.pane_id.as_str()))
    }

    /// The first words of an agent started on the to-do `task_key` names, in
    /// whichever start it is: with how the to-do ends while the board is on.
    pub(super) fn todo_prompt(
        &self,
        device: Option<&str>,
        task_key: Option<&str>,
        prompt: Option<String>,
    ) -> Option<String> {
        let todo = self
            .todo_day
            .and(task_key)
            .and_then(|key| self.todo_of(device, key))
            .and_then(|id| self.todo(&id));
        match todo {
            Some(todo) => prompt.map(|prompt| crate::todos::with_end(&prompt, todo)),
            None => prompt,
        }
    }

    fn todo_of(&self, device: Option<&str>, task_key: &str) -> Option<TodoId> {
        let (path, number) = crate::tasks::parse_local_key(task_key)?;
        Some(TodoId {
            machine: device
                .filter(|device| *device != self.node.as_str())
                .map(str::to_owned),
            path: path.to_owned(),
            number,
        })
    }

    /// Keeps the run of an agent the task `task` starts on the to-do
    /// `task_key` names, whichever surface started it, so the work is one
    /// card.
    pub(super) fn record_todo_run(
        &mut self,
        task: u64,
        device: Option<&str>,
        task_key: Option<&str>,
        agent: Option<&str>,
        launch: &hide_agent_adapter::LaunchChoice,
    ) {
        // Off in Labs an agent is told of no to-do and no run is kept of it.
        let Some(agent) = agent.filter(|_| self.todo_day.is_some()) else {
            return;
        };
        let Some(id) = task_key.and_then(|key| self.todo_of(device, key)) else {
            return;
        };
        let Some(read) = self
            .todo(&id)
            .filter(|todo| todo.open)
            .map(LocalIssue::spec)
        else {
            return;
        };
        let run = Run {
            agent: agent.to_owned(),
            model: launch.model.clone(),
            effort: launch.effort.clone(),
            started_at_unix_ms: unix_milliseconds(),
            read,
            ..Run::default()
        };
        if let Ok(store) = self.local_issues.as_mut() {
            store.begin_run(id.machine.as_deref(), &id.path, id.number, run);
        }
        self.todo_runs.starting.push(TodoStarting {
            id,
            task,
            answered: false,
        });
        self.persist_local_issues();
    }

    /// The agents of `machine`, or of this one, were read again: a start
    /// answered before is over, whether its agent is among them or not.
    pub(super) fn todo_agents_read(&mut self, machine: Option<&str>) {
        let under_way = self.todo_runs.starting.len();
        self.todo_runs
            .starting
            .retain(|start| !start.answered || start.id.machine.as_deref() != machine);
        if self.todo_runs.starting.len() != under_way {
            self.refresh_todos();
        }
    }

    /// Takes what the task a run waits on has come to: its pane, and then
    /// that its agent started or why it did not. The card stands by it at
    /// once, and the surface that sent the start reads its answer.
    pub(super) fn settle_todo_start(&mut self) -> bool {
        let Some(task) = self.snapshot.task_operation.clone() else {
            return false;
        };
        // One task runs at a time, so an older one that never answered is over.
        self.todo_runs
            .starting
            .retain(|start| start.answered || start.task == task.id);
        let Some(start) = self
            .todo_runs
            .starting
            .iter()
            .position(|start| start.task == task.id && !start.answered)
        else {
            return false;
        };
        let id = self.todo_runs.starting[start].id.clone();
        let agent = task.agent_phase.as_deref();
        let (place, failure, over) = match (task.phase.as_str(), agent) {
            // What a screen that made the folder alone says, in the to-do's words.
            ("failed", _) => {
                let folder = task.kind == "worktree_create"
                    && task
                        .failure
                        .as_deref()
                        .is_none_or(|code| code == "task_operation.failed");
                let code = folder.then(|| "todo_folder_failed".to_owned());
                (None, Some(code.or(task.failure)), true)
            }
            ("ready", Some("starting")) => (task.pane_id, None, false),
            ("ready", Some("started")) => (task.pane_id, None, true),
            // No agent runs there; whoever is started in that pane by hand
            // later is another.
            ("ready", Some("failed")) => (None, Some(task.agent_reason), true),
            // The engine did not say, so the pane is watched.
            ("ready", Some(_)) => (task.pane_id, Some(task.agent_reason), true),
            _ => return false,
        };
        let failure = failure.map(|code| code.unwrap_or_else(|| "task_operation.failed".into()));
        if let Some(run) = self.todo_mut(&id).and_then(LocalIssue::run_mut) {
            match place {
                Some(pane_id) if run.place.is_none() => {
                    run.place = Some(RunPlace {
                        pane_id,
                        session_id: None,
                    });
                }
                Some(_) => {}
                None => run.place = None,
            }
            run.failure.clone_from(&failure);
            if run.place.is_some() {
                run.folder = task.path;
            }
        }
        if failure.is_some() {
            self.todo_runs.starting.remove(start);
        } else if over {
            self.todo_runs.starting[start].answered = true;
        }
        if let Some(answer) = self
            .snapshot
            .issue_work
            .start
            .as_mut()
            .filter(|answer| Some(&answer.request_id) == task.request_id.as_ref())
        {
            answer.phase = match (&failure, over) {
                (Some(_), _) => RequestPhase::Failed,
                (None, true) => RequestPhase::Ready,
                (None, false) => RequestPhase::Working,
            };
            answer.failure = failure.as_deref().map(CodedFailure::new);
        } else if let (Some(code), Some(request_id)) = (&failure, task.request_id) {
            // Failed before the event that sent it was done with it.
            self.snapshot.issue_work.start = Some(TodoStartSnapshot {
                request_id,
                task_key: id.key(),
                phase: RequestPhase::Failed,
                failure: Some(CodedFailure::new(code)),
            });
        }
        self.persist_local_issues();
        self.refresh_todos();
        true
    }

    /// `todo_take_back` (`할 일로`): an open to-do leaves its agent, which
    /// goes on as an agent of its own.
    pub(super) fn take_todo_back(&mut self, id: &TodoId) -> Result<(), &'static str> {
        let now = self.todo_seen(id);
        if now.pane_id.is_none() && !now.starting {
            return Err("todo_no_agent");
        }
        let run = self
            .todo_mut(id)
            .and_then(LocalIssue::run_mut)
            .ok_or("todo_no_agent")?;
        run.off = true;
        // A start under way goes on as an agent of its own, which answers the
        // press no more.
        self.todo_runs.starting.retain(|start| start.id != *id);
        let key = id.key();
        if let Some(answer) = self.snapshot.issue_work.start.as_mut()
            && answer.task_key == key
        {
            answer.phase = RequestPhase::Ready;
        }
        self.persist_local_issues();
        self.refresh_todos();
        Ok(())
    }

    /// `todo_tell` (`지금 알리기`): the operator's letter tells the agent at once
    /// that the to-do changed, in the middle of its turn too. Told of one
    /// change once.
    pub(super) fn tell_todo(&mut self, id: &TodoId) -> Result<(), String> {
        let pane = self.todo_seen(id).pane_id.ok_or("todo_no_agent")?;
        let todo = self.todo(id).ok_or("local_issue.missing")?;
        let spec = todo.spec();
        let run = todo.run().ok_or("todo_no_agent")?;
        if run.read == spec {
            return Err("todo_no_change".into());
        }
        if run.told.as_ref().is_some_and(|told| told.spec == spec) {
            return Ok(());
        }
        // One letter, whichever of the two below carries it.
        let intent = format!("todo-{spec}-{}", unix_milliseconds());
        let letter = |force: bool| {
            let command = crate::delivery::Command::Send {
                target: pane.clone(),
                intent: intent.clone(),
                body: crate::todos::CHANGED.to_owned(),
                // A report asks for no answer and wakes a sleeping agent.
                kind: "report".into(),
                now: !force,
                force,
            };
            self.operator_prepare_waking(&pane, command)
                .map_err(|code| match code.as_str() {
                    "target_unavailable" => "todo_no_agent",
                    _ => "todo_unavailable",
                })
        };
        // Typed now, unless a person's words stand in its input or it
        // sleeps; then it takes the letter at its next tool call or rest.
        let typed = match self.delivery_engine(&self.todo_device(id)) {
            Some(engine) => Some(letter(true)?.forced_through(engine)),
            None => None,
        };
        let waits = letter(false)?;
        let context = self.worker_context.clone().ok_or("todo_unavailable")?;
        let (told, sent) = (id.clone(), spec.clone());
        std::thread::Builder::new()
            .name("hide-todo-tell".into())
            .spawn(move || {
                let kept = typed
                    .and_then(|letter| letter.run(TELL_CALL).ok())
                    .map_or_else(|| waits.run(TELL_CALL), Ok);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let mut guard = crate::recover::lock(&runtime);
                match kept {
                    Ok(letter) => guard.todo_told(&told, &sent, &letter),
                    Err(code) => guard.todo_untold(&told, &sent, &code),
                }
                drop(guard);
                context.notifier.notify();
            })
            .map_err(|_| "todo_unavailable")?;
        if let Some(run) = self.todo_mut(id).and_then(LocalIssue::run_mut) {
            run.told = Some(Told { spec, letter: None });
        }
        self.persist_local_issues();
        Ok(())
    }

    /// The letter of a `지금 알리기` is kept: its run holds it until the agent
    /// reads the change, and one that did already has it taken back here.
    fn todo_told(&mut self, id: &TodoId, spec: &str, letter: &serde_json::Value) {
        let Some(letter) = letter["id"].as_str() else {
            return;
        };
        let told = self
            .todo_mut(id)
            .and_then(LocalIssue::run_mut)
            .and_then(|run| run.told.as_mut())
            .filter(|told| told.spec == spec);
        match told {
            Some(told) => {
                told.letter = Some(letter.to_owned());
                self.persist_local_issues();
            }
            None => self.take_back_letter(letter.to_owned()),
        }
    }

    /// Takes back each letter that has nothing more to tell: its agent read
    /// the to-do before the letter reached it, or holds it no longer.
    fn take_back_told(&mut self) {
        let Ok(store) = self.local_issues.as_mut() else {
            return;
        };
        let projects = store
            .projects
            .values_mut()
            .chain(store.devices.values_mut().flat_map(BTreeMap::values_mut));
        let mut over = Vec::new();
        for todo in projects.flat_map(|project| &mut project.issues) {
            if todo.runs.last().is_none_or(|run| run.told.is_none()) {
                continue;
            }
            let holds = todo.open.then(|| todo.spec());
            if let Some(run) = todo.runs.last_mut()
                && (run.off || holds.is_none_or(|spec| run.read == spec))
            {
                over.extend(run.told.take().and_then(|told| told.letter));
            }
        }
        for letter in over {
            self.take_back_letter(letter);
        }
    }

    fn take_back_letter(&self, letter: String) {
        let waits = self.delivery_state().is_ok_and(|ledger| {
            let mut letters = ledger.letters.iter();
            letters
                .find(|kept| kept.id == letter)
                .is_none_or(|kept| kept.state == crate::delivery::ledger::State::Pending)
        });
        let Ok((client, authority, actor)) = self.operator_authority() else {
            return;
        };
        if !waits {
            return;
        }
        let back = crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            None,
            crate::delivery::Command::Cancel { id: letter },
        );
        // One that is taken meanwhile is read again and changes nothing.
        let spawned = std::thread::Builder::new()
            .name("hide-todo-tell".into())
            .spawn(move || back.run(TELL_CALL));
        if let Err(error) = spawned {
            crate::diagnostic!(serde_json::json!({
                "component": "todos", "kind": "todo.tell_not_taken_back", "code": error.to_string(),
            }));
        }
    }

    /// The letter of a `지금 알리기` was not kept, so the press is offered
    /// again with why.
    fn todo_untold(&mut self, id: &TodoId, spec: &str, code: &str) {
        crate::diagnostic!(serde_json::json!({
            "component": "todos", "kind": "todo.tell_failed", "todo": crate::local_issues::display_id(id.number), "code": code,
        }));
        if let Some(run) = self.todo_mut(id).and_then(LocalIssue::run_mut)
            && run.told.as_ref().is_some_and(|told| told.spec == spec)
        {
            run.told = None;
        }
        let todo = crate::local_issues::display_id(id.number);
        self.set_error("todo_unavailable", format!("{todo}: {code}"), true);
        self.persist_local_issues();
        self.refresh_todos();
    }

    /// Brings an ended to-do back to where it was: with its agent when that
    /// is still there, else in 할 일.
    pub(super) fn reopen_todo(&mut self, id: &TodoId, now_unix_ms: u64) -> bool {
        let pane = self.todo_seen(id).pane_id;
        let Ok(store) = self.local_issues.as_mut() else {
            return false;
        };
        if !store.set_open(
            id.machine.as_deref(),
            &id.path,
            id.number,
            true,
            now_unix_ms,
        ) {
            return false;
        }
        // Hide put its agent's row away by itself once the pull request
        // merged; the operator has the work open again.
        let resolved = &mut self.snapshot.ui_state.resolved_sessions;
        if let Some(pane) = &pane
            && resolved
                .get(pane)
                .is_some_and(|kept| kept.source == ResolveSource::Automatic)
        {
            resolved.remove(pane);
            self.persist_ui_state();
        }
        self.persist_local_issues();
        // Who brings it back has seen how it ended, so it comes back quiet.
        if let Some(pane) = &pane {
            self.read_finished_turn(pane);
        }
        self.refresh_issue_rows(id.machine.as_deref());
        true
    }

    /// Lays each to-do's title on the rows of the agent it was handed to, so
    /// the work has one name wherever it is listed; a name a person gave the
    /// session, in Hide or in the agent, stands before it.
    pub(super) fn lay_todo_titles(
        &self,
        device: &str,
        payload: &mut crate::sidebar::SessionSnapshotPayload,
    ) {
        let Some(titles) = self.todo_runs.titles.get(device) else {
            return;
        };
        for agent in &mut payload.agents {
            if agent.hide_name.is_some() {
                continue;
            }
            let Some(title) = agent
                .pane_id
                .as_deref()
                .or(agent.id.as_deref())
                .map(|pane| crate::address::named_pane_id(self.node.as_str(), device, pane))
                .and_then(|pane| titles.get(&pane))
            else {
                continue;
            };
            let manual = crate::session_names::agent_manual(
                agent.facts.as_ref(),
                agent.record.as_ref().map(|record| &record.metadata),
            );
            if manual.flatten().is_some() {
                continue;
            }
            agent.hide_name = Some(crate::session_names::HideName {
                name: title.clone(),
                over: crate::session_names::Settled::Unread,
            });
        }
    }

    /// Has each machine whose rows' to-dos or titles moved draw them again.
    fn lay_todo_titles_again(&mut self, titles: BTreeMap<String, BTreeMap<String, String>>) {
        if self.todo_runs.titles == titles {
            return;
        }
        let before = std::mem::replace(&mut self.todo_runs.titles, titles);
        let machines: Vec<String> = before
            .keys()
            .chain(self.todo_runs.titles.keys())
            .filter(|machine| before.get(*machine) != self.todo_runs.titles.get(*machine))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for machine in machines {
            self.read_machine_again(&machine);
        }
    }
}

/// Whether `row`'s agent began another turn after `at`. A core that starts
/// again gives the turn it finds a new number, and an agent that goes on by
/// itself starts the turn's clock again, so a turn is another only by both; a
/// device of an older build numbers none.
fn turned_after(row: &SidebarAgentSnapshot, at: u64) -> bool {
    let began = row.last_prompt_at_unix_ms;
    match row.turn.number {
        0 => began.is_some_and(|began| began > at),
        number => number > at && began.is_none_or(|began| began > at),
    }
}

/// Every to-do whose newest run is followed: handed over, and not taken back.
/// One that ended is followed too, since its agent's row is the same work
/// until it is given other work.
fn followed_runs(store: &crate::local_issues::LocalIssueStore) -> Vec<TodoId> {
    let own = std::iter::once((None, &store.projects));
    let devices = store.devices.iter().map(|(id, kept)| (Some(id), kept));
    own.chain(devices)
        .flat_map(|(machine, projects)| {
            projects.iter().flat_map(move |(path, project)| {
                project
                    .issues
                    .iter()
                    .filter(|todo| todo.run().is_some())
                    .map(move |todo| TodoId {
                        machine: machine.cloned(),
                        path: path.clone(),
                        number: todo.number,
                    })
            })
        })
        .collect()
}

fn same_kind(one: &str, other: &str) -> bool {
    hide_agent_adapter::canonical_kind(one) == hide_agent_adapter::canonical_kind(other)
}

/// The branch of a to-do's new folder, which names the to-do as the Start
/// dialog's does (`web/src/issueStart.ts`): its number and its title's ASCII
/// words, the number alone when it has none, as a Korean one; the next free
/// one when an earlier run's branch has it.
fn folder_branch(todo: &LocalIssue, branches: &[String]) -> String {
    let id = crate::local_issues::display_id(todo.number);
    let slug = crate::ai::branch_slug(&todo.title);
    let name = if slug.is_empty() {
        id
    } else {
        format!("{id}-{slug}")
    };
    let taken = |name: &str| {
        branches
            .iter()
            .any(|branch| branch.eq_ignore_ascii_case(name))
    };
    // A start that made no folder can have left its branch behind, which
    // `branches` names only once it is read again: its name is passed over.
    let left = todo
        .runs
        .iter()
        .rev()
        .take_while(|run| run.failure.is_some())
        .count();
    std::iter::once(name.clone())
        .chain((2..).map(|next| format!("{name}-{next}")))
        .filter(|name| !taken(name))
        .nth(left)
        .expect("a number past every branch is free")
}

#[cfg(test)]
mod tests {
    use super::{LocalIssue, day_start_in, folder_branch};

    /// A Korean title has no word a branch takes, so its number names it, and
    /// a second hand over of the same to-do takes the next free name.
    #[test]
    fn a_to_dos_folder_is_named_by_its_number_and_never_a_taken_name() {
        let named = |title: &str, branches: &[&str]| {
            let todo = LocalIssue {
                number: 7,
                title: title.into(),
                ..LocalIssue::default()
            };
            let branches: Vec<String> = branches.iter().map(|&name| name.to_owned()).collect();
            folder_branch(&todo, &branches)
        };
        assert_eq!(named("첫 화면 사진 바꾸기", &["main"]), "L-7");
        assert_eq!(named("Fix the login", &["main"]), "L-7-fix-the-login");
        assert_eq!(named("첫 화면", &["main", "l-7", "L-7-2"]), "L-7-3");
        // Git's list may not name yet what a failed start left.
        let failed = crate::local_issues::Run {
            failure: Some("task_operation.failed".into()),
            ..Default::default()
        };
        let todo = LocalIssue {
            number: 7,
            runs: vec![Default::default(), failed],
            ..LocalIssue::default()
        };
        assert_eq!(folder_branch(&todo, &["L-7".to_owned()]), "L-7-3");
    }

    /// The day is this machine's: two hours after Seoul's midnight it is
    /// still the day before in UTC, and the day a clock change shortens
    /// begins at its own midnight.
    #[test]
    fn the_day_begins_at_this_machines_midnight() {
        let zone = |name: &str| jiff::tz::TimeZone::get(name).unwrap();
        let at = |text: &str| {
            u64::try_from(text.parse::<jiff::Timestamp>().unwrap().as_millisecond()).unwrap()
        };
        let now = at("2027-01-01T17:00:00Z");
        assert_eq!(
            day_start_in(&zone("Asia/Seoul"), now),
            at("2027-01-01T15:00:00Z")
        );
        assert_eq!(
            day_start_in(&jiff::tz::TimeZone::UTC, now),
            at("2027-01-01T00:00:00Z")
        );
        assert_eq!(
            day_start_in(&zone("America/New_York"), at("2027-03-14T20:00:00Z")),
            at("2027-03-14T05:00:00Z")
        );
    }
}
