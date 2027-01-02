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
//! asks once more. A letter is handed to one turn; it is the thread's
//! intake once that turn ended done (the agent took it), and no later turn
//! reads it while the ledger's confirmation is on its way or failed, which
//! the thread's next done turn sends again. A turn that failed leaves its
//! letters to the next turn. A reply to a letter records its intake in the
//! ledger, so a restart never hands an answered letter again; one neither
//! answered nor confirmed is read once more after a restart.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::super::Runtime;
use super::super::child_ends::ChildEnd;
use super::conducting::MissionInput;
use super::threads::Facts;
use crate::coordination::started::BotWork;
use crate::delivery::Actor;
use crate::delivery::mailbox::Command;
use crate::desk::thread_store::{ThreadLine, UNREAD_ENDS};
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
    /// The book or a posted cell moved since the last coordinator pass.
    mission_inputs_dirty: bool,
    /// What the missions each thread conducts owed it at the last pass
    /// (`desk_note_mission_inputs`), so a pass that moved nothing moves no
    /// thread; memory only.
    mission_owed: BTreeMap<u64, Vec<MissionInput>>,
    /// Threads whose body is being read off the lock for their letters.
    loading: BTreeSet<u64>,
    /// Threads whose body the last such read failed on: not read again until
    /// they are owed something new (`desk_parent_moved`).
    unreadable: BTreeSet<u64>,
    /// Threads that left whose registration's end is on its way, one each;
    /// the worker lets go of its number when it ends, done or failed.
    ending: std::sync::Arc<std::sync::Mutex<BTreeSet<u64>>>,
    /// The revisions of this machine's rows and of the devices' the asks
    /// were last read at, from the snapshot's sections, so a snapshot that
    /// moved neither reads them again for nothing (review round 2, O1).
    pub(in crate::runtime) asks_read_for: Option<(u64, u64)>,
    /// How many times the asks were read, for the test of that rule.
    #[cfg(test)]
    pub(in crate::runtime) asks_reads: u32,
}

/// Why a letter starts no turn of its recipient
/// (`Runtime::letter_wakes_recipient`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::runtime) enum NoWake {
    /// Its kind is news, and its recipient waits on no answer of its sender.
    News,
    /// It is a thread's letter to a bot's lasting conversation: background
    /// for that conversation's next turn, or busy threads would keep starting
    /// it. Only a result it is owed calls it back.
    Conversation,
}

/// One letter a thread is owed, as the ledger names it.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Owed {
    id: String,
    wakes: bool,
    from_conversation: bool,
    at_ms: u64,
    from: String,
    /// Its sender waits for an answer (a `request` or a `block`).
    waiting: bool,
    /// Its body's first line, cut to [`LINE_CHARS`]: what the thread's line
    /// says the session asks while the letter calls the operator
    /// (with-hide/hide#3838).
    line: String,
}

/// The characters of an ask's or a letter's words a thread's line keeps.
const LINE_CHARS: usize = 200;

/// `text`'s first line with words, cut to [`LINE_CHARS`].
fn first_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .chars()
        .take(LINE_CHARS)
        .collect()
}

/// One ask of a root of a thread's work.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SessionAsk {
    /// Names one ask: the pane where it stands and since when, so a new
    /// question or block, or a new raise, is another key a turn reads once.
    key: (String, u64),
    agent_id: String,
    pub(super) pane_id: String,
    name: String,
    /// The operator's alone, which never wakes the thread: a sign-in or a
    /// permission step (B17), or a prompt on another core.
    human: bool,
    /// One line of what it asks, for the operator's line; empty while
    /// `subject` says it.
    line: String,
    /// What stopped it on a screen only a person ends, the row's or the
    /// raise's own (`AskSubject::Screen`), which each window words in place
    /// of `line`, as the session's row says it.
    subject: Option<crate::model::AskSubject>,
    since_ms: u64,
    /// A question Hide AI read off the root's turn end, not one its agent
    /// put up itself (a native question, an approval, a block): left at
    /// rest, it follows the operator's read of the thread as the thread's
    /// own Hide AI question does, where the others stay until answered.
    read_by_ai: bool,
    /// What it waits on, as the asking session's card says it
    /// (`jobs::row_ask_kind`), which a window words while `line` is empty.
    asks: crate::model::DeskAskKind,
}

#[derive(Default)]
struct Told {
    /// Letters handed to a turn: they wake the thread no more.
    letters: BTreeSet<String>,
    /// Of those, the ones a turn that ended done took: no later turn reads
    /// them while the ledger has not confirmed them yet.
    taken: BTreeSet<String>,
    /// An open ask handed to a turn, and the first reply that conveyed it to the operator.
    asks: BTreeMap<(String, u64), Option<u64>>,
    /// The unread ends (by session and turn) handed to a turn: they wake the
    /// thread no more; a turn that read them and ended done lets them go
    /// from the thread's record, and from here.
    ends: BTreeSet<(String, u64)>,
    /// What the missions it conducts owed it, handed to a turn: their cells
    /// and the operator's answers (PRD bot-thread-conductor D-03). They wake
    /// it no more; a turn that ended done makes them the thread's, and a
    /// failed one leaves them for the next turn to read again.
    missions: Vec<MissionInput>,
}

/// What a thread's next turn reads besides the operator's post: the words
/// before the post, and what it is to confirm and remember once read.
pub(super) struct Fold {
    pub(super) text: String,
    pub(super) read: Read,
}

/// What of its sessions a turn of the thread was handed, which is the
/// thread's own once that turn ends done: its letters, confirmed as its
/// intake, and its end lines, marked read.
pub(in crate::runtime) use crate::desk::thread_store::turn::TurnRead as Read;

impl Runtime {
    /// Only delegation gives a thread ownership, for as long as the
    /// thread is present and the operator keeps Hide Bot on.
    pub(in crate::runtime) fn bot_work_kept(&self) -> Vec<&BotWork> {
        self.hide_started
            .bot_work
            .iter()
            .filter(|work| self.desk_thread_hears(work.thread))
            .collect()
    }

    /// A direct start has a spawn intent for placement in the thread tab.
    pub(in crate::runtime) fn bot_starts(&self) -> Vec<&BotWork> {
        self.bot_work_kept()
            .into_iter()
            .filter(|work| work.intent.is_some())
            .collect()
    }

    /// Whether thread `thread` is there to hear of a session it started that
    /// ended (`runtime::child_ends`): Hide Bot is on and the thread did not
    /// leave, the same two of `bot_work_kept`'s rules an ended registration
    /// can still meet.
    pub(in crate::runtime) fn desk_thread_hears(&self, thread: u64) -> bool {
        self.desk.stored.settings.enabled && self.desk.threads.line(thread).is_some()
    }

    /// A row belongs to a thread only while its pane still hosts that
    /// delegated session. A recorded mission chip grants no ownership.
    pub(in crate::runtime) fn lay_bot_work(&self, agents: &mut [SidebarAgentSnapshot]) {
        let kept = self.bot_work_kept();
        let node = self.node.as_str();
        // A registration's session in its pane, or a start's pane while it
        // waits for its agent's session.
        let runs = |work: &BotWork, agent: &SidebarAgentSnapshot| match &work.session {
            Some(session) => {
                work.pane_id == agent.pane_id && agent.lineage_session.as_ref() == Some(session)
            }
            None => work.agent_id.is_none() && work.pane(node) == agent.pane_id,
        };
        for agent in agents {
            agent.bot_owner =
                kept.iter()
                    .find(|work| runs(work, agent))
                    .map(|work| crate::model::BotOwner {
                        thread: work.thread,
                        bot: self
                            .desk
                            .threads
                            .line(work.thread)
                            .and_then(|line| line.bot.clone()),
                    });
        }
    }

    /// The registration of thread `thread`'s work whose pane is the one
    /// `key` names, as a pane command reads it on `device`: the one rule
    /// that lets the thread's agent type into a session's prompt (D-34),
    /// its own delegated work, never a shell. Binding a session to a node
    /// changes no parent.
    pub(in crate::runtime) fn desk_thread_work_in(
        &self,
        thread: u64,
        device: &str,
        key: &str,
    ) -> Option<&BotWork> {
        let node = self.node.as_str();
        let pane = crate::address::named_pane_id(node, device, key);
        self.bot_work_kept().into_iter().find(|work| {
            work.thread == thread && crate::address::same_pane(node, node, &work.pane(node), &pane)
        })
    }

    /// The prompt thread `thread`'s agent answers by typing at `key` (D-34,
    /// B17): one of its work whose prompt is open now
    /// ([`Runtime::desk_thread_prompt_row`]), as its row shows it, which each
    /// write of the send must still find ([`Runtime::desk_thread_answer_still`]).
    pub(in crate::runtime) fn desk_thread_send_target(
        &self,
        thread: u64,
        device: &str,
        key: &str,
    ) -> Result<crate::pane_command::ThreadAnswer, &'static str> {
        let work = self
            .desk_thread_work_in(thread, device, key)
            .ok_or(crate::access::DESK_NOT_OWN_PANE)?;
        let pane = work.pane(self.node.as_str());
        let row = self.desk_thread_prompt_row(thread, &pane)?;
        Ok(crate::pane_command::ThreadAnswer {
            thread,
            agent_id: work.agent_id.clone(),
            pane,
            session: row.session_id.clone(),
            state_change: row.state_change_seq,
            changed_at_ms: row.changed_at_unix_ms,
            asked: row.asked.as_ref().map(|asked| asked.command.clone()),
        })
    }

    /// Whether the prompt `answer` was admitted for still stands, asked
    /// under the lock right before each write of the send, on this machine
    /// or a guest's pane alike: the same session's row shows the same
    /// prompt, so a prompt that closed, moved on, or gave its place to
    /// another one is not answered (review round 2, S4).
    pub(crate) fn desk_thread_answer_still(
        &self,
        answer: &crate::pane_command::ThreadAnswer,
    ) -> Result<(), &'static str> {
        let row = self.desk_thread_prompt_row(answer.thread, &answer.pane)?;
        let same = row.session_id == answer.session
            && row.state_change_seq == answer.state_change
            && row.changed_at_unix_ms == answer.changed_at_ms
            && row.asked.as_ref().map(|asked| asked.command.as_str()) == answer.asked.as_deref();
        if same {
            Ok(())
        } else {
            Err(crate::access::DESK_NO_PROMPT)
        }
    }

    /// The row of `pane` (as the core names it) thread `thread`'s agent may
    /// type into now (B17): on a machine that answers, still the thread's
    /// (the registration's session, or its start before the first session),
    /// so a pane whose session ended, now another agent's or a shell, is not;
    /// showing a prompt of its own (an approval, a question, a block, a
    /// starting session's trust prompt among them), so an input box at rest
    /// is not; and no person's step its agent declared, which is the
    /// operator's alone.
    fn desk_thread_prompt_row(
        &self,
        thread: u64,
        pane: &str,
    ) -> Result<&SidebarAgentSnapshot, &'static str> {
        let node = self.node.as_str();
        let row = self
            .reachable_agent_rows()
            .find(|row| {
                row.bot_owner
                    .as_ref()
                    .is_some_and(|owner| owner.kept_by(thread))
                    && crate::address::same_pane(node, node, &row.pane_id, pane)
            })
            .ok_or(crate::access::DESK_NOT_OWN_PANE)?;
        if row.human_turn.as_ref().is_some_and(|turn| turn.own) {
            return Err(crate::access::DESK_OPERATOR_STEP);
        }
        if !own_prompt(row) {
            return Err(crate::access::DESK_NO_PROMPT);
        }
        Ok(row)
    }

    /// A send the thread's agent typed into one of its sessions' panes
    /// (D-34): its one line, what it typed or what its first answering key
    /// did ([`crate::pane_command::AnsweredLine`]), stays in the thread (B17).
    pub(crate) fn desk_answered_line(
        &mut self,
        thread: u64,
        agent_id: Option<&str>,
        pane: &str,
        line: crate::pane_command::AnsweredLine,
    ) -> bool {
        let name = self
            .agent_rows()
            .find(|row| row.pane_id == pane)
            .map_or_else(|| pane.to_owned(), |row| row.identity_label.clone());
        let Some(body) = self.desk.threads.body_mut(thread) else {
            return false;
        };
        let id = body.conversation.next_id();
        body.conversation.push(DeskItem::Answered {
            id,
            agent_id: agent_id.map(str::to_owned),
            pane_id: pane.to_owned(),
            name,
            sent: crate::desk::cut_text(&line.sent, crate::desk::MAX_ANSWERED_BYTES),
            answer: Some(line.answer),
            words: line
                .words
                .map(|words| crate::desk::cut_text(&words, crate::desk::MAX_ANSWERED_BYTES)),
            at_ms: crate::links::now_ms(),
        });
        self.desk_mark_item(thread, id);
        self.desk.threads.changed(thread);
        self.request_republish();
        true
    }

    /// Whether `letter` starts a turn of its recipient, a sleeping pane
    /// agent or a Hide Bot thread at rest, or why it does not: the one
    /// decision that wakes either, drops a report's sleep and words what the
    /// sender is told (`letter_told`). The kinds and the waits are the
    /// ledger's (`Ledger::wakes`).
    pub(in crate::runtime) fn letter_wakes_recipient(
        &self,
        ledger: &crate::delivery::ledger::Ledger,
        letter: &crate::delivery::ledger::Letter,
    ) -> Result<(), NoWake> {
        let node = self.node.as_str();
        let room = letter.recipient.desk_thread_on(node);
        if room.is_some_and(|number| self.desk.threads.exempt(number))
            && letter.sender.desk_thread_on(node).is_some()
        {
            return Err(NoWake::Conversation);
        }
        if ledger.wakes(letter, |recipient| self.turn_asks(recipient)) {
            Ok(())
        } else {
            Err(NoWake::News)
        }
    }

    /// `sender`'s letter `id` with what reads it, while it waits and wakes no
    /// one: a letter to a bot's lasting conversation from a thread, and news
    /// to an agent asleep. None for any other letter, news to an agent that
    /// is awake among them.
    pub(crate) fn letter_told(
        &self,
        id: &str,
        sender: &Actor,
    ) -> Option<crate::delivery::answer::LetterAnswer> {
        use super::super::agent_sleep::letters::Stage;
        let ledger = self.delivery_ledger.as_ref().ok()?;
        let letter = ledger.letters.iter().rev().find(|letter| letter.id == id)?;
        if !letter.waits_for_intake() || !letter.sender.same_identity(sender) {
            return None;
        }
        let node = self.node.as_str();
        let (name, kind) = (&letter.recipient.name, &letter.kind);
        let thread = letter.recipient.desk_thread_on(node);
        let waits = match self.letter_wakes_recipient(ledger, letter).err()? {
            NoWake::Conversation => {
                // A thread's reply goes back by itself only while its
                // conversation is owed one (`desk/results.rs`).
                let calls = sender
                    .desk_thread_on(node)
                    .and_then(|number| self.desk.threads.line(number))
                    .is_some_and(|line| {
                        line.reporting
                            && line.in_room.is_none()
                            && super::conversation::number(line.bot.as_deref()).ok() == thread
                    });
                format!(
                    "{name} is a bot's lasting conversation, and a letter from a thread does not wake it: its next turn reads this letter.{}",
                    if calls {
                        " What calls it back is your own final answer, which Hide returns to it."
                    } else {
                        ""
                    }
                )
            }
            NoWake::News => {
                let asleep = match thread {
                    Some(number) => !self.desk_turn_runs(number),
                    None => self
                        .asleep_route(&letter.recipient)
                        .is_some_and(|(_, stage)| stage != Stage::Waking),
                };
                if !asleep {
                    return None;
                }
                format!(
                    "{name} is asleep, and a {kind} letter does not wake it: it reads this letter at its next wake. A letter of any other kind wakes it."
                )
            }
        };
        Some(crate::delivery::answer::LetterAnswer {
            letter: letter.read_by(sender.pane_reader()),
            waits: Some(waits),
        })
    }

    /// Whether Hide Bot thread `actor` sleeps: at rest with no process, as
    /// its seat gave it up, until a turn of its loads its session again.
    pub(in crate::runtime) fn desk_thread_asleep(&self, actor: &Actor) -> bool {
        actor
            .desk_thread_on(self.node.as_str())
            .and_then(|number| self.desk.threads.line(number))
            .is_some_and(|line| {
                self.desk_conducts(line.number)
                    && self.desk.seats.of(line.number).is_none()
                    && !self.desk_goes(line)
                    && !self.desk_away_leads(line.number)
            })
    }

    /// The letters to each thread awaiting intake and those it owes an
    /// answer to, read again when the ledger is installed; true when what a
    /// thread owes moved, so its state and the dispatch follow.
    pub(in crate::runtime) fn desk_note_letters(
        &mut self,
        ledger: &crate::delivery::ledger::Ledger,
    ) -> bool {
        self.desk_end_left_threads(ledger);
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
                from_conversation: letter
                    .sender
                    .desk_thread_on(node)
                    .is_some_and(|n| self.desk.threads.exempt(n)),
                wakes: self.letter_wakes_recipient(ledger, letter).is_ok(),
                at_ms: letter.created_at_unix_ms,
                from: letter.sender.pane_id.clone(),
                waiting: letter.waiting_answer,
                line: first_line(&letter.body),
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
        let mut moved = moved_threads(&parent.letters, &letters);
        moved.extend(moved_threads(&parent.unanswered, &unanswered));
        if moved.is_empty() {
            return false;
        }
        parent.letters = letters;
        parent.unanswered = unanswered;
        // What a letter that left the ledger was told is let go with it.
        for (thread, told) in &mut parent.told {
            let open = parent.letters.get(thread);
            let open =
                |id: &String| open.is_some_and(|open| open.iter().any(|owed| &owed.id == id));
            told.letters.retain(open);
            told.taken.retain(open);
        }
        self.desk_parent_moved(&moved);
        true
    }

    /// Fold changes together until the coordinator next runs, including
    /// while no desktop or phone is reading snapshots.
    pub(in crate::runtime) fn desk_mission_inputs_changed(&mut self) {
        self.desk.parent.mission_inputs_dirty = true;
    }

    pub(crate) fn tick_desk_mission_inputs(&mut self) -> bool {
        std::mem::take(&mut self.desk.parent.mission_inputs_dirty)
            && self.desk_note_mission_inputs()
    }

    /// Reads again what the missions each thread conducts owe it (PRD
    /// bot-thread-conductor D-03, D-18): a new cell, an update of one or the
    /// operator's answer moves that thread, which a resting one then wakes
    /// for and a working one reads with its next turn, as a letter moves it.
    fn desk_note_mission_inputs(&mut self) -> bool {
        let owed = self.desk_mission_inputs();
        let moved = moved_threads(&self.desk.parent.mission_owed, &owed);
        if moved.is_empty() {
            return false;
        }
        // The book and the conversation have separate writers. Repair
        // a missing record before dispatch, including after a restart.
        let answers: Vec<_> = moved
            .iter()
            .flat_map(|n| owed.get(n).into_iter().flatten())
            .filter_map(|input| {
                let MissionInput::Answer { mission, key } = input else {
                    return None;
                };
                let m = self.missions.book.get(mission)?;
                let (question, a, node) = m.turn_answer(*key)?;
                Some(super::super::mission_events::answer_to_draw(
                    mission,
                    question,
                    a.text.clone(),
                    a.option,
                    a.key,
                    node.map(str::to_owned),
                    a.at_unix_ms,
                ))
            })
            .collect();
        self.desk.parent.mission_owed = owed;
        for answer in answers {
            self.desk_note_mission_answer(answer);
        }
        self.desk_parent_moved(&moved);
        true
    }

    /// Ends, off the lock, the live registration of each Hide Bot thread
    /// of this machine that no line holds any more (swept past the cap, or
    /// deleted), read from the ledger at each install: an end that failed
    /// is tried again at the next, and the room drops the registration once
    /// nothing names it (`coordination::room`), so the ledger keeps no live
    /// registration per thread that ever ran. Only while every thread's
    /// line is known, so a thread is never taken for gone before its index
    /// is read.
    /// Holds the end of thread `thread`'s registration while `세션도 끝내기`
    /// ends its sessions as their parent (`thread_end.rs`), which a parent
    /// ended first would refuse.
    pub(super) fn desk_hold_left_thread_end(&self, thread: u64) {
        self.desk
            .parent
            .ending
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(thread);
    }

    /// Lets the held end of thread `thread`'s registration go once none of
    /// its sessions waits to be ended again, and ends it now if the thread
    /// left, without waiting for the next ledger.
    pub(super) fn desk_release_left_thread_end(&mut self, thread: u64) -> bool {
        if self.desk_thread_unended(thread).next().is_some() {
            return false;
        }
        let_go(&self.desk.parent.ending, thread);
        if let Ok(ledger) = self.delivery_ledger.clone() {
            self.desk_end_left_threads(&ledger);
        }
        false
    }

    fn desk_end_left_threads(&self, ledger: &crate::delivery::ledger::Ledger) {
        for (number, prepared) in self.desk_left_thread_ends(ledger) {
            let held = std::sync::Arc::clone(&self.desk.parent.ending);
            let started = std::thread::Builder::new()
                .name("hide-core-desk-thread-end".into())
                .spawn(move || {
                    if let Err(error) = prepared.run(std::time::Duration::from_secs(5)) {
                        crate::diagnostic!(json!({
                            "component": "desk",
                            "kind": "desk.thread_end_failed",
                            "thread": number,
                            "error": error,
                        }));
                    }
                    let_go(&held, number);
                })
                .is_ok();
            if !started {
                let_go(&self.desk.parent.ending, number);
            }
        }
    }

    /// The end of each left thread's registration not already being ended,
    /// as that thread's own identity, which may end its own registration
    /// and nothing else once no line holds it
    /// ([`Runtime::desk_left_thread_ends_itself`]); each is marked ending
    /// until its run lets it go.
    fn desk_left_thread_ends(
        &self,
        ledger: &crate::delivery::ledger::Ledger,
    ) -> Vec<(u64, crate::delivery::worker::Prepared)> {
        let mut ends = Vec::new();
        for (number, id) in self.desk_threads_left(ledger) {
            if !self
                .desk
                .parent
                .ending
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(number)
            {
                continue;
            }
            let Ok((client, authority, actor)) =
                self.hide_delivery(&format!("{}:{number}", crate::delivery::HIDE_THREAD_ROLE))
            else {
                let_go(&self.desk.parent.ending, number);
                continue;
            };
            ends.push((
                number,
                crate::delivery::worker::Prepared::new(
                    client,
                    authority,
                    actor,
                    None,
                    Command::Agents {
                        command: crate::coordination::Command::End {
                            id,
                            actor: None,
                            keep_pane: true,
                        },
                    },
                ),
            ));
        }
        ends
    }

    /// Whether `mutation` is a Hide Bot thread that left ending its own
    /// registration (review O3): the one change its identity still makes
    /// once no line holds it, so the room can drop the registration, while
    /// its spawns, letters and every other change stay refused
    /// (`code_owned_authority_current`).
    pub(crate) fn desk_left_thread_ends_itself(
        &self,
        caller: &str,
        actor: &Actor,
        mutation: &crate::coordination::Mutation,
        ledger: &crate::delivery::ledger::Ledger,
    ) -> bool {
        let Some(thread) = actor.desk_thread_number() else {
            return false;
        };
        caller == actor.pane_id
            && *actor == Actor::desk_thread(thread, self.node.as_str())
            && self.desk_installed()
            && self.desk.threads.known()
            && !self.desk_thread_exists(thread)
            && matches!(
                mutation,
                crate::coordination::Mutation::End { id, actor: None }
                    if crate::coordination::resolve_actor(ledger, id)
                        .is_some_and(|own| own.same_identity(actor))
            )
    }

    /// The live registrations, by thread and id, of this machine's Hide Bot
    /// threads that no line holds; none while a line may not be known.
    fn desk_threads_left(&self, ledger: &crate::delivery::ledger::Ledger) -> Vec<(u64, String)> {
        if !self.desk.threads.known() {
            return Vec::new();
        }
        let node = self.node.as_str();
        ledger
            .agents
            .iter()
            .filter(|agent| !agent.ended && agent.actor.device_id == node)
            .filter_map(|agent| Some((agent.actor.desk_thread_number()?, agent.id.clone())))
            .filter(|(number, _)| self.desk.threads.line(*number).is_none())
            .collect()
    }

    /// What the roots of each thread's work ask, read again when the rows
    /// moved; true when it moved, so the threads' state and the dispatch
    /// follow. A device that is not connected asks nothing until it is
    /// again, when its rows move and are read again.
    pub(in crate::runtime) fn desk_note_session_asks(&mut self) -> bool {
        #[cfg(test)]
        {
            self.desk.parent.asks_reads += 1;
        }
        let mut asks: BTreeMap<u64, Vec<SessionAsk>> = BTreeMap::new();
        for row in self.reachable_agent_rows() {
            if row.lineage_depth != 0 {
                continue;
            }
            let Some(owner) = &row.bot_owner else {
                continue;
            };
            let thread = owner.thread;
            let found = self.desk_session_asks(row);
            if !found.is_empty() {
                asks.entry(thread).or_default().extend(found);
            }
        }
        let parent = &mut self.desk.parent;
        let moved = moved_threads(&parent.asks, &asks);
        if moved.is_empty() {
            return false;
        }
        parent.asks = asks;
        for (thread, told) in &mut parent.told {
            let open = parent.asks.get(thread);
            told.asks
                .retain(|key, _| open.is_some_and(|open| open.iter().any(|ask| &ask.key == key)));
        }
        self.desk_parent_moved(&moved);
        true
    }

    /// What a root of a thread's work asks now, read off its row: its own
    /// person's step, question, approval or block, and each ask raised to it
    /// from a session it delegated, named by that session's pane and title
    /// (where the prompt stands), a person's step there the operator's.
    fn desk_session_asks(&self, row: &SidebarAgentSnapshot) -> Vec<SessionAsk> {
        let mut asks = Vec::new();
        let human = row.human_turn.as_ref().filter(|turn| turn.own);
        // A question Hide read from a turn that already reached the thread
        // wakes it no more (`Runtime::child_told_with_turn`); a prompt on the
        // screen is the session's turn asking, which reached no one.
        // A used-up limit stays the operator's though its turn's end was told:
        // the thread's agent has no account to give.
        if human.is_some()
            || crate::agent_state::stopped_at_limit(row)
            || own_prompt(row) && !self.child_told_with_turn(row)
        {
            let since_ms = human
                .and_then(|turn| turn.since_unix_ms)
                .or(row.changed_at_unix_ms)
                .unwrap_or_default();
            // What it asks in the words its own row's second line says
            // (`detail`), so the thread's line and the session's row read
            // alike (with-hide/hide#3838); a native question names no hook
            // message. A stop on a screen only a person ends is said by its
            // subject, as the row says it, never by a message of the turn
            // before (with-hide/hide#3841).
            let subject = screen_subject(row.ask_subject.as_ref());
            let line = match human {
                Some(turn) => turn.place.clone(),
                None if subject.is_some() => String::new(),
                None => row
                    .asked
                    .as_ref()
                    .map(|asked| asked.command.clone())
                    .or_else(|| row.detail.clone())
                    .or_else(|| row.message.clone())
                    .unwrap_or_default(),
            };
            asks.push(SessionAsk {
                key: (row.pane_id.clone(), since_ms),
                agent_id: row.id.clone(),
                pane_id: row.pane_id.clone(),
                name: row.identity_label.clone(),
                human: human.is_some()
                    || crate::address::CoreAddress::parse(&row.pane_id).is_some(),
                line: line.chars().take(LINE_CHARS).collect(),
                subject,
                since_ms,
                read_by_ai: human.is_none() && read_by_ai(row),
                asks: super::jobs::row_ask_kind(row),
            });
        }
        for raised in &row.raised {
            let since_ms = raised
                .since_unix_ms
                .or(row.changed_at_unix_ms)
                .unwrap_or_default();
            asks.push(SessionAsk {
                key: (raised.raised_pane_id.clone(), since_ms),
                agent_id: row.id.clone(),
                pane_id: raised.raised_pane_id.clone(),
                name: raised.origin_title.clone(),
                // A prompt on another machine's core is the operator's too: the
                // thread cannot type there, since that core passes on no
                // code-owned identity (review round 2, S4).
                human: raised.human_turn()
                    || crate::address::CoreAddress::parse(&raised.raised_pane_id).is_some(),
                line: raised
                    .what
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .take(LINE_CHARS)
                    .collect(),
                subject: screen_subject(raised.subject.as_ref()),
                since_ms,
                // A raise does not say whether its question was the agent's
                // own, so it stays until answered.
                read_by_ai: false,
                asks: if raised.human_turn() {
                    crate::model::DeskAskKind::Blocked
                } else {
                    crate::model::DeskAskKind::Question
                },
            });
        }
        asks
    }

    /// What threads `moved` owe moved: their rows and the dispatch follow,
    /// and a thread now owed whose body is not in memory has it read. What
    /// a thread owes is memory only, so only their `rev` moves; the index
    /// is not written for it.
    fn desk_parent_moved(&mut self, moved: &BTreeSet<u64>) {
        for number in moved {
            self.desk.threads.moved(*number);
        }
        let threads = &self.desk.threads;
        self.desk.parent.told.retain(|number, told| {
            // What a turn was handed of the ends leaves once they are read.
            let unread = threads.line(*number).map(|line| &line.ends.unread);
            told.ends.retain(|(agent, turn)| {
                unread.is_some_and(|unread| {
                    unread
                        .iter()
                        .any(|end| end.agent_id == *agent && end.turn == *turn)
                })
            });
            threads.line(*number).is_some()
                && !(told.letters.is_empty()
                    && told.asks.is_empty()
                    && told.ends.is_empty()
                    && told.missions.is_empty())
        });
        self.desk
            .parent
            .unreadable
            .retain(|number| !moved.contains(number));
        self.desk_load_owed_bodies();
        if self.desk_dispatch() {
            self.compose_desk_live();
        }
        self.compose_desk_threads();
    }

    /// The ends each thread is owed now (`runtime::child_ends`): each one
    /// its record does not hold yet (`ThreadEnds::holds`) joins the record on
    /// its index line in this pass, unread and to draw, and its conversation
    /// draws it as Hide's line at once when its body is in memory, else when
    /// a read brings the body in, whoever asked for it; a thread with one no
    /// turn has read wakes (or reads it with its next turn when it works),
    /// several together.
    pub(in crate::runtime) fn desk_note_session_ends(
        &mut self,
        ends: BTreeMap<u64, Vec<ChildEnd>>,
    ) {
        let mut moved = BTreeSet::new();
        for (number, ends) in ends {
            if !self.desk_thread_hears(number) {
                continue;
            }
            let Some(line) = self.desk.threads.line_mut(number) else {
                continue;
            };
            let record = &mut line.ends;
            let mut written = false;
            for end in ends {
                if record.holds(&end.agent_id, end.turn) {
                    continue;
                }
                crate::diagnostic!(json!({
                    "component": "desk", "kind": "child_end.told", "thread": number,
                    "agent_id": end.agent_id, "pane_id": end.pane_id, "end": end.end,
                }));
                record.told.insert(end.agent_id.clone(), end.turn);
                record.unread.push(ChildEnd {
                    to_draw: true,
                    ..end
                });
                written = true;
            }
            if !written {
                continue;
            }
            record.unread.retain(|end| {
                !end.to_draw
                    || record
                        .told
                        .get(&end.agent_id)
                        .is_none_or(|turn| *turn <= end.turn)
            });
            moved.insert(number);
            if !self.desk_draw_held(number) {
                self.desk.threads.changed(number);
            }
        }
        if moved.is_empty() {
            return;
        }
        self.request_republish();
        self.desk_parent_moved(&moved);
    }

    /// Each thread's record of the ends it was told keeps only the sessions
    /// the ledger still has, read when the ledger moved
    /// (`Runtime::drive_child_ends`): every registration has one parent, so
    /// together they stay within the ledger's registrations.
    pub(in crate::runtime) fn desk_prune_told(&mut self, ledger: &crate::delivery::ledger::Ledger) {
        let known: BTreeSet<&str> = ledger
            .agents
            .iter()
            .map(|record| record.id.as_str())
            .collect();
        let stale: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| {
                line.ends
                    .told
                    .keys()
                    .any(|agent| !known.contains(agent.as_str()))
            })
            .map(|line| line.number)
            .collect();
        for number in stale {
            if let Some(line) = self.desk.threads.line_mut(number) {
                line.ends
                    .told
                    .retain(|agent, _| known.contains(agent.as_str()));
            }
            self.desk.threads.line_changed(number);
        }
    }

    /// Draws into thread `number`'s conversation, when its body is in
    /// memory, what its line holds to draw: each end its record keeps (Hide's
    /// line) and each answer of the operator's to one of its missions
    /// (mission-149), in the order they happened whatever their kind, and
    /// none the conversation holds already, which a stop between the body's
    /// write and the index's leaves (engineering #11). Whether it drew any.
    pub(in crate::runtime) fn desk_draw_held(&mut self, number: u64) -> bool {
        if self.desk.threads.body(number).is_none() || self.desk.threads.history_full(number) {
            return false;
        }
        let Some(line) = self.desk.threads.line_mut(number) else {
            return false;
        };
        let mut undrawn = Vec::new();
        for end in line.ends.unread.iter_mut().filter(|end| end.to_draw) {
            end.to_draw = false;
            undrawn.push(end.clone());
        }
        let mut answers = std::mem::take(&mut line.answers_to_draw);
        if undrawn.is_empty() && answers.is_empty() {
            return false;
        }
        shed(number, &mut line.ends.unread);
        let Some(body) = self.desk.threads.body_mut(number) else {
            return false;
        };
        let mut held_ends = BTreeSet::new();
        let mut held_answers = BTreeSet::new();
        for item in &body.conversation.items {
            match item {
                DeskItem::SessionEnd { agent_id, turn, .. } => {
                    held_ends.insert((agent_id.clone(), *turn));
                }
                DeskItem::MissionAnswer {
                    mission,
                    key,
                    at_ms,
                    ..
                } => {
                    held_answers.insert((mission.clone(), *key, *at_ms));
                }
                _ => {}
            }
        }
        undrawn.retain(|end| !held_ends.contains(&(end.agent_id.clone(), end.turn)));
        answers.retain(|answer| {
            !held_answers.contains(&(answer.mission.clone(), answer.key, answer.at_ms))
        });
        let mut drawn: Vec<(u64, Held)> = undrawn
            .into_iter()
            .map(|end| (end.at_ms, Held::End(end)))
            .chain(
                answers
                    .into_iter()
                    .map(|answer| (answer.at_ms, Held::Answer(answer))),
            )
            .collect();
        drawn.sort_by_key(|(at_ms, _)| *at_ms);
        for (_, held) in drawn {
            let id = body.conversation.next_id();
            body.conversation.items.push(match held {
                Held::End(end) => DeskItem::SessionEnd {
                    id,
                    agent_id: end.agent_id,
                    pane_id: end.pane_id,
                    name: end.name,
                    end: end.end,
                    turn: end.turn,
                    at_ms: end.at_ms,
                },
                Held::Answer(answer) => answer.item(id),
            });
        }
        body.conversation.trim();
        self.desk.threads.changed(number);
        self.request_republish();
        true
    }

    /// Whether thread `number` has an end that wakes it: one its record holds
    /// unread that no running turn was handed. Read off its line.
    fn desk_ends_owed(&self, number: u64) -> bool {
        let Some(line) = self.desk.threads.line(number) else {
            return false;
        };
        let told = self.desk.parent.told.get(&number);
        line.ends.unread.iter().any(|end| {
            told.is_none_or(|told| !told.ends.contains(&(end.agent_id.clone(), end.turn)))
        })
    }

    /// A turn of thread `number` that read the ends `ends` ended done: they
    /// leave its record of unread ends, saved with its line, so they wake it
    /// no more.
    fn desk_ends_read(&mut self, number: u64, ends: &[(String, u64)]) {
        if ends.is_empty() {
            return;
        }
        if let Some(told) = self.desk.parent.told.get_mut(&number) {
            told.ends.retain(|key| !ends.contains(key));
        }
        let Some(line) = self.desk.threads.line_mut(number) else {
            return;
        };
        let before = line.ends.unread.len();
        line.ends.unread.retain(|end| {
            !ends
                .iter()
                .any(|(agent, turn)| *agent == end.agent_id && *turn == end.turn)
        });
        if line.ends.unread.len() != before {
            self.desk.threads.changed(number);
        }
    }

    /// Whether thread `line` has something of its sessions it has not read
    /// yet that wakes it: a letter that does (`Ledger::wakes`), or an ask of
    /// a root of its work that is not a person's step.
    pub(super) fn desk_owes(&self, line: &ThreadLine) -> bool {
        let parent = &self.desk.parent;
        let told = parent.told.get(&line.number);
        let letter = parent.letters.get(&line.number).is_some_and(|letters| {
            letters
                .iter()
                .any(|owed| owed.wakes && told.is_none_or(|told| !told.letters.contains(&owed.id)))
        });
        // While a question of the thread's own about a session waits for
        // the operator, that session's prompt is what it asked about: it
        // wakes the thread no more, after a restart too, until the answer.
        let asked: Vec<&str> = line.waiting_asks().filter_map(|ask| ask.pane()).collect();
        letter
            || self.desk_has_results(line)
            || self.desk_ends_owed(line.number)
            || parent.mission_owed.get(&line.number).is_some_and(|inputs| {
                inputs
                    .iter()
                    .any(|input| told.is_none_or(|told| !told.missions.contains(input)))
            })
            || parent.asks.get(&line.number).is_some_and(|asks| {
                asks.iter().any(|ask| {
                    !ask.human
                        && !asked.contains(&ask.pane_id.as_str())
                        && told.is_none_or(|told| !told.asks.contains_key(&ask.key))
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
        // Keep unplaced messages and letters in their owners while a
        // stalled archive is full. A turn already admitted can finish.
        // Another agent chosen for the next turn whose account refused its
        // sign-in holds the line for it, as the line's own refusal does
        // (mission-163 review S3).
        let switch_held = line.switch.as_ref().is_some_and(|switch| {
            switch
                .agent
                .is_some_and(|agent| self.desk_login_blocked(agent, switch.profile.as_deref()))
        });
        !self.desk.threads.history_full(line.number)
            && !switch_held
            && ((line.can_go() && self.desk_line_moves(line.number))
                || (self.desk_owes(line)
                    && self.desk_thread_can_move(line)
                    // While the mission it conducts is stopped, only the
                    // operator's own message starts it.
                    && !self.halt_holds_thread(line.number)))
    }

    /// Whether a message waiting in thread `number` may start its turn:
    /// while the mission it conducts is stopped, only the operator's own may,
    /// so an automation's run, another bot's call or a tool's post waits.
    fn desk_line_moves(&self, number: u64) -> bool {
        !self.halt_holds_thread(number)
            || self.desk.threads.body(number).is_none_or(|body| {
                body.queued
                    .iter()
                    .any(|message| message.author.is_operator())
            })
    }

    /// Whether a turn of thread `number` was handed `input` and did not end
    /// done, so nothing hands it again before the thread's next turn.
    pub(in crate::runtime) fn desk_mission_input_handed(&self, number: u64, key: u64) -> bool {
        self.desk.parent.told.get(&number).is_some_and(|told| {
            told.missions.iter().any(
                |one| matches!(one, MissionInput::Answer { key: handed, .. } if *handed == key),
            )
        })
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
            // An end line counts while no turn read it: once read, a session
            // resting on it gives the thread no work.
            .chain(
                self.desk
                    .threads
                    .lines()
                    .map(|line| line.number)
                    .filter(|number| self.desk_ends_owed(*number)),
            )
            .chain(parent.mission_owed.keys().copied())
            .collect()
    }

    /// Whether thread `line` rests for its sessions: no turn runs, nothing
    /// waits in its line and they owe it nothing to read, so what its turns
    /// read and left open is the operator's.
    fn desk_rests_for_sessions(&self, line: &ThreadLine, facts: &Facts) -> bool {
        !facts.turn && line.line_since_ms.is_none() && !line.can_go() && !self.desk_owes(line)
    }

    /// The call of thread `line`'s sessions that stands in its 내 차례 until
    /// answered or folded, read or not (B17, B19, B45): a person's step one of
    /// them waits on, at once; any of their asks or a letter that wakes it
    /// while the thread cannot move; and, at rest, an ask its turns read that
    /// Hide AI did not read as a question, or a letter still unanswered. None
    /// while a turn runs, the thread waits for a seat or owes a read, since
    /// it will answer then, and never one the operator folded. A question Hide
    /// AI read is the thread's to hold ([`Self::desk_session_question`]).
    pub(super) fn desk_session_call(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<SessionCall> {
        let parent = &self.desk.parent;
        let number = line.number;
        let asks = parent.asks.get(&number).map(Vec::as_slice).unwrap_or(&[]);
        if let Some(ask) = asks
            .iter()
            .find(|ask| ask.human && !line.folds(ask.since_ms))
        {
            return Some(SessionCall::ask(ask, true));
        }
        let letters = parent
            .letters
            .get(&number)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if !self.desk_thread_can_move(line) {
            if let Some(ask) = asks.iter().find(|ask| !line.folds(ask.since_ms)) {
                return Some(SessionCall::ask(ask, true));
            }
            return letters
                .iter()
                .find(|owed| owed.wakes && !line.folds(owed.at_ms))
                .map(|owed| SessionCall::letter(owed, true));
        }
        if !self.desk_rests_for_sessions(line, facts) {
            return None;
        }
        let told = parent.told.get(&number);
        if let Some(ask) = asks.iter().find(|ask| {
            !ask.read_by_ai
                && !line.folds(ask.since_ms)
                && told.is_some_and(|told| told.asks.contains_key(&ask.key))
        }) {
            return Some(SessionCall::ask(ask, false));
        }
        // A letter handed to a turn is unanswered whether or not the ledger
        // took its confirmation yet, so a confirmation that failed never
        // hides it from the operator.
        let handed = letters.iter().filter(|owed| {
            owed.waiting
                && !line.folds(owed.at_ms)
                && told.is_some_and(|told| told.letters.contains(&owed.id))
        });
        parent
            .unanswered
            .get(&number)
            .into_iter()
            .flatten()
            .filter(|owed| !line.folds(owed.at_ms))
            .chain(handed)
            // A conversation request is answered by the result receipt,
            // never by asking the operator for a reply to the bot itself.
            .filter(|owed| !owed.from_conversation)
            .min_by_key(|owed| owed.at_ms)
            .map(|owed| SessionCall::letter(owed, false))
    }

    /// The question of thread `line`'s sessions it holds at rest (B45,
    /// final.html 4): an ask its turns read that Hide AI read as a question,
    /// with the reply that told the operator of it, the first one unread,
    /// else the first; never one the operator folded. Read, it leaves
    /// Needs You and stays in the thread's `확인할 것` until answered.
    pub(super) fn desk_session_question(
        &self,
        line: &ThreadLine,
        facts: &Facts,
    ) -> Option<(SessionCall, Option<u64>)> {
        if !self.desk_thread_can_move(line) || !self.desk_rests_for_sessions(line, facts) {
            return None;
        }
        let parent = &self.desk.parent;
        let told = parent.told.get(&line.number)?;
        let asks = parent.asks.get(&line.number)?;
        let mut first = None;
        for ask in asks
            .iter()
            .filter(|ask| ask.read_by_ai && !ask.human && !line.folds(ask.since_ms))
        {
            let Some(&reply) = told.asks.get(&ask.key) else {
                continue;
            };
            if !line.question_read(reply) {
                return Some((SessionCall::ask(ask, false), reply));
            }
            first.get_or_insert((SessionCall::ask(ask, false), reply));
        }
        first
    }

    /// Whether an ask or letter of thread `number`'s sessions named after
    /// `since_ms` still stands, so a fold of it is no finished one.
    pub(super) fn desk_session_ask_stands(&self, number: u64, since_ms: u64) -> bool {
        let parent = &self.desk.parent;
        parent
            .asks
            .get(&number)
            .is_some_and(|asks| asks.iter().any(|ask| ask.since_ms == since_ms))
            || parent
                .letters
                .get(&number)
                .is_some_and(|letters| letters.iter().any(|owed| owed.at_ms == since_ms))
            || parent
                .unanswered
                .get(&number)
                .is_some_and(|letters| letters.iter().any(|owed| owed.at_ms == since_ms))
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
                subject: ask.subject,
                asks: Some(ask.asks),
            },
            SessionCallOf::Letter { pane, line } => {
                let row = self.agent_rows().find(|row| row.pane_id == pane);
                crate::model::DeskThreadAskKind::Session {
                    name: row
                        .map(|row| row.identity_label.clone())
                        .unwrap_or_else(|| pane.clone()),
                    pane_id: pane,
                    line,
                    subject: None,
                    asks: None,
                }
            }
        }
    }

    /// What thread `number`'s next turn reads of its sessions: its letters
    /// awaiting intake, in the envelope a hook hands a pane agent, the
    /// prompt of each root of its work that asks, in the words a pane
    /// parent's note has, and every end line no turn read yet, in the words
    /// a pane parent's cell has (`child_ends::end_note`); each letter read
    /// for the first time joins the conversation as its sender's line. None
    /// when it owes nothing.
    pub(super) fn desk_fold(&mut self, number: u64) -> Option<Fold> {
        // The operator's message moves a thread whose mission is stopped,
        // and nothing of what waits for it rides along.
        if self.halt_holds_thread(number) {
            return None;
        }
        let results = self.desk_take_results(number);
        let parent = &self.desk.parent;
        let letters_open = parent.letters.contains_key(&number);
        let asks: Vec<SessionAsk> = parent
            .asks
            .get(&number)
            .map(|asks| asks.iter().filter(|ask| !ask.human).cloned().collect())
            .unwrap_or_default();
        let ends: Vec<ChildEnd> = self
            .desk
            .threads
            .line(number)
            .map(|line| line.ends.unread.clone())
            .unwrap_or_default();
        // A letter or the operator can start the turn before the next
        // coordinator pass. Include a just-stored answer on that turn too.
        let missions = if parent.mission_inputs_dirty || parent.mission_owed.contains_key(&number) {
            self.desk_mission_inputs()
                .remove(&number)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if results.text.is_empty()
            && !letters_open
            && asks.is_empty()
            && ends.is_empty()
            && missions.is_empty()
        {
            return None;
        }
        let mut text = results.text;
        let mut letters = Vec::new();
        if letters_open && let Ok(ledger) = self.delivery_state() {
            let thread = Actor::desk_thread(number, self.node.as_str());
            let taken = parent
                .told
                .get(&number)
                .map(|told| &told.taken)
                .cloned()
                .unwrap_or_default();
            let mut intake = crate::delivery::mailbox::thread_intake(
                &ledger,
                &thread,
                self.interface_language(),
                &taken,
            );
            intake.ids.truncate(LETTERS_PER_TURN);
            if !intake.ids.is_empty() {
                text.push_str(
                    "Incoming letters. Answer a question with \
                     `hide letter reply <id> --intent <key> --body <text>`:\n",
                );
                text.push_str(intake.context.trim_start_matches('\n'));
                let request = ledger.letters.iter().any(|letter| {
                    letter.kind == "request"
                        && intake.ids.contains(&letter.id)
                        && letter
                            .sender
                            .desk_thread_on(self.node.as_str())
                            .is_some_and(|room| self.desk.threads.exempt(room))
                });
                if request && let Some(line) = self.desk.threads.line_mut(number) {
                    line.reporting = true;
                    text.push_str("\nThis is work requested in the conversation. Give the result as your final answer here. Hide returns it automatically.\n");
                }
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
        for end in &ends {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&super::super::child_ends::end_note(end));
            text.push('\n');
        }
        // The missions it conducts: their changed cells, as a pane
        // Conductor's prompt reads them, and the operator's answers, as the
        // doorbell types them into a pane (PRD bot-thread-conductor D-03).
        if !missions.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&self.desk_mission_text(&missions));
        }
        if text.is_empty() {
            return None;
        }
        Some(Fold {
            text,
            read: Read {
                results: results.receipts,
                results_asking: results.asking,
                letters,
                ends: ends
                    .into_iter()
                    .map(|end| (end.agent_id, end.turn))
                    .collect(),
                asks: asks.into_iter().map(|ask| ask.key).collect(),
                missions,
            },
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
                    thread: letter.sender.desk_thread_number(),
                    id: 0,
                    agent_id: sender.map(|agent| agent.id.clone()).unwrap_or_default(),
                    pane_id: letter.sender.pane_id.clone(),
                    name: sender
                        .and_then(|agent| agent.name.clone())
                        .unwrap_or_else(|| letter.sender.name.clone()),
                    letter_kind: letter.kind.clone(),
                    line: crate::desk::thread_store::first_line(&letter.body),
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
    pub(super) fn desk_fold_told(&mut self, number: u64, read: &Read) {
        let told = self.desk.parent.told.entry(number).or_default();
        told.letters.extend(read.letters.iter().cloned());
        told.ends.extend(read.ends.iter().cloned());
        for key in &read.asks {
            told.asks.entry(key.clone()).or_insert(None);
        }
        told.missions.clone_from(&read.missions);
        self.desk_mission_handed(number, &read.missions);
    }

    /// The turn that was to read `read` never reached its agent: it wakes the
    /// thread again.
    pub(super) fn desk_fold_untold(&mut self, number: u64, read: &Read) {
        let Some(told) = self.desk.parent.told.get_mut(&number) else {
            return;
        };
        for letter in &read.letters {
            told.letters.remove(letter);
        }
        for end in &read.ends {
            told.ends.remove(end);
        }
        for ask in &read.asks {
            told.asks.remove(ask);
        }
        told.missions.clear();
    }

    /// Only AI-read questions still standing and handed to this turn can be relayed by its reply.
    pub(super) fn desk_reply_questions(
        &self,
        number: u64,
        read: &Read,
    ) -> Vec<crate::labels::thread::RelayQuestion> {
        let parent = &self.desk.parent;
        let Some(told) = parent.told.get(&number) else {
            return Vec::new();
        };
        parent
            .asks
            .get(&number)
            .into_iter()
            .flatten()
            .filter(|ask| {
                ask.read_by_ai
                    && !ask.line.is_empty()
                    && read.asks.contains(&ask.key)
                    && told.asks.get(&ask.key) == Some(&None)
            })
            .map(|ask| crate::labels::thread::RelayQuestion {
                key: ask.key.clone(),
                name: ask.name.clone(),
                text: ask.line.clone(),
            })
            .collect()
    }

    /// Remember the first reply with evidence for each question it actually conveyed.
    pub(super) fn desk_asks_replied(
        &mut self,
        number: u64,
        relayed: &[(String, u64)],
        reply: u64,
    ) -> bool {
        let Some(told) = self.desk.parent.told.get_mut(&number) else {
            return false;
        };
        let mut changed = false;
        for key in relayed {
            if let Some(at) = told.asks.get_mut(key)
                && at.is_none_or(|at| reply < at)
            {
                *at = Some(reply);
                changed = true;
            }
        }
        changed
    }

    /// A turn of thread `number` that was handed `read` ended done: its
    /// letters are the thread's intake and its end lines are read.
    pub(in crate::runtime) fn desk_read_taken(&mut self, number: u64, read: &Read) {
        self.desk_letters_taken(number, &read.letters);
        self.desk_ends_read(number, &read.ends);
        if !read.missions.is_empty() {
            self.desk_mission_taken(number, &read.missions);
            // Recompute before dispatch can run again, including the next
            // page of cells when a prompt was full.
            if let Some(owed) = self.desk_mission_inputs().remove(&number) {
                self.desk.parent.mission_owed.insert(number, owed);
            } else {
                self.desk.parent.mission_owed.remove(&number);
            }
            if let Some(told) = self.desk.parent.told.get_mut(&number) {
                told.missions.clear();
            }
        }
    }

    /// A turn of thread `number` that was handed `letters` ended done: the
    /// agent took them, so no later turn reads them, and they are confirmed
    /// as the thread's intake off the lock, with any an earlier done turn
    /// took that the ledger still holds, at most one bundle, oldest first.
    fn desk_letters_taken(&mut self, number: u64, letters: &[String]) {
        let parent = &mut self.desk.parent;
        let Some(open) = parent.letters.get(&number) else {
            return;
        };
        let told = parent.told.entry(number).or_default();
        told.taken.extend(letters.iter().cloned());
        let taken: Vec<String> = open
            .iter()
            .filter(|owed| told.taken.contains(&owed.id))
            .take(LETTERS_PER_TURN)
            .map(|owed| owed.id.clone())
            .collect();
        self.desk_confirm_letters(number, taken);
    }

    /// Confirms `letters` as thread `number`'s intake, off the lock; a
    /// failure is logged and confirmed again by the thread's next turn.
    fn desk_confirm_letters(&self, number: u64, letters: Vec<String>) {
        if letters.is_empty() {
            return;
        }
        let Ok((client, authority, actor)) =
            self.hide_delivery(&format!("{}:{number}", crate::delivery::HIDE_THREAD_ROLE))
        else {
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

    /// Reads off the lock the body memory does not hold of each thread that
    /// has something to draw or to hand on in it: an end, a mission answer,
    /// an automation's run, the words of a talk. A thread that goes for what
    /// its sessions owe it is the dispatch's to read in
    /// (`desk_read_going_bodies`).
    pub(in crate::runtime) fn desk_load_owed_bodies(&mut self) {
        let wanted: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk.threads.body(line.number).is_none())
            .filter(|line| !self.desk.parent.loading.contains(&line.number))
            .filter(|line| {
                line.ends.to_draw()
                    || !line.answers_to_draw.is_empty()
                    || self.automation_wakes(line.number)
                    || self.desk_talk_reads(line)
                    // A hidden seat whose waiting messages are refused, or
                    // stopped, by its calling device.
                    || line.asked.is_some() && line.queued > 0
                    // One a bot of another device leaves, which it says.
                    || self.desk_away_leaves(line)
                    // A thread whose guest's seat has words waiting, which
                    // its reply or its refusal joins.
                    || line
                        .guests()
                        .filter_map(|guest| self.desk.threads.line(guest.line))
                        .any(|seat| seat.queued > 0 || seat.line_since_ms.is_some())
            })
            .map(|line| line.number)
            .collect();
        self.desk_read_bodies(wanted);
    }

    /// Reads off the lock the body of each thread that goes for what its
    /// sessions owe it, or that a talk hands words from or to, and whose body
    /// memory does not hold. Asked by every dispatch rather than by the letter
    /// or the call: an agent that could not run when the letter came reads it
    /// once it can (with-hide/hide#4635).
    pub(super) fn desk_read_going_bodies(&mut self) {
        let parent = &self.desk.parent;
        let going: Vec<u64> = self
            .desk
            .threads
            .lines()
            .filter(|line| self.desk.threads.body(line.number).is_none())
            .filter(|line| {
                !parent.loading.contains(&line.number) && !parent.unreadable.contains(&line.number)
            })
            .filter(|line| {
                (self.desk_owes(line) && self.desk_goes(line)) || self.desk_talk_reads(line)
            })
            .map(|line| line.number)
            .collect();
        self.desk_read_bodies(going);
    }

    fn desk_read_bodies(&mut self, wanted: Vec<u64>) {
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
                    let read =
                        || crate::desk::thread_store::read_body_within(&dir, number, u64::MAX);
                    #[allow(clippy::disallowed_methods)] // a production wait, off the lock
                    let body = read_while_held(read, std::thread::sleep).whole();
                    handle.apply(move |runtime| runtime.desk_owed_body_read(number, body));
                })
                .is_ok();
            if started {
                self.desk.parent.loading.insert(number);
            }
        }
    }

    /// Thread `number`'s saved words could not be read, so no turn starts for
    /// the letters that would wake it: each waits as one a sleeping pane
    /// agent's failed wake leaves, and its sender is told the same way.
    fn desk_letters_unread(&mut self, number: u64) {
        let parent = &self.desk.parent;
        let told = parent.told.get(&number);
        let letters: Vec<String> = parent
            .letters
            .get(&number)
            .into_iter()
            .flatten()
            .filter(|owed| owed.wakes && told.is_none_or(|told| !told.letters.contains(&owed.id)))
            .map(|owed| owed.id.clone())
            .collect();
        self.letters_unwoken(
            letters,
            super::super::agent_sleep::letters::THREAD_UNREADABLE,
        );
        self.letter_wakes.touch();
    }

    /// Whether thread `number`'s saved words could not be read, and nothing
    /// moved in it since.
    pub(super) fn desk_words_unreadable(&self, number: u64) -> bool {
        self.desk.parent.unreadable.contains(&number)
    }

    /// Whether a thread's words are asked for and not here yet.
    #[cfg(test)]
    pub(super) fn desk_reads_a_body(&self) -> bool {
        !self.desk.parent.loading.is_empty()
    }

    /// A body read for the letters its thread is owed joins it, and the
    /// dispatch runs again.
    pub(super) fn desk_owed_body_read(
        &mut self,
        number: u64,
        body: Result<Option<crate::desk::thread_store::ThreadBody>, String>,
    ) -> bool {
        self.desk.parent.loading.remove(&number);
        self.desk.parent.unreadable.remove(&number);
        if self.desk.threads.body(number).is_some() {
            // Another read brought it in first, such as a window's of the
            // thread it shows, which starts nothing.
            let sent = self.desk_dispatch();
            if sent {
                self.compose_desk_live();
                self.compose_desk_threads();
            }
            return sent;
        }
        let unread = body.is_err();
        let read = super::DeskBodyRead {
            thread: number,
            body,
        };
        if self.desk_thread_read_in(Some(read)).is_none() {
            self.desk.parent.unreadable.insert(number);
            self.desk_letters_unread(number);
            // Its runs cannot be followed: they end rather than have it read
            // again at every look of the clock.
            return unread && self.automations_thread_unread(number);
        }
        // What waited for its words to go to another device goes now.
        if self
            .desk
            .threads
            .line(number)
            .is_some_and(|line| !line.away.is_empty() || line.asked.is_some())
        {
            self.desk_away_over();
            self.desk_peers_wake();
        }
        let changed = self.desk_dispatch();
        if changed {
            self.compose_desk_live();
        }
        // A body read in only to draw its ends or its mission answers (a
        // thread that does not go) leaves again once they are drawn.
        if let Some(line) = self.desk.threads.line(number)
            && !self.desk_goes(line)
            && self.desk.threads.body(number).is_some()
            && !self.desk.parent.told.contains_key(&number)
            && !self.automation_wakes(number)
            // One of a talk waits for the other it is handed from or to.
            && !self.desk_talk_reads(line)
        {
            self.desk.threads.drop_body(number);
        }
        self.compose_desk_threads();
        true
    }
}

/// What `read` of a thread's file came to, asked again while another program
/// holds the file, as Windows lets one: as many tries in all as a sleeping
/// pane agent's letter wake gets, after the same waits (`wake_failed`). Any
/// other failure, a file that does not decode among them, is the answer at
/// once, since the next read would meet it too.
fn read_while_held<T>(
    mut read: impl FnMut() -> crate::desk::thread_store::Within<T>,
    wait: impl Fn(std::time::Duration),
) -> crate::desk::thread_store::Within<T> {
    use super::super::agent_sleep::letters::{WAKE_TRIES, wake_retry_ms};
    let mut tries = 1;
    loop {
        let came = read();
        let held = matches!(
            came,
            crate::desk::thread_store::Within::Failed { held: true, .. }
        );
        if !held || tries >= WAKE_TRIES {
            return came;
        }
        wait(std::time::Duration::from_millis(wake_retry_ms(tries)));
        tries += 1;
    }
}

/// The thread's own line for its sessions: who it is about, since when,
/// and whether the operator read it, so it has left Needs You.
#[derive(Clone, Debug)]
pub(super) struct SessionCall {
    pub(super) of: SessionCallOf,
    pub(super) since_ms: u64,
    /// It waits on a person now: a person's step, or a prompt or a letter
    /// while the thread cannot move, which no turn of the thread takes up.
    /// Otherwise it is what the thread's turns left open at rest.
    pub(super) now: bool,
}

impl SessionCall {
    fn ask(ask: &SessionAsk, now: bool) -> Self {
        Self {
            of: SessionCallOf::Ask(ask.clone()),
            since_ms: ask.since_ms,
            now,
        }
    }

    fn letter(owed: &Owed, now: bool) -> Self {
        Self {
            of: SessionCallOf::Letter {
                pane: owed.from.clone(),
                line: owed.line.clone(),
            },
            since_ms: owed.at_ms,
            now,
        }
    }
}

/// Who the thread's own line for its sessions is about.
#[derive(Clone, Debug)]
pub(super) enum SessionCallOf {
    Ask(SessionAsk),
    /// A letter from the pane that sent it, and its first line.
    Letter {
        pane: String,
        line: String,
    },
}

/// Thread `number`'s end is no longer under way, so the next install may
/// try it again.
fn let_go(ending: &std::sync::Mutex<BTreeSet<u64>>, number: u64) {
    ending
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&number);
}

/// Whether the row's own question is one Hide AI read off its turn end:
/// a question with no native question waiting and no approval or block.
fn read_by_ai(row: &SidebarAgentSnapshot) -> bool {
    let (demand, _, _) = crate::agent_state::axes_of(row);
    demand == crate::agent_state::AgentDemand::Question && !row.blocked && row.user_turn.is_none()
}

/// Whether the row's own agent shows a prompt that waits for an answer:
/// a question, an approval or a block of its own, not one raised to it.
fn own_prompt(row: &SidebarAgentSnapshot) -> bool {
    let (demand, _, _) = crate::agent_state::axes_of(row);
    row.blocked
        || matches!(
            demand,
            crate::agent_state::AgentDemand::Question | crate::agent_state::AgentDemand::Approval
        )
}

/// The subject of a row or a raise when it is a stop on a screen only a
/// person ends, the one subject a session's call carries: the others are
/// said by its line.
fn screen_subject(subject: Option<&crate::model::AskSubject>) -> Option<crate::model::AskSubject> {
    subject
        .filter(|subject| matches!(subject, crate::model::AskSubject::Screen { .. }))
        .cloned()
}

/// The threads whose entry differs between `before` and `after`.
fn moved_threads<T: PartialEq>(
    before: &BTreeMap<u64, T>,
    after: &BTreeMap<u64, T>,
) -> BTreeSet<u64> {
    before
        .keys()
        .chain(after.keys())
        .copied()
        .filter(|number| before.get(number) != after.get(number))
        .collect()
}

/// What a thread's line holds for its conversation to draw once its body is
/// in memory (`Runtime::desk_draw_held`).
enum Held {
    End(ChildEnd),
    Answer(crate::desk::thread_store::MissionAnswerToDraw),
}

/// Keeps at most [`UNREAD_ENDS`] drawn ends for the next bot turn. Their
/// lines stay in the conversation. Superseded ends go first, then the oldest.
fn shed(number: u64, ends: &mut Vec<ChildEnd>) {
    let drawn = ends.iter().filter(|end| !end.to_draw).count();
    let excess = drawn.saturating_sub(UNREAD_ENDS);
    if excess == 0 {
        return;
    }
    let mut newest = BTreeSet::new();
    let mut superseded = Vec::new();
    for (at, end) in ends.iter().enumerate().rev() {
        if !newest.insert(end.agent_id.as_str()) && !end.to_draw {
            superseded.push(at);
        }
    }
    let mut dropped: BTreeSet<_> = superseded.into_iter().rev().take(excess).collect();
    for (at, end) in ends.iter().enumerate() {
        if dropped.len() == excess {
            break;
        }
        if !end.to_draw {
            dropped.insert(at);
        }
    }
    let mut positions = 0..;
    ends.retain(|end| {
        let drop = positions.next().is_some_and(|at| dropped.contains(&at));
        if drop {
            crate::diagnostic!(json!({
                "component": "desk", "kind": "child_end.unread_dropped", "thread": number,
                "agent_id": end.agent_id, "cap": UNREAD_ENDS,
            }));
        }
        !drop
    });
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::Receiver;

    use serde_json::json;

    use super::super::seat::{SeatOrder, SeatReport, TurnOutcome};
    use super::super::tests::{event, opened, runtime, say, send, sent};
    use super::super::worker::{Order, Report};
    use super::*;
    use crate::coordination::started::tests::{Child, pane_on, register, spawn, waiting_start};
    use crate::delivery::ledger::Ledger;
    use crate::desk::AdapterId;
    use crate::desk::thread_store::ThreadStopped;
    use crate::model::{DeskAgentState, DeskThreadAskKind, DeskThreadState};

    const NODE: &str = "test-node";
    pub(in crate::runtime::desk) const CHILD_PANE: &str = "w1:p2";

    /// Thread 1 posted and answered, resting in seat 0; a ledger where it
    /// started one session under itself (`child-fix` in `w1:p2`).
    pub(in crate::runtime::desk) struct Bot {
        pub(in crate::runtime::desk) runtime: Runtime,
        received: Receiver<Order>,
        pub(in crate::runtime::desk) ledger: Ledger,
        pub(in crate::runtime::desk) thread: Actor,
        pub(in crate::runtime::desk) child: Actor,
        /// The grant thread 1's process in seat 0 acts under.
        pub(in crate::runtime::desk) grant: u64,
    }

    impl Bot {
        pub(in crate::runtime::desk) fn new(root: &std::path::Path) -> Self {
            Self::of(runtime(root))
        }

        /// [`Bot::new`] over threads its store keeps on disk under `root`,
        /// which [`Bot::restart`] reads back.
        pub(in crate::runtime::desk) fn stored(root: &std::path::Path) -> Self {
            Self::of(super::super::thread_call::tests::started(root))
        }

        fn of((mut runtime, received): (Runtime, Receiver<Order>)) -> Self {
            event(&mut runtime, "desk_select", json!({"agent": "claude"}));
            assert!(say(&mut runtime, json!({"text": "fix it"})));
            let tag = sent(&received).tag;
            let grant = opened(&mut runtime, AdapterId::CLAUDE);
            ended(&mut runtime, 0, tag);
            let mut ledger = Ledger::default();
            let thread = Actor::desk_thread(1, NODE);
            let origin = register(&mut ledger, &thread);
            let child_at = Child {
                machine: NODE,
                pane: CHILD_PANE,
                session: "session",
            };
            spawn(&mut ledger, &thread, &origin, true, None, "fix", child_at).unwrap();
            let mut child = pane_on(NODE, CHILD_PANE, "session");
            child.name = "child-fix".into();
            let mut bot = Self {
                runtime,
                received,
                ledger,
                thread,
                child,
                grant,
            };
            bot.install();
            bot
        }

        /// What `hide pane send <pane> --enter` from thread 1's process is
        /// refused, if it is refused by who may type there.
        /// The thread's agent's `hide pane send --enter` to `pane`, as the
        /// core prepares it: the refusal's code, none when it may go. The
        /// fixture runs no engine, so a send the thread's checks let go
        /// stops at the engine, which is no refusal of theirs.
        fn send_refusal(&self, pane: &str) -> Option<String> {
            let command = crate::pane_command::PaneCommand::Send {
                pane: pane.into(),
                text: None,
                keys: Vec::new(),
                enter: true,
                paste: false,
            };
            let node = self.runtime.node.as_str();
            self.runtime
                .prepare_pane_command(
                    node,
                    &crate::workspace_control::desk_caller_id(self.grant),
                    &crate::desk::desk_context(node),
                    command,
                )
                .err()
                .filter(|code| code != "engine_unavailable")
        }

        fn send_refused(&self, pane: &str) -> bool {
            self.send_refusal(pane).as_deref() == Some(crate::access::DESK_NOT_OWN_PANE)
        }

        /// The thread's work's rows at `panes`, each shown with a prompt of
        /// its own.
        fn asking_rows(&mut self, panes: &[&str]) {
            self.runtime.snapshot.navigator.agents = panes
                .iter()
                .map(|pane| {
                    let mut row = crate::sidebar::project_agents(
                        serde_json::from_value(json!({"agents": [{
                            "pane_id": pane, "agent": "claude", "agent_status": "idle",
                            "state_change_seq": 1,
                        }]}))
                        .unwrap(),
                    )
                    .agents
                    .remove(0);
                    row.bot_owner = Some(crate::model::BotOwner::kept(1));
                    row.changed_at_unix_ms = Some(5);
                    asking(&mut row);
                    row
                })
                .collect();
        }

        /// The ledger as the core installs it.
        pub(in crate::runtime::desk) fn install(&mut self) {
            let ledger = Arc::new(self.ledger.clone());
            self.runtime.hide_started = crate::coordination::started::hide_started(&ledger);
            self.runtime.delivery_ledger = Ok(Arc::clone(&ledger));
            self.runtime.desk_note_letters(&ledger);
        }

        /// The session writes its parent a letter of `kind`; its id.
        pub(in crate::runtime::desk) fn letter(&mut self, kind: &str, body: &str) -> String {
            self.letter_at(kind, body, 10)
        }

        fn letter_at(&mut self, kind: &str, body: &str, at: u64) -> String {
            let sent = crate::delivery::mailbox::apply(
                &mut self.ledger,
                &self.child,
                Some(&self.thread),
                &Command::Send {
                    target: crate::coordination::PARENT.into(),
                    intent: format!("{kind}-{body}"),
                    body: body.into(),
                    kind: kind.into(),
                    now: false,
                    force: false,
                },
                at,
            )
            .expect("sent");
            self.install();
            sent["id"].as_str().unwrap().to_owned()
        }

        /// The session's row, the thread's root of work, doing `doing`.
        pub(in crate::runtime::desk) fn row(
            &mut self,
            doing: impl FnOnce(&mut SidebarAgentSnapshot),
        ) {
            let mut row = crate::sidebar::project_agents(
                serde_json::from_value(json!({"agents": [{
                    "pane_id": CHILD_PANE, "agent": "claude", "agent_status": "idle",
                    "state_change_seq": 1,
                }]}))
                .unwrap(),
            )
            .agents
            .remove(0);
            row.bot_owner = Some(crate::model::BotOwner::kept(1));
            row.changed_at_unix_ms = Some(5);
            doing(&mut row);
            self.runtime.snapshot.navigator.agents = vec![row];
            self.runtime.desk_note_session_asks();
        }

        /// A second session of thread 1 in `pane`, as the ledger starts it.
        pub(in crate::runtime::desk) fn second(&mut self, pane: &'static str) -> Actor {
            let origin = self
                .ledger
                .agents
                .iter()
                .find(|agent| agent.actor.same_identity(&self.thread))
                .expect("thread 1 registered")
                .id
                .clone();
            let at = Child {
                machine: NODE,
                pane,
                session: pane,
            };
            spawn(
                &mut self.ledger,
                &self.thread,
                &origin,
                true,
                None,
                pane,
                at,
            )
            .unwrap();
            self.install();
            pane_on(NODE, pane, pane)
        }

        /// The thread's sessions' rows: each `(pane, session, row)` at rest
        /// after a turn that began at `turn` and ended `end`, or still at work.
        fn ends(&mut self, rows: &[(&str, &Actor, Option<crate::model::TurnEnd>, u64)]) {
            self.lay(rows);
            self.settle();
        }

        /// The rows as [`Bot::ends`] lays them, with no pass after.
        pub(in crate::runtime::desk) fn lay(
            &mut self,
            rows: &[(&str, &Actor, Option<crate::model::TurnEnd>, u64)],
        ) {
            self.runtime.snapshot.navigator.agents = rows
                .iter()
                .map(|(pane, actor, end, turn)| {
                    let mut row = crate::sidebar::project_agents(
                        serde_json::from_value(json!({"agents": [{
                            "pane_id": pane, "agent": "claude", "agent_status": "idle",
                            "state_change_seq": 1,
                        }]}))
                        .unwrap(),
                    )
                    .agents
                    .remove(0);
                    row.bot_owner = Some(crate::model::BotOwner::kept(1));
                    row.lineage_session = actor.session.clone();
                    row.changed_at_unix_ms = Some(turn + 5);
                    row.turn.number = *turn;
                    match end {
                        Some(end) => {
                            row.set_activity("stopped");
                            row.turn.ended = Some(*end);
                            row.turn.rested_start_unix_ms = Some(*turn);
                        }
                        None => {
                            row.set_activity("working");
                            row.turn.started_at_unix_ms = Some(*turn);
                        }
                    }
                    row
                })
                .collect();
        }

        /// An engine pass for the Codex CLI child, with a native request read
        /// available only on the passes that carry it.
        fn codex(
            &mut self,
            status: &str,
            seq: u64,
            request: Option<u64>,
            now: u64,
        ) -> (u64, Option<u64>) {
            self.codex_read(status, seq, request.map(|at| (seq, at, at)), now)
        }

        fn codex_read(
            &mut self,
            status: &str,
            seq: u64,
            request: Option<(u64, u64, u64)>,
            now: u64,
        ) -> (u64, Option<u64>) {
            let mut payload: crate::sidebar::SessionSnapshotPayload =
                serde_json::from_value(json!({"agents": [{
                    "pane_id": CHILD_PANE, "agent": "codex", "agent_status": status,
                    "state_change_seq": seq, "changed_at_unix_ms": 1,
                    "agent_session": {"kind": "id", "value": "session"},
                }]}))
                .unwrap();
            let agent = &mut payload.agents[0];
            if status == "unknown" {
                agent.agent_session = None;
                agent.telemetry_stale = true;
            } else {
                agent.lineage_session = self.child.session.clone();
            }
            if let Some((read, offset, at)) = request {
                agent.facts = Some(crate::request_view::RowFacts {
                    operator_request: Some(
                        serde_json::from_value(json!({
                            "text": "fix it", "offset": offset, "at_unix_ms": at,
                            "requester": {"kind": "operator"}
                        }))
                        .unwrap(),
                    ),
                    record: crate::agent_state::agent_turn::Record::read(
                        Some(read),
                        None,
                        Vec::new(),
                    ),
                    ..Default::default()
                });
            }
            self.runtime
                .lay_turns(&mut payload, str::to_owned, |_| true, now);
            let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
            row.bot_owner = Some(crate::model::BotOwner::kept(1));
            let turn = (row.turn.number, row.turn.rested_start_unix_ms);
            self.runtime.snapshot.navigator.agents = vec![row];
            self.settle_at(now);
            turn
        }

        /// The core stops and starts again over the same files: the desk as
        /// its store wrote it, no body in memory, and the ledger as its file
        /// reads back.
        pub(in crate::runtime::desk) fn restart(self, root: &std::path::Path) -> Self {
            let Self {
                runtime,
                received,
                ledger,
                thread,
                child,
                grant,
            } = self;
            drop((runtime, received));
            let (runtime, received) = super::super::thread_call::tests::started(root);
            let ledger: Ledger =
                serde_json::from_value(serde_json::to_value(&ledger).unwrap()).unwrap();
            let mut bot = Self {
                runtime,
                received,
                ledger,
                thread,
                child,
                grant,
            };
            bot.install();
            bot
        }

        /// Thread 1's body read in off the lock, as any reader brings it
        /// (`Runtime::desk_thread_read_in`).
        pub(in crate::runtime::desk) fn read_in(&mut self) {
            let dir = self
                .runtime
                .desk
                .threads
                .dir()
                .expect("the threads' folder");
            let body = crate::desk::thread_store::read_body(&dir, 1);
            self.runtime
                .desk_thread_read_in(Some(crate::runtime::DeskBodyRead { thread: 1, body }));
        }

        /// A pass, and the store recording the ends it saw, as its worker
        /// does (`coordination::turn_end::record`); then the pass that tells.
        fn settle(&mut self) {
            self.settle_at(crate::observed::now_unix_ms());
        }

        fn settle_at(&mut self, now: u64) {
            self.runtime.drive_child_ends(now);
            let seen = self.runtime.delivery_child_ends();
            let checkpointed = crate::coordination::turn_end::checkpoint(
                &mut self.ledger,
                &self.runtime.delivery_turn_checkpoints(),
            );
            let recorded = crate::coordination::turn_end::record(&mut self.ledger, &seen);
            if checkpointed || !recorded.is_empty() {
                self.install();
            }
            self.runtime.drive_child_ends(now);
        }

        /// The end lines the thread holds: how each ended and whether a
        /// turn read it (its record no longer holds it unread).
        fn end_lines(&self) -> Vec<(String, crate::model::SessionEnd, bool)> {
            let unread = self
                .runtime
                .desk
                .threads
                .line(1)
                .map(|line| line.ends.unread.clone())
                .unwrap_or_default();
            self.items()
                .into_iter()
                .filter_map(|item| match item {
                    DeskItem::SessionEnd {
                        agent_id,
                        pane_id,
                        end,
                        turn,
                        ..
                    } => Some((
                        pane_id,
                        end,
                        !unread
                            .iter()
                            .any(|end| end.agent_id == agent_id && end.turn == turn),
                    )),
                    _ => None,
                })
                .collect()
        }

        /// What the first turn that starts once `change` ran is told; none
        /// when none starts. The threads' words are read off the lock, on a
        /// thread of its own that takes it to hand them over, so the turn's
        /// order is what to wait for, with the lock free.
        fn turn_after(self, change: impl FnOnce(&mut Runtime)) -> Option<String> {
            let core = Arc::new(std::sync::Mutex::new(self.runtime));
            {
                let mut runtime = core.lock().unwrap();
                let notifier = crate::handle::ChangeNotifier::noop();
                runtime.hand_test_desk(Arc::downgrade(&core), notifier);
                change(&mut runtime);
            }
            loop {
                let wait = std::time::Duration::from_secs(5);
                let order = self.received.recv_timeout(wait).ok()?;
                if let Order::Seat(_, SeatOrder::Send(send)) = order {
                    return Some(send.text);
                }
            }
        }

        /// The texts sent to seats since the last read, each with its tag.
        pub(in crate::runtime::desk) fn sends(&self) -> Vec<(u64, String)> {
            self.sent_to()
                .into_iter()
                .map(|(tag, _, text)| (tag, text))
                .collect()
        }

        /// [`Bot::sends`] with the agent each went to.
        pub(in crate::runtime::desk) fn sent_to(
            &self,
        ) -> Vec<(u64, crate::desk::AdapterId, String)> {
            self.received
                .try_iter()
                .filter_map(|order| match order {
                    Order::Seat(_, SeatOrder::Send(send)) => {
                        Some((send.tag, send.adapter, send.text))
                    }
                    _ => None,
                })
                .collect()
        }

        pub(in crate::runtime::desk) fn state(&self) -> DeskThreadState {
            let line = self.runtime.desk.threads.line(1).expect("thread 1");
            super::super::threads::desk_thread_state(line, &self.runtime.desk_thread_facts_of(1))
        }

        pub(in crate::runtime::desk) fn asks(&self) -> Vec<DeskThreadAskKind> {
            self.runtime
                .snapshot
                .desk_threads
                .as_deref()
                .map(|section| section.asks.iter().map(|ask| ask.ask.clone()).collect())
                .unwrap_or_default()
        }

        /// The read lines resting in 쉬는 중.
        pub(in crate::runtime::desk) fn resting(&self) -> Vec<DeskThreadAskKind> {
            self.runtime
                .snapshot
                .desk_threads
                .as_deref()
                .map(|section| section.resting.iter().map(|ask| ask.ask.clone()).collect())
                .unwrap_or_default()
        }

        pub(in crate::runtime::desk) fn items(&self) -> Vec<DeskItem> {
            self.runtime
                .desk
                .threads
                .body(1)
                .map(|body| body.conversation.items.clone())
                .unwrap_or_default()
        }
    }

    pub(in crate::runtime::desk) fn ended(runtime: &mut Runtime, seat: usize, tag: u64) {
        runtime.desk_report(Report::Seat(
            seat,
            SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Done,
            },
        ));
    }

    fn asking(row: &mut SidebarAgentSnapshot) {
        row.set_activity("stopped");
        row.demand = "approval".into();
        row.blocked = true;
    }

    fn ai_question(row: &mut SidebarAgentSnapshot) {
        row.set_activity("stopped");
        row.demand = "question".into();
        row.blocked = false;
        row.message = Some("Which signing key?".into());
    }

    fn native_question(row: &mut SidebarAgentSnapshot) {
        ai_question(row);
        row.user_turn = Some(hide_session::turns::UserTurnFact {
            kind: hide_session::turns::UserTurnKind::Question,
            content: None,
        });
    }

    fn conducting(bot: &mut Bot) {
        let mut mission = crate::missions::tests::planned_mission();
        mission.id = "mission-1".into();
        mission.device_id = NODE.to_owned();
        mission.status = crate::missions::MissionStatus::Running;
        mission.conductor.actor = bot.thread.clone();
        mission.conductor.agent_id = Some(bot.ledger.agents[0].id.clone());
        bot.runtime.missions.book.missions.push(mission);
    }

    fn cell(bot: &mut Bot, seq: u64, pr: u32, to: Option<&str>) {
        let m = bot.runtime.missions.book.get_mut("mission-1").unwrap();
        m.wake_seq = seq;
        m.wakes.push(
            serde_json::from_value(json!({
                "seq":seq,"node":"a","event":"merged","pr":pr,"to":to
            }))
            .unwrap(),
        );
    }

    #[test]
    fn thread_conductor_gets_the_latest_own_cell_and_only_confirms_the_revision_it_read() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        cell(&mut bot, 1, 81236, Some("worker"));
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
        cell(&mut bot, 2, 81237, None);
        cell(&mut bot, 3, 81238, None);
        let before = bot.items().len();
        bot.runtime.save_missions();
        assert!(bot.runtime.tick_desk_mission_inputs());
        let (tag, text) = bot.sends().pop().expect("the node woke its thread");
        assert!(
            text.contains("81238") && !text.contains("81237") && !text.contains("81236"),
            "{text}"
        );
        assert_eq!(
            bot.items().len(),
            before,
            "a cell is not a conversation item"
        );
        cell(&mut bot, 4, 81239, None);
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
        ended(&mut bot.runtime, 0, tag);
        let (next, text) = bot.sends().pop().expect("the newer revision survived");
        assert!(text.contains("81239") && !text.contains("81238"), "{text}");
        ended(&mut bot.runtime, 0, next);
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
        assert!(bot.runtime.desk_mission_inputs().is_empty());
    }

    fn answer(bot: &mut Bot) {
        bot.runtime
            .decide_mission(
                "mission-1",
                Some("Which direction?".into()),
                (None, vec![], None, None, vec![]),
                None,
                10,
            )
            .unwrap();
        let key = bot
            .runtime
            .missions
            .book
            .get("mission-1")
            .unwrap()
            .question
            .as_ref()
            .unwrap()
            .key;
        bot.runtime
            .answer_mission("mission-1", key, None, Some("Turn left".into()), false)
            .unwrap();
    }

    #[test]
    fn thread_conductor_does_not_wake_for_an_answer_after_the_mission_was_cancelled() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        answer(&mut bot);
        bot.runtime
            .close_mission(
                "mission-1",
                crate::missions::MissionEnd::Cancelled,
                None,
                "operator",
                30,
            )
            .unwrap();
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
        assert!(
            bot.runtime.missions.book.missions[0]
                .turn_answers
                .is_empty()
        );
        assert!(
            bot.items()
                .iter()
                .any(|item| matches!(item, DeskItem::MissionAnswer { .. }))
        );
    }

    #[test]
    fn thread_conductor_takes_the_answer_even_if_a_letter_starts_the_turn_before_the_tick() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        answer(&mut bot);
        bot.letter("report", "ready for directions");
        let (tag, text) = bot.sends().pop().expect("the report woke the thread");
        assert!(
            text.contains("ready for directions") && text.contains("Turn left"),
            "{text}"
        );
        bot.runtime.tick_desk_mission_inputs();
        ended(&mut bot.runtime, 0, tag);
        assert!(bot.sends().is_empty(), "both were read by the same turn");
        assert!(
            bot.runtime
                .missions
                .book
                .get("mission-1")
                .unwrap()
                .answer
                .is_none()
        );
    }

    #[test]
    fn thread_conductor_retries_an_answer_after_failure_and_keeps_one_record() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        answer(&mut bot);
        assert!(bot.runtime.mission_answers_due().is_empty());
        bot.runtime.desk_note_mission_inputs();
        let (tag, text) = bot.sends().pop().expect("the answer woke the thread");
        assert!(
            text.contains("Which direction?") && text.contains("Turn left"),
            "{text}"
        );
        bot.runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Failed(None),
        });
        assert!(
            bot.runtime
                .missions
                .book
                .get("mission-1")
                .unwrap()
                .answer
                .is_some()
        );
        assert_eq!(
            bot.state(),
            DeskThreadState::Stopped,
            "a failed wake needs attention even without closing words"
        );
        assert!(bot.runtime.test_thread_unread(1));
        assert!(send(&mut bot.runtime, Some(1), json!({"text":"go on"})));
        let (tag, text) = bot.sends().pop().unwrap();
        assert!(text.contains("Turn left"), "{text}");
        ended(&mut bot.runtime, 0, tag);
        assert!(
            bot.runtime
                .missions
                .book
                .get("mission-1")
                .unwrap()
                .decision
                .is_none()
        );
        assert!(bot.runtime.desk_mission_inputs().is_empty());
        assert_eq!(
            bot.items()
                .iter()
                .filter(|item| matches!(item, DeskItem::MissionAnswer { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn thread_conductor_wakes_are_quiet_and_a_real_reply_stays_unread() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        bot.runtime.desk_read_through_newest([1]);
        bot.letter("report", "branch ready");
        reply(&mut bot, "Checking it");
        assert!(!bot.runtime.test_thread_unread(1));
        assert_eq!(bot.state(), DeskThreadState::Working);
        bot.runtime.desk_read_through_newest([1]);
        assert!(bot.runtime.desk_thread_unseen(1));
        assert!(
            bot.runtime.test_thread_unread(1),
            "mark unread also works on a quiet reply"
        );
        bot.runtime.desk_read_through_newest([1]);
        assert!(send(&mut bot.runtime, Some(1), json!({"text":"how far?"})));
        reply(&mut bot, "Halfway");
        assert!(
            !bot.runtime.test_thread_unread(1),
            "waits on its mission until Hide AI reads it as finished"
        );
        bot.runtime
            .test_thread_judged(1, crate::labels::analysis::LabelEnd::Done);
        assert!(bot.runtime.test_thread_unread(1));
        cell(&mut bot, 1, 7319, None);
        bot.runtime.desk_note_mission_inputs();
        reply(&mut bot, "Moving on");
        assert!(
            bot.runtime.test_thread_unread(1),
            "the previous operator turn stays unread"
        );
        bot.runtime.desk_read_through_newest([1]);
        bot.runtime.compose_desk_threads();
        assert!(!bot.runtime.test_thread_unread(1));
        assert!(bot.runtime.desk_thread_unseen(1));
        assert!(
            bot.runtime.test_thread_unread(1),
            "mark unread reaches the latest quiet reply"
        );
    }

    #[test]
    fn thread_conductor_explicit_unread_survives_another_wake_and_a_restart_on_both_lists() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        conducting(&mut bot);
        let on_both = |bot: &Bot| {
            let section = bot.runtime.snapshot.desk_threads.as_ref().unwrap();
            let row = section.rows.iter().find(|row| row.number == 1).unwrap();
            (
                row.unread,
                crate::agent_state::phone::PhoneThreadRow::of(row).unread,
            )
        };
        bot.runtime.desk_read_through_newest([1]);
        bot.letter("report", "ready");
        let last = reply(&mut bot, "Which build?");
        relay(&mut bot, last, &[], true);
        bot.runtime.desk_read_through_newest([1]);
        bot.runtime.compose_desk_threads();
        assert!(!bot.resting().is_empty());
        assert!(bot.runtime.desk_thread_unseen(1));
        assert!(!bot.asks().is_empty(), "the resting question calls again");
        bot.runtime.desk_read_through_newest([1]);
        cell(&mut bot, 1, 7320, None);
        bot.runtime.desk_note_mission_inputs();
        reply(&mut bot, "Continuing");
        bot.runtime.desk_read_through_newest([1]);
        assert!(bot.runtime.desk_thread_unseen(1));
        assert_eq!(on_both(&bot), (true, true));
        cell(&mut bot, 2, 7321, None);
        bot.runtime.desk_note_mission_inputs();
        reply(&mut bot, "Checked");
        assert_eq!(on_both(&bot), (true, true));
        let mut bot = bot.restart(root.path());
        conducting(&mut bot);
        bot.read_in();
        bot.runtime.compose_desk_threads();
        assert_eq!(on_both(&bot), (true, true));
        bot.runtime.desk_read_through_newest([1]);
        bot.runtime.compose_desk_threads();
        assert_eq!(on_both(&bot), (false, false));
    }

    #[test]
    fn thread_conductor_stopping_a_wake_does_not_mark_its_words_unread() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        bot.runtime.desk_read_through_newest([1]);
        bot.letter("report", "ready");
        let (tag, _) = bot.sends().pop().unwrap();
        bot.runtime.test_seat_report(SeatReport::Text {
            tag,
            text: "Looking".into(),
        });
        bot.runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        assert!(!bot.runtime.test_thread_unread(1));
    }

    #[test]
    fn thread_conductor_takes_posted_cells_addressed_to_its_session() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        for (subject, line) in [
            ("mission-report:mission-1", "report refused"),
            ("letter:letter-1", "letter held"),
        ] {
            assert!(
                bot.runtime
                    .post_status(&bot.thread, subject.into(), line.into(), true, 3)
                    .is_ok()
            );
        }
        assert!(bot.runtime.tick_desk_mission_inputs());
        let (tag, text) = bot
            .sends()
            .pop()
            .expect("the posted cells woke their recipient");
        assert!(
            text.contains("letter held") && text.contains("report refused"),
            "{text}"
        );
        ended(&mut bot.runtime, 0, tag);
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
    }

    #[test]
    fn thread_conductor_keeps_pending_work_while_off_and_reopens_above_both_seat_limits() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        let runtime = &mut bot.runtime;
        runtime.desk.stored.settings.threads_cap = Some(1);
        answer(&mut bot);
        bot.runtime.desk.stored.settings.enabled = false;
        assert!(!bot.runtime.conductor_present(&bot.thread));
        assert!(bot.runtime.mission_answers_due().is_empty());
        assert!(bot.runtime.desk_mission_inputs().is_empty());
        bot.runtime.desk.stored.settings.enabled = true;
        assert!(bot.runtime.desk_conductor_rests(1));
        bot.runtime
            .desk_seat_close(0, super::super::seats::Close::MemoryTotal);
        assert!(bot.runtime.conductor_present(&bot.thread));
        assert!(bot.runtime.desk_conductor_rests(1));
        assert!(send(
            &mut bot.runtime,
            None,
            json!({"text":"other busy seat"})
        ));
        assert_eq!(bot.sends().len(), 1);
        bot.runtime.desk.seats.get_mut(0).unwrap().rss_bytes = Some(u64::MAX / 2);
        bot.runtime.desk_note_mission_inputs();
        let (tag, text) = bot.sends().pop().expect("over cap and memory");
        assert!(text.contains("Turn left"));
        assert!(!bot.runtime.desk_conductor_rests(1));
        let seat = bot.runtime.desk.seats.of(1).unwrap();
        ended(&mut bot.runtime, seat, tag);
        assert_eq!(
            bot.runtime.desk.seats.of(1),
            Some(seat),
            "a quiet Conductor keeps its seat"
        );
        assert!(send(
            &mut bot.runtime,
            None,
            json!({"text":"ordinary post"})
        ));
        assert!(bot.sends().is_empty(), "ordinary work still waits");
    }

    #[test]
    fn thread_conductor_reads_its_remote_childs_letter_on_reconnect_once() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        let origin = bot.ledger.agents[0].id.clone();
        let child = Child {
            machine: "mini",
            pane: "w1:p4",
            session: "remote",
        };
        spawn(
            &mut bot.ledger,
            &bot.thread,
            &origin,
            true,
            None,
            "port",
            child,
        )
        .unwrap();
        bot.child = pane_on("mini", "w1:p4", "remote");
        bot.child.name = "child-port".into();
        crate::runtime::delivery::tests::show_rows(&mut bot.runtime, Some("mini"), Vec::new());
        bot.runtime.snapshot.status.remote[0].state = "disconnected".into();
        bot.install();
        assert!(bot.sends().is_empty());
        bot.runtime.snapshot.status.remote[0].state = "connected".into();
        bot.letter("report", "port is ready");
        let (tag, text) = bot.sends().pop().unwrap();
        assert!(text.contains("port is ready"));
        ended(&mut bot.runtime, 0, tag);
        bot.install();
        assert!(bot.sends().is_empty());
    }

    /// Mission-163, c3: a thread that conducts a session on a connected
    /// device reads that session's letters once each across a change of its
    /// agent: the one before on the old agent, the one after on the new,
    /// neither again, and the device session stays the thread's child.
    #[test]
    fn thread_conductor_reads_its_remote_childs_letters_once_each_across_a_switch() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        let origin = bot.ledger.agents[0].id.clone();
        let child = Child {
            machine: "mini",
            pane: "w1:p4",
            session: "remote",
        };
        spawn(
            &mut bot.ledger,
            &bot.thread,
            &origin,
            true,
            None,
            "port",
            child,
        )
        .unwrap();
        bot.child = pane_on("mini", "w1:p4", "remote");
        bot.child.name = "child-port".into();
        crate::runtime::delivery::tests::show_rows(&mut bot.runtime, Some("mini"), Vec::new());
        bot.install();
        assert!(bot.sends().is_empty());
        bot.letter("report", "first report from the device");
        let sent = bot.sent_to();
        assert_eq!(sent.len(), 1);
        let (tag, agent, text) = &sent[0];
        assert_eq!(*agent, crate::desk::AdapterId::CLAUDE);
        assert!(text.contains("first report from the device"));
        ended(&mut bot.runtime, 0, *tag);
        bot.runtime
            .test_thread_switch(1, crate::desk::AdapterId::PI);
        bot.install();
        assert!(
            bot.sends().is_empty(),
            "nothing is read again for the switch"
        );
        bot.letter("report", "second report from the device");
        let sent = bot.sent_to();
        assert_eq!(sent.len(), 1);
        let (_, agent, text) = &sent[0];
        assert_eq!(*agent, crate::desk::AdapterId::PI);
        assert!(text.contains("second report from the device"));
        assert!(!text.contains("first report from the device"));
        assert!(
            bot.ledger
                .agents
                .iter()
                .any(|agent| agent.machine == "mini"
                    && agent.parent.as_deref() == Some(origin.as_str())),
            "the device session stays the thread's child"
        );
    }

    #[test]
    fn thread_conductor_wakes_for_a_stored_close_when_the_ledger_becomes_available() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        conducting(&mut bot);
        cell(&mut bot, 1, 40726, None);
        let mission = &mut bot.runtime.missions.book.missions[0];
        mission.status = crate::missions::MissionStatus::MergeWait;
        mission.wake_seq = 2;
        mission
            .wakes
            .push(serde_json::from_value(json!({"seq":2,"node":"","event":"closed"})).unwrap());
        let saved = crate::missions::encode_mission(mission).unwrap();
        let recipient = mission.conductor.agent_id.clone().unwrap();
        bot.ledger
            .status_seen
            .entry(recipient)
            .or_default()
            .insert("node:mission-1:a".into(), 1);
        bot = bot.restart(root.path());
        bot.runtime.invalidate_delivery();
        bot.runtime.install_mission_store(
            crate::mission_store::MissionStore::new(root.path()),
            crate::mission_store::Restored::Read(crate::missions::decode(&saved).unwrap().book),
        );
        assert!(
            !bot.runtime.tick_desk_mission_inputs(),
            "cannot tell what was read yet"
        );
        assert!(bot.sends().is_empty(), "wait for the ledger's read marks");

        // Neither the book nor a window changes while delivery recovers.
        bot.runtime
            .publish_delivery(Arc::new(bot.ledger.clone()), false);
        assert!(
            bot.runtime.tick_desk_mission_inputs(),
            "the recovered ledger makes the closed cell due: {:?}",
            bot.runtime.desk_mission_inputs()
        );
        bot.read_in();
        bot.runtime.desk_dispatch();
        let sends = bot.sends();
        assert_eq!(
            sends.len(),
            1,
            "a closed seat takes the stored close once: {:?}, {:?}",
            bot.state(),
            bot.runtime.desk_mission_inputs()
        );
        let (tag, text) = sends.into_iter().next().unwrap();
        assert!(
            text.contains("Hide closed mission mission-1") && !text.contains("40726"),
            "{text}"
        );
        ended(&mut bot.runtime, 0, tag);
        bot.runtime.tick_desk_mission_inputs();
        assert!(bot.sends().is_empty(), "the close was already read");
    }

    #[test]
    fn thread_conductor_restart_replays_inputs_until_done_but_draws_the_answer_once() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        conducting(&mut bot);
        cell(&mut bot, 1, 40726, None);
        answer(&mut bot);
        for _ in 0..2 {
            let saved =
                crate::missions::encode_mission(&bot.runtime.missions.book.missions[0]).unwrap();
            bot = bot.restart(root.path());
            bot.runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
            bot.runtime.desk_note_mission_inputs();
            bot.read_in();
            bot.runtime.desk_dispatch();
            let (_, text) = bot.sends().pop().expect("replayed");
            assert!(
                text.contains("40726") && text.contains("Turn left"),
                "{text}"
            );
            assert_eq!(
                bot.items()
                    .iter()
                    .filter(|item| matches!(item, DeskItem::MissionAnswer { .. }))
                    .count(),
                1
            );
        }
        let tag = bot.runtime.desk_turn_tag(0).unwrap();
        ended(&mut bot.runtime, 0, tag);
        assert!(bot.runtime.desk_mission_inputs().is_empty());
        assert!(bot.runtime.missions.book.missions[0].answer.is_none());
    }

    /// The words a stopped mission goes on with are an answer's equal: a turn
    /// a restart cut was handed them and may have done part of it, so the
    /// next one is handed them again, the conversation keeps one line of
    /// them, and a turn that ends done is the last to have them.
    #[test]
    fn thread_conductor_restart_hands_a_stopped_missions_words_again_until_a_turn_took_them() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        conducting(&mut bot);
        assert!(bot.runtime.mission_halt_event("mission-1"));
        let halt = |bot: &Bot| bot.runtime.missions.book.missions[0].halt.clone().unwrap();
        let key = halt(&bot).key;
        assert!(
            bot.runtime
                .mission_go_on_event("mission-1", key, "Only the token table")
        );
        for _ in 0..2 {
            let saved =
                crate::missions::encode_mission(&bot.runtime.missions.book.missions[0]).unwrap();
            bot = bot.restart(root.path());
            bot.runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
            bot.runtime.desk_note_mission_inputs();
            bot.read_in();
            bot.runtime.desk_dispatch();
            let (_, text) = bot.sends().pop().expect("handed again");
            assert_eq!(text.matches("Only the token table").count(), 1, "{text}");
            assert!(halt(&bot).telling().is_some(), "no turn took them yet");
            assert_eq!(
                bot.items()
                    .iter()
                    .filter(|item| matches!(item, DeskItem::MissionAnswer { .. }))
                    .count(),
                1
            );
        }
        let tag = bot.runtime.desk_turn_tag(0).unwrap();
        ended(&mut bot.runtime, 0, tag);
        assert!(halt(&bot).telling().is_none(), "taken once");
        bot.runtime.desk_note_mission_inputs();
        assert!(bot.sends().is_empty());
    }

    /// While the mission it conducts is stopped, a message an automation, a
    /// connection or another bot left in its line starts no turn; the
    /// operator's own does, past one that waits before it.
    #[test]
    fn thread_conductor_of_a_stopped_mission_goes_for_the_operators_message_alone() {
        use crate::model::DeskThreadOpener;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        assert!(bot.runtime.mission_halt_event("mission-1"));
        let queue = |bot: &mut Bot, id: u64, text: &str, author: DeskThreadOpener| {
            let body = bot.runtime.desk.threads.body_mut(1).unwrap();
            let mut message: crate::model::DeskQueuedMessage = serde_json::from_value(json!({
                "id": id, "text": text, "at_ms": 1, "mentions": []
            }))
            .unwrap();
            message.author = author;
            body.queued.push(message);
            bot.runtime.desk.threads.changed(1);
            bot.runtime.desk_dispatch();
        };
        for (id, author) in [
            (
                901,
                DeskThreadOpener::Connection {
                    id: "c1".into(),
                    name: "tool".into(),
                },
            ),
            (
                902,
                DeskThreadOpener::Bot {
                    id: "b9".into(),
                    name: "Other".into(),
                },
            ),
        ] {
            queue(&mut bot, id, "Look at this", author);
            assert!(bot.sends().is_empty(), "{id} waits for the mission");
        }
        queue(&mut bot, 903, "Stop there", DeskThreadOpener::default());
        let (_, text) = bot.sends().pop().expect("the operator's own goes");
        assert!(
            text.contains("Stop there") && !text.contains("Look at this"),
            "{text}"
        );
    }

    #[test]
    fn thread_conductor_keeps_an_answer_across_a_new_question_and_a_cancelled_turn() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        answer(&mut bot);
        bot.runtime.desk_note_mission_inputs();
        let (tag, text) = bot.sends().pop().unwrap();
        assert!(text.contains("Turn left"));
        bot.runtime
            .decide_mission(
                "mission-1",
                Some("And then?".into()),
                (None, vec![], None, None, vec![]),
                None,
                30,
            )
            .unwrap();
        let saved =
            crate::missions::encode_mission(&bot.runtime.missions.book.missions[0]).unwrap();
        bot.runtime.missions.book = crate::missions::decode(&saved).unwrap().book;
        bot.runtime.test_seat_report(SeatReport::TurnEnded {
            tag,
            outcome: TurnOutcome::Cancelled,
        });
        bot.runtime.desk_note_mission_inputs();
        assert!(send(&mut bot.runtime, Some(1), json!({"text":"continue"})));
        let (tag, text) = bot.sends().pop().unwrap();
        assert!(
            text.contains("Which direction?") && text.contains("Turn left"),
            "{text}"
        );
        ended(&mut bot.runtime, 0, tag);
        let mission = &bot.runtime.missions.book.missions[0];
        assert_eq!(mission.decision.as_deref(), Some("And then?"));
        assert!(mission.turn_answers.is_empty());
        assert_eq!(
            bot.items()
                .iter()
                .filter(|item| matches!(item, DeskItem::MissionAnswer { .. }))
                .count(),
            1
        );
    }

    fn reply(bot: &mut Bot, text: &str) -> u64 {
        let (tag, _) = bot.sends().pop().expect("woke");
        bot.runtime.test_seat_report(SeatReport::Text {
            tag,
            text: text.into(),
        });
        ended(&mut bot.runtime, 0, tag);
        bot.runtime
            .desk
            .threads
            .line(1)
            .unwrap()
            .last_reply
            .unwrap()
    }

    /// Hide AI's turn-end judgment of the reply `through`, which relayed the
    /// questions of `panes` it was handed (PRD bot-thread-analysis D-12).
    fn relay(bot: &mut Bot, through: u64, panes: &[&str], question: bool) {
        let questions = bot
            .runtime
            .desk_label_relay_of(1)
            .filter(|(reply, _)| *reply == through)
            .map(|(_, questions)| questions.clone())
            .unwrap_or_default();
        let relayed = panes
            .iter()
            .map(|pane| {
                questions
                    .iter()
                    .find(|ask| ask.key.0 == *pane)
                    .expect("the turn was handed that question")
                    .key
                    .clone()
            })
            .collect();
        bot.runtime
            .desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
                number: 1,
                reply: Some((
                    through,
                    if question {
                        crate::labels::analysis::LabelEnd::Question
                    } else {
                        crate::labels::analysis::LabelEnd::Done
                    },
                )),
                line: Some("Which signing key?".into()),
                relayed,
                ..Default::default()
            }]);
    }

    /// B16: a session's request wakes its thread at rest; the turn reads it
    /// in the envelope a pane agent's hook gets, the thread shows the
    /// sender's letter line, and the letter wakes it no more.
    #[test]
    fn a_request_from_its_session_wakes_a_resting_thread_with_the_senders_line() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(bot.sends().is_empty(), "nothing owed yet");

        let id = bot.letter("request", "which branch?");
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the letter woke the thread: {sends:?}");
        let (tag, text) = &sends[0];
        assert!(
            text.contains(&format!("Hide letter {id} from child-fix"))
                && text.contains("which branch?"),
            "{text}"
        );
        assert!(bot.items().iter().any(|item| matches!(
            item,
            DeskItem::Letter { letter_id, name, letter_kind, .. }
                if *letter_id == id && name == "child-fix" && letter_kind == "request"
        )));
        assert_eq!(bot.state(), DeskThreadState::Thinking);

        ended(&mut bot.runtime, 0, *tag);
        bot.install();
        assert!(bot.sends().is_empty(), "a letter read wakes no second turn");
    }

    /// A letter wakes a thread whose agent's adapter an update left out of
    /// place: the turn it owes fetches the adapter, and goes once it is there.
    #[test]
    fn a_letter_to_a_thread_without_its_adapter_fetches_it_and_is_read_after() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let agent = AdapterId::CLAUDE;
        let look = |bot: &mut Bot, state| {
            bot.runtime
                .desk_report(Report::Availability(vec![(agent, state, None)]));
        };
        look(&mut bot, DeskAgentState::NotFetched);
        assert!(bot.received.try_iter().next().is_none(), "nothing is owed");

        bot.letter("request", "which branch?");
        let orders: Vec<_> = bot.received.try_iter().collect();
        assert!(
            matches!(orders[..], [Order::Install { adapter, .. }] if adapter == agent),
            "the fetch and no turn"
        );
        look(&mut bot, DeskAgentState::Ready);
        assert_eq!(bot.sends().len(), 1);
    }

    /// B16: a progress letter wakes nothing; the next turn that starts for
    /// another reason reads it.
    #[test]
    fn a_progress_letter_wakes_nothing_and_rides_the_next_turn() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.letter("progress", "half done");
        assert!(bot.sends().is_empty());
        assert_eq!(bot.state(), DeskThreadState::Done);

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "how is it going?"})
        ));
        let sends = bot.sends();
        assert_eq!(sends.len(), 1);
        assert!(sends[0].1.contains("half done") && sends[0].1.ends_with("how is it going?"));
    }

    /// with-hide/hide#4635: a thread reads the one rule of what wakes a
    /// sleeping pane agent (`Ledger::wakes`). Another bot thread's letter of
    /// any kind but progress wakes a thread at rest, and a progress letter
    /// wakes it only as the answer it waits on.
    #[test]
    fn another_threads_letter_wakes_a_resting_thread_by_the_rule_of_a_sleeping_agent() {
        let other = Actor::desk_thread(2, NODE);
        for (kind, asked, wakes) in [
            ("report", false, true),
            ("request", false, true),
            ("block", false, true),
            ("progress", false, false),
            ("progress", true, true),
        ] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            let mut write = |from: &Actor, to: &Actor, kind: &str, at| {
                crate::delivery::mailbox::send(
                    &mut bot.ledger,
                    from,
                    to,
                    kind,
                    "merged, ready to deploy",
                    kind,
                    None,
                    at,
                )
                .unwrap();
            };
            if asked {
                write(&bot.thread, &other, "request", 10);
            }
            write(&other, &bot.thread, kind, 20);
            bot.install();
            let sends = bot.sends();
            assert_eq!(sends.len(), usize::from(wakes), "{kind}, asked {asked}");
            if let Some((_, text)) = sends.first() {
                assert!(text.contains("ready to deploy"), "{text}");
            }
        }
    }

    /// with-hide/hide#4635: a resting thread keeps its words on disk alone,
    /// and a letter has them read in first. A window that shows the thread
    /// can bring them in meanwhile, which starts nothing: the letter's own
    /// read still starts the turn.
    #[test]
    fn a_letter_wakes_a_thread_whose_words_another_read_brought_in_first() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        assert!(bot.runtime.desk.threads.body(1).is_none());
        bot.letter("report", "merged");
        assert!(bot.sends().is_empty(), "its words are not here yet");
        bot.read_in();
        let dir = bot.runtime.desk.threads.dir().expect("the threads' folder");
        let body = crate::desk::thread_store::read_body(&dir, 1);
        bot.runtime.desk_owed_body_read(1, body);
        assert_eq!(bot.sends().len(), 1);
    }

    /// with-hide/hide#4635: a letter that came while its thread's agent could
    /// not run (its program gone, its account signed out) has the thread's
    /// words read in once the agent can, though no other letter comes.
    #[test]
    fn a_letter_kept_while_its_agent_could_not_run_wakes_the_thread_once_it_can() {
        type Change = fn(&mut Runtime, bool);
        let program: Change = |runtime, runs| {
            let state = match runs {
                true => DeskAgentState::Ready,
                false => DeskAgentState::CliMissing,
            };
            runtime.desk_report(Report::Availability(vec![(AdapterId::CLAUDE, state, None)]));
        };
        let account: Change = |runtime, runs| {
            runtime.desk.sign_in.insert((AdapterId::CLAUDE, None), runs);
            runtime.desk_report(Report::Availability(Vec::new()));
        };
        for (what, change) in [("program", program), ("account", account)] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::stored(root.path()).restart(root.path());
            change(&mut bot.runtime, false);
            bot.letter("report", "merged");
            assert!(bot.sends().is_empty(), "{what}");
            assert!(bot.runtime.desk.threads.body(1).is_none(), "{what}");
            let text = bot.turn_after(|runtime| change(runtime, true));
            assert!(text.is_some_and(|text| text.contains("merged")), "{what}");
        }
    }

    /// with-hide/hide#4635: a file another program holds is read again after
    /// the waits a refused letter wake takes, three times in all; a file that
    /// is broken is read once.
    #[test]
    fn a_threads_file_is_read_again_only_while_it_is_held_and_three_times_in_all() {
        use crate::desk::thread_store::Within;
        let failed = |held| Within::Failed {
            reason: "refused".into(),
            bytes: 0,
            held,
        };
        let whole = |value| Within::Read { value, bytes: 0 };
        let seconds = |waits: &[u64]| -> Vec<_> {
            let second = std::time::Duration::from_secs;
            waits.iter().map(|wait| second(*wait)).collect()
        };
        for (answers, read, waits) in [
            (
                vec![failed(true), failed(true), whole(7)],
                true,
                &[5, 10][..],
            ),
            (
                vec![failed(true), failed(true), failed(true), whole(7)],
                false,
                &[5, 10],
            ),
            (vec![failed(false), whole(7)], false, &[]),
        ] {
            let mut answers = answers.into_iter();
            let waited = std::cell::RefCell::new(Vec::new());
            let came = read_while_held(
                || answers.next().expect("no more reads than answers"),
                |wait| waited.borrow_mut().push(wait),
            );
            assert_eq!(matches!(came, Within::Read { value: 7, .. }), read);
            assert_eq!(waited.into_inner(), seconds(waits));
        }
    }

    /// with-hide/hide#4635: a thread's words that could not be read are not
    /// asked for again by the reports that follow, only once the thread is
    /// owed something new, whose turn then reads both letters.
    #[test]
    fn unreadable_words_are_read_again_only_when_their_thread_is_owed_something_new() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        bot.letter("report", "merged");
        bot.runtime.desk_owed_body_read(1, Err("is broken".into()));
        let mut ledger = bot.ledger.clone();
        crate::delivery::mailbox::send(
            &mut ledger,
            &bot.child,
            &bot.thread,
            "next",
            "deployed too",
            "report",
            None,
            20,
        )
        .unwrap();
        let text = bot.turn_after(|runtime| {
            runtime.desk_report(Report::Availability(Vec::new()));
            assert!(!runtime.desk_reads_a_body());
            runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
            runtime.desk_note_letters(&ledger);
        });
        let text = text.expect("the new letter's turn");
        assert!(
            text.contains("merged") && text.contains("deployed too"),
            "{text}"
        );
    }

    /// with-hide/hide#4635: the sender of a letter whose thread's words could
    /// not be read is told as one whose sleeping recipient could not be
    /// woken, once, and to cancel it or tell the operator, since another
    /// letter meets the same file; a bot thread reads it with a turn of its
    /// own.
    #[test]
    fn the_sender_of_a_letter_to_an_unreadable_thread_is_told_once() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let unreadable = bot.runtime.test_new_thread();
        bot.runtime.desk.threads.drop_body(unreadable);
        let sent = crate::delivery::mailbox::send(
            &mut bot.ledger,
            &bot.thread,
            &Actor::desk_thread(unreadable, NODE),
            "merged",
            "merged, ready to deploy",
            "report",
            None,
            10,
        )
        .unwrap();
        bot.install();
        assert!(bot.sends().is_empty());
        bot.runtime
            .desk_owed_body_read(unreadable, Err("is broken".into()));
        bot.runtime.drive_letter_wakes();
        assert!(bot.runtime.tick_desk_mission_inputs());
        let (tag, text) = bot.sends().pop().expect("the sender's turn");
        assert!(
            text.contains(&sent.id) && text.contains("its saved conversation could not be read"),
            "{text}"
        );
        assert!(
            text.contains(&format!("hide letter cancel {}", sent.id))
                && !text.contains("Send another letter"),
            "{text}"
        );
        ended(&mut bot.runtime, 0, tag);
        bot.runtime.letter_wakes.touch();
        bot.runtime.drive_letter_wakes();
        bot.runtime.tick_desk_mission_inputs();
        assert!(bot.sends().is_empty(), "told once");
    }

    /// with-hide/hide#4635: a thread whose seat gave its process up is asleep
    /// to an agent that asks, stopped and not connected, as a pane agent Hide
    /// put to sleep is; with its process still there it runs.
    #[test]
    fn a_thread_whose_seat_closed_reads_asleep() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let id = bot.ledger.agents[0].id.clone();
        let shown = |bot: &Bot| {
            let answer = crate::coordination::executor::Shown::read(&bot.runtime, &bot.child, &id)
                .unwrap()
                .answer(bot.child.pane_reader());
            ["runtime", "connection"].map(|field| answer[field].as_str().unwrap().to_owned())
        };
        assert_eq!(shown(&bot), ["running", "connected"]);
        bot.runtime
            .desk_seat_close(0, super::super::seats::Close::Slept);
        assert_eq!(shown(&bot), ["asleep", "disconnected"]);
    }

    /// B16: a letter that comes while the thread works waits for the turn
    /// to end, and one that comes with the operator's post waiting is read
    /// in the same turn as the post.
    #[test]
    fn a_letter_waits_behind_a_running_turn_and_is_read_with_a_waiting_post() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "status?"})));
        let (tag, _) = bot.sends().pop().expect("the reply went");
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "and then deploy"})
        ));
        bot.letter("block", "tests need a login");
        assert!(
            bot.sends().is_empty(),
            "the running turn is not interrupted"
        );

        ended(&mut bot.runtime, 0, tag);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "one turn reads both: {sends:?}");
        let text = &sends[0].1;
        assert!(
            text.contains("tests need a login") && text.ends_with("and then deploy"),
            "{text}"
        );
    }

    /// B19 (Conductor's addition 4): a letter that comes while its thread
    /// waits for a seat is read when the thread starts.
    #[test]
    fn a_letter_while_the_thread_waits_for_a_seat_is_read_when_it_starts() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.runtime.desk.stored.settings.threads_cap = Some(1);
        // Another thread takes the one seat and works.
        assert!(send(&mut bot.runtime, None, json!({"text": "other work"})));
        let (other, _) = bot.sends().pop().expect("thread 2 went");
        bot.letter("request", "merge now?");
        assert!(bot.sends().is_empty());
        assert_eq!(bot.state(), DeskThreadState::Waiting);
        assert!(
            bot.asks().is_empty(),
            "nothing reaches the operator while it waits"
        );

        ended(&mut bot.runtime, 0, other);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "{sends:?}");
        assert!(sends[0].1.contains("merge now?"));
    }

    /// B17, B19: a session blocked at a prompt wakes its thread with the
    /// note a pane parent gets; while the thread works the operator is not
    /// called, and its line is the thread's state.
    #[test]
    fn a_blocked_session_wakes_its_thread_and_calls_no_one_while_it_works() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(asking);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "{sends:?}");
        assert!(
            sends[0].1.contains(&format!(
                "is blocked at a prompt: read it with `hide pane read {CHILD_PANE}`"
            )),
            "{}",
            sends[0].1
        );
        assert_eq!(bot.state(), DeskThreadState::Thinking);
        assert!(bot.asks().is_empty());
    }

    /// B17, B18: a session the thread started that stops at a prompt before
    /// its agent shows a session (Claude's folder trust comes first) is the
    /// thread's from the moment its pane exists: its row is the thread's
    /// work, never the operator's, the thread is told of the prompt, and its
    /// agent may answer there.
    #[test]
    fn a_session_that_stops_before_its_first_session_is_the_threads_from_its_pane() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let origin = bot.ledger.agents[0].id.clone();
        let thread = bot.thread.clone();
        waiting_start(&mut bot.ledger, &thread, &origin, true, "w1:p3");
        bot.install();
        let mut rows = vec![
            crate::sidebar::project_agents(
                serde_json::from_value(json!({"agents": [{
                    "pane_id": "w1:p3", "agent": "claude", "agent_status": "idle",
                    "state_change_seq": 1,
                }]}))
                .unwrap(),
            )
            .agents
            .remove(0),
        ];
        assert_eq!(rows[0].lineage_session, None, "no session shown yet");
        asking(&mut rows[0]);
        rows[0].changed_at_unix_ms = Some(5);
        bot.runtime.lay_bot_work(&mut rows);
        assert_eq!(
            rows[0].bot_owner,
            Some(crate::model::BotOwner::kept(1)),
            "the thread's work"
        );

        bot.runtime.snapshot.navigator.agents = rows;
        assert_eq!(bot.send_refusal("w1:p3"), None, "its agent answers there");
        bot.runtime.desk_note_session_asks();
        let sends = bot.sends();
        assert!(
            sends
                .iter()
                .any(|(_, text)| text.contains("read it with `hide pane read w1:p3`")),
            "{sends:?}"
        );
    }

    /// B45: a thread whose turn ended with its session's prompt still open
    /// puts up its one line, which goes once the session no longer asks.
    #[test]
    fn a_thread_that_rests_with_its_sessions_prompt_open_calls_the_operator_until_it_closes() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(asking);
        let (tag, _) = bot.sends().pop().expect("woke");
        ended(&mut bot.runtime, 0, tag);
        assert!(bot.sends().is_empty(), "the same prompt wakes it no more");
        assert_eq!(bot.state(), DeskThreadState::Asking);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == CHILD_PANE),
            "{:?}",
            bot.asks()
        );

        bot.row(|row| row.set_activity("working"));
        assert!(bot.asks().is_empty(), "answered");
        assert_ne!(bot.state(), DeskThreadState::Asking);
    }

    /// with-hide/hide#3838: a thread that asks shows, over its box, what it
    /// asks. Resting with its session's prompt open, its 내 차례 line and
    /// its `확인할 것` are the same ask, which `×` can fold; answered, the dot
    /// and the tray go together.
    #[test]
    fn a_thread_asking_for_its_sessions_prompt_shows_that_prompt_over_its_box() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(|row| {
            asking(row);
            row.detail = Some("Pick the signing key".into());
        });
        let (tag, _) = bot.sends().pop().expect("woke");
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let line = bot
            .runtime
            .snapshot
            .desk_threads
            .as_deref()
            .and_then(|section| section.asks.first().cloned())
            .expect("its 내 차례 line");

        assert!(
            matches!(&line.ask, DeskThreadAskKind::Session { line, .. } if line == "Pick the signing key"),
            "in its row's own words: {line:?}"
        );
        let page = super::super::tests::page(&bot.runtime);
        let over = |bot: &Bot| {
            let section = bot.runtime.snapshot.desk_threads.as_deref().unwrap();
            section.bots[0].checks.clone()
        };
        let [check] = over(&bot).try_into().expect("over the main box too");
        assert_eq!((&check.id, check.folds), (&line.id, true));
        assert!(
            matches!(&check.what, crate::model::DeskCheckKind::Session { line, .. } if line == "Pick the signing key"),
            "{check:?}"
        );
        assert_eq!(page.question, Some(line), "the tray shows the line");
        assert!(page.question_folds, "a session's call can be folded");

        bot.row(|row| row.set_activity("working"));
        assert_ne!(bot.state(), DeskThreadState::Asking);
        assert_eq!(super::super::tests::page(&bot.runtime).question, None);
        assert!(over(&bot).is_empty());
    }

    /// Folding a session's call (`desk_ask_fold` `dismissed`) takes it out of
    /// 내 차례, 쉬는 중 and the tray so the thread rests without answering the
    /// session; `open` brings it back, and a newer ask from the session still
    /// comes to 내 차례.
    #[test]
    fn a_session_call_folds_and_reopens_without_answering_the_session() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(|row| {
            asking(row);
            row.detail = Some("Update profile link before posting".into());
        });
        let (tag, _) = bot.sends().pop().expect("woke");
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let id = super::super::tests::page(&bot.runtime)
            .question
            .expect("session call")
            .id;

        assert!(super::super::tests::event(
            &mut bot.runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": "dismissed"}),
        ));
        assert!(bot.asks().is_empty(), "left 내 차례");
        assert!(
            bot.runtime
                .snapshot
                .desk_threads
                .as_deref()
                .is_none_or(|section| section.resting.is_empty()),
            "left 쉬는 중"
        );
        assert_eq!(super::super::tests::page(&bot.runtime).question, None);
        assert_eq!(bot.state(), DeskThreadState::Done);
        assert!(bot.sends().is_empty(), "nothing sent to the thread");

        assert!(super::super::tests::event(
            &mut bot.runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": "open"}),
        ));
        assert_eq!(bot.state(), DeskThreadState::Asking);
        assert_eq!(
            super::super::tests::page(&bot.runtime)
                .question
                .map(|ask| ask.id),
            Some(id.clone())
        );

        assert!(super::super::tests::event(
            &mut bot.runtime,
            "desk_ask_fold",
            json!({"ids": [id], "status": "dismissed"}),
        ));
        assert!(bot.asks().is_empty());

        bot.row(|row| {
            asking(row);
            row.changed_at_unix_ms = Some(99);
            row.detail = Some("Second question".into());
        });
        let (tag, _) = bot.sends().pop().expect("new ask wakes the thread");
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(bot.state(), DeskThreadState::Asking);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { line, .. }] if line == "Second question"),
            "{:?}",
            bot.asks()
        );
    }

    /// with-hide/hide#3841: a thread whose session stopped on a screen only
    /// a person ends says, over its box and in 내 차례, what stopped it, the
    /// one value the session's row says it by, never a message of the turn
    /// before; the screen let go, the line goes with it.
    #[test]
    fn a_thread_whose_session_stopped_on_a_screen_says_why_over_its_box() {
        let stop = crate::model::AskSubject::Screen {
            asks: hide_agent_adapter::definition::Asks::AnotherAccount,
        };
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(|row| {
            asking(row);
            row.ask_subject = Some(stop.clone());
            row.message = Some("Earlier turn's message".into());
        });
        let (tag, _) = bot.sends().pop().expect("woke");
        ended(&mut bot.runtime, 0, tag);
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let line = bot
            .runtime
            .snapshot
            .desk_threads
            .as_deref()
            .and_then(|section| section.asks.first().cloned())
            .expect("its 내 차례 line");
        assert!(
            matches!(&line.ask, DeskThreadAskKind::Session { line, subject, .. }
                if line.is_empty() && subject.as_ref() == Some(&stop)),
            "said by what stopped it: {line:?}"
        );
        let page = super::super::tests::page(&bot.runtime);
        assert_eq!(page.question, Some(line), "the tray shows the line");

        bot.row(|row| {
            row.set_activity("working");
            row.ask_subject = None;
        });
        assert_eq!(super::super::tests::page(&bot.runtime).question, None);
    }

    /// Its session's question Hide AI read off a turn end, which the thread
    /// read and left open with a reply, leaves Needs You once the operator
    /// read that reply, its turn mark dimmed, and comes back when the reply
    /// is unread again; its agent's own question in the same steps stays
    /// until answered, read or not (threads #10 and #11, 2026-12-04, where
    /// the declining reply was a question Hide AI read as well).
    #[test]
    fn a_sessions_question_hide_ai_read_leaves_needs_you_once_the_thread_is_read() {
        let row_of = |bot: &Bot| {
            bot.runtime
                .snapshot
                .desk_threads
                .as_deref()
                .and_then(|section| section.rows.iter().find(|row| row.number == 1))
                .map(|row| (row.state, row.mark_read, row.unread))
                .expect("thread 1's row")
        };
        let seen = |bot: &mut Bot, unread: bool| {
            let through = bot.runtime.desk.threads.line(1).unwrap().last_reply;
            let payload = if unread {
                json!({"thread": 1, "unread": true})
            } else {
                json!({"thread": 1, "through": through})
            };
            assert!(event(&mut bot.runtime, "desk_thread_seen", payload));
        };
        let passes_it_up = |bot: &mut Bot| {
            let reply = reply(bot, "Which signing key should the session use?");
            assert!(bot.sends().is_empty(), "the same question wakes it no more");
            // Thread #11: Hide AI reads the declining reply as the thread's own
            // question to the operator too, so both stand on the one line.
            let handed = bot
                .runtime
                .desk_label_relay_of(1)
                .is_some_and(|(at, asks)| *at == reply && !asks.is_empty());
            relay(bot, reply, if handed { &[CHILD_PANE] } else { &[] }, true);
        };

        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(ai_question);
        passes_it_up(&mut bot);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == CHILD_PANE),
            "{:?}",
            bot.asks()
        );
        assert_eq!(row_of(&bot), (DeskThreadState::Asking, false, true));

        assert!(bot.resting().is_empty());

        seen(&mut bot, false);
        assert!(bot.asks().is_empty(), "read, it left Needs You");
        assert!(
            matches!(bot.resting().as_slice(), [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == CHILD_PANE),
            "and rests in 쉬는 중: {:?}",
            bot.resting()
        );
        assert_eq!(
            row_of(&bot),
            (DeskThreadState::Asking, true, false),
            "the thread still asks, its turn mark dimmed"
        );

        seen(&mut bot, true);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { .. }]),
            "unread again, it stands again"
        );
        assert!(bot.resting().is_empty());
        // A 내 차례 line's `읽음으로 표시` reads it through its last reply.
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1})
        ));
        assert!(bot.asks().is_empty());
        assert_eq!(bot.resting().len(), 1);

        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(native_question);
        passes_it_up(&mut bot);
        seen(&mut bot, false);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { .. }]),
            "a native question stays until answered"
        );
        assert!(bot.resting().is_empty());
        assert_eq!(row_of(&bot), (DeskThreadState::Asking, false, false));
    }

    #[test]
    fn a_read_session_question_leaves_other_prompts_and_requests_in_needs_you() {
        const SECOND: &str = "w1:p3";
        for remaining in ["question", "approval", "block", "request"] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            let expected_pane = if remaining == "request" {
                CHILD_PANE
            } else {
                SECOND
            };
            if remaining == "request" {
                bot.row(|row| {
                    ai_question(row);
                    row.message = Some("Which signing key?".into());
                });
                bot.letter("request", "Which branch should I deploy?");
            } else {
                bot.second(SECOND);
                bot.asking_rows(&[CHILD_PANE, SECOND]);
                let rows = &mut bot.runtime.snapshot.navigator.agents;
                ai_question(&mut rows[0]);
                rows[1].blocked = false;
                match remaining {
                    "question" => native_question(&mut rows[1]),
                    "block" => {
                        rows[1].demand = "none".into();
                        rows[1].blocked = true;
                    }
                    _ => {}
                }
                bot.runtime.desk_note_session_asks();
            }
            let through = reply(
                &mut bot,
                "Please choose the signing key for the first session.",
            );
            relay(&mut bot, through, &[CHILD_PANE], false);
            if remaining == "request" {
                let (tag, _) = bot.sends().pop().expect("the request woke another turn");
                ended(&mut bot.runtime, 0, tag);
            }
            assert!(event(
                &mut bot.runtime,
                "desk_thread_seen",
                json!({"thread": 1, "through": through})
            ));
            let asks = bot.asks();
            assert!(
                matches!(asks.as_slice(), [DeskThreadAskKind::Session {pane_id, line, ..}]
                    if pane_id == expected_pane
                        && (remaining != "request" || line == "Which branch should I deploy?")),
                "{remaining}: {asks:?}"
            );
            assert!(bot.resting().is_empty(), "{remaining}");
        }
    }

    #[test]
    fn a_silent_turn_cannot_make_a_session_question_read() {
        for previous_reply in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            if previous_reply {
                assert!(send(&mut bot.runtime, Some(1), json!({"text": "Status?"})));
                let through = reply(&mut bot, "Status: ready.");
                assert!(event(
                    &mut bot.runtime,
                    "desk_thread_seen",
                    json!({"thread": 1, "through": through})
                ));
            }
            bot.row(ai_question);
            let (tag, _) = bot.sends().pop().expect("woke");
            ended(&mut bot.runtime, 0, tag);
            assert_eq!(
                bot.asks().len(),
                1,
                "silent with previous reply={previous_reply}"
            );
            assert!(bot.resting().is_empty());

            assert!(send(
                &mut bot.runtime,
                Some(1),
                json!({"text": "List the builds."})
            ));
            let through = reply(&mut bot, "Two builds finished.");
            relay(&mut bot, through, &[], false);
            assert!(event(
                &mut bot.runtime,
                "desk_thread_seen",
                json!({"thread": 1, "through": through})
            ));
            assert_eq!(
                bot.asks().len(),
                1,
                "an unrelated later reply cannot read the ask"
            );
        }
    }

    #[test]
    fn reading_one_relayed_question_leaves_the_unmentioned_question() {
        const SECOND: &str = "w1:p3";
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.second(SECOND);
        bot.asking_rows(&[CHILD_PANE, SECOND]);
        let rows = &mut bot.runtime.snapshot.navigator.agents;
        ai_question(&mut rows[0]);
        ai_question(&mut rows[1]);
        rows[1].message = Some("Which branch?".into());
        bot.runtime.desk_note_session_asks();
        let first = reply(&mut bot, "Which signing key should the first session use?");
        assert_eq!(bot.runtime.desk_label_relay_of(1).unwrap().1.len(), 2);
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": first})
        ));
        relay(&mut bot, first, &[CHILD_PANE], false);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == SECOND)
        );

        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "Any other questions?"})
        ));
        let second = reply(&mut bot, "Which branch should the second session use?");
        relay(&mut bot, second, &[SECOND], false);
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": second})
        ));
        assert!(bot.asks().is_empty());
    }

    #[test]
    fn the_tenth_question_can_be_read_from_the_same_reply() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let panes = [
            CHILD_PANE, "w1:p10", "w1:p11", "w1:p12", "w1:p13", "w1:p14", "w1:p15", "w1:p16",
            "w1:p17", "w1:p18", "w1:p19",
        ];
        for &pane in &panes[1..] {
            bot.second(pane);
        }
        bot.asking_rows(&panes);
        for row in &mut bot.runtime.snapshot.navigator.agents {
            ai_question(row);
            row.message = Some(format!("Sign the release for {}?", row.pane_id));
        }
        bot.runtime.desk_note_session_asks();
        let words = panes[..10]
            .iter()
            .map(|pane| format!("Sign the release for {pane}?"))
            .collect::<Vec<_>>()
            .join("\n");
        let through = reply(&mut bot, &words);
        let (_, questions) = bot.runtime.desk_label_relay_of(1).unwrap();
        assert_eq!(questions.len(), 11);
        let tenth = questions
            .iter()
            .find(|ask| ask.key.0 == panes[9])
            .unwrap()
            .key
            .clone();
        relay(&mut bot, through, &panes[..9], true);
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": through })
        ));
        bot.runtime
            .desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
                number: 1,
                reply: Some((through, crate::labels::analysis::LabelEnd::Question)),
                relayed: vec![tenth],
                ..Default::default()
            }]);
        assert!(
            matches!(bot.asks().as_slice(), [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == panes[10])
        );
    }

    #[test]
    fn a_later_reply_neither_hides_a_new_question_nor_changes_which_reply_to_unread() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(ai_question);
        let covering = reply(&mut bot, "Please choose the signing key.");
        relay(&mut bot, covering, &[CHILD_PANE], false);
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "What else?"})
        ));
        let later = reply(&mut bot, "Which version should I deploy?");
        bot.runtime
            .desk_thread_labels(vec![crate::labels::worker::ThreadLabel {
                number: 1,
                reply: Some((later, crate::labels::analysis::LabelEnd::Question)),
                line: Some("Which version?".into()),
                ..Default::default()
            }]);
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": covering})
        ));
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Question { .. }]
        ));
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "through": later})
        ));
        assert!(bot.asks().is_empty());
        assert!(matches!(
            bot.resting().as_slice(),
            [DeskThreadAskKind::Session { .. }]
        ));
        assert!(event(
            &mut bot.runtime,
            "desk_thread_seen",
            json!({"thread": 1, "unread": true})
        ));
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { .. }]
        ));
    }

    /// B45: a request the thread read and left unanswered at rest is the
    /// thread's line too, until it is answered.
    #[test]
    fn a_request_left_unanswered_at_rest_calls_the_operator() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let id = bot.letter("request", "which branch?");
        let (tag, _) = bot.sends().pop().expect("woke");
        ended(&mut bot.runtime, 0, tag);
        // The core confirmed it as the thread's intake.
        crate::delivery::mailbox::apply(
            &mut bot.ledger,
            &bot.thread,
            None,
            &Command::Confirm {
                ids: vec![id.clone()],
            },
            20,
        )
        .unwrap();
        bot.install();
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { line, .. }] if line == "which branch?"
        ));
        // with-hide/hide#3838: the thread asks, and its tray says what.
        assert_eq!(bot.state(), DeskThreadState::Asking);
        let shown = super::super::tests::page(&bot.runtime).question;
        assert_eq!(shown.map(|ask| ask.ask), bot.asks().first().cloned());

        crate::delivery::mailbox::apply(
            &mut bot.ledger,
            &bot.thread,
            None,
            &Command::Reply {
                id,
                intent: "answer".into(),
                body: "main".into(),
                now: false,
            },
            21,
        )
        .unwrap();
        bot.install();
        assert!(bot.asks().is_empty(), "answered");
        assert_ne!(bot.state(), DeskThreadState::Asking);
        assert_eq!(super::super::tests::page(&bot.runtime).question, None);
    }

    /// B19: a thread that cannot move (its process stopped) and a session
    /// that asks put up the thread's line at once, and nothing wakes it.
    #[test]
    fn a_stopped_thread_with_its_session_asking_calls_the_operator_at_once() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        if let Some(line) = bot.runtime.desk.threads.line_mut(1) {
            line.stopped = Some(ThreadStopped::Process);
        }
        bot.row(asking);
        assert!(bot.sends().is_empty());
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { .. }]
        ));
    }

    /// B17: a sign-in its session waits on is the operator's: the thread's
    /// line comes at once and the thread is not woken for it.
    #[test]
    fn a_sign_in_its_session_waits_on_is_the_operators_through_the_thread() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(|row| {
            row.set_activity("working");
            row.human_turn = Some(crate::model::HumanTurnLead {
                id: "h1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                pane_id: CHILD_PANE.into(),
                title: "child-fix".into(),
                device_id: None,
                since_unix_ms: Some(3),
                own: true,
            });
        });
        assert!(bot.sends().is_empty(), "the bot does not answer a sign-in");
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { line, .. }] if line == "github.com/login"
        ));
    }

    /// A parentless start in an older ledger and its children are
    /// operator rows on both lists, even while the thread exists.
    #[test]
    fn only_the_threads_delegated_work_stays_off_the_desktop_and_phone_lists() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let thread = bot.thread.clone();
        let origin = bot
            .ledger
            .agents
            .iter()
            .find(|agent| agent.actor.same_identity(&thread))
            .expect("thread 1 registered")
            .id
            .clone();
        let lead = Child {
            machine: NODE,
            pane: "w1:p4",
            session: "lead",
        };
        spawn(&mut bot.ledger, &thread, &origin, false, None, "lead", lead).unwrap();
        let lead_id = bot.ledger.agents.last().unwrap().id.clone();
        let mut conductor = pane_on(NODE, "w1:p4", "lead");
        conductor.name = "child-lead".into();
        let work = Child {
            machine: NODE,
            pane: "w1:p5",
            session: "work",
        };
        spawn(
            &mut bot.ledger,
            &conductor,
            &lead_id,
            true,
            None,
            "work",
            work,
        )
        .unwrap();
        bot.install();
        const ROWS: [(&str, &str, Option<&str>); 3] = [
            (CHILD_PANE, "session", None),
            ("w1:p4", "lead", None),
            ("w1:p5", "work", Some("w1:p4")),
        ];
        // One project of this machine with a tab for each, so a listed row
        // is a task its lists and the phone place.
        {
            use crate::runtime::tests::{checkout, pane, tab, workspace};
            let local = bot.runtime.snapshot.navigator.devices[0].id.clone();
            let mut main = checkout("w1", "w1-main", "/fixture", None);
            main.has_panes = true;
            main.tabs = ROWS
                .iter()
                .enumerate()
                .map(|(at, (id, _, _))| {
                    let mut one = tab("w1", "w1-main", Some(pane(id, "/fixture")));
                    one.id = Some(format!("w1-main:tab{at}"));
                    one
                })
                .collect();
            let mut project = workspace("w1", "w1", "/fixture", vec![main]);
            project.device_id = local;
            bot.runtime.snapshot.navigator.workspaces = vec![project];
        }
        // Each row asking, as a pass lays it; then whether each stands on a
        // list of the core's and on the phone's.
        let lists = |bot: &mut Bot| -> Vec<(bool, bool)> {
            bot.runtime.snapshot.navigator.agents = ROWS
                .iter()
                .map(|(pane, session, parent)| {
                    let mut row = crate::sidebar::project_agents(
                        serde_json::from_value(json!({"agents": [{
                            "pane_id": pane, "agent": "claude", "agent_status": "idle",
                            "state_change_seq": 1,
                        }]}))
                        .unwrap(),
                    )
                    .agents
                    .remove(0);
                    row.lineage_session = crate::engine::tokens::session_digest(session);
                    row.declared_parent_pane_id = parent.map(str::to_owned);
                    row.changed_at_unix_ms = Some(5);
                    row.unread = true;
                    native_question(&mut row);
                    row
                })
                .collect();
            bot.runtime.refresh_agent_lineage();
            bot.runtime.refresh_agent_scopes();
            bot.runtime.desk_note_session_asks();
            let scope = &bot.runtime.snapshot.navigator.devices[0].agent_scope;
            let rest = serde_json::to_value(&bot.runtime.snapshot).unwrap();
            let phone = crate::agent_state::phone::project(&rest, NODE);
            ROWS.iter()
                .map(|(pane, _, _)| {
                    // `listed` is the pool search and links find a row in,
                    // every row of the machine, so no list reads it here.
                    let core = scope.raised.iter().any(|group| {
                        group
                            .shown
                            .iter()
                            .chain(&group.more)
                            .any(|row| row.pane_id == *pane)
                    }) || scope.tasks.cards.iter().any(|card| {
                        card.root == *pane || card.members.iter().any(|member| member == pane)
                    });
                    (core, phone_lists(&phone, pane))
                })
                .collect()
        };
        let conductor_asks = |bot: &Bot| {
            bot.asks().iter().any(|ask| {
                matches!(ask, DeskThreadAskKind::Session { pane_id, .. } if pane_id == "w1:p4")
            })
        };

        assert_eq!(
            lists(&mut bot),
            [(false, false), (true, true), (true, true)]
        );
        assert!(!conductor_asks(&bot));

        bot.runtime.desk.stored.settings.enabled = false;
        assert_eq!(lists(&mut bot), [(true, true); 3], "Hide Bot is off");
        assert!(!conductor_asks(&bot));

        bot.runtime.desk.stored.settings.enabled = true;
        bot.runtime.desk.threads.remove(1);
        assert_eq!(lists(&mut bot), [(true, true); 3], "the thread left");
        assert!(!conductor_asks(&bot));
    }

    /// Whether the phone's list draws `pane`: a group's row, shown or behind
    /// its fold, or a child hung under one.
    fn phone_lists(phone: &crate::agent_state::phone::Projection, pane: &str) -> bool {
        fn holds(agent: &crate::agent_state::phone::PhoneAgent, pane: &str) -> bool {
            agent.pane_id == pane
                || agent
                    .children
                    .iter()
                    .chain(&agent.more_children)
                    .any(|child| holds(child, pane))
        }
        phone.groups.iter().any(|group| {
            group.rows.iter().chain(&group.more).any(|row| {
                matches!(row, crate::agent_state::phone::GroupRow::Agent(agent) if holds(agent, pane))
            })
        })
    }

    /// B33: the ledger keeps the thread as its session's parent and the
    /// letter it has not read across a start, and after it the thread, in
    /// whatever seat and program it runs next, is woken to read it.
    #[test]
    fn a_letter_unread_before_a_start_wakes_the_thread_after_it() {
        use super::super::thread_call::tests::{call, started};
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        call(&mut runtime, json!({"send": {"text": "fix it"}})).unwrap();
        let tag = sent(&received).tag;
        opened(&mut runtime, AdapterId::CLAUDE);
        ended(&mut runtime, 0, tag);
        let mut ledger = Ledger::default();
        let thread = Actor::desk_thread(1, NODE);
        let origin = register(&mut ledger, &thread);
        let at = Child {
            machine: NODE,
            pane: CHILD_PANE,
            session: "session",
        };
        spawn(&mut ledger, &thread, &origin, true, None, "fix", at).unwrap();
        let mut child = pane_on(NODE, CHILD_PANE, "session");
        child.name = "child-fix".into();
        crate::delivery::mailbox::apply(
            &mut ledger,
            &child,
            Some(&thread),
            &Command::Send {
                target: crate::coordination::PARENT.into(),
                intent: "ask-branch".into(),
                body: "which branch?".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
            10,
        )
        .expect("sent");
        // The ledger as its file reads back on the next start.
        let ledger: Ledger =
            serde_json::from_value(serde_json::to_value(&ledger).unwrap()).unwrap();
        drop((runtime, received));

        let (mut runtime, received) = started(root.path());
        let ledger = Arc::new(ledger);
        runtime.hide_started = crate::coordination::started::hide_started(&ledger);
        runtime.delivery_ledger = Ok(Arc::clone(&ledger));
        runtime.desk_note_letters(&ledger);
        // The thread had no work left, so its body is read off the lock
        // (`desk_load_owed_bodies`), here in place.
        if runtime.desk.threads.body(1).is_none() {
            let dir = runtime.desk.threads.dir().expect("the threads' folder");
            let body = crate::desk::thread_store::read_body(&dir, 1);
            runtime.desk_owed_body_read(1, body);
        }
        let send = sent(&received);
        assert_eq!(send.thread, 1);
        assert!(
            send.text.contains("from child-fix") && send.text.contains("which branch?"),
            "{}",
            send.text
        );
    }

    /// D-34 (Conductor's addition): the thread's agent types into the
    /// prompts of its whole work, a session it started and one that session
    /// delegated, and is refused with its reason everywhere else: the
    /// operator's session, a Conductor it only handed a mission to and that
    /// Conductor's worker. Its own work keeps the same parent.
    #[test]
    fn the_thread_types_only_into_its_own_works_prompts() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let at = |pane| Child {
            machine: NODE,
            pane,
            session: "session",
        };
        let child_id = bot.ledger.agents.last().unwrap().id.clone();
        let child = bot.child.clone();
        spawn(
            &mut bot.ledger,
            &child,
            &child_id,
            true,
            None,
            "deeper",
            at("w1:p3"),
        )
        .unwrap();
        let origin = bot.ledger.agents[0].id.clone();
        let thread = bot.thread.clone();
        spawn(
            &mut bot.ledger,
            &thread,
            &origin,
            false,
            None,
            "mission",
            at("w1:p4"),
        )
        .unwrap();
        let conductor_id = bot.ledger.agents.last().unwrap().id.clone();
        let mut conductor = pane_on(NODE, "w1:p4", "session");
        conductor.name = "child-mission".into();
        spawn(
            &mut bot.ledger,
            &conductor,
            &conductor_id,
            true,
            None,
            "worker",
            at("w1:p5"),
        )
        .unwrap();
        bot.install();
        bot.asking_rows(&[CHILD_PANE, "w1:p3"]);

        assert_eq!(bot.send_refusal(CHILD_PANE), None, "its session");
        assert_eq!(
            bot.send_refusal("w1:p3"),
            None,
            "what its session delegated"
        );
        for other in ["w1:p4", "w1:p5", "w1:p9"] {
            assert!(bot.send_refused(other), "{other}");
        }

        let mut mission = crate::missions::tests::mission();
        mission.conductor.agent_id = Some(child_id);
        bot.runtime.missions.book.missions.push(mission);
        assert_eq!(
            bot.send_refusal(CHILD_PANE),
            None,
            "the parent is unchanged"
        );
        assert_eq!(bot.send_refusal("w1:p3"), None);
    }

    /// Conductor's addition 1: a session its thread's session delegated
    /// asks its own pane parent first, as any delegated child does, and
    /// wakes the thread only once its ask is raised to the root of the
    /// thread's work, after the chain under it stopped.
    #[test]
    fn a_delegated_sessions_ask_reaches_the_thread_only_once_raised_to_its_root() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let row = |pane: &str, depth: usize| {
            let mut row = crate::sidebar::project_agents(
                serde_json::from_value(json!({"agents": [{
                    "pane_id": pane, "agent": "claude", "agent_status": "idle",
                    "state_change_seq": 1,
                }]}))
                .unwrap(),
            )
            .agents
            .remove(0);
            row.bot_owner = Some(crate::model::BotOwner::kept(1));
            row.lineage_depth = depth;
            row.changed_at_unix_ms = Some(5);
            row
        };
        let mut session = row(CHILD_PANE, 0);
        session.set_activity("working");
        let mut below = row("w1:p3", 1);
        asking(&mut below);
        bot.runtime.snapshot.navigator.agents = vec![session.clone(), below.clone()];
        bot.runtime.desk_note_session_asks();
        assert!(
            bot.sends().is_empty(),
            "its parent session answers it first"
        );
        assert!(bot.asks().is_empty());

        session.raised = vec![crate::agent_state::escalation::RaisedAsk {
            verb: crate::agent_state::escalation::Verb::Approval,
            what: None,
            subject: None,
            raised_pane_id: "w1:p3".into(),
            origin_title: "child-deeper".into(),
            pane_id: "w1:p3".into(),
            title: "child-deeper".into(),
            agent_kind: "claude".into(),
            open_pane_id: "w1:p3".into(),
            open_device_id: None,
            since_unix_ms: Some(6),
            unreceived_by: None,
            path: Vec::new(),
            checkout: None,
        }];
        bot.runtime.snapshot.navigator.agents = vec![session, below];
        bot.runtime.desk_note_session_asks();
        assert_eq!(
            bot.sends().len(),
            1,
            "raised to the root, it is the thread's"
        );
    }

    /// Review round 1, S1 (B16, B45): the letters a done turn took are read
    /// by no later turn while the ledger's confirmation has not landed (it
    /// never does here), and the request among them still calls the
    /// operator once the thread rests.
    #[test]
    fn a_letter_a_done_turn_took_is_read_by_no_later_turn_and_calls_the_operator_at_rest() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.letter("request", "which branch?");
        let (tag, text) = bot.sends().pop().expect("woke");
        assert!(text.contains("which branch?"));
        assert!(send(
            &mut bot.runtime,
            Some(1),
            json!({"text": "and deploy"})
        ));
        ended(&mut bot.runtime, 0, tag);

        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the waiting post went: {sends:?}");
        assert!(!sends[0].1.contains("which branch?"), "{sends:?}");
        ended(&mut bot.runtime, 0, sends[0].0);
        assert!(bot.sends().is_empty(), "the letter wakes nothing again");
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == CHILD_PANE
        ));
    }

    /// Review round 1, S1 (B19, B45): a turn that fails after it read a
    /// request leaves it to the next turn; meanwhile the thread rests and
    /// the request calls the operator, and the next turn reads it again.
    #[test]
    fn a_request_a_failed_turn_read_calls_the_operator_and_the_next_turn_reads_it() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.letter("request", "which branch?");
        let (tag, _) = bot.sends().pop().expect("woke");
        bot.runtime.desk_report(Report::Seat(
            0,
            SeatReport::TurnEnded {
                tag,
                outcome: TurnOutcome::Failed(None),
            },
        ));
        assert!(bot.sends().is_empty(), "it wakes nothing again");
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == CHILD_PANE
        ));

        assert!(send(&mut bot.runtime, Some(1), json!({"text": "go on"})));
        let sends = bot.sends();
        assert!(
            sends.len() == 1 && sends[0].1.contains("which branch?"),
            "{sends:?}"
        );
    }

    /// Review rounds 1 and 2, S4 (B17): the thread types into its session
    /// only while the session shows a prompt of its own; an input box at
    /// rest is not one, a sign-in the session declared is the operator's,
    /// and a pane another thread's work runs in is not its own. Right before
    /// each write, here and on a guest's pane, the session must still show
    /// the same prompt, so one that moved on or gave its place to another
    /// takes no further key.
    #[test]
    fn the_thread_types_only_into_a_prompt_its_session_shows_now() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(|row| row.set_activity("idle"));
        assert_eq!(
            bot.send_refusal(CHILD_PANE).as_deref(),
            Some(crate::access::DESK_NO_PROMPT)
        );
        bot.row(|row| {
            asking(row);
            row.human_turn = Some(crate::model::HumanTurnLead {
                id: "h1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                pane_id: CHILD_PANE.into(),
                title: "child-fix".into(),
                device_id: None,
                since_unix_ms: Some(3),
                own: true,
            });
        });
        assert_eq!(
            bot.send_refusal(CHILD_PANE).as_deref(),
            Some(crate::access::DESK_OPERATOR_STEP)
        );
        bot.row(|row| {
            asking(row);
            row.bot_owner = Some(crate::model::BotOwner::kept(2));
        });
        assert!(bot.send_refused(CHILD_PANE), "not its thread's row");

        bot.row(asking);
        assert_eq!(bot.send_refusal(CHILD_PANE), None, "a prompt is open");

        // Admitted while that prompt stood, the write meets what the
        // session shows by then: another prompt in its place, or none, takes
        // no key, on this machine and on a guest's pane alike. The text and
        // its Enter are one submission, which the holder writes whole.
        let node = bot.runtime.node.as_str().to_owned();
        let answer = bot
            .runtime
            .desk_thread_send_target(1, &node, CHILD_PANE)
            .unwrap();
        let shared = std::sync::Arc::new(std::sync::Mutex::new(bot.runtime));
        let weak = std::sync::Arc::downgrade(&shared);
        let next_prompt = move |runtime: &std::sync::Weak<std::sync::Mutex<Runtime>>| {
            let runtime = runtime.upgrade().unwrap();
            let mut runtime = runtime.lock().unwrap();
            let row = &mut runtime.snapshot.navigator.agents[0];
            row.state_change_seq = row.state_change_seq.map(|seq| seq + 1);
        };
        let engine = crate::engine::fake::FakeEngine::start(|_, _| crate::engine::fake::reply(()));
        let local = || crate::pane_command::Prepared {
            engine: Some(engine.engine()),
            step: crate::pane_command::Step::Send {
                pane: CHILD_PANE.into(),
                raw: CHILD_PANE.into(),
                text: Some("1".into()),
                keys: Vec::new(),
                enter: true,
                paste: false,
            },
            noted: Some(CHILD_PANE.into()),
            caller: String::new(),
            gate: None,
            agent_kind: None,
            runtime: weak.clone(),
            thread_answer: Some(answer.clone()),
        };
        let writes = || {
            engine
                .calls()
                .iter()
                .filter(|(method, _)| *method != "read_screen")
                .count()
        };

        assert!(local().run().is_ok(), "the prompt it saw still stands");
        assert_eq!(writes(), 1, "the text and its Enter, one submission");

        next_prompt(&weak);
        let refused = local().run().unwrap_err();
        let (code, sent) = crate::coordination::split_refusal(&refused);
        assert_eq!(
            code,
            crate::access::DESK_NO_PROMPT,
            "another prompt took its place before the write"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(sent.unwrap()).unwrap(),
            json!({"text_sent": false, "keys_sent": [], "enter_sent": false}),
            "the refusal says nothing landed"
        );
        assert_eq!(writes(), 1, "nothing more was written");

        let guest = super::super::super::pane_command::tests::GuestRoutes {
            tap_connected: true,
            ..Default::default()
        };
        let guest = std::sync::Arc::new(guest);
        let routes: std::sync::Arc<dyn hide_node_link::terminal::TerminalRoutes> = guest.clone();
        let on_guest = crate::pane_command::Prepared {
            engine: None,
            step: crate::pane_command::Step::GuestSend {
                pane: "guest:macbook:pane:w1:p2".into(),
                terminals: routes,
                text: Some("1".into()),
                enter: true,
                agent: None,
            },
            noted: None,
            caller: String::new(),
            gate: None,
            agent_kind: None,
            runtime: weak.clone(),
            thread_answer: Some(answer),
        };
        assert_eq!(
            on_guest.run().err().as_deref(),
            Some(crate::access::DESK_NO_PROMPT),
            "the prompt moved on before the guest's permit came"
        );
        assert!(
            guest.typed.lock().unwrap().is_empty() && guest.prompted.lock().unwrap().is_empty(),
            "no key reached the guest"
        );
    }

    /// Review round 2, O1: what a thread's sessions ask is read again only
    /// when the rows it reads moved, this machine's or a connected
    /// device's; a snapshot that moved anything else reads none.
    #[test]
    fn the_sessions_asks_are_read_again_only_when_the_rows_moved() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.row(asking);
        let first = bot.runtime.snapshot_delta_payload(0).revision;
        let reads = bot.runtime.desk.parent.asks_reads;
        let loading = &mut bot.runtime.snapshot.git_worktrees_loading;
        *loading = !*loading;
        let second = bot.runtime.snapshot_delta_payload(first).revision;
        assert!(second > first, "the snapshot moved");
        assert_eq!(bot.runtime.desk.parent.asks_reads, reads, "no row moved");

        bot.runtime.snapshot.navigator.agents[0].demand = "question".into();
        bot.runtime.snapshot_delta_payload(second);
        assert_eq!(bot.runtime.desk.parent.asks_reads, reads + 1, "a row moved");
    }

    /// Review round 1, S6 (B38): a device that is not connected keeps its
    /// last rows, which ask nothing of the thread until it is connected
    /// again.
    #[test]
    fn a_disconnected_devices_session_asks_nothing_until_it_is_back() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let mut row = crate::sidebar::project_agents(
            serde_json::from_value(json!({"agents": [{
                "pane_id": "remote:mini:pane:w1:p2", "agent": "claude",
                "agent_status": "idle", "state_change_seq": 1,
            }]}))
            .unwrap(),
        )
        .agents
        .remove(0);
        row.bot_owner = Some(crate::model::BotOwner::kept(1));
        row.changed_at_unix_ms = Some(5);
        asking(&mut row);
        crate::runtime::delivery::tests::show_rows(&mut bot.runtime, Some("mini"), vec![row]);
        bot.runtime.snapshot.status.remote[0].state = "disconnected".into();
        bot.runtime.desk_note_session_asks();
        assert!(bot.sends().is_empty(), "nothing wakes the thread");
        assert!(bot.asks().is_empty(), "nothing calls the operator");

        bot.runtime.snapshot.status.remote[0].state = "connected".into();
        bot.runtime.desk_note_session_asks();
        assert_eq!(bot.sends().len(), 1, "back, its prompt wakes the thread");
    }

    /// Review round 1, O1: a move in what one thread owes marks that thread
    /// alone and writes no index (what is owed is memory only); a row
    /// change that moves no ask marks none.
    #[test]
    fn what_a_thread_owes_moves_only_that_thread_and_writes_no_index() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let other = bot.runtime.test_new_thread();
        let revs = |bot: &Bot| {
            (
                bot.runtime.desk.threads.rev(1),
                bot.runtime.desk.threads.rev(other),
            )
        };
        let writes = bot.runtime.desk.threads.index_writes();
        bot.row(|row| row.set_activity("working"));
        let before = revs(&bot);
        bot.row(|row| row.set_activity("working"));
        assert_eq!(revs(&bot), before, "no ask moved");

        // A sign-in its session waits on: what thread 1 owes moves, and
        // no turn starts for it.
        bot.row(|row| {
            row.set_activity("working");
            row.human_turn = Some(crate::model::HumanTurnLead {
                id: "h1".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                pane_id: CHILD_PANE.into(),
                title: "child-fix".into(),
                device_id: None,
                since_unix_ms: Some(3),
                own: true,
            });
        });
        assert!(bot.sends().is_empty());
        let after = revs(&bot);
        assert!(after.0 > before.0, "thread 1 moved");
        assert_eq!(after.1, before.1, "the other thread did not");
        assert_eq!(
            bot.runtime.desk.threads.index_writes(),
            writes,
            "no index write for what is owed"
        );
    }

    /// Claude review round 1, O1 (B17): an ask raised to the root from a
    /// session it delegated names that session's pane, where the prompt
    /// stands, and a person's step there is the operator's at once.
    #[test]
    fn a_raised_ask_names_its_own_pane_and_a_raised_sign_in_is_the_operators() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let raise = |subject| crate::agent_state::escalation::RaisedAsk {
            verb: crate::agent_state::escalation::Verb::Approval,
            what: Some("deploy?".into()),
            subject,
            raised_pane_id: "w1:p3".into(),
            origin_title: "child-deeper".into(),
            pane_id: "w1:p3".into(),
            title: "child-deeper".into(),
            agent_kind: "claude".into(),
            open_pane_id: "w1:p3".into(),
            open_device_id: None,
            since_unix_ms: Some(6),
            unreceived_by: None,
            path: Vec::new(),
            checkout: None,
        };
        bot.row(|row| {
            row.set_activity("working");
            row.raised = vec![raise(None)];
        });
        let sends = bot.sends();
        assert!(
            sends.len() == 1 && sends[0].1.contains("hide pane read w1:p3"),
            "{sends:?}"
        );
        ended(&mut bot.runtime, 0, sends[0].0);

        bot.row(|row| {
            row.set_activity("working");
            let mut signing = raise(Some(crate::model::AskSubject::HumanTurn {
                id: "h2".into(),
                kind: crate::coordination::human_turn::HumanKind::Auth,
                place: "github.com/login".into(),
                device: None,
            }));
            signing.since_unix_ms = Some(7);
            row.raised = vec![signing];
        });
        assert!(bot.sends().is_empty(), "the bot does not answer a sign-in");
        assert!(matches!(
            bot.asks().as_slice(),
            [DeskThreadAskKind::Session { pane_id, .. }] if pane_id == "w1:p3"
        ));
    }

    /// Claude review round 1, O2: a thread that left (swept or deleted)
    /// keeps no work, so its session is the operator's again.
    #[test]
    fn a_thread_that_left_keeps_no_work() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let kept = |bot: &Bot| {
            bot.runtime
                .bot_work_kept()
                .iter()
                .map(|work| work.thread)
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(&bot), [1]);
        bot.runtime.desk.threads.remove(1);
        assert!(kept(&bot).is_empty(), "its session is the operator's again");
        assert!(bot.send_refused(CHILD_PANE));
    }

    /// Review rounds 1 and 2, O3: the registration of a thread that left
    /// is ended through the delivery worker's own checks, as that thread's
    /// identity, read from the ledger at each install; that identity ends
    /// nothing else, and a thread with a line is never taken for gone.
    #[test]
    fn the_registration_of_a_thread_that_left_is_ended_from_the_ledger() {
        use std::time::Duration;
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = super::super::thread_call::tests::started(root.path());
        assert!(say(&mut runtime, json!({"text": "fix it"})));
        assert!(send(&mut runtime, None, json!({"text": "and this"})));
        assert!(runtime.desk_thread_exists(2));
        let shared = Arc::new(std::sync::Mutex::new(runtime));
        let (worker, client) = crate::delivery::worker::Worker::store(
            Arc::downgrade(&shared),
            crate::handle::ChangeNotifier::noop(),
            root.path().join("delivery.json"),
        )
        .unwrap();
        shared.lock().unwrap().install_delivery_client(client);
        let identity = |thread: u64| {
            shared
                .lock()
                .unwrap()
                .hide_delivery(&format!("{}:{thread}", crate::delivery::HIDE_THREAD_ROLE))
                .unwrap()
        };
        let registered = |thread: u64| {
            let (client, authority, actor) = identity(thread);
            crate::coordination::executor::register_code_owned(&client, &authority, &actor).unwrap()
        };
        let (one, two) = (registered(1), registered(2));
        let ledger = || (*shared.lock().unwrap().delivery_state().unwrap()).clone();
        let live = |id: &str| {
            ledger()
                .agents
                .iter()
                .any(|agent| agent.id == id && !agent.ended)
        };
        let ends = || {
            let ledger = ledger();
            shared.lock().unwrap().desk_left_thread_ends(&ledger)
        };
        assert!(ends().is_empty(), "every line holds its thread");

        shared.lock().unwrap().desk.threads.remove(1);
        let ending = ends();
        assert_eq!(
            ending.iter().map(|(number, _)| *number).collect::<Vec<_>>(),
            vec![1]
        );
        assert!(ends().is_empty(), "one end of a thread at a time");
        for (number, prepared) in ending {
            prepared.run(Duration::from_secs(5)).unwrap();
            let_go(&shared.lock().unwrap().desk.parent.ending, number);
        }
        assert!(!live(&one), "the left thread's registration is ended");
        assert!(live(&two), "thread 2 keeps its line and its registration");
        assert!(ends().is_empty(), "nothing is left to end");

        let (client, authority, actor) = identity(1);
        let other = crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            None,
            Command::Agents {
                command: crate::coordination::Command::End {
                    id: two.clone(),
                    actor: None,
                    keep_pane: true,
                },
            },
        );
        assert!(
            other.run(Duration::from_secs(5)).is_err(),
            "a left thread ends its own registration and nothing else"
        );
        assert!(live(&two));
        drop(worker);
    }

    /// Operator decision 2026-12-03 (c1): a session of the thread that ends
    /// its turn without a letter to it leaves one Hide line in the thread at
    /// once and wakes the resting thread, which reads it with the note a pane
    /// parent gets; another read changes nothing, and once a turn that read
    /// it ended done the line wakes nothing, after a restart too (c3).
    #[test]
    fn a_result_waits_for_the_child_end_and_the_threads_final_words() {
        use super::super::thread_call::tests::call;
        use super::super::threads::SpawnedFacts;
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        let child = bot.child.clone();
        call(
            &mut bot.runtime,
            json!({"send":{"source":"conversation","text":"hello"}}),
        )
        .unwrap();
        let room = sent(&bot.received);
        let seat = bot.runtime.desk.seats.of(room.thread).unwrap();
        ended(&mut bot.runtime, seat, room.tag);
        assert!(say(&mut bot.runtime, json!({"text":"edit it"})));
        let job = sent(&bot.received);
        assert_eq!(job.thread, 1);
        bot.runtime.desk.threads.line_mut(1).unwrap().reporting = true;
        bot.runtime.test_seat_report(SeatReport::Text {
            tag: job.tag,
            text: "started a session".into(),
        });
        ended(&mut bot.runtime, 0, job.tag);
        bot.runtime.desk.threads.read_spawned(
            [(
                1,
                SpawnedFacts {
                    open: true,
                    working: true,
                    cancelled: 0,
                },
            )]
            .into(),
        );
        bot.runtime.compose_desk_threads();
        assert_eq!(bot.state(), DeskThreadState::Working);
        assert!(!bot.runtime.tick_desk_results(u64::MAX));
        bot.runtime.desk.threads.read_spawned(Default::default());
        bot.runtime.compose_desk_threads();
        assert!(!bot.runtime.tick_desk_results(crate::links::now_ms()));
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        let reply = sent(&bot.received);
        assert_eq!(reply.thread, 1);
        assert!(!bot.runtime.tick_desk_results(u64::MAX));
        bot.runtime.test_seat_report(SeatReport::Text {
            tag: reply.tag,
            text: "fixed".into(),
        });
        ended(&mut bot.runtime, 0, reply.tag);
        assert!(bot.runtime.tick_desk_results(u64::MAX));
        let result = sent(&bot.received);
        assert_eq!(result.thread, room.thread);
        assert!(result.text.contains("[Result #1] fixed"), "{}", result.text);
        assert!(!result.text.contains("[Result #1] started"));
        assert!(!bot.runtime.tick_desk_results(u64::MAX));
    }

    #[test]
    fn a_session_that_ends_without_a_letter_leaves_one_line_and_wakes_its_resting_thread() {
        use crate::model::{SessionEnd, TurnEnd};
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        assert_eq!(
            bot.end_lines(),
            [(CHILD_PANE.to_owned(), SessionEnd::Done, false)]
        );
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the line woke the thread: {sends:?}");
        let (tag, text) = &sends[0];
        assert!(
            text.contains("✓ ") && text.contains("ended its turn without a report"),
            "{text}"
        );
        assert_eq!(bot.state(), DeskThreadState::Thinking);

        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        assert_eq!(bot.end_lines().len(), 1, "one line per end");
        assert!(bot.sends().is_empty());

        ended(&mut bot.runtime, 0, *tag);
        assert_eq!(
            bot.end_lines(),
            [(CHILD_PANE.to_owned(), SessionEnd::Done, true)]
        );
        // A restart forgets what the core held in memory; the file keeps the
        // line, read, and the session's start reads as its request, earlier.
        bot.runtime.desk.parent = Parent::default();
        bot.runtime.child_ends = Default::default();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 18)]);
        assert_eq!(bot.end_lines().len(), 1, "never told twice");
        assert!(bot.sends().is_empty(), "a read line wakes nothing");

        // Its next turn ends too: a new end, a new line.
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Interrupted), 40)]);
        assert_eq!(
            bot.end_lines().last(),
            Some(&(CHILD_PANE.to_owned(), SessionEnd::Interrupted, false))
        );
        assert_eq!(bot.sends().len(), 1);
    }

    /// c1: a report, a question or a block sent this turn is the session's
    /// own word, so no line comes; a progress letter is not, and neither is
    /// a report from an earlier turn; a session still at work, or asking,
    /// gives none.
    #[test]
    fn a_session_that_wrote_its_thread_this_turn_or_still_works_gives_no_line() {
        use crate::model::TurnEnd;
        for kind in ["report", "request", "block"] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            let child = bot.child.clone();
            bot.letter(kind, "here it is");
            bot.sends();
            bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 5)]);
            assert!(bot.end_lines().is_empty(), "{kind}");
        }
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.letter("progress", "half way");
        bot.ends(&[(CHILD_PANE, &child, None, 5)]);
        assert!(bot.end_lines().is_empty(), "still at work");
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 5)]);
        assert_eq!(bot.end_lines().len(), 1, "a progress letter is no report");
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.letter("report", "the first task");
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 30)]);
        assert_eq!(
            bot.end_lines().len(),
            1,
            "a report from an earlier turn is not this turn's"
        );
    }

    /// c3: ends that come while the thread works wait for its turn to end,
    /// each its own line at once, and its next turn reads them together.
    #[test]
    fn several_ends_while_the_thread_works_are_read_together_by_its_next_turn() {
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        let other = bot.second("w1:p3");
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "status?"})));
        let (tag, _) = bot.sends().pop().expect("the reply went");
        bot.ends(&[
            (CHILD_PANE, &child, Some(TurnEnd::Done), 20),
            ("w1:p3", &other, Some(TurnEnd::Interrupted), 20),
        ]);
        assert_eq!(bot.end_lines().len(), 2, "each line comes at once");
        assert!(bot.sends().is_empty(), "the running turn goes on");

        ended(&mut bot.runtime, 0, tag);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "one turn reads both: {sends:?}");
        assert!(
            sends[0].1.contains("✓ ") && sends[0].1.contains("■ "),
            "{}",
            sends[0].1
        );
    }

    /// S2 (review round 1): an end owed while the thread's body is not in
    /// memory is the ledger's, so it waits through a restart and through the
    /// session's next turn, and joins the conversation once whoever reads the
    /// body in does.
    #[test]
    fn an_end_owed_while_the_body_is_away_is_written_when_any_read_brings_it_in() {
        use crate::model::{SessionEnd, TurnEnd};
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        let child = bot.child.clone();
        assert!(
            bot.runtime.desk.threads.body(1).is_none(),
            "the body is away"
        );
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        assert!(bot.runtime.desk.threads.body(1).is_none());

        let mut bot = bot.restart(root.path());
        bot.ends(&[(CHILD_PANE, &child, None, 30)]);
        bot.read_in();
        assert_eq!(
            bot.end_lines(),
            [(CHILD_PANE.to_owned(), SessionEnd::Done, false)],
            "written once the body came, the session at work again"
        );
        bot.read_in();
        bot.ends(&[(CHILD_PANE, &child, None, 30)]);
        assert_eq!(bot.end_lines().len(), 1, "once");
    }

    /// S3 (review round 1): the thread's record of its ends outlives the
    /// conversation's oldest lines, so a restart after the line was let go
    /// writes it again no more and wakes nothing; one not read yet is still
    /// read whole.
    #[test]
    fn an_end_the_conversation_let_go_is_neither_written_again_nor_lost_unread() {
        use crate::model::{SessionEnd, TurnEnd};
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        let child = bot.child.clone();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        let (tag, _) = bot.sends().pop().expect("it woke the thread");
        ended(&mut bot.runtime, 0, tag);
        let flood = |bot: &mut Bot| {
            let body = bot.runtime.desk.threads.body_mut(1).unwrap();
            for turn in 0..crate::desk::MAX_END_ITEMS as u64 + 1 {
                let id = body.conversation.next_id();
                body.conversation.push(DeskItem::SessionEnd {
                    id,
                    agent_id: "agent-other".into(),
                    pane_id: "w9:p9".into(),
                    name: "other".into(),
                    end: SessionEnd::Done,
                    turn,
                    at_ms: turn,
                });
            }
            body.conversation.trim();
            bot.runtime.desk.threads.changed(1);
        };
        flood(&mut bot);
        let mine = |bot: &Bot| {
            bot.end_lines()
                .into_iter()
                .filter(|(pane, ..)| pane == CHILD_PANE)
                .count()
        };
        assert_eq!(mine(&bot), 0, "the conversation let the line go");

        let mut bot = bot.restart(root.path());
        bot.read_in();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 18)]);
        assert_eq!(mine(&bot), 0, "not written again");
        assert!(bot.sends().is_empty(), "and nothing wakes");

        // A new end, its line let go before any turn read it: still read.
        assert!(send(&mut bot.runtime, Some(1), json!({"text": "status?"})));
        let (tag, _) = bot.sends().pop().expect("the reply went");
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Interrupted), 40)]);
        flood(&mut bot);
        assert_eq!(mine(&bot), 0);
        ended(&mut bot.runtime, 0, tag);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "{sends:?}");
        assert!(sends[0].1.contains("(interrupted)"), "{}", sends[0].1);
    }

    /// With the body away, the thread keeps the newest undrawn end for a
    /// session, including across a restart before the body is read.
    #[test]
    fn a_sessions_newer_undrawn_end_replaces_the_older_one_across_restart() {
        use crate::model::{SessionEnd, TurnEnd};
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        let child = bot.child.clone();
        // The first end is seen, not yet recorded, when the next one comes.
        bot.lay(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        bot.runtime.drive_child_ends(21);
        bot.lay(&[(CHILD_PANE, &child, Some(TurnEnd::Interrupted), 40)]);
        bot.settle();
        bot.settle();
        let unread = bot
            .runtime
            .desk
            .threads
            .line(1)
            .unwrap()
            .ends
            .unread
            .clone();
        assert_eq!(unread.len(), 1);
        assert_eq!(unread[0].turn, 40);
        assert!(unread[0].to_draw);
        let mut bot = bot.restart(root.path());
        bot.read_in();
        assert_eq!(
            bot.end_lines()
                .into_iter()
                .map(|(_, end, _)| end)
                .collect::<Vec<_>>(),
            [SessionEnd::Interrupted]
        );
    }

    /// A stop between the body's write and the index's leaves an end on the
    /// line to draw that the conversation holds already: it is not drawn
    /// twice.
    #[test]
    fn an_end_the_conversation_holds_is_not_drawn_again() {
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        assert_eq!(bot.end_lines().len(), 1);
        bot.runtime.desk.threads.line_mut(1).unwrap().ends.unread[0].to_draw = true;
        assert!(bot.runtime.desk_draw_held(1));
        assert_eq!(bot.end_lines().len(), 1, "drawn once");
    }

    #[test]
    fn a_codex_end_is_drawn_once_when_its_session_read_catches_up() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.codex("idle", 1, None, 1_000);
        let (number, _) = bot.codex("working", 2, None, 2_000);
        assert_eq!(bot.codex("done", 3, None, 4_000), (number, Some(2_000)));
        assert_eq!(bot.end_lines().len(), 1);
        assert!(
            bot.items()
                .iter()
                .any(|item| { matches!(item, DeskItem::SessionEnd { at_ms: 4_000, .. }) }),
            "the line uses the core's rest time"
        );
        let wakes = bot.sends();
        assert_eq!(wakes.len(), 1);
        ended(&mut bot.runtime, 0, wakes[0].0);
        assert_eq!(
            bot.codex("done", 3, Some(2_500), 4_100),
            (number, Some(2_500))
        );
        assert_eq!(bot.end_lines().len(), 1);
        assert!(bot.sends().is_empty());
    }

    #[test]
    fn a_report_before_the_core_saw_work_belongs_to_the_native_request() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.codex("idle", 1, None, 1);
        bot.letter("report", "finished before the next poll");
        let report = bot.sends();
        assert_eq!(report.len(), 1);
        ended(&mut bot.runtime, 0, report[0].0);
        let (number, _) = bot.codex("working", 2, None, 20);
        assert_eq!(bot.codex("done", 3, None, 30), (number, Some(20)));
        assert!(bot.runtime.delivery_child_ends().is_empty());
        assert!(bot.end_lines().is_empty(), "wait for the request");
        assert_eq!(bot.codex("done", 3, Some(5), 31), (number, Some(5)));
        assert!(
            bot.end_lines().is_empty(),
            "the report at 10 belongs to the turn"
        );
        assert!(bot.ledger.agents.iter().any(|record| {
            record.actor.same_identity(&bot.child)
                && record
                    .end
                    .is_some_and(|end| end.turn == number && end.spoke)
        }));
        assert!(bot.sends().is_empty(), "the report was the only wake");
    }

    #[test]
    fn an_ambiguous_report_counts_if_the_native_read_is_still_unfinished_at_expiry() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.codex("idle", 1, None, 1);
        bot.letter("report", "before the observed start");
        let report = bot.sends();
        assert_eq!(report.len(), 1);
        ended(&mut bot.runtime, 0, report[0].0);
        let (number, _) = bot.codex("working", 2, None, 20);
        bot.codex("done", 3, None, 30);
        let deadline = 30 + crate::runtime::child_ends::REPORT_READ_WAIT_MS;
        bot.settle_at(deadline - 1);
        assert!(bot.end_lines().is_empty());
        assert!(bot.sends().is_empty());
        bot.settle_at(deadline);
        assert!(bot.ledger.agents.iter().any(|record| {
            record.actor.same_identity(&bot.child)
                && record
                    .end
                    .is_some_and(|end| end.turn == number && end.spoke)
        }));
        assert_eq!(bot.codex("done", 3, Some(15), deadline + 1).0, number);
        assert!(bot.end_lines().is_empty());
        assert!(bot.sends().is_empty());
    }

    #[test]
    fn a_report_during_the_hold_does_not_overwrite_the_one_seen_at_rest() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        bot.codex("idle", 1, None, 1);
        bot.letter("report", "before the native start");
        let (number, _) = bot.codex("working", 2, None, 20);
        bot.codex("done", 3, None, 30);
        assert!(bot.runtime.delivery_child_ends().is_empty());
        bot.letter_at("report", "after the core saw rest", 35);

        let mut bot = bot.restart(root.path());
        bot.read_in();
        assert_eq!(bot.codex("done", 1, Some(15), 40).0, number);
        assert_eq!(
            bot.end_lines().len(),
            1,
            "neither report belongs to this turn"
        );
    }

    #[test]
    fn rereading_the_previous_request_cannot_make_a_silent_end_spoken() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.codex("idle", 1, Some(5), 6);
        bot.letter("report", "first task");
        bot.codex("working", 2, None, 20);
        bot.codex("working", 3, Some(5), 21);
        bot.codex("done", 4, Some(21), 30);
        assert_eq!(
            bot.end_lines().len(),
            1,
            "the old report cannot cover the new task"
        );
    }

    #[test]
    fn a_rewritten_request_after_restart_cannot_repeat_an_end() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        bot.codex("idle", 1, None, 1);
        bot.codex("working", 2, None, 20);
        let (first, _) = bot.codex_read("done", 3, Some((3, 100, 22)), 30);
        assert_eq!(bot.end_lines().len(), 1);
        let wakes = bot.sends();
        assert_eq!(wakes.len(), 1);
        ended(&mut bot.runtime, 0, wakes[0].0);

        let mut bot = bot.restart(root.path());
        bot.read_in();
        // The rewrite moved the request. A later read also changes its time
        // to after the saved rest, though no new work began.
        for (seq, at, now) in [(1, 22, 50), (2, 52, 55)] {
            let (replayed, _) = bot.codex_read("done", seq, Some((seq, 200, at)), now);
            assert_eq!(bot.end_lines().len(), 1, "the existing end appears once");
            assert!(bot.sends().is_empty(), "a replay does not wake the bot");
            assert_eq!(replayed, first);
        }

        let (next, _) = bot.codex("working", 3, None, 60);
        assert!(next > first);
        assert_eq!(bot.codex_read("done", 4, Some((4, 300, 62)), 70).0, next);
        assert_eq!(bot.end_lines().len(), 2, "new work has its own end");
        assert_eq!(bot.sends().len(), 1);
    }

    #[test]
    fn a_late_request_does_not_split_a_restored_provisional_turn() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        bot.codex("idle", 1, Some(1), 5);
        let (first, _) = bot.codex("working", 2, None, 20);
        bot.letter_at("report", "first task", 30);

        let mut bot = bot.restart(root.path());
        bot.read_in();
        assert_eq!(bot.codex("done", 1, None, 50).0, first);
        assert_eq!(bot.codex("done", 2, Some(40_000), 55).0, first);
        assert!(bot.end_lines().is_empty());
    }

    #[test]
    fn a_codex_end_keeps_its_number_and_line_after_reopening() {
        use crate::delivery::store::LedgerStore;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        bot.codex("idle", 1, None, 1_000);
        bot.codex("working", 2, None, 2_000);
        let (number, _) = bot.codex("done", 3, None, 4_000);
        assert_eq!(bot.end_lines().len(), 1);
        let wakes = bot.sends();
        assert_eq!(wakes.len(), 1);
        ended(&mut bot.runtime, 0, wakes[0].0);

        let path = root.path().join("delivery-test.sqlite3");
        let (mut store, before, _) = LedgerStore::open(&path).unwrap();
        // The spawn fixture's native name and the session it runs differ.
        bot.ledger
            .agents
            .iter_mut()
            .find(|record| record.actor.same_identity(&bot.child))
            .unwrap()
            .session = "session".into();
        bot.ledger.validate().unwrap();
        store.write(&before, &bot.ledger).unwrap();
        drop(store);
        let (_, ledger, _) = LedgerStore::open(&path).unwrap();
        bot.ledger = ledger;
        let mut bot = bot.restart(root.path());
        bot.read_in();
        bot.codex("unknown", 1, None, 5_900);
        assert_eq!(
            bot.codex("done", 2, Some(2_500), 6_000),
            (number, Some(2_500))
        );
        assert_eq!(bot.end_lines().len(), 1);
        assert!(bot.sends().is_empty());

        let (next, _) = bot.codex("working", 3, None, 7_000);
        assert!(next > number, "new work after rest starts another turn");
        assert_eq!(bot.codex("done", 4, Some(7_050), 8_000).0, next);
        assert_eq!(bot.end_lines().len(), 2);
        assert_eq!(bot.sends().len(), 1);
    }

    /// Past the cap of drawn ends, one a newer end of the same session
    /// supersedes goes first, then the oldest; ends not drawn yet are kept
    /// until the body comes in, regardless of how many sessions ended.
    #[test]
    fn past_the_cap_a_drawn_end_goes_and_a_line_not_drawn_stays() {
        let end = |agent: &str, turn: u64, to_draw: bool| ChildEnd {
            agent_id: agent.into(),
            pane_id: "w1:p2".into(),
            name: agent.into(),
            end: crate::model::SessionEnd::Done,
            turn,
            at_ms: turn,
            to_draw,
        };
        let mut ends: Vec<ChildEnd> = (0..UNREAD_ENDS as u64)
            .map(|turn| end(&format!("agent-{turn}"), turn, false))
            .collect();
        ends.push(end("agent-5", 100, false));
        shed(1, &mut ends);
        assert_eq!(ends.len(), UNREAD_ENDS);
        assert!(
            !ends.contains(&end("agent-5", 5, false)),
            "superseded first"
        );

        ends.push(end("agent-new", 101, false));
        shed(1, &mut ends);
        assert_eq!(ends.len(), UNREAD_ENDS);
        assert!(!ends.contains(&end("agent-0", 0, false)), "then the oldest");

        let burst = (0..=UNREAD_ENDS as u64).map(|at| end(&format!("burst-{at}"), 200 + at, true));
        ends.extend(burst);
        shed(1, &mut ends);
        assert_eq!(
            ends.iter().filter(|end| end.to_draw).count(),
            UNREAD_ENDS + 1
        );
    }

    /// Review round 3 (O1): a paused thread with its body away still draws
    /// every end its record takes: the body is read in to draw them (here in
    /// place of the read off the lock, `desk_load_owed_bodies`) and leaves
    /// again; past the cap a drawn end goes, never a line.
    #[test]
    fn a_paused_threads_ends_are_all_drawn_past_the_cap() {
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        bot.runtime.desk.threads.line_mut(1).unwrap().paused = true;
        let child = bot.child.clone();
        let dir = bot.runtime.desk.threads.dir().unwrap();
        for at in 1..=UNREAD_ENDS as u64 + 1 {
            bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), at * 20)]);
            if bot.runtime.desk.threads.body(1).is_none() {
                let line = bot.runtime.desk.threads.line(1).unwrap();
                assert!(line.ends.to_draw(), "an end waits to be drawn");
                assert!(!bot.runtime.desk_goes(line), "paused");
                let body = crate::desk::thread_store::read_body(&dir, 1);
                bot.runtime.desk_owed_body_read(1, body);
            }
        }
        let line = bot.runtime.desk.threads.line(1).unwrap();
        assert_eq!(line.ends.unread.len(), UNREAD_ENDS);
        assert!(!line.ends.to_draw());
        if bot.runtime.desk.threads.body(1).is_none() {
            bot.read_in();
        }
        assert_eq!(bot.end_lines().len(), UNREAD_ENDS + 1, "every line drawn");
    }

    /// The largest undrawn batch fits in the body even when it held older
    /// items, with only the latest undrawn end from each session.
    #[test]
    fn a_burst_of_ends_with_the_body_away_draws_every_line() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path()).restart(root.path());
        assert!(bot.runtime.desk.threads.body(1).is_none());
        let burst_limit = crate::coordination::AGENT_LIMIT;
        let device = "d".repeat(256);
        let pane_prefix = "p".repeat(252);
        let name = format!("{}?", "끝".repeat(85));
        let mut burst: Vec<ChildEnd> = (0..burst_limit as u64)
            .map(|at| ChildEnd {
                agent_id: format!("agent-{}", at + 10_000),
                pane_id: crate::address::scoped_pane_id(&device, &format!("{pane_prefix}{at:04}")),
                name: name.clone(),
                end: crate::model::SessionEnd::Done,
                turn: 100 + at,
                at_ms: 100 + at,
                to_draw: false,
            })
            .collect();
        let replaced = burst[0].pane_id.clone();
        burst.push(ChildEnd {
            turn: 10_000,
            at_ms: 10_000,
            end: crate::model::SessionEnd::Interrupted,
            ..burst[0].clone()
        });
        bot.runtime
            .desk_note_session_ends(BTreeMap::from([(1, burst)]));
        let line = bot.runtime.desk.threads.line(1).unwrap();
        assert_eq!(line.ends.unread.len(), burst_limit);
        assert!(line.ends.unread.iter().all(|end| end.to_draw));
        let mut bot = bot.restart(root.path());
        assert!(bot.runtime.desk.threads.body(1).is_none());
        assert_eq!(
            bot.runtime.desk.threads.line(1).unwrap().ends.unread.len(),
            burst_limit
        );
        bot.read_in();
        let ends = bot.end_lines();
        assert_eq!(ends.len(), burst_limit);
        assert!(ends.iter().any(|(pane, how, _)| {
            pane == &replaced && *how == crate::model::SessionEnd::Interrupted
        }));
        assert_eq!(
            bot.runtime.desk.threads.line(1).unwrap().ends.unread.len(),
            UNREAD_ENDS
        );
        let mut bot = bot.restart(root.path());
        bot.read_in();
        let mut read = crate::model::DeskThreadRead {
            thread: Some(1),
            ..Default::default()
        };
        let mut seen = BTreeSet::new();
        loop {
            let page = bot
                .runtime
                .desk_thread_page(&read, crate::model::DESK_THREAD_PAGE_BYTES)
                .unwrap();
            for item in &page.items {
                if let DeskItem::SessionEnd { agent_id, .. } = item {
                    assert!(seen.insert(agent_id.clone()), "the page repeated an end");
                }
            }
            if !page.more {
                break;
            }
            read.before = Some(page.items[0].id());
        }
        assert_eq!(seen.len(), burst_limit);
    }

    /// Review round 4 (O1): a thread's record of the ends it was told keeps
    /// only the sessions the ledger still has, pruned when the ledger moves.
    #[test]
    fn a_threads_told_ends_leave_with_their_registration() {
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        let told = |bot: &Bot| bot.runtime.desk.threads.line(1).unwrap().ends.told.len();
        assert_eq!(told(&bot), 1);
        bot.ledger
            .agents
            .retain(|record| !record.actor.same_identity(&child));
        bot.install();
        bot.runtime.drive_child_ends(crate::observed::now_unix_ms());
        assert_eq!(told(&bot), 0);
    }

    /// A bot's answered line keeps what the send left (B17): the keys an
    /// older reader draws, what it did and its words, each cut at the cap.
    #[test]
    fn an_answered_line_keeps_the_keys_what_they_did_and_the_words() {
        use crate::model::DeskAnswered;
        use crate::pane_command::AnsweredLine;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let long = "말".repeat(crate::desk::MAX_ANSWERED_BYTES);
        for (sent, answered, words) in [
            ("[down] [enter]", DeskAnswered::Chose, None),
            ("[esc]", DeskAnswered::Refused, None),
            (long.as_str(), DeskAnswered::Typed, Some(long.as_str())),
        ] {
            let line = AnsweredLine {
                sent: sent.to_owned(),
                answer: answered,
                words: words.map(str::to_owned),
            };
            assert!(bot.runtime.desk_answered_line(1, None, CHILD_PANE, line));
        }
        let kept: Vec<_> = bot
            .runtime
            .desk
            .threads
            .body(1)
            .unwrap()
            .conversation
            .items
            .iter()
            .filter_map(|item| match item {
                DeskItem::Answered {
                    sent,
                    answer,
                    words,
                    ..
                } => Some((sent.clone(), *answer, words.clone())),
                _ => None,
            })
            .collect();
        let cut = crate::desk::cut_text(&long, crate::desk::MAX_ANSWERED_BYTES);
        assert!(cut.len() < long.len());
        assert_eq!(
            kept,
            [
                ("[down] [enter]".to_owned(), Some(DeskAnswered::Chose), None),
                ("[esc]".to_owned(), Some(DeskAnswered::Refused), None),
                (cut.clone(), Some(DeskAnswered::Typed), Some(cut)),
            ]
        );
    }

    /// The questions Hide AI read from the session's last words, as its
    /// record keeps them (`나를 기다리는 것`) and the core lays the first on its
    /// resting row (`Runtime::lay_plan_reviews`); then the rows are read.
    fn record_asks(bot: &mut Bot, asks: &[&str]) {
        use crate::links::ledger::{
            MissedKind, MissedStatus, MissedWork, SessionIdentity, SessionWorkSummary,
        };
        bot.runtime.ai_settings = Some(hide_ai::settings::AiSettings {
            enabled: true,
            chosen: true,
            agent_summary: true,
            ..Default::default()
        });
        let work = SessionWorkSummary {
            session: SessionIdentity {
                device_id: NODE.into(),
                agent: "claude".into(),
                session_id: "session".into(),
            },
            title: "issue-desk-priority".into(),
            fallback_title: "Claude".into(),
            native_title: None,
            manual_title: None,
            cwd: None,
            ended_at_unix_ms: None,
            open_missed: 0,
            subtree_open_missed: 0,
            thread: None,
            missed: Vec::new(),
            asks: asks
                .iter()
                .enumerate()
                .map(|(at, text)| MissedWork {
                    id: format!("m{at}"),
                    kind: MissedKind::Ask,
                    text: (*text).into(),
                    status: MissedStatus::Open,
                    at_unix_ms: 30 + at as u64,
                    turn_offset: 0,
                    turn_witness: None,
                    issue_repository: None,
                    issue_number: None,
                    backlog_key: None,
                    creating: false,
                    reason: None,
                    reopened: false,
                    operator_only: None,
                    given: false,
                    quote: None,
                    quoted_at_unix_ms: None,
                    first: None,
                })
                .collect(),
            ask_put_away_at_unix_ms: None,
            last_line: None,
            committed_at_unix_ms: None,
            parent: None,
        };
        bot.runtime.snapshot.link_summaries = Some(crate::links::LinkSummariesSnapshot {
            projects: [(
                "w1".to_owned(),
                crate::links::ProjectLinkSummary {
                    work: vec![work],
                    ..Default::default()
                },
            )]
            .into(),
            filling: false,
        });
        let mut rows = std::mem::take(&mut bot.runtime.snapshot.navigator.agents);
        for row in &mut rows {
            row.session_id = Some("session".into());
        }
        bot.runtime.lay_plan_reviews(NODE, &mut rows);
        bot.runtime.snapshot.navigator.agents = rows;
        bot.runtime.desk_note_session_asks();
        bot.settle();
    }

    /// Hide AI judged the end of the session's resting turn a question; then
    /// the rows are read.
    fn judged_question(bot: &mut Bot) {
        bot.runtime.snapshot.navigator.agents[0].demand = "question".into();
        bot.runtime.desk_note_session_asks();
        bot.settle();
    }

    /// mission-130 child-rewake (operator report 2026-12-04, thread 13): a
    /// session that reports to its thread and ends its turn wakes the thread
    /// once, by its letter. What Hide reads from that turn's words, Hide
    /// AI's end judged a question or the questions its record keeps laid on
    /// the row, before the core judged the end or after, is the turn the
    /// thread already read, so it wakes the thread no more and calls it to no
    /// prompt, as a pane parent gets no cell for it.
    #[test]
    fn a_session_that_reported_its_turn_wakes_its_thread_once_whatever_hide_reads_in_its_words() {
        use crate::model::TurnEnd;
        const DECISIONS: [&str; 2] = [
            "CI 플레이크 이슈를 비공개 저장소로 옮길지 결정",
            "#3443을 이번 주에 고칠지 결정",
        ];
        let reads: [fn(&mut Bot); 2] = [judged_question, |bot| record_asks(bot, &DECISIONS)];
        for read in reads {
            for judged_first in [true, false] {
                let root = tempfile::tempdir().unwrap();
                let mut bot = Bot::new(root.path());
                let child = bot.child.clone();
                bot.letter("report", "조사 끝, 결정할 것 2건");
                let sends = bot.sends();
                assert_eq!(sends.len(), 1, "the report wakes the thread: {sends:?}");
                ended(&mut bot.runtime, 0, sends[0].0);

                bot.lay(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 5)]);
                if judged_first {
                    bot.settle();
                }
                read(&mut bot);
                let case = format!("end judged first: {judged_first}");
                assert_eq!(
                    bot.runtime.snapshot.navigator.agents[0].demand, "question",
                    "{case}: the row asks the operator what the words asked"
                );
                assert!(bot.sends().is_empty(), "{case}: no second wake");
                assert!(
                    bot.end_lines().is_empty(),
                    "{case}: no line for a turn it reported"
                );
                assert!(
                    bot.runtime.desk.parent.asks.is_empty(),
                    "{case}: no prompt of the session's"
                );
            }
        }
    }

    /// What a session shows after its turn reached the thread is new: a menu
    /// it opens at rest after it reported, as Codex does near its usage
    /// limit, is a prompt that makes its turn ask again
    /// (`agent_state::agent_turn::own_phase`), and it wakes the thread.
    #[test]
    fn a_prompt_a_session_shows_after_its_reported_turn_still_wakes_its_thread() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        bot.codex("working", 1, Some(5), 6);
        let report = bot.letter_at("report", "조사 끝", 12);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "{report}: {sends:?}");
        ended(&mut bot.runtime, 0, sends[0].0);
        bot.codex("done", 2, Some(5), 20);
        assert!(bot.end_lines().is_empty(), "the report told the end");
        assert!(bot.sends().is_empty());

        bot.codex("blocked", 3, Some(5), 30);
        bot.runtime.desk_note_session_asks();
        bot.settle();
        let row = &bot.runtime.snapshot.navigator.agents[0];
        assert!(
            row.blocked && row.turn.phase == crate::model::TurnPhase::Asking,
            "the menu asks: {:?}",
            row.turn.phase
        );
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "{sends:?}");
        assert!(sends[0].1.contains("blocked at a prompt"), "{}", sends[0].1);
    }

    /// A report the session sent before the core saw its turn begin, while
    /// the turn's request is still unread, is that turn's report for the end
    /// and for a question Hide reads from its words alike
    /// (`child_ends::turn_report`): read while the end waits for the request,
    /// the question keeps the end from being judged, and read after the wait
    /// it follows the end judged spoken; either way it wakes the thread no
    /// more.
    #[test]
    fn a_report_before_the_core_saw_its_turn_begin_holds_a_question_read_after_it() {
        let deadline = 30 + crate::runtime::child_ends::REPORT_READ_WAIT_MS;
        for waited in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let mut bot = Bot::new(root.path());
            bot.codex("idle", 1, None, 1);
            bot.letter("report", "finished before the next poll");
            let sends = bot.sends();
            assert_eq!(sends.len(), 1);
            ended(&mut bot.runtime, 0, sends[0].0);
            bot.codex("working", 2, None, 20);
            bot.codex("done", 3, None, 30);
            if waited {
                bot.settle_at(deadline);
            }
            judged_question(&mut bot);
            let case = format!("read after the wait: {waited}");
            assert!(
                bot.sends().is_empty(),
                "{case}: the report was the only wake"
            );
            assert!(bot.end_lines().is_empty(), "{case}");
            assert!(bot.runtime.desk.parent.asks.is_empty(), "{case}");
        }
    }

    /// A silent turn reaches the thread once too: by Hide's end line when
    /// the core judged its end first, after which a question Hide reads from
    /// its words wakes the thread no more; by that question when Hide read it
    /// first, which holds the end and stays the thread's to take up.
    #[test]
    fn a_silent_turn_reaches_its_thread_once_by_its_end_line_or_its_question() {
        use crate::model::TurnEnd;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.ends(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the end line wakes the thread: {sends:?}");
        ended(&mut bot.runtime, 0, sends[0].0);
        judged_question(&mut bot);
        assert!(bot.sends().is_empty(), "end first: no second wake");
        assert!(bot.runtime.desk.parent.asks.is_empty(), "end first");

        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let child = bot.child.clone();
        bot.lay(&[(CHILD_PANE, &child, Some(TurnEnd::Done), 20)]);
        judged_question(&mut bot);
        assert_eq!(
            bot.runtime.desk.parent.asks.get(&1).map(Vec::len),
            Some(1),
            "question first: the thread's to take up"
        );
        assert!(bot.end_lines().is_empty(), "question first: no end line");
    }

    /// mission-144 D3: the safety net's `report` from Hide's own
    /// `hide:safety-net` identity to a thread that started a Conductor wakes
    /// the thread at rest with the letter's words, and owes no answer, so it
    /// never calls the operator through the thread's line.
    #[test]
    fn hides_safety_net_report_wakes_a_resting_thread_and_owes_no_answer() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        let hide = Actor::hide(crate::runtime::mission_net::SAFETY_NET_ROLE, NODE);
        let thread = bot
            .ledger
            .agents
            .iter()
            .find(|record| record.actor.same_identity(&bot.thread))
            .unwrap()
            .id
            .clone();
        let sent = crate::delivery::mailbox::apply(
            &mut bot.ledger,
            &hide,
            Some(&bot.thread.clone()),
            &Command::Send {
                target: thread,
                intent: "safety-net:mission-1:5".into(),
                body: "The Conductor you started, agent-7, has rested 20 minutes.".into(),
                kind: "report".into(),
                now: false,
                force: false,
            },
            10,
        )
        .expect("sent");
        assert_eq!(sent["waiting_answer"], false);
        bot.install();
        let sends = bot.sends();
        assert_eq!(sends.len(), 1, "the report woke the thread: {sends:?}");
        assert!(
            sends[0].1.contains("has rested 20 minutes"),
            "{}",
            sends[0].1
        );
    }

    /// A letter that comes to the thread of a stopped mission waits without
    /// the thread reading at work: nothing wakes it but the operator.
    #[test]
    fn a_thread_whose_mission_is_stopped_reads_stopped_while_a_letter_waits() {
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::new(root.path());
        conducting(&mut bot);
        bot.runtime.missions.book.get_mut("mission-1").unwrap().halt = Some(
            serde_json::from_value(json!({
                "key": 1, "since_unix_ms": 1, "stage": {"at": "stopped"}
            }))
            .unwrap(),
        );
        bot.runtime.compose_desk_threads();
        let before = bot.state();
        bot.letter("request", "Which way?");
        bot.install();
        assert!(bot.sends().is_empty(), "a stopped mission's thread sleeps");
        assert_eq!(
            (before, bot.state()),
            (DeskThreadState::Stopped, DeskThreadState::Stopped)
        );
    }

    /// A start of Hide before the device of its session is back: no row says
    /// what the session does, so its thread's result waits on it.
    #[test]
    fn a_result_waits_while_the_device_its_session_works_on_is_not_back() {
        use super::super::thread_call::tests::call;
        let root = tempfile::tempdir().unwrap();
        let mut bot = Bot::stored(root.path());
        let origin = bot.ledger.agents[0].id.clone();
        let child = Child {
            machine: "mini",
            pane: "w1:p4",
            session: "remote",
        };
        spawn(
            &mut bot.ledger,
            &bot.thread,
            &origin,
            true,
            None,
            "port",
            child,
        )
        .unwrap();
        let mut row = crate::sidebar::project_agents(
            serde_json::from_value(json!({"agents": [{
                "pane_id": "remote:mini:pane:w1:p4", "agent": "claude",
                "agent_status": "working", "state_change_seq": 1,
            }]}))
            .unwrap(),
        )
        .agents
        .remove(0);
        row.bot_owner = Some(crate::model::BotOwner::kept(1));
        row.set_activity("working");
        row.state.working = true;
        crate::runtime::delivery::tests::show_rows(&mut bot.runtime, Some("mini"), vec![row]);
        bot.install();
        call(
            &mut bot.runtime,
            json!({"send":{"source":"conversation","text":"hello"}}),
        )
        .unwrap();
        let room = sent(&bot.received);
        let seat = bot.runtime.desk.seats.of(room.thread).unwrap();
        ended(&mut bot.runtime, seat, room.tag);
        assert!(say(&mut bot.runtime, json!({"text":"edit it on the mini"})));
        let job = sent(&bot.received);
        let line = bot.runtime.desk.threads.line_mut(1).unwrap();
        line.reporting = true;
        line.add_spawned("intent-port", 1, |_| true);
        bot.runtime.test_seat_report(SeatReport::Text {
            tag: job.tag,
            text: "started a session there".into(),
        });
        ended(&mut bot.runtime, 0, job.tag);
        bot.runtime.compose_desk_jobs();
        bot.runtime.compose_desk_threads();
        assert_eq!(bot.state(), DeskThreadState::Working, "it works there");
        assert!(!bot.runtime.tick_desk_results(u64::MAX));
        // As a start finds it: the device not connected and no row of it.
        let device = &mut bot.runtime.snapshot.status.remote[0];
        device.state = "disconnected".into();
        device.session = None;
        bot.runtime.compose_desk_jobs();
        bot.runtime.compose_desk_threads();
        let told = bot.runtime.tick_desk_results(u64::MAX);
        assert_eq!((bot.state(), told), (DeskThreadState::Working, false));
    }
}
