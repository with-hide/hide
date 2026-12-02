//! A Hide Bot thread as the parent of the sessions it starts (PRD Hide Bot 2
//! D-22, D-33, D-34, D-41): which rows are its work, what of theirs it owes
//! an answer (their letters, their asks), when that wakes it, what its next
//! turn reads, and when the operator gets the thread's own Needs You line.
//!
//! The coordination ledger is the one parent: a session the thread started
//! under itself names the thread's registration (`hide:thread:<n>`) as its
//! parent, so its letters, its lineage and the spawn cap are the ledger's as
//! for a pane parent (`coordination::ParentSeat`). A thread has no pane, so
//! the row lineage draws its sessions as roots the bot keeps
//! (`Ownership::Bot`): nothing on those rows calls the operator, and no
//! grace raises them, since a root has no parent row to give a minute to.
//! What they ask calls the thread instead, here: a letter to it awaiting
//! intake, or a root of its work asking (its own question, approval or
//! block, or a raise from a session it delegated, which asked its own pane
//! parent first). Each wakes a thread at rest, waits behind a turn under way
//! or the seat line, and is read with a post of the operator's that waits.
//!
//! What is owed is read from the ledger and the rows, never stored: the
//! ledger keeps the letters across a restart (B33), and what a turn already
//! read (`Told`) is memory only, so after a restart a thread reads its open
//! letters and asks once more.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::json;

use super::super::Runtime;
use super::threads::Facts;
use crate::coordination::started::BotWork;
use crate::delivery::Actor;
use crate::delivery::mailbox::Command;
use crate::desk::thread_store::ThreadLine;
use crate::model::{DeskItem, SidebarAgentSnapshot};

/// Letters a turn reads at most, past which the rest wait for the next
/// turn: what one bundle confirms (`delivery::BUNDLE_LETTERS`).
const LETTERS_PER_TURN: usize = crate::delivery::BUNDLE_LETTERS;

/// What each thread owes its sessions, as the ledger and the rows read
/// last, and what its turns already read.
#[derive(Default)]
pub(super) struct Parent {
    /// Letters to each thread awaiting intake, oldest first.
    letters: BTreeMap<u64, Vec<Owed>>,
    /// Letters each thread took in and still owes an answer to (a
    /// `request` or a `block` whose answer wait stands), oldest first.
    unanswered: BTreeMap<u64, Vec<Owed>>,
    /// What the roots of each thread's work ask now.
    asks: BTreeMap<u64, Vec<SessionAsk>>,
    /// What each thread's turns already read; memory only.
    told: BTreeMap<u64, Told>,
    /// Threads whose body is being read off the lock for their letters.
    loading: BTreeSet<u64>,
}

/// One letter a thread is owed, as the ledger names it.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Owed {
    id: String,
    kind: String,
    at_ms: u64,
    from: String,
}

impl Owed {
    /// A progress letter never wakes a thread; it is read with the next
    /// turn that starts for another reason (B16).
    fn wakes(&self) -> bool {
        self.kind != "progress"
    }
}

/// One ask of a root of a thread's work.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SessionAsk {
    /// Names one ask: a new question, a new block or another raise on the
    /// same session is another key, so a turn reads each once.
    key: (String, u64, usize),
    agent_id: String,
    pane_id: String,
    name: String,
    /// A sign-in or a permission step: the operator's alone (B17).
    human: bool,
    /// One line of what it asks, for the operator's line.
    line: String,
    since_ms: u64,
}

#[derive(Default)]
struct Told {
    letters: BTreeSet<String>,
    asks: BTreeSet<(String, u64, usize)>,
}

/// What a thread's next turn reads besides the operator's post: the words
/// before the post, and what it is to confirm and remember once read.
pub(super) struct Fold {
    pub(super) text: String,
    pub(super) letters: Vec<String>,
    asks: Vec<(String, u64, usize)>,
}

impl Runtime {
    /// The registrations Hide Bot's threads keep now: none while Hide Bot
    /// is off (D-35: its sessions' questions are the operator's then), and
    /// none at or below a session that conducts a mission, which is the
    /// operator's from then (D-39, B43).
    pub(in crate::runtime) fn bot_work_kept(&self) -> Vec<&BotWork> {
        let work = &self.hide_started.bot_work;
        if work.is_empty() || !self.desk.stored.settings.enabled {
            return Vec::new();
        }
        let conductors: Vec<&crate::missions::Conductor> = self
            .missions
            .book
            .missions
            .iter()
            .map(|mission| &mission.conductor)
            .collect();
        let conducts = |work: &BotWork| {
            conductors
                .iter()
                .any(|conductor| match conductor.agent_id.as_deref() {
                    Some(id) => id == work.agent_id,
                    None => {
                        conductor.actor.pane_id == work.pane_id
                            && work.session.is_some()
                            && work.session == conductor.actor.session
                    }
                })
        };
        let by_id: HashMap<&str, &BotWork> = work
            .iter()
            .map(|work| (work.agent_id.as_str(), work))
            .collect();
        work.iter()
            .filter(|work| {
                let mut at = Some(*work);
                for _ in 0..by_id.len() {
                    let Some(here) = at else {
                        return true;
                    };
                    if conducts(here) {
                        return false;
                    }
                    at = by_id.get(here.parent.as_str()).copied();
                }
                true
            })
            .collect()
    }

    /// Lays on each row the thread whose work it is (`bot_thread`), by its
    /// pane and the session its registration holds, so an agent that took
    /// the pane later is not the thread's.
    pub(in crate::runtime) fn lay_bot_work(&self, agents: &mut [SidebarAgentSnapshot]) {
        let kept = self.bot_work_kept();
        for agent in agents {
            agent.bot_thread = kept
                .iter()
                .find(|work| {
                    work.pane_id == agent.pane_id
                        && work.session.is_some()
                        && work.session == agent.lineage_session
                })
                .map(|work| work.thread);
        }
    }

    /// The registration of thread `thread`'s work whose pane is the one
    /// `key` names, as a pane command reads it on `device`: the one rule
    /// that lets the thread's agent type into a session's prompt (D-34),
    /// its whole work and nothing else, never a mission's Conductor or its
    /// workers, never a shell.
    pub(in crate::runtime) fn desk_thread_work_in(
        &self,
        thread: u64,
        device: &str,
        key: &str,
    ) -> Option<&BotWork> {
        let node = self.node.as_str();
        let pane = crate::address::named_pane_id(node, device, key);
        self.bot_work_kept().into_iter().find(|work| {
            work.thread == thread && crate::address::same_pane(node, node, &work.pane_id, &pane)
        })
    }

    /// A send the thread's agent typed into one of its sessions' panes
    /// (D-34): one line of what it typed stays in the thread (B17).
    pub(crate) fn desk_answered_line(
        &mut self,
        thread: u64,
        agent_id: &str,
        pane: &str,
        sent: &str,
    ) -> bool {
        let name = self
            .agent_rows()
            .find(|row| row.pane_id == pane)
            .map(|row| row.identity_label.clone())
            .unwrap_or_else(|| pane.to_owned());
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return false;
        };
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Answered {
            id,
            agent_id: agent_id.to_owned(),
            pane_id: pane.to_owned(),
            name,
            sent: crate::desk::cut_text(sent, crate::desk::MAX_ANSWERED_BYTES),
            at_ms: crate::links::now_ms(),
        });
        self.desk_mark_item(thread, id);
        self.desk.threads.changed(thread);
        self.request_republish();
        true
    }

    /// The letters to each thread awaiting intake and those it owes an
    /// answer to, read again when the ledger is installed; true when what a
    /// thread owes moved, so its state and the dispatch follow.
    pub(in crate::runtime) fn desk_note_letters(
        &mut self,
        ledger: &crate::delivery::ledger::Ledger,
    ) -> bool {
        let node = self.node.as_str();
        let mut letters: BTreeMap<u64, Vec<Owed>> = BTreeMap::new();
        let mut unanswered: BTreeMap<u64, Vec<Owed>> = BTreeMap::new();
        for letter in &ledger.letters {
            let Some(thread) = letter
                .recipient
                .desk_thread_number()
                .filter(|_| letter.recipient.device_id == node)
            else {
                continue;
            };
            let owed = || Owed {
                id: letter.id.clone(),
                kind: letter.kind.clone(),
                at_ms: letter.created_at_unix_ms,
                from: letter.sender.pane_id.clone(),
            };
            if letter.awaiting_intake() {
                letters.entry(thread).or_default().push(owed());
            } else if letter.waiting_answer {
                unanswered.entry(thread).or_default().push(owed());
            }
        }
        for list in letters.values_mut().chain(unanswered.values_mut()) {
            list.sort_by_key(|owed| owed.at_ms);
        }
        let parent = &mut self.desk.parent;
        if parent.letters == letters && parent.unanswered == unanswered {
            return false;
        }
        parent.letters = letters;
        parent.unanswered = unanswered;
        // What a letter that left the ledger was told is let go with it.
        for (thread, told) in &mut parent.told {
            let open = parent.letters.get(thread);
            told.letters
                .retain(|id| open.is_some_and(|open| open.iter().any(|owed| &owed.id == id)));
        }
        self.desk_parent_moved();
        true
    }

    /// What the roots of each thread's work ask, read again when the rows
    /// moved; true when it moved, so the threads' state and the dispatch
    /// follow.
    pub(in crate::runtime) fn desk_note_session_asks(&mut self) -> bool {
        let mut asks: BTreeMap<u64, Vec<SessionAsk>> = BTreeMap::new();
        for row in self.agent_rows() {
            let Some(thread) = row.bot_thread.filter(|_| row.lineage_depth == 0) else {
                continue;
            };
            if let Some(ask) = session_ask(row) {
                asks.entry(thread).or_default().push(ask);
            }
        }
        let parent = &mut self.desk.parent;
        if parent.asks == asks {
            return false;
        }
        parent.asks = asks;
        for (thread, told) in &mut parent.told {
            let open = parent.asks.get(thread);
            told.asks
                .retain(|key| open.is_some_and(|open| open.iter().any(|ask| &ask.key == key)));
        }
        self.desk_parent_moved();
        true
    }

    /// What a thread owes moved: its row and the dispatch follow, and a
    /// thread now owed whose body is not in memory has it read.
    fn desk_parent_moved(&mut self) {
        let numbers: Vec<u64> = self
            .desk
            .threads
            .lines()
            .map(|line| line.number)
            .filter(|number| {
                let parent = &self.desk.parent;
                parent.letters.contains_key(number)
                    || parent.unanswered.contains_key(number)
                    || parent.asks.contains_key(number)
                    || parent.told.contains_key(number)
            })
            .collect();
        for number in numbers {
            self.desk.threads.line_changed(number);
        }
        self.desk
            .parent
            .told
            .retain(|_, told| !(told.letters.is_empty() && told.asks.is_empty()));
        self.desk_load_owed_bodies();
        if self.desk_dispatch() {
            self.compose_desk_live();
        }
        self.compose_desk_threads();
    }

    /// Whether thread `line` has something of its sessions it has not read
    /// yet that wakes it: a letter other than progress, or an ask of a root
    /// of its work that is not a person's step.
    pub(super) fn desk_owes(&self, line: &ThreadLine) -> bool {
        let parent = &self.desk.parent;
        let told = parent.told.get(&line.number);
        let letter = parent.letters.get(&line.number).is_some_and(|letters| {
            letters.iter().any(|owed| {
                owed.wakes() && told.is_none_or(|told| !told.letters.contains(&owed.id))
            })
        });
        letter
            || parent.asks.get(&line.number).is_some_and(|asks| {
                asks.iter().any(|ask| {
                    !ask.human && told.is_none_or(|told| !told.asks.contains(&ask.key))
                })
            })
    }

    /// Whether thread `line` can take a turn for its sessions: nothing the
    /// operator alone lifts holds it (a stopped process, its agent's
    /// sign-in, a stop they pressed), and its agent can run.
    pub(super) fn desk_thread_can_move(&self, line: &ThreadLine) -> bool {
        !line.held() && !line.paused && self.desk_thread_blocked(line).is_none()
    }

    /// The one rule `desk_dispatch`, a seat's keep and the waiting state
    /// read: a thread goes when a message of the operator's can go
    /// (`ThreadLine::can_go`), or when its sessions owe it a read and
    /// nothing holds it.
    pub(super) fn desk_goes(&self, line: &ThreadLine) -> bool {
        line.can_go() || (self.desk_owes(line) && self.desk_thread_can_move(line))
    }

    /// The threads whose sessions have a letter or an ask open.
    pub(super) fn desk_owed_threads(&self) -> BTreeSet<u64> {
        let parent = &self.desk.parent;
        parent
            .letters
            .keys()
            .chain(parent.unanswered.keys())
            .chain(parent.asks.keys())
            .copied()
            .collect()
    }

    /// The thread's own Needs You line for its sessions (B17, B19, B45):
    /// a person's step one of them waits on, at once; any of their asks or
    /// unread letters while the thread cannot move; and, at rest, what its
    /// turns read and left open: an ask still standing, a letter still
    /// unanswered. None while a turn runs, the thread waits for a seat or
    /// owes a read, since it will answer then.
    pub(super) fn desk_session_call(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<(SessionCallOf, u64)> {
        let parent = &self.desk.parent;
        let number = line.number;
        let asks = parent.asks.get(&number).map(Vec::as_slice).unwrap_or(&[]);
        if let Some(ask) = asks.iter().find(|ask| ask.human) {
            return Some((SessionCallOf::Ask(ask.clone()), ask.since_ms));
        }
        let letters = parent.letters.get(&number).map(Vec::as_slice).unwrap_or(&[]);
        if !self.desk_thread_can_move(line) {
            if let Some(ask) = asks.first() {
                return Some((SessionCallOf::Ask(ask.clone()), ask.since_ms));
            }
            return letters
                .iter()
                .find(|owed| owed.wakes())
                .map(|owed| (SessionCallOf::Letter(owed.from.clone()), owed.at_ms));
        }
        let rests =
            !facts.turn && line.line_since_ms.is_none() && !line.can_go() && !self.desk_owes(line);
        if !rests {
            return None;
        }
        let told = parent.told.get(&number);
        if let Some(ask) = asks
            .iter()
            .find(|ask| told.is_some_and(|told| told.asks.contains(&ask.key)))
        {
            return Some((SessionCallOf::Ask(ask.clone()), ask.since_ms));
        }
        parent
            .unanswered
            .get(&number)
            .and_then(|unanswered| unanswered.first())
            .map(|owed| (SessionCallOf::Letter(owed.from.clone()), owed.at_ms))
    }

    /// The line `call` gives the thread's Needs You row: who asks and what.
    pub(super) fn desk_session_call_kind(
        &self,
        call: SessionCallOf,
    ) -> crate::model::DeskThreadAskKind {
        match call {
            SessionCallOf::Ask(ask) => crate::model::DeskThreadAskKind::Session {
                name: ask.name,
                pane_id: ask.pane_id,
                line: ask.line,
            },
            SessionCallOf::Letter(pane) => {
                let row = self.agent_rows().find(|row| row.pane_id == pane);
                crate::model::DeskThreadAskKind::Session {
                    name: row
                        .map(|row| row.identity_label.clone())
                        .unwrap_or_else(|| pane.clone()),
                    pane_id: pane,
                    line: String::new(),
                }
            }
        }
    }

    /// What thread `number`'s next turn reads of its sessions: its letters
    /// awaiting intake, in the envelope a hook hands a pane agent, and the
    /// prompt of each root of its work that asks, in the words a pane
    /// parent's note has; each letter read for the first time joins the
    /// conversation as its sender's line. None when it owes nothing.
    pub(super) fn desk_fold(&mut self, number: u64) -> Option<Fold> {
        let parent = &self.desk.parent;
        let letters_open = parent.letters.contains_key(&number);
        let asks: Vec<SessionAsk> = parent
            .asks
            .get(&number)
            .map(|asks| asks.iter().filter(|ask| !ask.human).cloned().collect())
            .unwrap_or_default();
        if !letters_open && asks.is_empty() {
            return None;
        }
        let mut text = String::new();
        let mut letters = Vec::new();
        if letters_open && let Ok(ledger) = self.delivery_state() {
            let thread = Actor::desk_thread(number, self.node.as_str());
            let mut intake = crate::delivery::mailbox::thread_intake(
                &ledger,
                &thread,
                self.interface_language(),
            );
            intake.ids.truncate(LETTERS_PER_TURN);
            if !intake.ids.is_empty() {
                text.push_str(
                    "Letters from your sessions. Answer a question with \
                     `hide letter reply <id> --intent <key> --body <text>`:\n",
                );
                text.push_str(intake.context.trim_start_matches('\n'));
                self.desk_letter_lines(number, &ledger, &intake.ids);
                letters = intake.ids;
            }
        }
        for ask in &asks {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&super::super::blocked_children::prompt_note(
                &ask.name,
                &ask.pane_id,
                super::super::blocked_children::NoteThen::Thread,
            ));
            text.push('\n');
        }
        if text.is_empty() {
            return None;
        }
        Some(Fold {
            text,
            letters,
            asks: asks.into_iter().map(|ask| ask.key).collect(),
        })
    }

    /// Each letter `ids` names that the thread's conversation does not hold
    /// yet joins it as its sender's line (B16).
    fn desk_letter_lines(
        &mut self,
        number: u64,
        ledger: &crate::delivery::ledger::Ledger,
        ids: &[String],
    ) {
        let lines: Vec<DeskItem> = ids
            .iter()
            .filter_map(|id| ledger.letters.iter().find(|letter| &letter.id == id))
            .map(|letter| {
                let sender = ledger
                    .agents
                    .iter()
                    .find(|agent| agent.actor.same_identity(&letter.sender));
                DeskItem::Letter {
                    id: 0,
                    agent_id: sender.map(|agent| agent.id.clone()).unwrap_or_default(),
                    pane_id: letter.sender.pane_id.clone(),
                    name: sender
                        .and_then(|agent| agent.name.clone())
                        .unwrap_or_else(|| letter.sender.name.clone()),
                    letter_kind: letter.kind.clone(),
                    line: super::jobs::first_line(&letter.body),
                    body: crate::desk::cut_text(&letter.body, crate::desk::MAX_LETTER_BYTES),
                    letter_id: letter.id.clone(),
                    at_ms: letter.created_at_unix_ms,
                    agent_kind: Some(letter.sender.kind.clone()),
                    mark: None,
                }
            })
            .collect();
        let Some(body) = self.desk.threads.body_mut(number) else {
            return;
        };
        for mut line in lines {
            let DeskItem::Letter { letter_id, .. } = &line else {
                continue;
            };
            let held = body.conversation.items.iter().any(|item| {
                matches!(item, DeskItem::Letter { letter_id: held, .. } if held == letter_id)
            });
            if held {
                continue;
            }
            let id = body.conversation.next_id();
            if let DeskItem::Letter { id: slot, .. } = &mut line {
                *slot = id;
            }
            body.conversation.push(line);
        }
    }

    /// The turn that reads `fold` started: what it read is told, so it
    /// wakes the thread no more while the turn runs or after it.
    pub(super) fn desk_fold_told(&mut self, number: u64, fold: &Fold) {
        let told = self.desk.parent.told.entry(number).or_default();
        told.letters.extend(fold.letters.iter().cloned());
        told.asks.extend(fold.asks.iter().cloned());
    }

    /// The turn that read `letters` ended done: they are confirmed as the
    /// thread's intake, off the lock. A turn that failed or was stopped
    /// leaves them awaiting intake, read again by the next turn that starts
    /// for another reason, and told, so they wake nothing again.
    pub(super) fn desk_confirm_letters(&self, number: u64, letters: Vec<String>) {
        if letters.is_empty() {
            return;
        }
        let Ok((client, authority, actor)) = self.hide_delivery(&format!(
            "{}:{number}",
            crate::delivery::HIDE_THREAD_ROLE
        )) else {
            return;
        };
        let prepared = crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            None,
            Command::Confirm { ids: letters },
        );
        let started = std::thread::Builder::new()
            .name("hide-core-desk-letters".into())
            .spawn(move || {
                if let Err(error) = prepared.run(std::time::Duration::from_secs(5)) {
                    crate::diagnostic!(json!({
                        "component": "desk",
                        "kind": "desk.letters_unconfirmed",
                        "thread": number,
                        "error": error,
                    }));
                }
            })
            .is_ok();
        if !started {
            crate::diagnostic!(json!({
                "component": "desk",
                "kind": "desk.letters_unconfirmed",
                "thread": number,
                "error": "thread_unavailable",
            }));
        }
    }

    /// Reads off the lock the body of each thread its sessions owe a read
    /// whose body memory does not hold, so `desk_dispatch` can start it.
    fn desk_load_owed_bodies(&mut self) {
        let wanted: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk.threads.body(line.number).is_none())
            .filter(|line| !self.desk.parent.loading.contains(&line.number))
            .filter(|line| self.desk_owes(line) && self.desk_thread_can_move(line))
            .map(|line| line.number)
            .collect();
        if wanted.is_empty() {
            return;
        }
        let (Some(handle), Some(dir)) = (self.desk.handle.clone(), self.desk.threads.dir()) else {
            return;
        };
        for number in wanted {
            let handle = handle.clone();
            let dir = dir.clone();
            let started = std::thread::Builder::new()
                .name("hide-core-desk-body".into())
                .spawn(move || {
                    let body = crate::desk::thread_store::read_body(&dir, number);
                    handle.apply(move |runtime| runtime.desk_owed_body_read(number, body));
                })
                .is_ok();
            if started {
                self.desk.parent.loading.insert(number);
            }
        }
    }

    /// A body read for the letters its thread is owed joins it, and the
    /// dispatch runs again.
    fn desk_owed_body_read(
        &mut self,
        number: u64,
        body: Result<Option<crate::desk::thread_store::ThreadBody>, String>,
    ) -> bool {
        self.desk.parent.loading.remove(&number);
        if self.desk.threads.body(number).is_some() {
            return false;
        }
        let read = super::DeskBodyRead {
            thread: number,
            body,
        };
        if self.desk_thread_read_in(Some(read)).is_none() {
            return false;
        }
        let changed = self.desk_dispatch();
        if changed {
            self.compose_desk_live();
        }
        self.compose_desk_threads();
        true
    }
}

/// Who the thread's own line for its sessions is about.
#[derive(Clone, Debug)]
pub(super) enum SessionCallOf {
    Ask(SessionAsk),
    /// A letter from the pane that sent it.
    Letter(String),
}

/// What a root of a thread's work asks now, read off its row: a person's
/// step (its own or one raised to it), else its own question, approval or
/// block, else a raise from a session it delegated.
fn session_ask(row: &SidebarAgentSnapshot) -> Option<SessionAsk> {
    let (demand, _, _) = crate::agent_state::axes_of(row);
    let human = row.human_turn.as_ref();
    let asks = human.is_some()
        || row.blocked
        || matches!(
            demand,
            crate::agent_state::AgentDemand::Question | crate::agent_state::AgentDemand::Approval
        )
        || !row.raised.is_empty();
    if !asks {
        return None;
    }
    let since_ms = human
        .and_then(|turn| turn.since_unix_ms)
        .or(row.changed_at_unix_ms)
        .unwrap_or_default();
    let line = match human {
        Some(turn) => turn.place.clone(),
        None => row
            .asked
            .as_ref()
            .map(|asked| asked.command.clone())
            .or_else(|| row.message.clone())
            .unwrap_or_default(),
    };
    Some(SessionAsk {
        key: (row.pane_id.clone(), since_ms, row.raised.len()),
        agent_id: row.id.clone(),
        pane_id: row.pane_id.clone(),
        name: row.identity_label.clone(),
        human: human.is_some(),
        line: line.chars().take(200).collect(),
        since_ms,
    })
}
