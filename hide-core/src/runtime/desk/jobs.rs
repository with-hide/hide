//! The sessions Desk starts (PRD Desk 1차 B16-B24, B36-B39): each is a
//! handoff spawn whose origin is `hide:desk`, so the delivery ledger is
//! their record; the core keeps beside it only Desk's queue and what the
//! ledger does not hold (`crate::desk::JobMark`). This machine starts one
//! session at a time: a spawn that meets another start waits in the queue
//! and starts, as `hide:desk`, once that start ends. No count of sessions
//! holds one back (mission-135).

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use super::super::Runtime;
use crate::coordination::{Command as AgentCommand, SPAWN_BUSY, SpawnMode};
use crate::delivery::{Actor, Command, HIDE_DESK_ROLE, HIDE_THREAD_ROLE};
use crate::desk::{MAX_QUEUE, QueuedJob, QueuedState};
use crate::model::{DeskJobActivity, DeskJobState, SidebarAgentSnapshot};

impl Runtime {
    /// Takes a spawn of Desk's into its queue when the queue is starting
    /// one or others wait before it, and answers with its place; any other command
    /// runs as it is. A spawn under a parent runs through the same places:
    /// the parent is the thread that asks, which is the seat the ledger,
    /// the letters and the asks of its sessions read (D-33), and another
    /// agent's id is refused by the ledger as it is for any caller.
    /// A spawn with words for the agent's own CLI is refused
    /// `desk_spawn_args`: they can lift the agent's permissions, and Codex's
    /// rules free a `hide agent spawn` by its start without seeing them.
    /// `thread` is the thread in the caller's seat, read once for the
    /// command (`Runtime::desk_caller_thread`).
    pub(in crate::runtime) fn desk_spawn_admission(
        &mut self,
        actor: &Actor,
        thread: Option<u64>,
        command: &Command,
    ) -> Result<Option<Value>, String> {
        if !actor.desk_owned() {
            return Ok(None);
        }
        let Command::Agents {
            command: spawn @ AgentCommand::Spawn { intent, args, .. },
        } = command
        else {
            return Ok(None);
        };
        if !args.is_empty() {
            return Err("desk_spawn_args".into());
        }
        if self.desk_intent_taken(thread, intent) {
            return Err("desk_intent_taken".into());
        }
        if let Some(position) = self.desk_queue_position(intent) {
            return Ok(Some(queued_answer(intent, position)));
        }
        // A spawn the ledger holds answers as the ledger says.
        if self.desk_spawned(intent) {
            return Ok(None);
        }
        let waiting = self.desk_waiting();
        // While the queue starts one, a spawn of Desk's lines up behind it
        // rather than meet it at this machine's start line.
        if waiting == 0 && !self.desk_queue_starting() {
            self.desk_thread_admitted(thread, intent);
            return Ok(None);
        }
        if !self.desk_queue_room() {
            return Err("desk_queue_full".into());
        }
        self.desk.stored.queue.push(QueuedJob {
            intent: intent.clone(),
            command: spawn.clone(),
            queued_at_ms: crate::links::now_ms(),
            state: QueuedState::Waiting,
            code: None,
        });
        self.desk_thread_admitted(thread, intent);
        self.desk_line(
            thread,
            crate::model::DeskItem::Job {
                id: 0,
                job_id: intent.clone(),
            },
        );
        // Its card is drawn with the answer, not at the next refresh.
        self.compose_desk_jobs();
        Ok(Some(queued_answer(intent, waiting + 1)))
    }

    /// Whether `intent` names a session of Hide Bot's that is not the
    /// calling thread's: an intent names one session across Hide Bot's
    /// threads, since its queue, its cards and their marks are keyed by it
    /// alone, while the ledger keys a spawn by its parent too. Another
    /// thread's (queued, started or ended), or one the ledger holds under
    /// no thread (Hide Bot's shared identity before threads, a thread that
    /// left), is refused before any place in the queue or session is
    /// answered; the thread that holds it asks again as before.
    fn desk_intent_taken(&self, thread: Option<u64>, intent: &str) -> bool {
        match self.desk_intent_thread(intent) {
            Some(holder) => Some(holder) != thread,
            // Held under no thread: a spawn of Hide Bot's shared identity or
            // of a thread that left, in the ledger or still in the queue
            // from before threads were parents, whose answer and start are
            // never a thread's (review round 2, S5).
            None => {
                thread.is_some()
                    && (self.desk_spawned(intent)
                        || self.desk.stored.queue.iter().any(|job| {
                            job.intent == intent
                                && matches!(job.state, QueuedState::Waiting | QueuedState::Starting)
                        }))
            }
        }
    }

    /// A spawn admitted fresh belongs to the calling thread from its first
    /// answer, queued or not, on this machine or a device (D-27, D-28); one
    /// refused is no thread's, and an intent a thread already holds stays
    /// that thread's (review round 2, S3).
    fn desk_thread_admitted(&mut self, thread: Option<u64>, intent: &str) {
        if let Some(thread) = thread
            && self.desk_intent_thread(intent).is_none()
        {
            self.desk_thread_spawned(thread, intent);
        }
    }

    /// What follows a spawn Desk's queue took: its card and line were made
    /// under the lock, so the screen is told once the lock is let go.
    pub(in crate::runtime) fn desk_queued_after(&self) -> Option<crate::delivery::worker::After> {
        let notifier = self.desk.handle.as_ref()?.notifier.clone();
        Some(Box::new(move |_: &mut Result<Value, String>| {
            notifier.notify()
        }))
    }

    /// Its place in the queue, from 1, while it waits.
    pub(super) fn desk_queue_position(&self, intent: &str) -> Option<usize> {
        self.desk
            .stored
            .queue
            .iter()
            .filter(|job| job.state == QueuedState::Waiting)
            .position(|job| job.intent == intent)
            .map(|index| index + 1)
    }

    /// Makes room in the queue for one more job, its oldest cancelled or
    /// failed one going first; whether there is any. A failed start that
    /// goes is still the ledger's (`desk_card`).
    fn desk_queue_room(&mut self) -> bool {
        let queue = &mut self.desk.stored.queue;
        if queue.len() >= MAX_QUEUE
            && let Some(ended) = queue
                .iter()
                .position(|job| matches!(job.state, QueuedState::Cancelled | QueuedState::Failed))
        {
            queue.remove(ended);
        }
        queue.len() < MAX_QUEUE
    }

    fn desk_waiting(&self) -> usize {
        self.desk
            .stored
            .queue
            .iter()
            .filter(|job| job.state == QueuedState::Waiting)
            .count()
    }

    /// Whether the queue is starting one of its spawns now: it starts one at
    /// a time, since this machine starts one session at a time.
    fn desk_queue_starting(&self) -> bool {
        self.desk
            .stored
            .queue
            .iter()
            .any(|job| job.state == QueuedState::Starting)
    }

    /// Whether the ledger holds a spawn of Desk's with this intent.
    fn desk_spawned(&self, intent: &str) -> bool {
        self.desk_spawns()
            .iter()
            .any(|spawn| spawn.intent == intent)
    }

    /// Desk's spawns in the ledger, oldest first.
    pub(super) fn desk_spawns(&self) -> Vec<crate::coordination::SpawnRecord> {
        let Ok(ledger) = self.delivery_state() else {
            return Vec::new();
        };
        // Hide Bot's registrations: its shared identity, whose spawns are
        // from before threads were parents, and each thread's.
        // Before thread registrations the shared identity started jobs
        // without a parent. A thread's own jobs are delegations only.
        let owners: HashMap<_, _> = ledger
            .agents
            .iter()
            .filter(|agent| agent.actor.desk_owned())
            .map(|agent| (agent.id.as_str(), agent.actor.desk_thread_number()))
            .collect();
        ledger
            .spawns
            .iter()
            .filter(|spawn| {
                owners
                    .get(spawn.parent.as_str())
                    .is_some_and(|thread| thread.is_none() || spawn.mode == SpawnMode::Delegation)
            })
            .cloned()
            .collect()
    }

    /// What follows a command of Desk's once it answered: the line in
    /// Desk's conversation for a session it started, or for work it handed
    /// to a session that already runs (B16).
    pub(in crate::runtime) fn desk_after(
        &self,
        actor: &Actor,
        thread: Option<u64>,
        command: &Command,
        target: Option<&crate::runtime::delivery::Observation>,
    ) -> Option<crate::delivery::worker::After> {
        if !actor.desk_owned() {
            return None;
        }
        // The line goes to the thread that asked, read before the command
        // runs, never at its answer.
        let handle = self.desk.handle.clone()?;
        let line = match command {
            Command::Agents {
                command: spawn @ AgentCommand::Spawn { .. },
            } => {
                let spawn = spawn.clone();
                return Some(Box::new(move |result: &mut Result<Value, String>| {
                    handle.apply(|runtime| runtime.desk_spawn_answered(spawn, thread, result));
                }));
            }
            Command::Send {
                target: key,
                body,
                kind,
                ..
            } => {
                let observed = target?;
                let agent_id = self
                    .delivery_state()
                    .ok()
                    .and_then(|ledger| {
                        ledger
                            .agents
                            .iter()
                            .find(|agent| agent.actor.same_identity(&observed.actor))
                            .map(|agent| agent.id.clone())
                    })
                    .unwrap_or_else(|| key.clone());
                crate::model::DeskItem::Handed {
                    thread: observed.actor.desk_thread_number(),
                    id: 0,
                    agent_id,
                    pane_id: observed.actor.pane_id.clone(),
                    name: observed.actor.name.clone(),
                    project: self.desk_pane_project(&observed.actor.pane_id),
                    letter_kind: kind.clone(),
                    line: crate::desk::thread_store::first_line(body),
                    body: crate::desk::cut_text(body, crate::desk::MAX_LETTER_BYTES),
                    letter_id: None,
                    read: false,
                    agent_kind: Some(observed.actor.kind.clone()),
                    mark: None,
                }
            }
            _ => return None,
        };
        Some(Box::new(move |result: &mut Result<Value, String>| {
            let Ok(answer) = result else {
                return;
            };
            let mut line = line;
            if let crate::model::DeskItem::Handed { letter_id, .. } = &mut line {
                *letter_id = answer.get("id").and_then(Value::as_str).map(str::to_owned);
            }
            handle.apply(move |runtime| runtime.desk_line(thread, line));
        }))
    }

    /// Desk's own spawn answered: its card line, or a failed card that
    /// `다시 시도` puts back in the queue (B22, B23). One refused only
    /// because another start held this machine's start line started
    /// nothing, so it waits first in the queue rather than fail, and its
    /// asker reads that it waits, as a spawn the queue admitted reads.
    fn desk_spawn_answered(
        &mut self,
        spawn: AgentCommand,
        asked: Option<u64>,
        result: &mut Result<Value, String>,
    ) -> bool {
        let AgentCommand::Spawn { intent, .. } = &spawn else {
            return false;
        };
        let intent = intent.clone();
        self.desk
            .stored
            .queue
            .retain(|job| job.intent != intent || job.state == QueuedState::Waiting);
        let mut queued = false;
        if let Err(code) = &*result {
            let code = code.clone();
            let busy = code == SPAWN_BUSY;
            if self.desk_queue_room() {
                let queue = &mut self.desk.stored.queue;
                let job = QueuedJob {
                    intent: intent.clone(),
                    command: spawn,
                    queued_at_ms: crate::links::now_ms(),
                    state: if busy {
                        QueuedState::Waiting
                    } else {
                        QueuedState::Failed
                    },
                    code: (!busy).then(|| code.clone()),
                };
                if busy {
                    // Asked before every spawn queued since, so first.
                    queue.insert(0, job);
                    queued = true;
                } else {
                    queue.push(job);
                }
            }
            // A busy spawn the full queue could not take is logged failed,
            // as it is: nothing will start it.
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": if queued { "desk.spawn_queued_busy" } else { "desk.spawn_failed" },
                "intent": intent,
                "code": code,
            }));
            if queued {
                *result = Ok(queued_answer(&intent, 1));
            }
        }
        // Admission put it on its thread's line; a spawn that skipped it
        // belongs to the thread that asked, read before the command ran,
        // never at its answer (review m6).
        let thread = self.desk_intent_thread(&intent).or_else(|| {
            let thread = asked?;
            self.desk_thread_spawned(thread, &intent);
            Some(thread)
        });
        self.desk_line(
            thread,
            crate::model::DeskItem::Job {
                id: 0,
                job_id: intent,
            },
        );
        if queued {
            self.desk_start_queued();
        }
        self.save_desk();
        self.compose_desk_jobs();
        true
    }

    /// The label of the project whose checkout holds `pane`.
    fn desk_pane_project(&self, pane: &str) -> Option<String> {
        self.snapshot
            .navigator
            .workspaces
            .iter()
            .find(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .flat_map(|checkout| &checkout.tabs)
                    .any(|tab| tab.panes.iter().any(|held| held.id == pane))
            })
            .filter(|workspace| !workspace.unlisted)
            .map(|workspace| workspace.label.clone())
    }

    /// The bot whose room thread `thread` is in (PRD Hide Bot 2 D-06), none
    /// for a thread no line holds any more or one whose bot is being
    /// deleted, so what it started is in no room's 개요 (B21, B50, B51).
    pub(in crate::runtime) fn desk_thread_bot(&self, thread: u64) -> Option<String> {
        let line = self.desk.threads.line(thread)?;
        let bot = line.bot.as_deref();
        (!self.desk.bots.leaving(bot)).then(|| self.desk.bots.owner(bot).to_owned())
    }

    /// The thread whose line holds the session `intent` (D-28).
    pub(in crate::runtime) fn desk_intent_thread(&self, intent: &str) -> Option<u64> {
        self.desk
            .threads
            .lines()
            .rev()
            .find(|line| line.spawned.iter().any(|spawned| spawned.intent == intent))
            .map(|line| line.number)
    }

    /// Thread `thread` started the session `intent`: its line keeps it,
    /// within its cap, the sessions still waiting or holding a place kept
    /// first.
    pub(super) fn desk_thread_spawned(&mut self, thread: u64, intent: &str) {
        let full = self.desk.threads.line(thread).is_some_and(|line| {
            line.spawned.len() >= crate::desk::thread_store::MAX_SPAWNED
                && !line.spawned.iter().any(|spawned| spawned.intent == intent)
        });
        // Which of its sessions still wait or hold a place, read by intent
        // however old, never from the section's newest cards (review round
        // 2, S3).
        let holding: HashSet<String> = match self.desk.threads.line(thread).filter(|_| full) {
            Some(line) => {
                let index = self.desk_card_index();
                self.desk_thread_cards(&index, &line.spawned)
                    .into_iter()
                    .filter(|(_, found)| found.card.has_work())
                    .map(|(intent, _)| intent)
                    .collect()
            }
            None => HashSet::new(),
        };
        let Some(line) = self.desk.threads.line_mut(thread) else {
            return;
        };
        let before = line.spawned.len();
        line.add_spawned(intent, crate::links::now_ms(), |intent| {
            holding.contains(intent)
        });
        if line.spawned.len() != before || full {
            self.desk.threads.line_changed(thread);
        }
    }

    /// Adds a job or handed line to thread `thread`'s conversation, once
    /// per job.
    fn desk_line(&mut self, thread: Option<u64>, line: crate::model::DeskItem) -> bool {
        use crate::model::DeskItem;
        let Some(thread) = thread else {
            return false;
        };
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return false;
        };
        if let DeskItem::Job { job_id, .. } = &line {
            let known =
                body.conversation.items.iter().any(
                    |item| matches!(item, DeskItem::Job { job_id: known, .. } if known == job_id),
                );
            if known {
                return false;
            }
        }
        let mut line = line;
        let id = body.conversation.next_id();
        match &mut line {
            DeskItem::Job { id: slot, .. } | DeskItem::Handed { id: slot, .. } => *slot = id,
            _ => return false,
        }
        body.conversation.push(line);
        self.desk_mark_item(thread, id);
        self.desk.threads.changed(thread);
        self.compose_desk();
        true
    }

    /// `취소` on a waiting card: it stays as cancelled and the ones behind
    /// it move up (B21).
    pub(super) fn desk_job_cancel(&mut self, intent: &str) -> bool {
        let Some(job) = self
            .desk
            .stored
            .queue
            .iter_mut()
            .find(|job| job.intent == intent && job.state == QueuedState::Waiting)
        else {
            return false;
        };
        job.state = QueuedState::Cancelled;
        true
    }

    /// `다시 맡기기` on a cancelled card, or `다시 시도` on a failed one: it
    /// waits again at the back of the queue (B21, B22). A failed start the
    /// queue holds no more is asked again from its ledger record.
    pub(super) fn desk_job_requeue(&mut self, intent: &str) -> bool {
        let queue = &mut self.desk.stored.queue;
        let command = match queue.iter().position(|job| job.intent == intent) {
            Some(at)
                if matches!(
                    queue[at].state,
                    QueuedState::Waiting | QueuedState::Starting
                ) =>
            {
                return false;
            }
            Some(at) => queue.remove(at).command,
            None => {
                let Some(start) = self
                    .desk_spawns()
                    .into_iter()
                    .find(|spawn| spawn.intent == intent && !spawn.completed)
                else {
                    return false;
                };
                if !self.desk_queue_room() {
                    return super::refused("desk_queue_full");
                }
                start.command()
            }
        };
        self.desk.stored.queue.push(QueuedJob {
            intent: intent.to_owned(),
            command,
            queued_at_ms: crate::links::now_ms(),
            state: QueuedState::Waiting,
            code: None,
        });
        true
    }

    /// Starts the first waiting spawn, on a thread of its own, as
    /// `hide:desk`, while the queue is starting none: its answer comes back
    /// to the queue and starts the next, one start after another, so its
    /// starts never meet each other at this machine's start line.
    pub(super) fn desk_start_queued(&mut self) -> bool {
        // Switched off, the queue keeps its spawns and starts none (D-76);
        // turning Desk on again starts them in order.
        if !self.desk.stored.settings.enabled || self.desk_queue_starting() {
            return false;
        }
        let Some(index) = self
            .desk
            .stored
            .queue
            .iter()
            .position(|job| job.state == QueuedState::Waiting)
        else {
            return false;
        };
        let job = &self.desk.stored.queue[index];
        let (intent, command) = (job.intent.clone(), job.command.clone());
        match self.desk_launch(intent, command) {
            Launch::Started => {
                self.desk.stored.queue[index].state = QueuedState::Starting;
                self.save_desk();
            }
            Launch::Unavailable => return false,
            // Nothing answers a start that never ran, so the next in line is
            // asked here; each pass takes one off the line.
            Launch::Failed(code) => {
                self.desk_queued_failed(index, code);
                self.save_desk();
                self.desk_start_queued();
            }
        }
        true
    }

    /// The queue's job at `index` failed to start with `code`: its card says
    /// so with `다시 시도` (B22).
    fn desk_queued_failed(&mut self, index: usize, code: String) {
        let job = &mut self.desk.stored.queue[index];
        crate::diagnostic!(json!({
            "component": "desk",
            "kind": "desk.queued_start_failed",
            "intent": job.intent,
            "code": code,
        }));
        job.state = QueuedState::Failed;
        job.code = Some(code);
    }

    /// `command` as `actor`'s start runs now. The mission it is for is the
    /// core's to name, and one read back from Desk's file or made from the
    /// ledger's record names none: it is asked again as a spawn asked now is
    /// (`Runtime::prepare_delivery`), so a mission's worker starts as one,
    /// under its cap and on its branch, or is refused as one.
    fn desk_admitted(
        &self,
        actor: &Actor,
        mut command: AgentCommand,
    ) -> Result<AgentCommand, String> {
        if let AgentCommand::Spawn {
            mission: mission @ None,
            machine,
            intent,
            brief,
            repo,
            ..
        } = &mut command
        {
            let (machine, repo) = (machine.as_deref(), repo.as_deref());
            let bot_folder = self.desk_worker_folder(actor, machine, repo)?;
            *mission = self
                .mission_spawn_admission_in(actor, machine, intent, brief.is_some(), repo)?
                .map(|mut admission| {
                    admission.bot_folder = bot_folder;
                    Box::new(admission)
                });
        }
        Ok(command)
    }

    /// Runs a queued start on a thread of its own, which reports to the
    /// queue under the lock this caller holds, so the job is marked before
    /// its answer can land.
    fn desk_launch(&mut self, intent: String, command: AgentCommand) -> Launch {
        // A queued start runs as the thread that asked for it, so a spawn
        // under `here` has that thread for its parent as it would have had
        // from its seat; one from before threads were parents has none left
        // to name and starts as `hide:desk`.
        let role = self.desk_start_role(&intent);
        let Some(handle) = self.desk.handle.clone() else {
            // A test with no handle runs no start: it reads which job the
            // queue started and answers it with `desk_queued_started`.
            #[cfg(test)]
            return match self.desk_admitted(&Actor::hide(&role, self.node.as_str()), command) {
                Ok(_) => {
                    self.desk.launched.push(intent);
                    Launch::Started
                }
                Err(code) => Launch::Failed(code),
            };
            #[cfg(not(test))]
            return Launch::Unavailable;
        };
        let Ok((client, authority, actor)) = self.hide_delivery(&role) else {
            return Launch::Unavailable;
        };
        let command = match self.desk_admitted(&actor, command) {
            Ok(command) => command,
            Err(code) => return Launch::Failed(code),
        };
        let spawned = std::thread::Builder::new()
            .name("hide-core-desk-start".into())
            .spawn(move || {
                let result = crate::coordination::run(client, authority, actor, command);
                let started = after_start(result, crate::coordination::wait_for_spawn_line);
                handle.apply(|runtime| runtime.desk_queued_answered(&intent, started));
            });
        match spawned {
            Ok(_) => Launch::Started,
            Err(_) => Launch::Failed("spawn_unavailable".into()),
        }
    }

    /// The role a queued start of `intent` runs as: its thread's, or Hide
    /// Bot's shared one for a spawn no thread holds.
    fn desk_start_role(&self, intent: &str) -> String {
        match self.desk_intent_thread(intent) {
            Some(thread) => format!("{HIDE_THREAD_ROLE}:{thread}"),
            None => HIDE_DESK_ROLE.to_owned(),
        }
    }

    /// A queued start's thread answered.
    fn desk_queued_answered(&mut self, intent: &str, started: Started) -> bool {
        match started {
            Started::LineFreed => self.desk_queued_busy(intent),
            Started::Answered(result) => self.desk_queued_started(intent, result),
        }
    }

    /// A queued start met another start at this machine's start line and
    /// started nothing; that start has let the line go. It waits again in
    /// its own place, first in line, and the queue asks it again.
    fn desk_queued_busy(&mut self, intent: &str) -> bool {
        let Some(job) = self
            .desk
            .stored
            .queue
            .iter_mut()
            .find(|job| job.intent == intent && job.state == QueuedState::Starting)
        else {
            return false;
        };
        job.state = QueuedState::Waiting;
        self.desk_start_queued();
        self.save_desk();
        self.compose_desk_jobs();
        true
    }

    /// A queued spawn's start answered: the ledger holds it now, or it
    /// failed and its card says so with `다시 시도` (B22).
    fn desk_queued_started(&mut self, intent: &str, result: Result<Value, String>) -> bool {
        let queue = &mut self.desk.stored.queue;
        let Some(index) = queue
            .iter()
            .position(|job| job.intent == intent && job.state == QueuedState::Starting)
        else {
            return false;
        };
        match result {
            Ok(_) => {
                queue.remove(index);
            }
            Err(code) => self.desk_queued_failed(index, code),
        }
        self.save_desk();
        self.desk_start_queued();
        self.compose_desk_jobs();
        true
    }
}

/// Whether a queued start went to its thread.
enum Launch {
    Started,
    /// Nothing can run it now (no handle or no delivery yet); it stays
    /// waiting.
    Unavailable,
    /// It never ran, for this reason.
    Failed(String),
}

/// What a queued start's thread hands back to the queue.
#[derive(Debug, PartialEq)]
enum Started {
    /// Another start held this machine's start line, nothing was started,
    /// and that start has since let the line go: it is asked again.
    LineFreed,
    Answered(Result<Value, String>),
}

/// What a queued start's answer is for the queue: a busy line is waited
/// out with `wait` (off the runtime's lock), never the job's failure.
fn after_start(result: Result<Value, String>, wait: impl FnOnce()) -> Started {
    match result {
        Err(code) if code == SPAWN_BUSY => {
            wait();
            Started::LineFreed
        }
        answer => Started::Answered(answer),
    }
}

/// A watch Desk asked for one of its sessions: whether an ask runs now,
/// and how many were refused.
#[derive(Debug, Default)]
pub(super) struct WatchAsk {
    pub asking: bool,
    pub refused: u8,
}

/// Refused watch asks after which Desk stops asking for that session.
const MAX_WATCH_REFUSALS: u8 = 3;

/// The newest conversation lines whose session chips follow the rows.
pub(super) const FOLLOWED_CHIPS: usize = 64;
/// The lineage roots the `@` menu lists, and the rows it lists with their
/// descendants (D-84).
const MENTION_PARENTS: usize = 50;
const MENTION_SESSIONS: usize = 200;

/// The pane a row was spawned from, when the `@` menu lists it too.
fn mention_parent<'a>(row: &'a SidebarAgentSnapshot, listed: &HashSet<&str>) -> Option<&'a str> {
    row.lineage_parent_pane_id
        .as_deref()
        .filter(|parent| listed.contains(parent))
}

fn has_chips(item: &crate::model::DeskItem) -> bool {
    match item {
        crate::model::DeskItem::Handed { .. } => true,
        crate::model::DeskItem::Reply { mentions, .. } => !mentions.is_empty(),
        _ => false,
    }
}

fn queued_answer(intent: &str, position: usize) -> Value {
    json!({
        "queued": true,
        "intent": intent,
        "position": position,
        "next_action": "Hide Bot starts it on its own when one of its places frees; tell the operator it waits",
    })
}

/// What a thread of Desk's needs to apply its answer to the runtime.
#[derive(Clone)]
pub(in crate::runtime) struct DeskHandle {
    pub runtime: std::sync::Weak<std::sync::Mutex<Runtime>>,
    pub notifier: crate::handle::ChangeNotifier,
}

impl DeskHandle {
    pub(in crate::runtime) fn apply(&self, apply: impl FnOnce(&mut Runtime) -> bool) {
        let Some(runtime) = self.runtime.upgrade() else {
            return;
        };
        let changed = match runtime.lock() {
            Ok(mut guard) => apply(&mut guard),
            Err(poisoned) => apply(&mut poisoned.into_inner()),
        };
        drop(runtime);
        if changed {
            self.notifier.notify();
        }
    }

    /// [`Self::apply`], with what `change` answers; none once the runtime
    /// is gone.
    pub(in crate::runtime) fn change<T>(
        &self,
        change: impl FnOnce(&mut Runtime) -> (T, bool),
    ) -> Option<T> {
        let runtime = self.runtime.upgrade()?;
        let (answer, changed) = match runtime.lock() {
            Ok(mut guard) => change(&mut guard),
            Err(poisoned) => change(&mut poisoned.into_inner()),
        };
        drop(runtime);
        if changed {
            self.notifier.notify();
        }
        Some(answer)
    }

    /// What `read` reads of the runtime now; none once it is gone.
    pub(in crate::runtime) fn read<T>(&self, read: impl FnOnce(&Runtime) -> T) -> Option<T> {
        let runtime = self.runtime.upgrade()?;
        let answer = match runtime.lock() {
            Ok(guard) => read(&guard),
            Err(poisoned) => read(&poisoned.into_inner()),
        };
        Some(answer)
    }
}

/// Cards the `desk_jobs` section lists, newest first; older ones stay in
/// the ledger and the sidebar.
pub(crate) const MAX_CARDS: usize = 64;

/// The places the cards' jobs hold.
/// The panes an item's chips name: a letter's, a reply's sessions, the
/// operator's `@session` mentions.
pub(super) fn item_panes(item: &crate::model::DeskItem) -> Vec<&str> {
    use crate::model::DeskItem;
    match item {
        DeskItem::Handed { pane_id, .. } => vec![pane_id.as_str()],
        DeskItem::Reply { mentions, .. } => {
            mentions.iter().map(|chip| chip.pane_id.as_str()).collect()
        }
        DeskItem::User { mentions, .. } => mentions
            .iter()
            .filter(|mention| mention.kind == crate::model::DeskMentionKind::Session)
            .map(|mention| mention.id.as_str())
            .collect(),
        _ => Vec::new(),
    }
}

/// What every card reads, gathered once per build of the cards rather than
/// once per card.
pub(super) struct CardIndex<'a> {
    /// Registration ids the session archive holds.
    archived: HashSet<&'a str>,
    pub(super) rows: HashMap<&'a str, &'a SidebarAgentSnapshot>,
    /// Devices whose link is connected.
    connected: HashSet<&'a str>,
    plans: HashMap<&'a str, &'a crate::plans::PlanView>,
    /// The missions each pane conducts.
    missions: HashMap<&'a str, Vec<&'a crate::runtime::missions::MissionView>>,
    /// Every open View that is a 결과물 (B30), with the checkout whose list holds it.
    pub(super) displays: Vec<(
        super::super::workspace_view::WorkspaceKey,
        &'a crate::view_layout::Display,
    )>,
    /// The thread whose line holds each session a thread started (D-28),
    /// read once a pass rather than once a card.
    pub(super) threads: HashMap<&'a str, u64>,
}

impl Runtime {
    pub(super) fn desk_card_index(&self) -> CardIndex<'_> {
        let mut missions: HashMap<&str, Vec<_>> = HashMap::new();
        for mission in &self.snapshot.missions.items {
            missions
                .entry(mission.conductor.pane_id.as_str())
                .or_default()
                .push(mission);
        }
        CardIndex {
            archived: self
                .snapshot
                .ui_state
                .session_archive
                .records
                .values()
                .flat_map(|record| &record.members)
                .filter_map(|member| member.registration.as_ref())
                .map(|registration| registration.id.as_str())
                .collect(),
            rows: self
                .agent_rows()
                .map(|row| (row.pane_id.as_str(), row))
                .collect(),
            connected: self
                .snapshot
                .status
                .remote
                .iter()
                .filter(|remote| remote.state == "connected")
                .map(|remote| remote.target_id.as_str())
                .collect(),
            plans: self
                .snapshot
                .plans
                .items
                .iter()
                .map(|plan| (plan.pane_id.as_str(), plan))
                .collect(),
            missions,
            displays: self
                .every_view()
                .filter(|(_, display)| super::super::view_sessions::is_output(display))
                .collect(),
            // The newest line holding an intent names it, as
            // [`Self::desk_intent_thread`] reads it.
            threads: self
                .desk
                .threads
                .lines()
                .flat_map(|line| {
                    line.spawned
                        .iter()
                        .map(move |spawned| (spawned.intent.as_str(), line.number))
                })
                .collect(),
        }
    }

    /// Desk's jobs as the `desk_jobs` section lists them.
    pub(super) fn desk_jobs(&self) -> Vec<crate::model::DeskJobSnapshot> {
        let mut cards = self.desk_cards(&self.desk_card_index());
        cards.truncate(MAX_CARDS);
        cards
    }

    /// Desk's jobs as cards, newest first: the queue's, then the newest
    /// [`MAX_CARDS`] of the ledger's, before the section's cap.
    pub(super) fn desk_cards(&self, index: &CardIndex<'_>) -> Vec<crate::model::DeskJobSnapshot> {
        self.desk_cards_of(index, None)
    }

    /// The cards of the jobs `wanted` names, however old, in one pass over
    /// the queue and the ledger's spawns; with none, the section's cards.
    /// A thread reads its sessions here by intent (D-28), never through the
    /// section's [`MAX_CARDS`].
    pub(super) fn desk_cards_of(
        &self,
        index: &CardIndex<'_>,
        wanted: Option<&HashSet<&str>>,
    ) -> Vec<crate::model::DeskJobSnapshot> {
        self.desk_cards_read(index, wanted)
            .into_iter()
            .map(|(card, _)| card)
            .collect()
    }

    /// [`Self::desk_cards_of`], each card with the sidebar row it read, if
    /// it read one.
    pub(super) fn desk_cards_read<'a>(
        &'a self,
        index: &CardIndex<'a>,
        wanted: Option<&HashSet<&str>>,
    ) -> Vec<(
        crate::model::DeskJobSnapshot,
        Option<&'a SidebarAgentSnapshot>,
    )> {
        let named = |intent: &str| wanted.is_none_or(|wanted| wanted.contains(intent));
        let mut cards = Vec::new();
        let ledger = self.delivery_state().ok();
        let spawns = self.desk_spawns();
        // A start the ledger holds is told by its record, one that failed
        // too, whatever the queue still keeps of it; only while the queue has
        // it waiting, starting or cancelled is its card the queue's.
        let told_by_ledger = |spawn: &crate::coordination::SpawnRecord| {
            spawn.completed
                || !self
                    .desk
                    .stored
                    .queue
                    .iter()
                    .any(|job| job.intent == spawn.intent && job.state != QueuedState::Failed)
        };
        for spawn in spawns
            .iter()
            .rev()
            .filter(|spawn| told_by_ledger(spawn))
            .take(if wanted.is_some() {
                usize::MAX
            } else {
                MAX_CARDS
            })
            .filter(|spawn| named(&spawn.intent))
        {
            // The agent at the job's work now: the one it started, or the
            // agent that took its pane over (`coordination::succeed`).
            let registration = ledger.as_ref().and_then(|ledger| {
                let child = spawn.child.as_ref()?;
                crate::coordination::at_work(ledger, child)
                    .or_else(|| ledger.agents.iter().find(|agent| &agent.id == child))
                    .cloned()
            });
            cards.push(self.desk_card(spawn, registration.as_ref(), index));
        }
        let mut position = 0;
        for job in &self.desk.stored.queue {
            if spawns
                .iter()
                .any(|spawn| spawn.intent == job.intent && told_by_ledger(spawn))
            {
                continue;
            }
            if job.state == QueuedState::Waiting {
                position += 1;
            }
            if !named(&job.intent) {
                continue;
            }
            let AgentCommand::Spawn {
                name,
                kind,
                repo: Some(repo),
                branch: Some(branch),
                path,
                machine,
                ..
            } = &job.command
            else {
                continue;
            };
            let mut card = self.desk_blank_card(
                &job.intent,
                name,
                kind,
                repo,
                branch,
                path.as_deref(),
                machine.as_deref(),
                job.queued_at_ms,
                index,
            );
            card.state = match job.state {
                QueuedState::Waiting => DeskJobState::Queued,
                QueuedState::Starting => DeskJobState::Starting,
                QueuedState::Cancelled => DeskJobState::Cancelled,
                QueuedState::Failed => DeskJobState::Failed,
            };
            if card.state == DeskJobState::Failed {
                self.desk_card_failed(&mut card);
            }
            card.queue_position = (card.state == DeskJobState::Queued).then_some(position);
            cards.insert(0, (card, None));
        }
        cards
    }

    #[allow(clippy::too_many_arguments)]
    fn desk_blank_card(
        &self,
        intent: &str,
        name: &str,
        kind: &str,
        repo: &str,
        branch: &str,
        path: Option<&str>,
        machine: Option<&str>,
        at: u64,
        index: &CardIndex<'_>,
    ) -> crate::model::DeskJobSnapshot {
        use crate::model::{DeskJobLocation, DeskJobLocationKind, DeskJobProject, DeskJobSnapshot};
        let device = machine.unwrap_or(self.node.as_str());
        let thread = index.threads.get(intent).copied();
        let bot = thread.and_then(|thread| self.desk_thread_bot(thread));
        let project = if device == self.node.as_str() && self.desk_folder_holds(repo) {
            DeskJobProject {
                workspace_id: None,
                label: self.desk_folder_label(bot.as_deref()),
            }
        } else {
            self.catalog_workspaces()
                .find(|workspace| {
                    workspace.device_id == device
                        && workspace.checkouts.iter().any(|checkout| {
                            checkout.path == repo || Some(checkout.path.as_str()) == path
                        })
                })
                .map(|workspace| DeskJobProject {
                    workspace_id: Some(workspace.id.clone()),
                    label: workspace.label.clone(),
                })
                .unwrap_or_else(|| DeskJobProject {
                    workspace_id: None,
                    label: repo.rsplit('/').next().unwrap_or(repo).to_owned(),
                })
        };
        let worktree = path.is_some_and(|path| path != repo);
        let mark = self.desk_mark(intent);
        DeskJobSnapshot {
            id: intent.to_owned(),
            thread,
            bot,
            agent_id: None,
            pane_id: None,
            title: name.to_owned(),
            agent_kind: kind.to_owned(),
            project,
            location: DeskJobLocation {
                kind: if worktree {
                    DeskJobLocationKind::Worktree
                } else {
                    DeskJobLocationKind::Checkout
                },
                label: branch.to_owned(),
            },
            state: DeskJobState::Starting,
            activity: None,
            queue_position: None,
            now: None,
            plan: None,
            question: None,
            subject: None,
            summary: None,
            pull_requests: Vec::new(),
            outputs: Vec::new(),
            outputs_more: false,
            joined: mark.is_some_and(|mark| mark.joined),
            reason: None,
            failure: None,
            ask: None,
            mark: None,
            mark_read: false,
            machine: machine.map(str::to_owned),
            disconnected: false,
            changed_at_unix_ms: mark.map_or(at, |mark| mark.changed_at_ms.max(at)),
            read: mark.is_some_and(|mark| mark.read),
            mission: None,
            workers: Vec::new(),
            no_retry: false,
        }
    }

    pub(super) fn desk_mark(&self, intent: &str) -> Option<&crate::desk::JobMark> {
        self.desk
            .stored
            .marks
            .iter()
            .find(|mark| mark.intent == intent)
    }

    /// One ledger spawn's card, from its row as the sidebar shows it.
    fn desk_card<'a>(
        &self,
        spawn: &crate::coordination::SpawnRecord,
        registration: Option<&crate::coordination::AgentRecord>,
        index: &CardIndex<'a>,
    ) -> (
        crate::model::DeskJobSnapshot,
        Option<&'a SidebarAgentSnapshot>,
    ) {
        let mut card = self.desk_blank_card(
            &spawn.intent,
            &spawn.name,
            &spawn.kind,
            &spawn.repo,
            &spawn.branch,
            spawn.path.as_deref(),
            spawn.machine.as_deref(),
            spawn.reserved_at_unix_ms,
            index,
        );
        card.agent_id = spawn.child.clone();
        card.pane_id = self.desk_spawn_pane(spawn);
        let mark = self.desk_mark(&spawn.intent);
        let pane = registration
            .map(|registration| registration.actor.pane_id.clone())
            .or_else(|| self.desk_owed_pane(spawn));
        let row = pane
            .as_deref()
            .and_then(|pane| index.rows.get(pane).copied())
            .filter(|row| {
                registration.is_none_or(|registration| {
                    row.lineage_session.is_none()
                        || row.lineage_session == registration.actor.session
                })
            });
        card.disconnected = spawn
            .machine
            .as_deref()
            .is_some_and(|machine| !index.connected.contains(machine));
        let archived = spawn
            .child
            .as_deref()
            .is_some_and(|child| index.archived.contains(child));
        card.activity = row.map(DeskJobActivity::of);
        card.state = if !spawn.completed {
            // A start is a fact of the run carrying it (ADR 0032): with none
            // it failed, or its hided ended under it. The agent it left in
            // its pane may work or ask all the same, which the card follows.
            if crate::coordination::running().as_deref() == Some(spawn.id.as_str()) {
                DeskJobState::Starting
            } else if matches!(
                card.activity,
                Some(DeskJobActivity::Working | DeskJobActivity::Asking)
            ) {
                DeskJobState::Open
            } else {
                DeskJobState::Failed
            }
        } else if archived {
            DeskJobState::Archived
        } else if mark.is_some_and(|mark| mark.closed) {
            DeskJobState::Closed
        } else if mark.is_some_and(|mark| mark.moved_out) {
            DeskJobState::MovedOut
        } else if row.is_none() && !card.disconnected {
            if registration.is_none_or(|registration| registration.ended) {
                // Its session started and ended, most often by its parent's
                // `hide agent end` once its work was done: an end, not a
                // failure. A program that ended mid-turn is told by the
                // thread's session end line.
                DeskJobState::Ended
            } else {
                // Its agent registered and its row is not read yet: still
                // starting for Desk, which says nothing of what it does.
                DeskJobState::Starting
            }
        } else {
            // A device that is not connected keeps the job open with no
            // row to say what its agent does.
            DeskJobState::Open
        };
        if card.state == DeskJobState::Failed {
            // It has no session: only the pane its agent still rests in.
            card.pane_id.clone_from(&pane);
            card.disconnected = false;
            card.no_retry = !self.desk_start_goes_on(spawn);
            self.desk_card_failed(&mut card);
        } else if let Some(row) = row {
            self.desk_card_from_row(&mut card, row, index);
        }
        if let Some(pane) = &pane {
            desk_card_from_pane(&mut card, pane, index);
        }
        (card, row)
    }

    /// The pane `spawn` made, as rows, tabs and missions name it: the ledger
    /// keeps the id its machine gives it.
    fn desk_spawn_pane(&self, spawn: &crate::coordination::SpawnRecord) -> Option<String> {
        let node = self.node.as_str();
        let machine = spawn.machine.as_deref().unwrap_or(node);
        let pane = spawn.pane.as_deref()?;
        Some(crate::address::named_pane_id(node, machine, pane))
    }

    /// The pane an unfinished start left its agent in, while the ledger owes
    /// that agent its registration (`identity_wait`); past that the pane's id
    /// can name another agent's.
    fn desk_owed_pane(&self, spawn: &crate::coordination::SpawnRecord) -> Option<String> {
        let ledger = self.delivery_state().ok()?;
        self.desk_spawn_pane(spawn).filter(|pane| {
            crate::coordination::identity_wait::owes(&ledger, &spawn.id)
                && !self.desk_pane_closed(pane)
        })
    }

    /// Whether the failed start `spawn` can go on when it is asked again: one
    /// whose place is not whole yet makes it, and one placed goes on only in
    /// the pane it recorded, on the terminal it opened there; with that pane
    /// gone every ask answers `pane_closed` (`coordination::executor`).
    fn desk_start_goes_on(&self, spawn: &crate::coordination::SpawnRecord) -> bool {
        !spawn.placed()
            || self
                .desk_spawn_pane(spawn)
                .and_then(|pane| self.listed_pane(&pane))
                .is_some_and(|pane| {
                    spawn.terminal.is_none()
                        || pane.terminal_id.is_none()
                        || spawn.terminal == pane.terminal_id
                })
    }

    /// Why the start of a failed card failed, from the code it answered,
    /// which the queue keeps with the job; none once the job left it, or
    /// when hided ended under the start.
    fn desk_card_failed(&self, card: &mut crate::model::DeskJobSnapshot) {
        use crate::model::{DeskJobFailure, DeskJobReason};
        card.failure = self
            .desk
            .stored
            .queue
            .iter()
            .find(|job| job.intent == card.id)
            .and_then(|job| job.code.as_deref())
            .map(DeskJobFailure::of);
        card.reason = Some(match card.failure {
            Some(DeskJobFailure::DeviceUnavailable) => DeskJobReason::DeviceDisconnected,
            _ => DeskJobReason::SpawnFailed,
        });
    }

    /// What a card reads from its session's sidebar row: its name, its mark,
    /// its ask, its line, its pull requests and its 결과물 (B24), the facts
    /// the row itself shows. Its name is the row's, never the spawn's
    /// `--name`, so a card and a chip call a session what the sidebar does.
    fn desk_card_from_row(
        &self,
        card: &mut crate::model::DeskJobSnapshot,
        row: &SidebarAgentSnapshot,
        index: &CardIndex<'_>,
    ) {
        card.title.clone_from(&row.identity_label);
        card.mark = Some(row.mark);
        card.mark_read = row.state.mark_tone.read;
        card.read = !row.unread;
        let ask = row_ask_kind(row);
        card.ask = (card.activity == Some(DeskJobActivity::Asking)).then_some(ask);
        card.now = row.detail.clone();
        // What stopped it on a screen only a person ends is said by its
        // subject, never by the label's line about the turn before.
        card.subject = row
            .ask_subject
            .clone()
            .filter(|subject| matches!(subject, crate::model::AskSubject::Screen { .. }))
            .filter(|_| card.activity == Some(DeskJobActivity::Asking));
        card.question = (card.activity == Some(DeskJobActivity::Asking) && card.subject.is_none())
            .then(|| {
                row.state
                    .ask
                    .as_ref()
                    .and_then(|ask| ask.what.clone())
                    .or_else(|| row.expected_reply.clone())
            })
            .flatten();
        card.summary = (card.activity == Some(DeskJobActivity::Done))
            .then(|| {
                row.request
                    .as_ref()
                    .and_then(|request| request.line.clone())
            })
            .flatten();
        let pulls = row
            .pulls
            .as_ref()
            .map(|pulls| pulls.pulls.as_slice())
            .unwrap_or_default();
        card.pull_requests = pulls
            .iter()
            .map(|pull| crate::model::DeskPullRequest {
                number: pull.number,
                state: pull.state,
            })
            .collect();
        let scope = self.session_scope_of_pane(&row.pane_id);
        let opened: Vec<_> = index
            .displays
            .iter()
            .filter(|(_, display)| {
                scope.as_ref().is_some_and(|scope| {
                    display
                        .openers
                        .iter()
                        .any(|opener| opener.of_session(scope))
                })
            })
            .collect();
        let (opened, more) = newest_outputs(opened, |(_, display)| display.opened_stamp);
        card.outputs_more = more;
        card.outputs = opened
            .into_iter()
            .map(|(key, display)| view_output(key, display))
            .chain(pulls.iter().map(|pull| crate::model::DeskJobOutput {
                id: pull.url.clone(),
                kind: crate::model::DeskOutputKind::Pr,
                label: format!("#{} {}", pull.number, pull.title),
                thumb: None,
                seen: true,
                pr_state: Some(pull.state),
                device_id: None,
                checkout: None,
                path: None,
                url: Some(pull.url.clone()),
            }))
            .collect();
    }

    /// The sessions the followed conversation names (a reply's chips, a
    /// letter's line, the operator's `@` chips), the one whose thread the
    /// lane holds and 한눈에's, that no card of `shown` is, each a card of its own read
    /// from its sidebar row (D-86, D-87), so a chip's hover card and the
    /// thread any press opens read the same facts as Desk's own. A session
    /// the sidebar no longer lists has none: its chip is dimmed. The
    /// sidebar's rows bound them.
    fn desk_named(
        &self,
        shown: &[&crate::model::DeskJobSnapshot],
        index: &CardIndex<'_>,
        moved: &[(String, String)],
    ) -> Vec<crate::model::DeskJobSnapshot> {
        let carded: HashSet<&str> = shown
            .iter()
            .filter_map(|card| card.pane_id.as_deref())
            .collect();
        // A gone pane whose session runs in another pane is that pane's card.
        let moved: HashMap<&str, &str> = moved
            .iter()
            .map(|(pane, live)| (pane.as_str(), live.as_str()))
            .collect();
        let mut seen: HashSet<&str> = HashSet::new();
        let mut named = Vec::new();
        for item in self.desk_newest_items().take(FOLLOWED_CHIPS) {
            let panes = item_panes(item);
            for pane in panes {
                let pane = moved.get(pane).copied().unwrap_or(pane);
                if carded.contains(pane) || !seen.insert(pane) {
                    continue;
                }
                if let Some(row) = index.rows.get(pane) {
                    named.push(self.desk_row_card(row, index));
                }
            }
        }
        // The session whose thread the lane holds, wherever it was pressed
        // (a thread's own parts included), so its head reads its row (D-87).
        let open = self
            .snapshot
            .session_thread
            .as_deref()
            .filter(|thread| thread.state != crate::model::ThreadState::Closed)
            .and_then(|thread| thread.pane_id.as_deref());
        if let Some(pane) = open
            && !carded.contains(pane)
            && seen.insert(pane)
            && let Some(row) = index.rows.get(pane)
        {
            named.push(self.desk_row_card(row, index));
        }
        // 한눈에's sessions that no card above is, so each of its rows reads
        // the session's card as a chip does.
        for kept in self.desk.stored.glance.iter().rev() {
            let pane = kept.pane_id.as_str();
            if carded.contains(pane) || !seen.insert(pane) {
                continue;
            }
            if let Some(row) = index.rows.get(pane) {
                named.push(self.desk_row_card(row, index));
            }
        }
        // The open conversation needs the original thread and its bot together,
        // even when a recent mention contributed its named card first.
        if let Some(pane) = open
            && let Some(card) = named
                .iter_mut()
                .find(|card| card.pane_id.as_deref() == Some(pane))
            && card.thread.is_none()
            && let Some(row) = index.rows.get(pane)
            && let Some(thread) = self.desk_thread_starting(row)
            && let Some(bot) = self.desk_thread_bot(thread)
        {
            card.thread = Some(thread);
            card.bot = Some(bot);
        }
        named
    }

    /// A card of a session Desk did not start, from its sidebar row: its
    /// project and checkout are where its pane is, its id its pane's.
    pub(super) fn desk_row_card(
        &self,
        row: &SidebarAgentSnapshot,
        index: &CardIndex<'_>,
    ) -> crate::model::DeskJobSnapshot {
        use crate::model::{DeskJobLocation, DeskJobLocationKind, DeskJobProject};
        let machine = crate::address::pane_device(&row.pane_id);
        let device = machine.unwrap_or(self.node.as_str());
        let place = self
            .catalog_workspaces()
            .filter(|workspace| workspace.device_id == device)
            .find_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .find(|checkout| {
                        checkout.tabs.iter().any(|tab| {
                            tab.panes.iter().any(|pane| {
                                crate::address::same_pane(
                                    self.node.as_str(),
                                    device,
                                    &pane.id,
                                    &row.pane_id,
                                )
                            })
                        })
                    })
                    .map(|checkout| (workspace, checkout))
            });
        let mut card = self.desk_blank_card(
            &format!("pane:{}", row.pane_id),
            &row.identity_label,
            &row.agent_kind,
            place.map_or("", |(_, checkout)| checkout.path.as_str()),
            "",
            None,
            machine,
            row.changed_at_unix_ms.unwrap_or_default(),
            index,
        );
        card.project = place.map_or_else(
            || DeskJobProject {
                workspace_id: None,
                label: row.workspace_label.clone(),
            },
            |(workspace, _)| DeskJobProject {
                workspace_id: (!workspace.unlisted).then(|| workspace.id.clone()),
                label: workspace.label.clone(),
            },
        );
        card.location = DeskJobLocation {
            kind: if place.is_some_and(|(_, checkout)| checkout.is_worktree) {
                DeskJobLocationKind::Worktree
            } else {
                DeskJobLocationKind::Checkout
            },
            label: place
                .and_then(|(_, checkout)| checkout.branch.clone())
                .or_else(|| row.checkout_label.clone())
                .unwrap_or_default(),
        };
        card.pane_id = Some(row.pane_id.clone());
        card.disconnected = machine.is_some_and(|machine| !index.connected.contains(machine));
        card.state = DeskJobState::Open;
        card.activity = Some(DeskJobActivity::of(row));
        self.desk_card_from_row(&mut card, row, index);
        desk_card_from_pane(&mut card, &row.pane_id, index);
        card
    }
}

/// What a card reads by its pane: its plan and the missions it conducts.
fn desk_card_from_pane(
    card: &mut crate::model::DeskJobSnapshot,
    pane: &str,
    index: &CardIndex<'_>,
) {
    use crate::model::DeskJobPlan;
    card.plan = index.plans.get(pane).map(|plan| DeskJobPlan {
        done: plan.progress.done as usize,
        total: plan.progress.total as usize,
    });
    let missions = index.missions.get(pane);
    card.mission = missions
        .and_then(|missions| missions.first())
        .map(|mission| desk_job_mission(mission));
    card.workers = missions
        .into_iter()
        .flatten()
        .flat_map(|mission| &mission.nodes)
        .filter_map(|node| node.pane_id.clone())
        .collect();
}

/// The mission a job conducts, as its card's `미션 k/n` chip (B34).
pub(crate) fn desk_job_mission(
    mission: &crate::runtime::missions::MissionView,
) -> crate::model::DeskJobMission {
    use crate::missions::{AttentionTo, MissionStatus, NodeStatus};
    use crate::model::DeskMissionTurn;
    let counted = mission
        .nodes
        .iter()
        .filter(|node| node.status != NodeStatus::Dropped);
    let open = matches!(
        mission.status,
        MissionStatus::Planning | MissionStatus::Running | MissionStatus::MergeWait
    );
    // The operator's turn while the mission is open, as the sidebar's chip
    // reads it: its decision, else a node raised to the operator.
    let raised = mission.nodes.iter().any(|node| {
        node.status != NodeStatus::Dropped
            && node
                .attention
                .as_ref()
                .is_some_and(|attention| attention.to == AttentionTo::Operator)
    });
    let turn = match (open, mission.decision.is_some(), raised) {
        (false, _, _) => None,
        (true, true, _) => Some(DeskMissionTurn::Decision),
        (true, false, true) => Some(DeskMissionTurn::Attention),
        (true, false, false) => None,
    };
    crate::model::DeskJobMission {
        id: mission.id.clone(),
        title: mission.title.clone(),
        status: mission.status,
        done: counted
            .clone()
            .filter(|node| node.status == NodeStatus::Done)
            .count(),
        total: counted.count(),
        turn,
        delay: mission.delay.clone().filter(|_| open),
        delay_until_unix_ms: mission.delay_until_unix_ms.filter(|_| open),
    }
}

impl Runtime {
    /// The `@` menu: the sessions in the sidebar's order, each with the
    /// parent it folds under and the project and branch of its second line
    /// (D-84), then the projects (B18). The first `MENTION_PARENTS` lineage
    /// roots are listed with their descendants, `MENTION_SESSIONS` rows at
    /// most; a row whose parent fell past the cap goes with it.
    pub(super) fn desk_mentions(&self) -> crate::model::DeskMentionsSnapshot {
        use crate::model::{DeskMentionProject, DeskMentionSession};
        let rows: Vec<_> = self.agent_rows().collect();
        let listed: HashSet<&str> = rows.iter().map(|row| row.pane_id.as_str()).collect();
        let roots: HashSet<&str> = rows
            .iter()
            .filter(|row| mention_parent(row, &listed).is_none())
            .take(MENTION_PARENTS)
            .map(|row| row.pane_id.as_str())
            .collect();
        let mut kept: Vec<&SidebarAgentSnapshot> = rows
            .iter()
            .copied()
            .filter(|row| {
                let root = row
                    .lineage_path_pane_ids
                    .first()
                    .map_or(row.pane_id.as_str(), String::as_str);
                roots.contains(root)
            })
            .take(MENTION_SESSIONS)
            .collect();
        loop {
            let ids: HashSet<&str> = kept.iter().map(|row| row.pane_id.as_str()).collect();
            let before = kept.len();
            kept.retain(|row| {
                mention_parent(row, &listed).is_none_or(|parent| ids.contains(parent))
            });
            if kept.len() == before {
                break;
            }
        }
        let places: HashMap<_, _> = self
            .catalog_workspaces()
            .flat_map(|workspace| {
                workspace.checkouts.iter().flat_map(move |checkout| {
                    checkout
                        .tabs
                        .iter()
                        .flat_map(|tab| &tab.panes)
                        .map(move |pane| {
                            (
                                pane.id.as_str(),
                                (workspace.unlisted, checkout.branch.as_deref()),
                            )
                        })
                })
            })
            .collect();
        let sessions = kept
            .into_iter()
            .map(|row| DeskMentionSession {
                id: row.pane_id.clone(),
                name: row.identity_label.clone(),
                agent_kind: row.agent_kind.clone(),
                mark: row.mark,
                detail: row.detail.clone(),
                parent: mention_parent(row, &listed).map(str::to_owned),
                project: if places
                    .get(row.pane_id.as_str())
                    .is_some_and(|(hidden, _)| *hidden)
                {
                    String::new()
                } else {
                    row.workspace_label.clone()
                },
                branch: places
                    .get(row.pane_id.as_str())
                    .and_then(|(_, branch)| branch.map(str::to_owned)),
                last_prompt_at_unix_ms: row.last_prompt_at_unix_ms,
            })
            .collect();
        let with_rows: HashSet<&str> = self.agent_rows().map(|row| row.pane_id.as_str()).collect();
        let projects = self
            .catalog_workspaces()
            .filter(|workspace| !workspace.unlisted)
            // A project is named by a path, as `@project(<path> <name>)`
            // promises Desk's agent, which hands it to `--repo`: its primary
            // checkout's, or the project's own for a folder with none.
            .map(|workspace| DeskMentionProject {
                id: workspace
                    .checkouts
                    .iter()
                    .find(|checkout| checkout.is_primary)
                    .map_or(&workspace.path, |checkout| &checkout.path)
                    .clone(),
                name: workspace.label.clone(),
                sessions: workspace
                    .checkouts
                    .iter()
                    .flat_map(|checkout| &checkout.tabs)
                    .flat_map(|tab| &tab.panes)
                    .filter(|pane| with_rows.contains(pane.id.as_str()))
                    .map(|pane| pane.id.clone())
                    .collect(),
            })
            .collect();
        crate::model::DeskMentionsSnapshot {
            sessions,
            projects,
            threads: self.desk_mention_threads(),
        }
    }

    /// The operator read a job's card or thread. A job with a row is read
    /// as the sidebar reads it, so the two never disagree; one without a row
    /// keeps its read on its mark.
    pub(super) fn desk_job_read(&mut self, intent: &str) -> bool {
        let pane = self
            .desk_jobs()
            .into_iter()
            .find(|job| job.id == intent)
            .and_then(|job| job.pane_id);
        if let Some(agent) = pane.and_then(|pane| self.agent_row(&pane).cloned()) {
            let mut records = std::mem::take(&mut self.snapshot.ui_state.pane_read_records);
            let change =
                crate::agent_state::read_now(&agent, &mut records, &self.local_read_connection);
            self.snapshot.ui_state.pane_read_records = records;
            let Some(change) = change else {
                return false;
            };
            self.record_read_record_changes(&[change]);
            self.refresh_pane_read_state();
            return true;
        }
        let mark = self.desk_mark_mut(intent);
        if mark.read {
            return false;
        }
        mark.read = true;
        true
    }

    pub(super) fn desk_mark_mut(&mut self, intent: &str) -> &mut crate::desk::JobMark {
        let marks = &mut self.desk.stored.marks;
        if let Some(index) = marks.iter().position(|mark| mark.intent == intent) {
            return &mut marks[index];
        }
        if marks.len() >= crate::desk::MAX_MARKS {
            marks.remove(0);
        }
        marks.push(crate::desk::JobMark {
            intent: intent.to_owned(),
            changed_at_ms: crate::links::now_ms(),
            ..Default::default()
        });
        marks.last_mut().expect("just pushed")
    }
}

/// Outputs one card lists; a session that opened more shows its newest.
const MAX_OUTPUTS: usize = 32;

/// A View as a card's 결과물 and 한눈에's file row: what it shows, whether it
/// was looked at, and the device and checkout whose list holds it.
pub(super) fn view_output(
    (device, checkout): &super::super::workspace_view::WorkspaceKey,
    display: &crate::view_layout::Display,
) -> crate::model::DeskJobOutput {
    let page = display.kind == crate::view_layout::DisplayKind::Browser;
    crate::model::DeskJobOutput {
        id: display.id.clone(),
        kind: output_kind(display),
        label: super::super::view_areas::display_label(display),
        thumb: None,
        seen: display.unseen.is_none(),
        pr_state: None,
        device_id: Some(device.clone()),
        checkout: Some(checkout.clone()),
        path: (!page && !display.path.is_empty()).then(|| display.path.clone()),
        url: display.url.clone().filter(|_| page),
    }
}

/// A session's opened Views as its card lists them: newest first, then cut,
/// so a session that opened more than the list holds shows its newest and
/// says the rest are left out (PRD desk-own-desk D-18, engineering principle
/// 15).
fn newest_outputs<T>(mut opened: Vec<T>, stamp: impl Fn(&T) -> u64) -> (Vec<T>, bool) {
    opened.sort_by_key(|item| std::cmp::Reverse(stamp(item)));
    let more = opened.len() > MAX_OUTPUTS;
    opened.truncate(MAX_OUTPUTS);
    (opened, more)
}

fn output_kind(display: &crate::view_layout::Display) -> crate::model::DeskOutputKind {
    use crate::model::DeskOutputKind;
    use crate::view_layout::DisplayKind;
    let path = match display.kind {
        DisplayKind::Browser => return DeskOutputKind::Page,
        DisplayKind::Diff => return DeskOutputKind::Doc,
        DisplayKind::External => display
            .external
            .as_ref()
            .map_or("", |file| file.name.as_str()),
        _ => display.path.as_str(),
    };
    let extension = path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ["png", "jpg", "jpeg", "gif", "webp", "svg"].contains(&extension.as_str()) {
        DeskOutputKind::Image
    } else if hide_platform::path::is_html_file(path) {
        DeskOutputKind::Page
    } else {
        DeskOutputKind::Doc
    }
}

impl Runtime {
    /// Follows Desk's jobs as a publish moves their rows: a session's
    /// placement in its bot's group (`desk_thread_place`), the operator's
    /// close, move out of the group and typing are remembered, a watch
    /// follows each, a freed place starts the next in the queue, and the
    /// section is sent again only when a card moved.
    pub(in crate::runtime) fn refresh_desk_jobs(&mut self) {
        if self.desk.worker.is_none() {
            self.compose_desk_mentions();
            return;
        }
        let mut marked = false;
        let ledger = self.delivery_state().ok();
        for spawn in self.desk_spawns().iter().rev().take(MAX_CARDS) {
            let registration = ledger.as_ref().and_then(|ledger| {
                let child = spawn.child.as_ref()?;
                ledger
                    .agents
                    .iter()
                    .find(|agent| &agent.id == child)
                    .cloned()
            });
            // A start that failed after it made its pane (its brief not
            // taken in time) has no child yet, and its tab is Desk's all
            // the same while its agent is still owed there.
            let Some(pane) = registration
                .as_ref()
                .map(|registration| registration.actor.pane_id.clone())
                .or_else(|| self.desk_owed_pane(spawn))
            else {
                continue;
            };
            // Every session Desk started is one of 한눈에's.
            let mark = self.desk_mark(&spawn.intent).cloned().unwrap_or_default();
            let mut next = mark.clone();
            next.intent.clone_from(&spawn.intent);
            // What the mark says of its placement and of 한눈에 is about one
            // pane.
            next.follow_pane(&pane);
            // Put among 한눈에's sessions once, when its pane is first found;
            // one pushed out after it stays out, so a refresh never churns
            // a full list.
            if !next.glanced {
                marked |= self.keep_desk_glance(&pane, spawn.reserved_at_unix_ms);
                next.glanced = true;
            }
            // A tab the operator closed and opened again (세션 복구하기,
            // ⇧⌘T) comes back to its place in the group and is Desk's again.
            if !mark.closed && self.desk_pane_closed(&pane) {
                next.closed = true;
            } else if mark.closed
                && !self.desk_pane_closed(&pane)
                && self.checkout_tab_holding_pane(&pane).is_some()
            {
                next.closed = false;
            }
            if !mark.joined
                && self
                    .delivery_observations
                    .get(&pane)
                    .is_some_and(|seen| seen.last_input_at_unix_ms > seen.observed_since_unix_ms)
            {
                next.joined = true;
            }
            if spawn.machine.is_none() && !next.closed && !next.moved_out {
                // Its pane is placed once, in its bot's group, by the step
                // that places panes (`desk_thread_place`); out of the group
                // after that is the operator's move.
                let bot = self
                    .desk_intent_thread(&spawn.intent)
                    .and_then(|thread| self.desk_thread_bot(thread))
                    .unwrap_or_else(|| crate::desk::bots::DEFAULT_BOT.to_owned());
                // Another bot's group is the operator's move only once Hide
                // placed it: before, it is the group every bot shared in an
                // older Hide, which hands it to its own bot.
                match self.desk_job_standing(&pane, &bot) {
                    Some((_, _, super::thread_tab::Standing::Own)) => next.grouped = true,
                    Some((_, _, super::thread_tab::Standing::Operator)) if next.grouped => {
                        next.moved_out = true;
                    }
                    Some((_, _, super::thread_tab::Standing::OtherBot)) if next.bot_placed => {
                        next.moved_out = true;
                    }
                    _ => {}
                }
            }
            // A session the thread started as its child already has the
            // watch its spawn made for its parent (`auto_watch_id`); the
            // shared identity still watches its pre-thread jobs.
            if let Some(registration) = registration.as_ref()
                && !mark.watched
                && spawn.completed
                && spawn.mode != SpawnMode::Delegation
                && !registration.ended
            {
                self.desk_watch(&spawn.intent, &registration.actor);
            }
            if next != mark {
                next.changed_at_ms = crate::links::now_ms();
                *self.desk_mark_mut(&spawn.intent) = next;
                marked = true;
            }
        }
        let letters_read = self.desk_letters_read();
        marked |= letters_read;
        let spawns = self.desk_spawns();
        self.desk
            .watch_asks
            .retain(|intent, _| spawns.iter().any(|spawn| &spawn.intent == intent));
        let before = self.desk.stored.queue.len();
        self.desk.stored.queue.retain(|job| {
            !spawns
                .iter()
                .any(|spawn| spawn.intent == job.intent && spawn.completed)
        });
        marked |= self.desk.stored.queue.len() != before;
        marked |= self.desk_keep_named();
        let started = self.desk_start_queued();
        if marked || started {
            self.save_desk();
        }
        // The gone chips' live panes, read once for every reader below.
        let moved = self.desk_moved();
        let index = self.desk_card_index();
        let mut cards = self.desk_cards(&index);
        cards.truncate(MAX_CARDS);
        let workers = self.desk_workers(&cards, &index);
        let named = self.desk_named(
            &cards.iter().chain(&workers).collect::<Vec<_>>(),
            &index,
            &moved,
        );
        let glance = self.desk_glance(&[&cards, &workers, &named], &index);
        // The threads' sessions read from the same index, past the cards'
        // cap (review S2, S3).
        let thread_sessions = self.desk_thread_sessions_read(&index, &glance.files);
        let records = self.desk_records(&moved);
        self.publish_desk_jobs(
            cards,
            workers,
            named,
            records,
            moved_snapshot(&moved),
            glance,
        );
        self.desk_take_thread_sessions(thread_sessions);
        // What the sessions a thread keeps ask moves with the rows, this
        // machine's or a connected device's: read again only when either
        // section moved since the last read (review round 2, O1).
        let rows = self.published_rows_revisions();
        if rows.is_none() || rows != self.desk.parent.asks_read_for {
            self.desk.parent.asks_read_for = rows;
            self.desk_note_session_asks();
        }
        self.compose_desk_mentions();
        if letters_read {
            self.compose_desk();
        }
    }

    /// The `desk_jobs` section, built again.
    pub(in crate::runtime) fn compose_desk_jobs(&mut self) {
        if self.desk.worker.is_none() {
            return;
        }
        let moved = self.desk_moved();
        let index = self.desk_card_index();
        let mut jobs = self.desk_cards(&index);
        jobs.truncate(MAX_CARDS);
        let workers = self.desk_workers(&jobs, &index);
        let named = self.desk_named(
            &jobs.iter().chain(&workers).collect::<Vec<_>>(),
            &index,
            &moved,
        );
        let glance = self.desk_glance(&[&jobs, &workers, &named], &index);
        // A queue change moves no row, so the threads' sessions are read
        // here too (review round 2, S3).
        let thread_sessions = self.desk_thread_sessions_read(&index, &glance.files);
        let records = self.desk_records(&moved);
        self.publish_desk_jobs(
            jobs,
            workers,
            named,
            records,
            moved_snapshot(&moved),
            glance,
        );
        self.desk_take_thread_sessions(thread_sessions);
    }

    /// The cards of the workers `jobs` conduct: each worker pane's spawn,
    /// whoever started it, as Desk's own cards read theirs, at most
    /// [`MAX_CARDS`].
    fn desk_workers(
        &self,
        jobs: &[crate::model::DeskJobSnapshot],
        index: &CardIndex<'_>,
    ) -> Vec<crate::model::DeskJobSnapshot> {
        let panes: HashSet<&str> = jobs
            .iter()
            .flat_map(|job| &job.workers)
            .map(String::as_str)
            .collect();
        if panes.is_empty() {
            return Vec::new();
        }
        let Ok(ledger) = self.delivery_state() else {
            return Vec::new();
        };
        ledger
            .spawns
            .iter()
            .rev()
            .filter(|spawn| {
                self.desk_spawn_pane(spawn)
                    .is_some_and(|pane| panes.contains(pane.as_str()))
            })
            .take(MAX_CARDS)
            .map(|spawn| {
                let registration = spawn
                    .child
                    .as_ref()
                    .and_then(|child| ledger.agents.iter().find(|agent| &agent.id == child));
                self.desk_card(spawn, registration, index).0
            })
            .collect()
    }

    /// Sends the cards as the `desk_jobs` section when they moved, so a
    /// card's change never resends the conversation.
    fn publish_desk_jobs(
        &mut self,
        jobs: Vec<crate::model::DeskJobSnapshot>,
        workers: Vec<crate::model::DeskJobSnapshot>,
        named: Vec<crate::model::DeskJobSnapshot>,
        records: Vec<crate::model::DeskRecordSnapshot>,
        moved: Vec<crate::model::DeskMovedSnapshot>,
        glance: crate::model::DeskGlanceSnapshot,
    ) {
        if self.snapshot.desk_jobs.as_ref().is_some_and(|section| {
            section.jobs == jobs
                && section.workers == workers
                && section.named == named
                && section.records == records
                && section.moved == moved
                && section.glance == glance
        }) {
            return;
        }
        self.snapshot.desk_jobs = Some(std::sync::Arc::new(crate::model::DeskJobsSnapshot {
            jobs,
            workers,
            named,
            records,
            moved,
            glance,
        }));
    }

    /// The `desk_mentions` section, sent again when the `@` menu moved.
    pub(in crate::runtime) fn compose_desk_mentions(&mut self) {
        if self.desk.worker.is_none() && !self.session_thread_is_open() {
            return;
        }
        let mentions = self.desk_mentions();
        if self.snapshot.desk_mentions.as_deref() == Some(&mentions) {
            return;
        }
        self.snapshot.desk_mentions = Some(std::sync::Arc::new(mentions));
    }

    /// Fills the session chips of the newest conversation lines with each
    /// row's mark and agent as the sidebar draws them now; an older line's
    /// chip shows none.
    pub(super) fn desk_fill_chips(&self, items: &mut [crate::model::DeskItem]) {
        use crate::model::DeskItem;
        let followed = || items.iter().rev().take(FOLLOWED_CHIPS);
        if !followed().any(has_chips) {
            return;
        }
        let moved = self.desk_moved();
        let rows = self.desk_chip_rows(&moved);
        for item in items.iter_mut().rev().take(FOLLOWED_CHIPS) {
            match item {
                DeskItem::Handed { pane_id, mark, .. } => {
                    *mark = rows.get(pane_id.as_str()).map(|row| row.mark);
                }
                DeskItem::Reply { mentions, .. } => {
                    for chip in mentions {
                        let row = rows.get(chip.pane_id.as_str());
                        chip.mark = row.map(|row| row.mark);
                        chip.agent_kind = row.map(|row| row.agent_kind.clone());
                    }
                }
                _ => {}
            }
        }
    }

    /// Marks Desk's letter lines read once their recipient took them in.
    /// Only the newest lines are followed; an older one keeps what it said.
    fn desk_letters_read(&mut self) -> bool {
        const FOLLOWED: usize = 64;
        let Ok(ledger) = self.delivery_state() else {
            return false;
        };
        let mut changed = Vec::new();
        for body in self.desk.threads.bodies_mut() {
            for item in body.conversation.items.iter_mut().rev().take(FOLLOWED) {
                let crate::model::DeskItem::Handed {
                    letter_id: Some(letter_id),
                    read: read @ false,
                    ..
                } = item
                else {
                    continue;
                };
                let taken = ledger.letters.iter().any(|letter| {
                    &letter.id == letter_id
                        && (letter.hook_confirmed == Some(true)
                            || letter.state == crate::delivery::ledger::State::Acknowledged)
                });
                if taken {
                    *read = true;
                    changed.push(body.number);
                }
            }
        }
        changed.dedup();
        for thread in &changed {
            self.desk.threads.changed(*thread);
        }
        !changed.is_empty()
    }

    /// Whether the operator is closing or closed the pane.
    pub(super) fn desk_pane_closed(&self, pane: &str) -> bool {
        use crate::recent_closed::ClosedItem;
        self.panes_closing.contains(pane)
            || self
                .close_operations
                .values()
                .any(|close| close.pane_ids.iter().any(|id| id == pane))
            || self.recent_closed.iter().any(|item| match item {
                ClosedItem::Pane { context, .. } | ClosedItem::Tab { context, .. } => {
                    context.pane_ids_before_close.iter().any(|id| id == pane)
                }
                _ => false,
            })
    }

    /// Asks for a watch on a Desk session with `hide:desk` as its observer,
    /// off the lock; its answer marks the job watched. One ask runs at a
    /// time, and a session refused [`MAX_WATCH_REFUSALS`] times is not
    /// asked again.
    fn desk_watch(&mut self, intent: &str, target: &Actor) {
        let ask = self.desk.watch_asks.entry(intent.to_owned()).or_default();
        if ask.asking || ask.refused >= MAX_WATCH_REFUSALS {
            return;
        }
        let Some(handle) = self.desk.handle.clone() else {
            return;
        };
        let Ok((client, authority, actor)) = self.hide_delivery(HIDE_DESK_ROLE) else {
            return;
        };
        let observed = self.delivery_observations.get(&target.pane_id).cloned();
        let prepared = crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            observed,
            Command::WatchStart {
                target: target.pane_id.clone(),
                observer: None,
                actor: None,
            },
        );
        let pane = target.pane_id.clone();
        let asked = intent.to_owned();
        let started = std::thread::Builder::new()
            .name("hide-core-desk-watch".into())
            .spawn(move || {
                let result = prepared.run(std::time::Duration::from_secs(5)).map(|_| ());
                handle.apply(move |runtime| runtime.desk_watch_answered(&asked, &pane, result));
            })
            .is_ok();
        if let Some(ask) = self.desk.watch_asks.get_mut(intent) {
            ask.asking = started;
        }
    }

    /// A watch ask answered: the job is watched, or the refusal is logged
    /// and the next publish asks again until its refusals run out.
    pub(super) fn desk_watch_answered(
        &mut self,
        intent: &str,
        pane: &str,
        result: Result<(), String>,
    ) -> bool {
        let Some(ask) = self.desk.watch_asks.get_mut(intent) else {
            return false;
        };
        ask.asking = false;
        match result {
            Ok(()) => {
                self.desk.watch_asks.remove(intent);
                let mark = self.desk_mark_mut(intent);
                if !mark.watched {
                    mark.watched = true;
                    mark.changed_at_ms = crate::links::now_ms();
                    self.save_desk();
                }
            }
            Err(code) => {
                ask.refused += 1;
                crate::diagnostic!(json!({
                    "component": "desk",
                    "kind": "desk.watch_refused",
                    "intent": intent,
                    "pane": pane,
                    "code": code,
                    "refused": ask.refused,
                    "asks_again": ask.refused < MAX_WATCH_REFUSALS,
                }));
            }
        }
        false
    }
}

/// The gone chips' pairs as the `desk_jobs` section sends them.
fn moved_snapshot(moved: &[(String, String)]) -> Vec<crate::model::DeskMovedSnapshot> {
    moved
        .iter()
        .map(|(pane, live)| crate::model::DeskMovedSnapshot {
            pane_id: pane.clone(),
            live_pane_id: live.clone(),
        })
        .collect()
}

/// What a session's row waits on the operator for, as its card and its
/// thread's 내 차례 line say it (D-75).
pub(super) fn row_ask_kind(row: &SidebarAgentSnapshot) -> crate::model::DeskAskKind {
    use crate::model::{AgentStatusCode, DeskAskKind};
    match (&row.ask_subject, row.status_code) {
        // A step only a person takes holds the job as a block does,
        // ahead of the agent's own ask (PRD ask-human D-21).
        _ if row.declared_human_turn.is_some() => DeskAskKind::Blocked,
        (Some(crate::model::AskSubject::PlanReview { .. }), _) => DeskAskKind::PlanReview,
        (
            Some(
                crate::model::AskSubject::MissionDecision { .. }
                | crate::model::AskSubject::MissionAttention { .. },
            ),
            _,
        ) => DeskAskKind::Decision,
        // Something on the agent's screen took Hide's input: a stop the
        // operator clears, as a block is.
        (Some(crate::model::AskSubject::InputUnconfirmed { .. }), _) => DeskAskKind::Blocked,
        (Some(crate::model::AskSubject::HumanTurn { .. }), _) => DeskAskKind::Blocked,
        (
            Some(
                crate::model::AskSubject::OpenAsk { .. }
                | crate::model::AskSubject::ChildUnanswered { .. },
            ),
            _,
        ) => DeskAskKind::Question,
        // A screen only a person ends stopped it: a block, said by why.
        (Some(crate::model::AskSubject::Screen { .. }), _) => DeskAskKind::Blocked,
        (None, AgentStatusCode::Approval) => DeskAskKind::Approval,
        (None, AgentStatusCode::Error) => DeskAskKind::Blocked,
        (None, _) => DeskAskKind::Question,
    }
}

#[cfg(test)]
impl Runtime {
    /// Hide Bot's shared identity, which the fixtures' spawns come from.
    fn desk_actor(&self) -> Actor {
        Actor::hide(HIDE_DESK_ROLE, self.node.as_str())
    }

    /// The start of thread `thread`'s that `command` asks for, as Desk's
    /// queue starts it now.
    pub(in crate::runtime) fn test_admitted_start(
        &self,
        thread: u64,
        command: AgentCommand,
    ) -> Result<AgentCommand, String> {
        self.desk_admitted(&Actor::desk_thread(thread, self.node.as_str()), command)
    }

    /// A start of Desk's that answered `code`, as its spawn's answer comes
    /// back to Desk.
    pub(in crate::runtime) fn fail_test_desk_start(&mut self, spawn: AgentCommand, code: &str) {
        let asked = self.test_seated_thread();
        self.desk_spawn_answered(spawn, asked, &mut Err(code.into()));
    }
}

#[cfg(test)]
impl Runtime {
    /// A spawn of Desk's, asked by `thread` (none: Hide Bot's shared
    /// identity), that met another start at this machine's start line,
    /// admitted and answered as hided does: it waits first in the queue,
    /// and every spawn asked after it waits behind it (mission-135: no
    /// count of sessions holds one back, only a start under way).
    pub(in crate::runtime) fn test_spawn_met_a_busy_line(
        &mut self,
        thread: Option<u64>,
        spawn: AgentCommand,
    ) {
        if let AgentCommand::Spawn { intent, .. } = &spawn {
            self.desk_thread_admitted(thread, intent);
        }
        self.desk_spawn_answered(spawn, thread, &mut Err(SPAWN_BUSY.into()));
    }
}

#[cfg(test)]
pub(super) mod tests {
    /// Adds a job or handed line to the newest thread.
    fn test_line(runtime: &mut Runtime, item: crate::model::DeskItem) -> bool {
        let thread = runtime.test_thread();
        runtime.desk_line(Some(thread), item)
    }

    use std::sync::Arc;

    use super::*;
    use crate::coordination::started::tests::{Child, register, spawn};
    use crate::delivery::ledger::Ledger;
    use crate::model::{DeskItem, DeskJobReason, DeskJobSnapshot};

    const NODE: &str = "test-node";

    /// A runtime whose Desk has started a session for each branch, each
    /// still working.
    pub(in crate::runtime::desk) fn desk(root: &std::path::Path, branches: &[&str]) -> Runtime {
        let (mut runtime, _orders) = super::super::tests::runtime(root);
        let mut ledger = Ledger::default();
        let desk = Actor::hide(HIDE_DESK_ROLE, NODE);
        let origin = register(&mut ledger, &desk);
        for (index, branch) in branches.iter().enumerate() {
            let pane = format!("p{index}");
            spawn(
                &mut ledger,
                &desk,
                &origin,
                false,
                None,
                branch,
                Child {
                    machine: NODE,
                    pane: &pane,
                    session: "session",
                },
            )
            .unwrap();
        }
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        // Hide Bot asks from the thread in its seat.
        let thread = runtime.test_thread();
        runtime.desk.test_seat_mut().thread = Some(thread);
        runtime
    }

    pub(in crate::runtime::desk) fn spawn_command(
        branch: &str,
        machine: Option<&str>,
    ) -> AgentCommand {
        AgentCommand::Spawn {
            pick: None,
            mission: None,
            plan_node: None,
            plan: None,
            parent: None,
            machine: machine.map(str::to_owned),
            name: format!("child-{branch}"),
            intent: format!("intent-{branch}"),
            kind: "codex".into(),
            repo: Some("/repo".into()),
            branch: Some(branch.into()),
            path: None,
            args: Vec::new(),
            launch: Default::default(),
            brief: None,
            task: None,
            beside: false,
            group: None,
            profile: None,
        }
    }

    fn admit(runtime: &mut Runtime, branch: &str) -> Option<Value> {
        try_admit(runtime, branch).unwrap()
    }

    fn try_admit(runtime: &mut Runtime, branch: &str) -> Result<Option<Value>, String> {
        let actor = runtime.desk_actor();
        runtime.desk_spawn_admission(
            &actor,
            runtime.test_seated_thread(),
            &Command::Agents {
                command: spawn_command(branch, None),
            },
        )
    }

    pub(in crate::runtime::desk) fn card(runtime: &Runtime, branch: &str) -> DeskJobSnapshot {
        let id = format!("intent-{branch}");
        runtime
            .desk_jobs()
            .into_iter()
            .find(|job| job.id == id)
            .unwrap_or_else(|| panic!("no card {id}"))
    }

    #[test]
    fn a_card_lists_its_sessions_newest_thirty_two_views_and_says_older_ones_were_left_out() {
        let stamps: Vec<u64> = (0..=MAX_OUTPUTS as u64).collect();
        let (listed, more) = newest_outputs(stamps.clone(), |stamp| *stamp);
        assert_eq!(listed.len(), MAX_OUTPUTS);
        assert_eq!(listed.first(), Some(&(MAX_OUTPUTS as u64)), "newest first");
        assert!(!listed.contains(&0), "the oldest is left out");
        assert!(more);
        let (listed, more) = newest_outputs(stamps[1..].to_vec(), |stamp| *stamp);
        assert_eq!((listed.len(), more), (MAX_OUTPUTS, false));
    }

    /// PRD Hide Bot 2 B10, B21 and operator decision 2026-12-04: a
    /// thread's session names its thread and that thread's bot on its card;
    /// once it left the seat line the registered project it went to is
    /// recorded on the thread once, and kept once its card no longer names
    /// it because the project left Hide; one still waiting records nothing,
    /// so one cancelled there went nowhere.
    #[test]
    fn a_thread_records_the_project_its_started_session_went_to_once_and_keeps_it() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        let app = crate::runtime::tests::checkout("ws-app", "ws-app", "/repo", None);
        runtime.snapshot.navigator.workspaces = vec![crate::runtime::tests::workspace(
            "ws-app",
            "app",
            "/repo",
            vec![app],
        )];
        let thread = runtime.test_seated_thread().expect("a seated thread");
        let row = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk_threads
                .as_deref()
                .unwrap()
                .rows
                .iter()
                .find(|row| row.number == thread)
                .unwrap()
                .clone()
        };
        behind_a_start(&mut runtime, "z");
        admit(&mut runtime, "b").expect("queued");
        runtime.compose_desk_sections();
        let queued = card(&runtime, "b");
        assert_eq!(queued.thread, Some(thread));
        assert_eq!(queued.bot.as_deref(), Some("hide"));
        assert!(
            row(&runtime).projects.is_empty(),
            "a session waiting for a place went nowhere yet"
        );
        assert!(runtime.desk_job_cancel("intent-b"));
        runtime.compose_desk_sections();
        assert!(row(&runtime).projects.is_empty(), "nor once cancelled");

        // `a` holds its place in `app`, read in two passes.
        runtime.desk_thread_spawned(thread, "intent-a");
        runtime.compose_desk_sections();
        runtime.compose_desk_sections();
        let app = crate::model::DeskThreadProject {
            id: "ws-app".into(),
            label: "app".into(),
            gone: false,
        };
        assert_eq!(
            row(&runtime).projects,
            std::slice::from_ref(&app),
            "named once"
        );

        // `app` removed from Hide: its card names none, and the row still
        // names it.
        runtime.snapshot.navigator.workspaces.clear();
        runtime.compose_desk_sections();
        assert_eq!(card(&runtime, "a").project.workspace_id, None);
        assert_eq!(
            row(&runtime).projects,
            [crate::model::DeskThreadProject { gone: true, ..app }],
            "named under its recorded name, dimmed"
        );
    }

    #[test]
    fn a_spawn_behind_a_start_waits_in_order_and_cancel_moves_the_rest_up() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        // Registered with no row read yet: starting.
        assert_eq!(card(&runtime, "a").state, DeskJobState::Starting);
        behind_a_start(&mut runtime, "z");

        let answer = admit(&mut runtime, "c").expect("queued");
        assert_eq!(answer["queued"], true);
        assert_eq!(answer["position"], 1);
        assert_eq!(admit(&mut runtime, "d").unwrap()["position"], 2);
        // Asking again answers the same place and queues nothing twice.
        assert_eq!(admit(&mut runtime, "c").unwrap()["position"], 1);
        assert_eq!(card(&runtime, "d").queue_position, Some(2));
        assert_eq!(
            runtime.desk.stored.queue.len(),
            3,
            "z, starting, and the two waiting"
        );

        assert!(runtime.desk_job_cancel("intent-c"));
        assert_eq!(card(&runtime, "c").state, DeskJobState::Cancelled);
        assert_eq!(card(&runtime, "d").queue_position, Some(1));

        assert!(runtime.desk_job_requeue("intent-c"));
        assert_eq!(card(&runtime, "c").queue_position, Some(2));

        let lines = runtime
            .desk
            .test_items()
            .iter()
            .filter(|item| matches!(item, DeskItem::Job { .. }))
            .count();
        assert_eq!(lines, 2, "one job line per job the thread queued");
    }

    #[test]
    fn a_card_s_change_resends_the_cards_and_not_the_conversation() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        behind_a_start(&mut runtime, "z");
        admit(&mut runtime, "b").expect("queued");
        runtime.compose_desk_sections();
        let room = runtime.snapshot.desk.clone().unwrap();
        let cards = runtime.snapshot.desk_jobs.clone().unwrap();
        assert!(runtime.desk_event(super::super::DeskEvent::JobCancel(
            super::super::JobPayload {
                id: "intent-b".into(),
            }
        )));
        assert!(Arc::ptr_eq(&room, runtime.snapshot.desk.as_ref().unwrap()));
        assert!(!Arc::ptr_eq(
            &cards,
            runtime.snapshot.desk_jobs.as_ref().unwrap()
        ));
    }

    #[test]
    fn a_spawn_the_desk_process_asks_for_reaches_desk_s_queue() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        behind_a_start(&mut runtime, "z");
        let seat = runtime.desk.test_seat_mut();
        seat.host.open = true;
        seat.grant = Some(super::super::TEST_DESK_GRANT);
        let prepared = runtime.prepare_delivery(
            NODE,
            &super::super::test_desk_caller(),
            &crate::desk::desk_context(NODE),
            None,
            Command::Agents {
                command: spawn_command("c", None),
            },
        );
        // This runtime holds no delivery client, so preparing ends there;
        // the refusal of Desk's own name came before Desk's admission.
        assert_eq!(prepared.err().as_deref(), Some("delivery_unavailable"));
        assert_eq!(card(&runtime, "c").queue_position, Some(1));
    }

    /// PRD Hide Bot 2 D-33, B34: a spawn a thread makes under `here` is that
    /// thread's child and waits behind a start under way like any other.
    #[test]
    fn a_spawn_under_its_thread_waits_behind_a_start_like_any_other() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        behind_a_start(&mut runtime, "z");
        let thread = runtime.test_seated_thread().expect("a seated thread");
        let actor = Actor::desk_thread(thread, runtime.node.as_str());
        let mut spawn = spawn_command("c", None);
        if let AgentCommand::Spawn { parent, .. } = &mut spawn {
            *parent = Some("here".into());
        }
        let answer = runtime
            .desk_spawn_admission(&actor, Some(thread), &Command::Agents { command: spawn })
            .expect("a spawn under its own thread is admitted")
            .expect("a start is under way, so it waits");
        assert_eq!(answer["queued"], true);
        assert_eq!(runtime.desk.stored.queue.len(), 2);
        assert_eq!(runtime.desk_intent_thread("intent-c"), Some(thread));
    }

    /// A queued start runs as the thread that asked, so its `here` names
    /// that thread, and `hide:desk` only when no thread holds the intent.
    #[test]
    fn a_queued_start_runs_as_the_thread_that_asked() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        let thread = runtime.test_seated_thread().expect("a seated thread");
        let actor = Actor::desk_thread(thread, runtime.node.as_str());
        let mut spawn = spawn_command("c", None);
        if let AgentCommand::Spawn { parent, .. } = &mut spawn {
            *parent = Some("here".into());
        }
        runtime
            .desk_spawn_admission(&actor, Some(thread), &Command::Agents { command: spawn })
            .unwrap();
        assert_eq!(
            runtime.desk_start_role("intent-c"),
            format!("{HIDE_THREAD_ROLE}:{thread}")
        );
        assert_eq!(
            runtime.desk_start_role("intent-from-before"),
            HIDE_DESK_ROLE
        );
    }

    #[test]
    fn a_spawn_of_desk_s_with_words_for_the_agent_s_cli_is_refused_and_queues_nothing() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        let actor = runtime.desk_actor();
        let mut spawn = spawn_command("c", None);
        if let AgentCommand::Spawn { args, .. } = &mut spawn {
            *args = vec!["--dangerously-bypass-approvals-and-sandbox".into()];
        }
        let answer = runtime.desk_spawn_admission(
            &actor,
            runtime.test_seated_thread(),
            &Command::Agents { command: spawn },
        );
        assert_eq!(answer, Err("desk_spawn_args".into()));
        assert!(runtime.desk.stored.queue.is_empty());
    }

    #[test]
    fn a_job_is_watched_only_once_its_watch_answered_and_a_refusal_asks_again() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        let ask = |runtime: &mut Runtime| {
            runtime.desk.watch_asks.insert(
                "intent-a".into(),
                WatchAsk {
                    asking: true,
                    refused: 0,
                },
            );
        };
        let watched = |runtime: &Runtime| {
            runtime
                .desk_mark("intent-a")
                .is_some_and(|mark| mark.watched)
        };
        ask(&mut runtime);
        runtime.desk_watch_answered("intent-a", "p0", Err("target_unavailable".into()));
        assert!(!watched(&runtime));
        let refused = &runtime.desk.watch_asks["intent-a"];
        assert_eq!((refused.asking, refused.refused), (false, 1));

        runtime.desk.watch_asks.get_mut("intent-a").unwrap().asking = true;
        runtime.desk_watch_answered("intent-a", "p0", Ok(()));
        assert!(watched(&runtime));
        assert!(!runtime.desk.watch_asks.contains_key("intent-a"));
    }

    #[test]
    fn a_conductors_workers_are_cards_of_their_own_found_by_their_panes() {
        let root = tempfile::tempdir().unwrap();
        let runtime = desk(root.path(), &["conductor", "worker", "other"]);
        let mut conductor = card(&runtime, "conductor");
        conductor.workers = vec!["p1".into()];
        // PRD session-docs-and-assistant B28, B34: the Threads list opens a
        // Conductor to its workers, each with its own state and pane.
        let workers = runtime.desk_workers(&[conductor], &runtime.desk_card_index());
        assert_eq!(
            workers
                .iter()
                .map(|worker| (worker.id.as_str(), worker.pane_id.as_deref()))
                .collect::<Vec<_>>(),
            [("intent-worker", Some("p1"))]
        );
        assert!(
            runtime
                .desk_workers(&[card(&runtime, "other")], &runtime.desk_card_index())
                .is_empty()
        );
    }

    /// A spawn that met another start at this machine's start line, which
    /// the queue now starts: a spawn asked for after it waits behind it,
    /// since no count of sessions holds one back, only a start under way
    /// (mission-135).
    pub(in crate::runtime::desk) fn behind_a_start(runtime: &mut Runtime, branch: &str) {
        runtime.start_test_desk();
        runtime.test_spawn_met_a_busy_line(None, spawn_command(branch, None));
        assert_eq!(card(runtime, branch).state, DeskJobState::Starting);
    }

    /// Mission-135: with sessions under way and no count to wait for, a
    /// spawn starts at once.
    #[test]
    fn a_spawn_beside_working_sessions_starts_at_once() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b", "c", "d", "e", "f", "g", "h", "i"]);
        assert_eq!(
            admit(&mut runtime, "j"),
            None,
            "admitted to start, not queued"
        );
        assert!(runtime.desk.stored.queue.is_empty());
    }

    /// letter-47172: three spawns waiting behind a start under way start in
    /// order, one start after the other, and none of them fails for
    /// meeting another start.
    #[test]
    fn the_queue_starts_in_order_one_start_at_a_time() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        behind_a_start(&mut runtime, "b");
        for (branch, position) in [("c", 1), ("d", 2)] {
            assert_eq!(admit(&mut runtime, branch).unwrap()["position"], position);
        }
        assert_eq!(runtime.desk.launched, ["intent-b"]);
        // A refresh while one starts starts no second one beside it.
        runtime.refresh_desk_jobs();
        assert_eq!(runtime.desk.launched, ["intent-b"]);
        assert_eq!(card(&runtime, "c").queue_position, Some(1));
        // A spawn Desk asks for now lines up behind them, too.
        assert_eq!(admit(&mut runtime, "e").unwrap()["position"], 3);

        for (answered, next) in [("b", "intent-c"), ("c", "intent-d"), ("d", "intent-e")] {
            assert!(runtime.desk_queued_started(&format!("intent-{answered}"), Ok(json!({}))));
            assert_eq!(runtime.desk.launched.last().map(String::as_str), Some(next));
        }
        assert_eq!(
            runtime.desk.launched,
            ["intent-b", "intent-c", "intent-d", "intent-e"]
        );
        assert!(
            runtime
                .desk_jobs()
                .iter()
                .all(|job| job.state != DeskJobState::Failed)
        );
    }

    /// A spawn of Desk's that met another start at this machine's start
    /// line started nothing: it waits first in the queue and starts from
    /// there, rather than read failed.
    #[test]
    fn a_spawn_refused_for_a_busy_start_line_waits_first_and_starts_from_the_queue() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        runtime.start_test_desk();
        assert_eq!(admit(&mut runtime, "b"), None);
        let mut answer = Err(SPAWN_BUSY.into());
        runtime.desk_spawn_answered(
            spawn_command("b", None),
            runtime.test_seated_thread(),
            &mut answer,
        );
        let answer = answer.expect("a busy spawn the queue took reads as queued");
        assert_eq!(
            (answer["queued"].as_bool(), answer["position"].as_u64()),
            (Some(true), Some(1))
        );
        assert_eq!(card(&runtime, "b").state, DeskJobState::Starting);
        assert_eq!(runtime.desk.launched, ["intent-b"]);
        assert_eq!(admit(&mut runtime, "c").unwrap()["position"], 1);
    }

    /// A queued start that met another start at the start line started
    /// nothing: once that start let the line go it waits in its own place,
    /// first, and the queue asks it again, ahead of the ones behind it.
    #[test]
    fn a_queued_start_that_met_a_busy_line_is_asked_again_before_the_rest() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        behind_a_start(&mut runtime, "b");
        admit(&mut runtime, "c").expect("queued");
        assert_eq!(runtime.desk.launched, ["intent-b"]);
        let busy = after_start(Err(SPAWN_BUSY.into()), || ());
        assert!(runtime.desk_queued_answered("intent-b", busy));
        assert_eq!(runtime.desk.launched, ["intent-b", "intent-b"]);
        assert_eq!(card(&runtime, "b").state, DeskJobState::Starting);
        assert_eq!(card(&runtime, "c").queue_position, Some(1));
    }

    /// A busy start line is waited out and the job asked again; any other
    /// refusal is the start's answer.
    #[test]
    fn a_busy_line_is_waited_out_and_any_other_answer_stands() {
        assert_eq!(
            after_start(Err(SPAWN_BUSY.into()), || ()),
            Started::LineFreed
        );
        let waited = std::cell::Cell::new(false);
        assert_eq!(
            after_start(Err("branch_in_use".into()), || {
                waited.set(true);
            }),
            Started::Answered(Err("branch_in_use".into()))
        );
        assert!(!waited.get(), "only a busy line is waited for");
        assert_eq!(
            after_start(Ok(json!({"id": "child"})), || ()),
            Started::Answered(Ok(json!({"id": "child"})))
        );
    }

    #[test]
    fn a_spawn_under_the_cap_runs_at_once() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        assert_eq!(admit(&mut runtime, "b"), None);
        assert!(runtime.desk.stored.queue.is_empty());
    }

    #[test]
    fn a_failed_spawn_shows_failed_with_its_reason_and_holds_no_place() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        runtime.desk_spawn_answered(
            spawn_command("b", Some("mini")),
            runtime.test_seated_thread(),
            &mut Err("machine_unavailable".into()),
        );
        runtime.desk_spawn_answered(
            spawn_command("c", None),
            runtime.test_seated_thread(),
            &mut Err("spawn_refused".into()),
        );
        let b = card(&runtime, "b");
        assert_eq!(
            (b.state, b.reason),
            (
                DeskJobState::Failed,
                Some(DeskJobReason::DeviceDisconnected)
            )
        );
        let c = card(&runtime, "c");
        assert_eq!(
            (c.state, c.reason),
            (DeskJobState::Failed, Some(DeskJobReason::SpawnFailed))
        );
        assert!(!b.holds_place() && !c.holds_place());

        assert!(runtime.desk_job_requeue("intent-c"));
        assert_eq!(card(&runtime, "c").state, DeskJobState::Queued);
    }

    #[test]
    fn a_tab_the_operator_closed_reads_closed_and_frees_its_place() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a", "b"]);
        runtime.compose_desk_sections();
        let room = runtime.snapshot.desk.clone().unwrap();
        runtime.panes_closing.insert("p0".into());
        runtime.refresh_desk_jobs();
        assert_eq!(card(&runtime, "a").state, DeskJobState::Closed);
        assert!(!card(&runtime, "a").holds_place());
        // The cards' section was sent again with the card that moved, and
        // the room's section with its conversation was not.
        let sent = runtime.snapshot.desk_jobs.as_ref().unwrap();
        assert!(
            sent.jobs
                .iter()
                .any(|job| job.state == DeskJobState::Closed)
        );
        assert!(Arc::ptr_eq(&room, runtime.snapshot.desk.as_ref().unwrap()));
    }

    /// A session Desk started whose agent ended, its parent's `hide agent
    /// end` once its work was done, and whose pane went with it reads ended,
    /// not failed: no reason, no failure, and no place held.
    #[test]
    fn a_session_whose_agent_ended_with_its_pane_reads_ended_not_failed() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        for agent in &mut ledger.agents {
            if agent.actor.pane_id == "p0" {
                agent.ended = true;
            }
        }
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        let ended = card(&runtime, "a");
        assert_eq!(
            (ended.state, ended.reason, ended.failure),
            (DeskJobState::Ended, None, None)
        );
        assert!(!ended.holds_place());
    }

    #[test]
    fn a_letter_line_reads_read_once_its_recipient_took_the_letter_in() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        let desk = Actor::hide(HIDE_DESK_ROLE, NODE);
        let recipient = crate::coordination::started::tests::pane_on(NODE, "p9", "s9");
        let letter = crate::delivery::mailbox::send(
            &mut ledger,
            &desk,
            &recipient,
            "k",
            "check it\nmore",
            "request",
            None,
            1,
        )
        .unwrap();
        runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
        test_line(
            &mut runtime,
            DeskItem::Handed {
                thread: None,
                id: 0,
                agent_id: "agent-9".into(),
                pane_id: "p9".into(),
                name: "p9".into(),
                project: None,
                letter_kind: "request".into(),
                line: crate::desk::thread_store::first_line("check it\nmore"),
                body: String::new(),
                letter_id: Some(letter.id.clone()),
                read: false,
                agent_kind: None,
                mark: None,
            },
        );
        let read = |runtime: &Runtime| {
            runtime.desk.test_items().iter().any(
                |item| matches!(item, DeskItem::Handed { read: true, line, .. } if line == "check it"),
            )
        };
        runtime.refresh_desk_jobs();
        assert!(!read(&runtime));

        for held in &mut ledger.letters {
            held.hook_confirmed = Some(true);
        }
        runtime.delivery_ledger = Ok(Arc::new(ledger));
        runtime.refresh_desk_jobs();
        assert!(read(&runtime));
    }

    /// A sidebar row for `pane` with the agent status the engine reports.
    fn row(pane: &str, status: &str) -> crate::model::SidebarAgentSnapshot {
        let payload: crate::sidebar::SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [
                {"pane_id": pane, "workspace_id": "w1", "tab_id": "w1:t1", "terminal_id": "t1",
                 "revision": 1, "focused": false, "agent_status": status, "agent": "claude",
                 "name": "fixer", "cwd": "/checkouts/fixture", "state_change_seq": 1},
            ]}))
            .unwrap();
        crate::sidebar::project_agents(payload).agents.remove(0)
    }

    #[test]
    fn a_session_chip_shows_the_mark_its_row_shows_now() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        runtime.snapshot.navigator.agents = vec![row("p3", "working")];
        test_line(
            &mut runtime,
            DeskItem::Handed {
                thread: None,
                id: 0,
                agent_id: "agent-3".into(),
                pane_id: "p3".into(),
                name: "fixer".into(),
                project: None,
                letter_kind: "request".into(),
                line: "check it".into(),
                body: String::new(),
                letter_id: None,
                read: false,
                agent_kind: Some("claude".into()),
                mark: None,
            },
        );
        let conversation = runtime.test_conversation();
        let id = conversation.next_id();
        conversation.push(DeskItem::Reply {
            end: None,
            id,
            agent: hide_desk::AdapterId::CLAUDE,
            text: "@session(p3 fixer) works".into(),
            at_ms: 0,
            state: crate::model::DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: vec![crate::model::DeskSessionChip {
                pane_id: "p3".into(),
                name: "fixer".into(),
                agent_kind: None,
                mark: None,
            }],
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        runtime.compose_desk();
        // Each chip as the window reads it: its row's mark now.
        let chips = |runtime: &Runtime| {
            let items = super::super::tests::items(runtime);
            let handed = items.iter().find_map(|item| match item {
                DeskItem::Handed { mark, .. } => Some(*mark),
                _ => None,
            });
            let replied = items.iter().find_map(|item| match item {
                DeskItem::Reply { mentions, .. } => {
                    Some((mentions[0].mark, mentions[0].agent_kind.clone()))
                }
                _ => None,
            });
            (handed.unwrap(), replied.unwrap())
        };
        let working = row("p3", "working").mark;
        assert_eq!(
            chips(&runtime),
            (Some(working), (Some(working), Some("claude".into())))
        );

        let done = row("p3", "done").mark;
        assert_ne!(done, working);
        runtime.snapshot.navigator.agents = vec![row("p3", "done")];
        runtime.refresh_desk_jobs();
        assert_eq!(
            chips(&runtime),
            (Some(done), (Some(done), Some("claude".into())))
        );
    }

    #[test]
    fn every_session_a_reply_names_has_a_card_of_its_own_while_the_sidebar_lists_it() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        // Each row named as the sidebar names it, not as the reply did.
        runtime.snapshot.navigator.agents = (1..=20)
            .map(|n| {
                let mut row = row(&format!("p{n}"), if n == 7 { "blocked" } else { "working" });
                row.identity_label = format!("task {n}");
                row
            })
            .collect();
        // Twenty listed sessions and one the sidebar no longer lists.
        let text: String = (1..=21)
            .map(|n| format!("@session(p{n} job-{n}) "))
            .collect();
        let mentions = hide_desk::Answer::read(&text)
            .sessions()
            .iter()
            .cloned()
            .map(|(pane_id, name)| crate::model::DeskSessionChip {
                pane_id,
                name,
                agent_kind: None,
                mark: None,
            })
            .collect();
        let conversation = runtime.test_conversation();
        let id = conversation.next_id();
        conversation.push(DeskItem::Reply {
            end: None,
            id,
            agent: hide_desk::AdapterId::CLAUDE,
            text,
            at_ms: 0,
            state: crate::model::DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions,
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        runtime.compose_desk_jobs();

        let section = runtime.snapshot.desk_jobs.as_ref().unwrap();
        let panes: Vec<&str> = section
            .named
            .iter()
            .map(|card| card.pane_id.as_deref().unwrap())
            .collect();
        let listed: Vec<String> = (1..=20).map(|n| format!("p{n}")).collect();
        assert_eq!(panes, listed);
        let titles: Vec<&str> = section
            .named
            .iter()
            .map(|card| card.title.as_str())
            .collect();
        let named: Vec<String> = (1..=20).map(|n| format!("task {n}")).collect();
        assert_eq!(titles, named);
        let asking = section
            .named
            .iter()
            .find(|card| card.pane_id.as_deref() == Some("p7"))
            .unwrap();
        assert_eq!(
            (asking.state, asking.activity),
            (DeskJobState::Open, Some(DeskJobActivity::Asking))
        );
        assert_eq!(asking.mark, Some(row("p7", "blocked").mark));
        assert!(section.jobs.is_empty() && section.workers.is_empty());
    }

    /// 한눈에 lists every session Desk started, newest first, kept in Desk's
    /// store once, so a refresh that finds them again saves nothing.
    #[test]
    fn every_session_desk_started_is_one_of_glances_newest_first() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["one", "two"]);
        runtime.start_test_desk();
        runtime.snapshot.navigator.agents = vec![row("p0", "working"), row("p1", "done")];
        runtime.refresh_desk_jobs();
        let kept = runtime.desk.stored.glance.clone();
        let mut panes: Vec<&str> = kept.iter().map(|kept| kept.pane_id.as_str()).collect();
        let section = runtime.snapshot.desk_jobs.as_ref().unwrap();
        panes.reverse();
        assert_eq!(section.glance.sessions, panes, "newest first");
        panes.sort_unstable();
        assert_eq!(panes, ["p0", "p1"]);
        runtime.refresh_desk_jobs();
        assert_eq!(runtime.desk.stored.glance, kept);
    }

    #[test]
    fn a_glance_session_has_a_card_while_its_row_stands() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        runtime.snapshot.navigator.agents = vec![row("p9", "working")];
        let named = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk_jobs
                .as_ref()
                .unwrap()
                .named
                .iter()
                .map(|card| card.pane_id.clone().unwrap())
                .collect::<Vec<_>>()
        };
        runtime.compose_desk_jobs();
        assert!(named(&runtime).is_empty());

        assert!(
            runtime.open_session_thread(crate::runtime::session_thread::ThreadOpenPayload {
                pane_id: "p9".into(),
                pane_conversation: false,
            })
        );
        assert_eq!(named(&runtime), ["p9"]);
        let section = runtime.snapshot.desk_jobs.as_ref().unwrap();
        assert!(section.jobs.is_empty() && section.workers.is_empty());

        // Closed, it stays one of 한눈에's, whose row reads its card.
        assert!(runtime.close_session_thread());
        assert_eq!(named(&runtime), ["p9"]);
        let listed = |runtime: &Runtime| {
            runtime
                .snapshot
                .desk_jobs
                .as_ref()
                .unwrap()
                .glance
                .sessions
                .clone()
        };
        assert_eq!(listed(&runtime), ["p9"]);
        // Its tab closed, the row is gone and so is it from 한눈에, though
        // the store still keeps it until newer sessions push it out.
        runtime.snapshot.navigator.agents.clear();
        runtime.compose_desk_jobs();
        assert!(named(&runtime).is_empty());
        assert!(listed(&runtime).is_empty());
        assert_eq!(runtime.desk.stored.glance.len(), 1);
    }

    /// More sessions of Desk's than 한눈에 keeps: the first refresh keeps
    /// the newest 32, and a refresh after it, with nothing changed, changes
    /// nothing in Desk's store, so nothing goes to save and no session is
    /// pushed out.
    #[test]
    fn a_refresh_with_more_desk_sessions_than_glance_keeps_changes_nothing_again() {
        let root = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..34).map(|at| format!("b{at}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut runtime = desk(root.path(), &names);
        runtime.start_test_desk();
        runtime.snapshot.navigator.agents =
            (0..34).map(|at| row(&format!("p{at}"), "done")).collect();
        runtime.refresh_desk_jobs();
        assert_eq!(
            runtime.desk.stored.glance.len(),
            crate::desk::MAX_GLANCE_SESSIONS
        );
        let stored = runtime.desk.stored.clone();
        for _ in 0..3 {
            runtime.refresh_desk_jobs();
            assert_eq!(runtime.desk.stored, stored, "a refresh changed the store");
        }
    }

    /// A session Desk just started is one of 한눈에's when its pane first
    /// shows, even when the list is full and a session opened since its
    /// start is newer: the oldest ended one makes room for it.
    #[test]
    fn a_desk_session_first_seen_after_a_newer_open_joins_a_full_glance() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["b0"]);
        runtime.start_test_desk();
        let reserved = runtime.desk_spawns()[0].reserved_at_unix_ms;
        assert!(reserved > 0, "the fixture's clock starts past zero");
        let max = crate::desk::MAX_GLANCE_SESSIONS as u64;
        // One kept before Desk reserved its spawn, the rest opened beside
        // Desk after it, the newest last.
        runtime.desk.stored.keep_glance("q1", reserved - 1);
        for at in 2..max {
            runtime
                .desk
                .stored
                .keep_glance(&format!("q{at}"), reserved + at);
        }
        runtime.desk.stored.keep_glance("newer", reserved + 1_000);
        runtime.snapshot.navigator.agents = vec![row("p0", "working")];

        runtime.refresh_desk_jobs();
        let kept: Vec<&str> = runtime
            .desk
            .stored
            .glance
            .iter()
            .map(|kept| kept.pane_id.as_str())
            .collect();
        assert_eq!(kept.len(), max as usize);
        assert!(kept.contains(&"p0"), "{kept:?}");
        assert!(!kept.contains(&"q1"), "the oldest ended one made room");
        assert_eq!(kept.last(), Some(&"newer"));
    }

    /// A session on a connected device, opened beside Desk, is one of
    /// 한눈에's as this machine's is: its row is the device's.
    #[test]
    fn a_device_session_opened_beside_desk_is_kept_in_glance() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        let pane = "remote:device-1:pane:p5";
        runtime
            .snapshot
            .status
            .remote
            .push(crate::model::RemoteStatusSnapshot {
                target_id: "device-1".into(),
                state: "connected".into(),
                message: None,
                session: Some(crate::model::RemoteSessionSnapshot {
                    workspaces: Vec::new(),
                    agents: vec![row(pane, "working")],
                    active_tab_ids: Default::default(),
                    focused_workspace_id: None,
                    focused_checkout_id: None,
                    focused_tab_id: None,
                    focused_pane_id: None,
                    pane_layouts: Vec::new(),
                    pane_hook_tokens: Default::default(),
                    issue_tokens: Default::default(),
                    issue_links: Default::default(),
                }),
                files: crate::model::RemoteFileListSnapshot::idle(),
                catalog: Default::default(),
                unreachable_since_unix_ms: None,
            });
        assert!(runtime.desk_glance_opened(pane));
        assert_eq!(runtime.desk.stored.glance[0].pane_id, pane);
        // B7/B20: the general session menu also includes a device's rows.
        assert_eq!(runtime.desk_mentions().sessions[0].id, pane);
    }

    /// 한눈에's cap lets an ended session go before one at work (engineering
    /// principle 15): with 32 kept, alternately working and done, the next
    /// one opened beside Desk takes the oldest done one's place, and the
    /// oldest working one stays.
    #[test]
    fn a_full_glance_makes_room_with_its_oldest_ended_session() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        let max = crate::desk::MAX_GLANCE_SESSIONS;
        runtime.snapshot.navigator.agents = (0..=max)
            .map(|at| {
                row(
                    &format!("p{at}"),
                    if at % 2 == 0 { "working" } else { "done" },
                )
            })
            .collect();
        let open = |runtime: &mut Runtime, pane: &str| {
            assert!(runtime.open_session_thread(
                crate::runtime::session_thread::ThreadOpenPayload {
                    pane_id: pane.into(),
                    pane_conversation: false,
                }
            ));
            assert!(runtime.close_session_thread());
        };
        for at in 0..max {
            open(&mut runtime, &format!("p{at}"));
        }
        runtime.compose_desk_jobs();
        assert_eq!(runtime.desk.stored.glance.len(), max);

        open(&mut runtime, &format!("p{max}"));
        let kept: Vec<&str> = runtime
            .desk
            .stored
            .glance
            .iter()
            .map(|kept| kept.pane_id.as_str())
            .collect();
        assert_eq!(kept.len(), max);
        assert!(kept.contains(&"p0"), "the oldest working one stays");
        assert!(!kept.contains(&"p1"), "the oldest done one went");
        assert_eq!(kept.last(), Some(&format!("p{max}").as_str()));
    }

    #[test]
    fn a_queued_spawn_s_card_is_drawn_with_its_answer_and_the_screen_is_told() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        behind_a_start(&mut runtime, "z");
        let told = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&told);
        runtime.desk.handle = Some(DeskHandle {
            runtime: std::sync::Weak::new(),
            notifier: crate::handle::ChangeNotifier::announcing(move || {
                counted.fetch_add(1, Ordering::SeqCst);
            }),
        });

        let answer = admit(&mut runtime, "b").expect("queued");
        assert_eq!(answer["position"], 1);
        let cards = &runtime.snapshot.desk_jobs.as_ref().expect("the cards").jobs;
        let queued = cards
            .iter()
            .find(|job| job.id == "intent-b")
            .expect("the queued card, before any refresh");
        assert_eq!(
            (queued.state, queued.queue_position),
            (DeskJobState::Queued, Some(1))
        );
        assert_eq!(told.load(Ordering::SeqCst), 0, "told after the lock");
        runtime.desk_queued_after().expect("Desk's handle")(&mut Ok(answer));
        assert_eq!(told.load(Ordering::SeqCst), 1);
    }

    /// Mockup v3 section 8: a session Desk started, or a start that was
    /// refused, stands in its turn where it came among the turn's calls and
    /// words, so the screen draws it there and not above the turn.
    #[test]
    fn a_turn_s_reply_keeps_where_each_session_it_started_came() {
        use super::super::{DeskEvent, Order, SeatOrder, SeatReport, TurnOutcome};
        use crate::model::DeskTurnLine;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = super::super::tests::runtime(root.path());
        assert!(
            runtime
                .desk_event(DeskEvent::decode("desk_select", json!({"agent": "claude"})).unwrap())
        );
        assert!(super::super::tests::say(
            &mut runtime,
            json!({"text": "start two"})
        ));
        let tag = std::iter::from_fn(|| received.try_recv().ok())
            .find_map(|order| match order {
                Order::Seat(_, SeatOrder::Send(send)) => Some(send.tag),
                _ => None,
            })
            .expect("a Send order");
        let call = crate::desk::kept_call(
            &json!({"toolCallId": "t1", "title": "Bash", "kind": "execute", "status": "completed",
                "rawInput": {"command": "hide agent spawn --intent a"}}),
            1,
        );
        runtime.test_seat_report(SeatReport::Call {
            tag,
            call: call.clone(),
        });
        runtime.desk_spawn_answered(
            spawn_command("a", None),
            runtime.test_seated_thread(),
            &mut Ok(json!({"id": "agent-1"})),
        );
        runtime.test_seat_report(SeatReport::Text {
            tag,
            text: "one started".into(),
        });
        runtime.desk_spawn_answered(
            spawn_command("b", None),
            runtime.test_seated_thread(),
            &mut Err("parent_unavailable".into()),
        );
        runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Done,
        });

        let items = runtime.desk.test_items();
        let card = |intent: &str| {
            items
                .iter()
                .find_map(|item| match item {
                    DeskItem::Job { id, job_id } if job_id == intent => Some(*id),
                    _ => None,
                })
                .expect("its card")
        };
        let Some(DeskItem::Reply { lines, .. }) = items.last() else {
            panic!("the turn's reply comes last");
        };
        assert_eq!(
            lines,
            &[
                DeskTurnLine::Tool { at: 0, call },
                DeskTurnLine::Item {
                    at: 0,
                    id: card("intent-a")
                },
                DeskTurnLine::Item {
                    at: "one started".len(),
                    id: card("intent-b")
                },
            ]
        );
    }

    /// A row of session `session` in `pane`, asking or working or at rest.
    pub(in crate::runtime::desk) fn session_row(
        pane: &str,
        session: &str,
        asking: bool,
        working: bool,
    ) -> SidebarAgentSnapshot {
        let mut row = row(pane, if working { "working" } else { "done" });
        row.session_id = Some(session.into());
        row.state.asking = asking;
        row.state.working = working;
        row
    }

    pub(in crate::runtime::desk) fn thread_row(
        runtime: &Runtime,
        thread: u64,
    ) -> crate::model::DeskThreadRow {
        let section = runtime.snapshot.desk_threads.as_deref().expect("threads");
        section
            .rows
            .iter()
            .find(|row| row.number == thread)
            .cloned()
            .expect("its row")
    }

    /// Review S2, S3 (D-28): a thread reads the sessions it started by
    /// intent, past the newest cards Desk's section keeps, and its row and
    /// the counts follow one as it works and comes to rest, the row's `rev`
    /// moving each time so a window holding the thread reads its tabs again,
    /// and not when nothing moved.
    #[test]
    fn a_thread_s_row_follows_a_session_it_started_past_the_cards_cap() {
        use crate::model::DeskThreadState;
        let root = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..MAX_CARDS + 6).map(|at| format!("b{at}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut runtime = desk(root.path(), &names);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk_thread_spawned(thread, "intent-b0");
        let read = |runtime: &Runtime| {
            let row = thread_row(runtime, thread);
            let counts = runtime.snapshot.desk_threads.as_deref().unwrap().counts;
            (row.state, counts.asking, counts.active, row.rev)
        };

        runtime.snapshot.navigator.agents = vec![session_row("p0", "s-b0", false, true)];
        runtime.refresh_desk_jobs();
        assert!(
            !runtime
                .desk_jobs()
                .iter()
                .any(|card| card.id == "intent-b0"),
            "the section's cards leave it out"
        );
        let (state, asking, active, working) = read(&runtime);
        assert_eq!((state, asking, active), (DeskThreadState::Working, 0, 1));
        runtime.refresh_desk_jobs();
        assert_eq!(read(&runtime).3, working, "nothing moved");

        runtime.snapshot.navigator.agents = vec![session_row("p0", "s-b0", false, false)];
        runtime.refresh_desk_jobs();
        let (state, asking, active, rested) = read(&runtime);
        assert_eq!((state, asking, active), (DeskThreadState::Done, 0, 0));
        assert!(rested > working);
    }

    /// Operator decision 2026-12-10 (thread #85): a thread stands in one of
    /// the sidebar's groups, as a session's row does. Its finished reply not
    /// read stands over a session it started at work, as a session's
    /// finished turn stands over its children, so it is among 읽을 것 alone
    /// and counted there once, its bot's counts the same; read, it is among
    /// 작업 중 again.
    #[test]
    fn a_finished_reply_over_a_session_at_work_is_to_read_and_not_working() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["b0"]);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk_thread_spawned(thread, "intent-b0");
        runtime.snapshot.navigator.agents = vec![session_row("p0", "s-b0", false, true)];
        runtime.refresh_desk_jobs();
        let groups = |runtime: &Runtime| {
            let section = runtime.snapshot.desk_threads.as_deref().unwrap();
            let bots = section.bots.iter().fold((0, 0, 0), |sum, of| {
                (
                    sum.0 + of.counts.asking,
                    sum.1 + of.counts.reads,
                    sum.2 + of.counts.active,
                )
            });
            let counts = (
                section.counts.asking,
                section.counts.reads,
                section.counts.active,
            );
            assert_eq!(bots, counts, "a bot counts its own threads alike");
            (section.reads.clone(), section.active.clone(), counts)
        };
        assert_eq!(groups(&runtime), (vec![], vec![thread], (0, 0, 1)));

        runtime.test_thread_reply(thread, 1);
        runtime.test_thread_judged(thread, crate::labels::analysis::LabelEnd::Done);
        assert_eq!(groups(&runtime), (vec![thread], vec![], (0, 1, 0)));

        runtime
            .desk
            .threads
            .line_mut(thread)
            .expect("a thread")
            .seen = 1;
        runtime.compose_desk_threads();
        assert_eq!(groups(&runtime), (vec![], vec![thread], (0, 0, 1)));
    }

    /// Operator 2026-12-04 (review of mission-124 polish, round 3): the
    /// session a conversation is open on carries, past the cards' cap and
    /// whatever the thread rows hold, the thread whose line started it and
    /// that thread's bot, so its record opens with that bot's task; an
    /// ordinary session's card names none.
    #[test]
    fn the_open_session_past_the_cards_cap_names_the_thread_that_started_it() {
        let root = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..MAX_CARDS + 6).map(|at| format!("b{at}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut runtime = desk(root.path(), &names);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk_thread_spawned(thread, "intent-b0");
        runtime.snapshot.navigator.agents = vec![
            session_row("p0", "s-b0", false, false),
            // No session any thread started: the fixture's spawns hold p0 to p69.
            session_row("p99", "s-own", false, false),
        ];
        runtime.refresh_desk_jobs();
        assert!(
            !runtime
                .desk_jobs()
                .iter()
                .any(|card| card.pane_id.as_deref() == Some("p0")),
            "the section's cards leave it out"
        );
        let opened = |runtime: &mut Runtime, pane: &str| {
            assert!(runtime.open_session_thread(
                crate::runtime::session_thread::ThreadOpenPayload {
                    pane_id: pane.into(),
                    pane_conversation: true,
                }
            ));
            let card = runtime
                .snapshot
                .desk_jobs
                .as_ref()
                .unwrap()
                .named
                .iter()
                .find(|card| card.pane_id.as_deref() == Some(pane))
                .cloned()
                .unwrap();
            (card.thread, card.bot)
        };
        let bot = runtime.desk_thread_bot(thread);
        assert!(bot.is_some());
        assert_eq!(opened(&mut runtime, "p0"), (Some(thread), bot));
        assert_eq!(opened(&mut runtime, "p99"), (None, None));
    }

    #[test]
    fn a_recent_mention_keeps_the_open_session_origin_past_both_windows() {
        let root = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..=MAX_CARDS).map(|at| format!("b{at}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut runtime = desk(root.path(), &names);
        runtime.start_test_desk();
        let origin = runtime.test_thread();
        runtime.desk_thread_spawned(origin, "intent-b0");
        for _ in 0..crate::model::DESK_THREAD_ROWS {
            runtime.test_new_thread();
        }
        let conversation = runtime.test_conversation();
        let id = conversation.next_id();
        conversation.push(DeskItem::Reply {
            end: None,
            id,
            agent: hide_desk::AdapterId::CLAUDE,
            text: "@session(p0 old-job)".into(),
            at_ms: 0,
            state: crate::model::DeskReplyState::Done,
            thought_ms: None,
            lines: Vec::new(),
            lines_cut: 0,
            compactions: Vec::new(),
            wake: false,
            steps: crate::model::OldSteps,
            mentions: vec![crate::model::DeskSessionChip {
                pane_id: "p0".into(),
                name: "old-job".into(),
                agent_kind: None,
                mark: None,
            }],
            missions: Vec::new(),
            automations: Vec::new(),
            files: Vec::new(),
            automation_drafts: Vec::new(),
            told_threads: Vec::new(),
            changed_automations: Vec::new(),
            bot: None,
        });
        runtime.snapshot.navigator.agents = vec![session_row("p0", "s-b0", false, false)];
        runtime.refresh_desk_jobs();
        runtime.compose_desk_threads();

        let jobs = runtime.snapshot.desk_jobs.as_deref().unwrap();
        assert!(
            !jobs
                .jobs
                .iter()
                .any(|card| card.pane_id.as_deref() == Some("p0"))
        );
        assert!(
            jobs.named
                .iter()
                .any(|card| card.pane_id.as_deref() == Some("p0"))
        );
        let threads = runtime.snapshot.desk_threads.as_deref().unwrap();
        assert!(threads.more && !threads.rows.iter().any(|row| row.number == origin));
        let bot = runtime
            .desk_thread_bot(origin)
            .expect("the originating bot");

        assert!(
            runtime.open_session_thread(crate::runtime::session_thread::ThreadOpenPayload {
                pane_id: "p0".into(),
                pane_conversation: true,
            })
        );
        let cards: Vec<_> = runtime
            .snapshot
            .desk_jobs
            .as_deref()
            .unwrap()
            .named
            .iter()
            .filter(|card| card.pane_id.as_deref() == Some("p0"))
            .map(|card| (card.thread, card.bot.as_deref()))
            .collect();
        assert_eq!(cards, [(Some(origin), Some(bot.as_str()))]);
    }

    /// Operator 2026-12-03: a session whose own turn ended while its
    /// children or its subagents still work is work in progress, as every
    /// parent row reads it (`has_work_in_progress`), so its thread stays
    /// working and never draws the resting ring meanwhile.
    #[test]
    fn a_thread_and_its_session_s_card_stay_working_while_its_turn_children_or_subagents_work() {
        use crate::model::DeskThreadState;
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["b0"]);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk_thread_spawned(thread, "intent-b0");
        let state = |runtime: &mut Runtime, row: SidebarAgentSnapshot| {
            runtime.snapshot.navigator.agents = vec![row];
            runtime.refresh_desk_jobs();
            thread_row(runtime, thread).state
        };

        let mut children = session_row("p0", "s-b0", false, false);
        children.children_moving = true;
        assert_eq!(state(&mut runtime, children), DeskThreadState::Working);
        let mut subagents = session_row("p0", "s-b0", false, false);
        subagents.subagents = 2;
        assert_eq!(state(&mut runtime, subagents), DeskThreadState::Working);
        // Its own turn works while a file it opened waits to be seen, so its
        // row stands in Needs You: the thread and the session's card both read
        // it working, and 개요 lists it at work, not behind 끝남.
        let mut looking = session_row("p0", "s-b0", false, false);
        looking.group = "needs_you".into();
        looking.turn.phase = crate::model::TurnPhase::Working;
        assert_eq!(state(&mut runtime, looking), DeskThreadState::Working);
        let card = runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].clone();
        assert_eq!(card.activity, Some(DeskJobActivity::Working));
        let rested = session_row("p0", "s-b0", false, false);
        assert_eq!(state(&mut runtime, rested), DeskThreadState::Done);
        let card = runtime.snapshot.desk_jobs.as_ref().unwrap().jobs[0].clone();
        assert_eq!(card.activity, Some(DeskJobActivity::Done));
    }

    /// Review round 2, S3 (D-16, D-28): a spawn queued behind a start
    /// makes its thread work at once, a cancel takes it out of the row's
    /// sessions and a requeue puts it back, each with no refresh between;
    /// another thread asking for the same intent is refused, never handed
    /// its place or its session, and its own intent queues as its own
    /// (PRD Hide Bot 2 B34, review round 1, S5).
    #[test]
    fn a_queued_spawn_works_its_thread_at_once_and_stays_the_thread_s_that_asked() {
        use super::super::{DeskEvent, JobPayload};
        use crate::model::DeskThreadState;
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        behind_a_start(&mut runtime, "z");
        let thread = runtime.test_thread();
        let read = |runtime: &Runtime, thread: u64| {
            let row = thread_row(runtime, thread);
            (row.state, row.sessions)
        };
        let job = |id: &str| JobPayload { id: id.into() };

        assert_eq!(admit(&mut runtime, "c").unwrap()["position"], 1);
        assert_eq!(read(&runtime, thread), (DeskThreadState::Working, 1));
        assert!(runtime.desk_event(DeskEvent::JobCancel(job("intent-c"))));
        assert_eq!(read(&runtime, thread), (DeskThreadState::Done, 0));
        assert!(runtime.desk_event(DeskEvent::JobRequeue(job("intent-c"))));
        assert_eq!(read(&runtime, thread), (DeskThreadState::Working, 1));

        let other = runtime.test_new_thread();
        runtime.desk.test_seat_mut().thread = Some(other);
        assert_eq!(
            try_admit(&mut runtime, "c"),
            Err("desk_intent_taken".into())
        );
        assert_eq!(runtime.desk_intent_thread("intent-c"), Some(thread));
        assert_eq!(admit(&mut runtime, "d").unwrap()["position"], 2);
        assert_eq!(runtime.desk_intent_thread("intent-d"), Some(other));
        runtime.compose_desk_sections();
        assert_eq!(read(&runtime, other).1, 1);
        assert_eq!(read(&runtime, thread).1, 1);

        runtime.desk.test_seat_mut().thread = Some(thread);
        assert_eq!(
            admit(&mut runtime, "c").unwrap()["position"],
            1,
            "the thread that holds it asks again as before"
        );
    }

    /// Review round 1, S5 (B34): with a place free, an intent another
    /// thread started, or one Hide Bot's shared identity started before
    /// threads were parents, is refused before the ledger is asked; a new
    /// intent goes to the ledger as the calling thread's.
    #[test]
    fn with_a_place_free_another_threads_intent_is_refused_and_a_new_one_is_its_own() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        runtime.start_test_desk();
        let first = runtime.test_seated_thread().expect("seated");
        assert_eq!(
            try_admit(&mut runtime, "a"),
            Err("desk_intent_taken".into()),
            "Hide Bot's shared identity holds it"
        );
        assert_eq!(admit(&mut runtime, "b"), None, "admitted to the ledger");
        assert_eq!(runtime.desk_intent_thread("intent-b"), Some(first));

        let second = runtime.test_new_thread();
        runtime.desk.test_seat_mut().thread = Some(second);
        assert_eq!(
            try_admit(&mut runtime, "b"),
            Err("desk_intent_taken".into())
        );
        assert_eq!(admit(&mut runtime, "e"), None);
        assert_eq!(runtime.desk_intent_thread("intent-e"), Some(second));

        runtime.desk.test_seat_mut().thread = Some(first);
        assert_eq!(admit(&mut runtime, "b"), None, "its own again");

        // A start Hide Bot's queue kept from before threads were parents
        // waits under no thread: its place and its start stay its own.
        runtime.desk.stored.queue.push(crate::desk::QueuedJob {
            intent: "intent-q".into(),
            command: spawn_command("q", None),
            queued_at_ms: 1,
            state: QueuedState::Waiting,
            code: None,
        });
        assert_eq!(
            try_admit(&mut runtime, "q"),
            Err("desk_intent_taken".into())
        );
        assert_eq!(runtime.desk_intent_thread("intent-q"), None);
    }

    /// Review S3 (D-28, B13, B15): a thread keeps the session it started
    /// once its row was seen, so after the ledger let the spawn go and the
    /// session woke in another pane, its row, its tab and `read {pane}`
    /// find it there by the session's identity, not by the pane it ran in.
    #[test]
    fn a_thread_finds_its_session_by_identity_after_the_ledger_let_its_spawn_go() {
        use crate::model::{DESK_THREAD_PAGE_BYTES, DeskThreadState};
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &["a"]);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk_thread_spawned(thread, "intent-a");
        runtime.snapshot.navigator.agents = vec![session_row("p0", "s-a", false, true)];
        runtime.refresh_desk_jobs();
        let kept = |runtime: &Runtime| {
            let line = runtime.desk.threads.line(thread).unwrap();
            let named = line.spawned[0]
                .session
                .clone()
                .expect("its session is kept");
            (named.pane_id, named.session.session_id)
        };
        assert_eq!(kept(&runtime), ("p0".to_owned(), "s-a".to_owned()));

        runtime.delivery_ledger = Ok(Arc::new(Ledger::default()));
        runtime.snapshot.navigator.agents = vec![
            session_row("p0", "s-other", false, false),
            session_row("p7", "s-a", false, true),
        ];
        runtime.refresh_desk_jobs();
        assert_eq!(thread_row(&runtime, thread).state, DeskThreadState::Working);
        assert_eq!(runtime.desk_pane_thread("p7"), Some(thread));
        assert_eq!(runtime.desk_pane_thread("p0"), None);
        let read = serde_json::from_value(json!({"thread": thread})).unwrap();
        let page = runtime
            .desk_thread_page(&read, DESK_THREAD_PAGE_BYTES)
            .unwrap();
        assert_eq!(page.spawned[0].job_id, "intent-a");
        assert_eq!(page.spawned[0].pane_id.as_deref(), Some("p7"));
        // The paths `hide thread read` reads a session's line from
        // (hided `thread_cli`).
        let wire = serde_json::to_value(&page).unwrap();
        let tab = &wire["spawned"][0];
        assert_eq!(tab["job_id"], "intent-a");
        assert_eq!(
            (
                tab["card"]["state"].clone(),
                tab["card"]["activity"].clone()
            ),
            (json!("open"), json!("working"))
        );
        assert!(tab["card"]["title"].is_string());
        assert_eq!(kept(&runtime), ("p7".to_owned(), "s-a".to_owned()));
    }

    /// Review round 2, S7 (B20): a session the first post names has its
    /// card on the page, as one a later line names does.
    #[test]
    fn a_session_the_first_post_names_has_its_card_on_the_page() {
        use crate::model::{DESK_THREAD_PAGE_BYTES, DeskMention, DeskMentionKind};
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        runtime.start_test_desk();
        let thread = runtime.test_thread();
        runtime.desk.threads.body_mut(thread).unwrap().head.mentions = vec![DeskMention {
            kind: DeskMentionKind::Session,
            id: "p3".into(),
            name: "login".into(),
        }];
        runtime.snapshot.navigator.agents = vec![session_row("p3", "s-login", false, true)];
        let read = serde_json::from_value(json!({"thread": thread})).unwrap();
        let page = runtime
            .desk_thread_page(&read, DESK_THREAD_PAGE_BYTES)
            .unwrap();
        let panes: Vec<Option<&str>> = page
            .cards
            .iter()
            .map(|card| card.pane_id.as_deref())
            .collect();
        assert_eq!(panes, vec![Some("p3")]);
    }

    #[test]
    fn a_project_in_the_at_menu_is_named_by_its_primary_checkout_s_path() {
        use crate::runtime::tests::{checkout, workspace};
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        let mut linked = checkout("w-repo", "c-linked", "/work/repo-fix", None);
        linked.is_worktree = true;
        let mut primary = checkout("w-repo", "c-primary", "/work/repo-home", None);
        primary.is_primary = true;
        let mut repo = workspace("w-repo", "repo", "/work/repo", vec![linked, primary]);
        repo.is_git = true;
        let notes = checkout("w-notes", "c-notes", "/work/notes", None);
        let folder = workspace("w-notes", "notes", "/work/notes", vec![notes]);
        runtime.snapshot.navigator.workspaces = vec![repo, folder];

        let projects = runtime.desk_mentions().projects;
        let named: Vec<_> = projects
            .iter()
            .map(|project| (project.id.as_str(), project.name.as_str()))
            .collect();
        assert_eq!(
            named,
            [("/work/repo-home", "repo"), ("/work/notes", "notes")]
        );
    }

    /// A row on pane `pane` under `parent`, whose lineage starts at `path`.
    fn lineage_row(pane: &str, parent: Option<&str>, path: &[&str]) -> SidebarAgentSnapshot {
        let mut row = row(pane, "working");
        row.identity_label = pane.to_uppercase();
        row.workspace_label = "repo".into();
        row.lineage_parent_pane_id = parent.map(str::to_owned);
        row.lineage_path_pane_ids = path.iter().map(|one| (*one).to_owned()).collect();
        row
    }

    #[test]
    fn the_at_menu_folds_a_session_under_its_parent_with_its_project_and_branch() {
        use crate::runtime::tests::{checkout, pane, workspace};
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        let mut fix = checkout(
            "w-repo",
            "c-fix",
            "/work/repo-fix",
            Some(pane("p2", "/work/repo-fix")),
        );
        fix.branch = Some("fix-menu".into());
        let home = checkout(
            "w-repo",
            "c-home",
            "/work/repo",
            Some(pane("p1", "/work/repo")),
        );
        runtime.snapshot.navigator.workspaces =
            vec![workspace("w-repo", "repo", "/work/repo", vec![fix, home])];
        runtime.snapshot.navigator.agents = vec![
            lineage_row("p1", None, &[]),
            lineage_row("p2", Some("p1"), &["p1"]),
            // Its parent is no row of the list, so it stands as a root.
            lineage_row("p3", Some("gone"), &[]),
        ];

        let sessions = runtime.desk_mentions().sessions;
        let read: Vec<_> = sessions
            .iter()
            .map(|one| {
                (
                    one.id.as_str(),
                    one.parent.as_deref(),
                    one.project.as_str(),
                    one.branch.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                ("p1", None, "repo", None),
                ("p2", Some("p1"), "repo", Some("fix-menu")),
                ("p3", None, "repo", None),
            ]
        );
    }

    #[test]
    fn the_at_menu_lists_the_first_fifty_parents_with_their_children() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        let mut rows: Vec<_> = (0..=MENTION_PARENTS)
            .map(|index| lineage_row(&format!("r{index}"), None, &[]))
            .collect();
        rows.push(lineage_row("first-child", Some("r0"), &["r0"]));
        rows.push(lineage_row(
            "late-child",
            Some(&format!("r{MENTION_PARENTS}")),
            &[&format!("r{MENTION_PARENTS}")],
        ));
        runtime.snapshot.navigator.agents = rows;

        let sessions = runtime.desk_mentions().sessions;
        let ids: HashSet<&str> = sessions.iter().map(|one| one.id.as_str()).collect();
        assert_eq!(
            sessions.iter().filter(|one| one.parent.is_none()).count(),
            MENTION_PARENTS
        );
        assert!(ids.contains("first-child"));
        assert!(!ids.contains("late-child"));
        assert!(!ids.contains(format!("r{MENTION_PARENTS}").as_str()));
    }

    #[test]
    fn a_job_line_is_added_once_and_a_handoff_line_each_time() {
        let root = tempfile::tempdir().unwrap();
        let mut runtime = desk(root.path(), &[]);
        let job = || DeskItem::Job {
            id: 0,
            job_id: "intent-a".into(),
        };
        assert!(test_line(&mut runtime, job()));
        assert!(!test_line(&mut runtime, job()));
        let handed = || DeskItem::Handed {
            thread: None,
            id: 0,
            agent_id: "agent-3".into(),
            pane_id: "p3".into(),
            name: "fixer".into(),
            project: Some("herdr-ide".into()),
            letter_kind: "request".into(),
            line: "check the dark capture".into(),
            body: String::new(),
            letter_id: None,
            read: false,
            agent_kind: None,
            mark: None,
        };
        assert!(test_line(&mut runtime, handed()));
        assert!(test_line(&mut runtime, handed()));
        assert_eq!(runtime.desk.test_items().len(), 3);
    }
}

#[cfg(test)]
mod failed_start_tests;
