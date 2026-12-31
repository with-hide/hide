//! The operator's words held for an agent at work (PRD desk-queue D-01..D-03,
//! D-09, D-12, D-14, D-15, D-17): what a session's input box or a phone's
//! reply sent while the agent's turn ran, kept by the core per pane, so every
//! window and the phone show the same line, and typed one at a time each time
//! the agent rests (`Runtime::send_queued_lines`, under the doorbell's
//! at-rest verdict).
//!
//! This module is the line itself and its file; when a line goes, and how,
//! is the runtime's (`runtime/input_queue.rs`). Every value here is memory
//! the runtime holds under its lock; the file is written off it
//! (`LatestFile`).

#[cfg(test)]
use schemars::JsonSchema;
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::latest_file::{LatestFile, read_or_set_aside};
use crate::model::{InputQueueCleared, InputQueueLine, InputQueueSnapshot, InputQueueState};

/// Lines one pane holds, Desk's own line's cap (`DESK_QUEUED_MAX`): a send
/// past it is refused and its words stay in the box, since a waiting line is
/// work not done yet and none can be dropped for it (engineering 15).
pub const LINES_MAX: usize = crate::model::DESK_QUEUED_MAX;
/// Files one pane's waiting lines attach together: one send's cap, so the
/// whole line is never more than one send could carry.
pub const FILES_MAX: usize = hide_node_link::attachments::MAX_FILES;
/// Bytes those files hold together, one send's cap.
pub const FILE_BYTES_MAX: u64 = hide_node_link::attachments::MAX_REQUEST_BYTES;
/// How long `모두 지우기` can be taken back (`되돌리기`, D-17).
pub const UNDO_MS: u64 = 10_000;

/// Why a line did not go, drawn under it while the line is paused (B23,
/// B24).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "InputQueueFailure"))]
pub enum Failure {
    /// The engine never answered: the line may be in the conversation, so it
    /// is not typed again until the operator says so.
    Uncertain,
    /// The pane's machine could not be reached for its files.
    DeviceUnreachable,
    /// A file the line attached is gone.
    FileMissing,
    /// The pane refused the input.
    Refused,
    /// A question it answers waits no more, or its session left the pane
    /// ([`Line::answers`]).
    AsksSettled,
}

impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Uncertain => "uncertain",
            Self::DeviceUnreachable => "device_unreachable",
            Self::FileMissing => "file_missing",
            Self::Refused => "refused",
            Self::AsksSettled => "asks_settled",
        }
    }
}

/// One held message.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub id: u64,
    pub text: String,
    /// The files it attaches, kept in hided's folder for waiting input
    /// (`hide_kit::layout::input_attachments`) until the line goes or is
    /// removed (D-12).
    #[serde(default)]
    pub paths: Vec<String>,
    /// Their bytes together, for the pane's cap.
    #[serde(default)]
    pub bytes: u64,
    /// The id the files are staged on a device under when the line goes: a
    /// UUID, the shape a device's staging takes.
    pub stage_id: String,
    pub at_ms: u64,
    #[serde(default)]
    pub failure: Option<Failure>,
    /// A task start's first prompt, which the agent took no input for in
    /// the start's wait: typed when the engine says the agent takes input,
    /// as the start itself types it, with no rest verdict of the doorbell's
    /// (`Runtime::send_queued_lines`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start: bool,
    /// The session whose questions it answers, for answers sent from a
    /// pane's sheet: typed only into that session, while each question they
    /// name still waits (`runtime/asks_answer.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<String>,
    /// Hide's line telling an agent the operator's stop cut to go on
    /// ([`Queues::push_go_on`]): it goes before every waiting line and past
    /// a pause of theirs, which holds the others still. One that did not go
    /// is an ordinary line, for the operator to send.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub go_on: bool,
    /// What it takes in the file at most, for the file's cap
    /// (`SAVED_BYTES_MAX`); counted again when the file is read.
    #[serde(skip)]
    pub size: usize,
}

/// One pane's line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queue {
    /// The agent the lines were written to: another kind in the pane pauses
    /// them (D-15).
    pub kind: String,
    pub paused: bool,
    pub lines: Vec<Line>,
    /// The state the agent's turn stood in
    /// (`AgentTurnSnapshot::since_unix_ms`) when the line last started waiting: a
    /// turn interrupted at or before it was seen already and pauses nothing.
    /// Hide 1.5.6 and earlier kept its engine's count here, as `baseline_seq`,
    /// which no time compares with and which is read past.
    #[serde(default)]
    pub waits_from: Option<u64>,
    /// The file did not say since when the line waits, so the first look at the
    /// agent does: an interruption it rests in by then came before.
    #[serde(skip)]
    pub undated: bool,
    /// The line on its way to the pane, kept in the file before it is
    /// typed: a restart that finds it there does not know whether it landed,
    /// so the line comes back paused as uncertain and is not typed again
    /// (D-14, B23).
    #[serde(default, rename = "sending", skip_serializing_if = "Option::is_none")]
    pub typing: Option<u64>,
    /// The last line typed, until the agent's state moves past the one it
    /// was typed under: the next goes at the rest after that turn (D-02, B3).
    #[serde(skip)]
    pub typed: Option<Typed>,
    /// The typed line moved nothing: the doorbell found the agent at rest,
    /// its composer empty, on a pass laid after the line landed, under the
    /// state it was typed under. The next waits for ▶ or the agent's next
    /// move (a line that opens no turn).
    #[serde(skip)]
    pub stalled: bool,
    /// ■ is on its way: the line neither goes nor pauses until the keys'
    /// answer (D-24).
    #[serde(skip)]
    pub interrupting: bool,
    /// What `모두 지우기` took, while it can be put back.
    #[serde(skip)]
    pub cleared: Option<Cleared>,
    /// Why the head line waits, logged once per change (D-18).
    #[serde(skip)]
    pub hold: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typed {
    /// The state the agent's turn stood in as it was typed.
    pub seq: Option<u64>,
    /// The observe pass that was laid when it landed.
    pub observed: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cleared {
    pub lines: Vec<Line>,
    pub until_ms: u64,
    /// Why the last `되돌리기` could not bring them back (`queue_full`,
    /// `queue_files_full`): they stay, for one once there is room.
    pub refused: Option<QueueRefusal>,
}

/// What the agent in a pane does now, as far as where new words go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agent {
    AtRest,
    Working,
    /// A question or a permission waits on the operator (D-23).
    Asking,
}

/// Where the operator's new words go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Typed now, as before the queue.
    Now,
    /// Held at the end of the pane's line.
    Queue,
}

/// ■'s steps, for a caller that types its keys off the lock (a phone's
/// reply): the keys, the last look before they are typed, and their answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InterruptStep {
    /// The agent's keys, the pane's line held meanwhile.
    Start,
    /// The agent still works and asks nothing, looked at last before the
    /// keys are typed (D-24).
    Ready,
    /// The keys' answer, the write as it came back: keys that may have
    /// reached the agent pause the line, and a refusal that typed nothing
    /// leaves it as it was (B12); the screen's own refusal is a fact the
    /// agent's turn takes.
    Answered {
        written: Result<(), crate::operator_input::Unwritten>,
    },
}

/// How a typed line ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sent {
    /// The pane took it.
    Taken,
    /// The agent moved before the words went: nothing was typed, and the
    /// line waits at the head for the next rest (D-14, B22).
    NotNow,
    /// The terminal's input held words, which these would have joined:
    /// nothing was typed, and the line waits at the head, paused as ■
    /// leaves it, until the operator sends it again or resumes.
    Held,
    Failed(Failure),
}

/// Every pane's line, as kept and saved.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queues {
    #[serde(default)]
    pub next_id: u64,
    /// By the pane's id as the core names it (a device's pane as
    /// `remote:<device>:pane:<id>`).
    #[serde(default)]
    pub panes: BTreeMap<String, Queue>,
}

/// Why `되돌리기` could not bring a cleared line back: the waiting line would
/// hold too much.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum QueueRefusal {
    QueueFull,
    QueueFilesFull,
}

/// A send the line refused, its words staying in the box (B8, B9).
pub const FULL: &str = "queue_full";
pub const FILES_FULL: &str = "queue_files_full";

impl Queues {
    /// Where words sent to `pane` go: behind a line still waiting, behind a
    /// line just typed whose turn has not shown, or behind a turn under way;
    /// typed now otherwise. A paused line holds nothing back: new words go
    /// to an agent at rest at once (D-09), and to a working one at the end
    /// of the paused line. An agent that asks takes them as its answer
    /// (D-23) unless a line waits ahead of them.
    pub fn route(&self, pane: &str, agent: Agent, seq: Option<u64>) -> Route {
        let queue = self.panes.get(pane);
        let waiting = queue.is_some_and(|queue| {
            !queue.paused
                && (!queue.lines.is_empty()
                    || queue.typing.is_some()
                    || queue.interrupting
                    || queue.settling(seq))
        });
        if waiting || agent == Agent::Working {
            Route::Queue
        } else {
            Route::Now
        }
    }

    /// Adds `text` with its files to the end of `pane`'s line, refused past
    /// the line's caps. A new line starts at the turn's state `seq`.
    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        pane: &str,
        kind: &str,
        text: String,
        paths: Vec<String>,
        bytes: u64,
        stage_id: String,
        seq: Option<u64>,
        now: u64,
    ) -> Result<u64, &'static str> {
        let mut line = Line {
            id: 0,
            text,
            paths,
            bytes,
            stage_id,
            at_ms: now,
            failure: None,
            answers: None,
            start: false,
            go_on: false,
            size: 0,
        };
        line.size = line_size(&line);
        let held = self.panes.get(pane);
        let (count, files, held_bytes) = held.map_or((0, 0, 0), |queue| {
            let (files, bytes) = files_of(&queue.lines);
            (queue.lines.len(), files, bytes)
        });
        if count >= LINES_MAX {
            return Err(FULL);
        }
        if files + line.paths.len() > FILES_MAX
            || held_bytes.saturating_add(line.bytes) > FILE_BYTES_MAX
        {
            return Err(FILES_FULL);
        }
        let room = if held.is_some() { 0 } else { pane_size(pane) };
        if self.saved_bytes() + room + line.size > SAVED_BYTES_MAX {
            return Err(FULL);
        }
        self.next_id += 1;
        line.id = self.next_id;
        let id = line.id;
        let queue = self.queue_of(pane, kind, seq);
        if queue.lines.is_empty() && !queue.paused {
            queue.kind = kind.to_owned();
            queue.wait_from(seq);
        }
        queue.lines.push(line);
        Ok(id)
    }

    /// `pane`'s line, an empty one waiting from the turn's state `seq`
    /// when it has none.
    fn queue_of(&mut self, pane: &str, kind: &str, seq: Option<u64>) -> &mut Queue {
        self.panes.entry(pane.to_owned()).or_insert_with(|| Queue {
            kind: kind.to_owned(),
            paused: false,
            lines: Vec::new(),
            waits_from: seq,
            undated: false,
            typing: None,
            typed: None,
            stalled: false,
            interrupting: false,
            cleared: None,
            hold: None,
        })
    }

    /// Puts Hide's own `text` telling the agent in `pane` to go on at the
    /// head of its line ([`Line::go_on`]), counting an interrupted turn seen
    /// by the turn's state `seq` as over. One already there stands for
    /// it. It is past the operator's own cap of lines and refused only when
    /// the file could not hold it.
    pub fn push_go_on(
        &mut self,
        pane: &str,
        kind: &str,
        text: String,
        seq: Option<u64>,
        now: u64,
    ) -> Result<u64, &'static str> {
        if let Some(line) = self.panes.get(pane).and_then(Queue::go_on) {
            return Ok(line.id);
        }
        let mut line = Line {
            id: self.next_id + 1,
            text,
            paths: Vec::new(),
            bytes: 0,
            stage_id: String::new(),
            at_ms: now,
            failure: None,
            answers: None,
            start: false,
            go_on: true,
            size: 0,
        };
        line.size = line_size(&line);
        let room = if self.panes.contains_key(pane) {
            0
        } else {
            pane_size(pane)
        };
        if self.saved_bytes() + room + line.size > SAVED_BYTES_MAX {
            return Err(FULL);
        }
        self.next_id += 1;
        let id = self.next_id;
        let queue = self.queue_of(pane, kind, seq);
        if queue.lines.is_empty() {
            queue.kind = kind.to_owned();
        }
        queue.wait_from(seq);
        queue.lines.insert(0, line);
        Ok(id)
    }

    /// What the file takes at most for every line it would keep now, the
    /// envelope and each pane's own fields counted (`SAVED_BYTES_MAX`).
    fn saved_bytes(&self) -> usize {
        self.panes
            .iter()
            .map(|(pane, queue)| {
                pane_size(pane) + queue.lines.iter().map(|line| line.size).sum::<usize>()
            })
            .sum::<usize>()
            + ENVELOPE_SIZE
    }

    /// ✕ on a line: it never goes. A line on its way has no ✕ (B7).
    pub fn remove(&mut self, pane: &str, id: u64) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        if queue.typing == Some(id) {
            return false;
        }
        let before = queue.lines.len();
        queue.lines.retain(|line| line.id != id);
        let removed = queue.lines.len() != before;
        self.forget_empty();
        removed
    }

    /// `취소` on the answers a pane's sheet left waiting: every one of `ids`
    /// leaves the line, or none does when one is gone or on its way.
    pub fn take_back(&mut self, pane: &str, ids: &[u64]) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        let waits =
            |id: &u64| queue.typing != Some(*id) && queue.lines.iter().any(|line| line.id == *id);
        if ids.is_empty() || !ids.iter().all(waits) {
            return false;
        }
        queue.lines.retain(|line| !ids.contains(&line.id));
        self.forget_empty();
        true
    }

    /// The line stops going (■, a turn interrupted in the terminal, another
    /// agent in the pane). Whether it changed.
    pub fn pause(&mut self, pane: &str) -> bool {
        let paused = self.panes.get_mut(pane).is_some_and(Queue::pause);
        self.forget_empty();
        paused
    }

    /// `▶ 이어 보내기`: the paused line waits again, from the engine's
    /// sequence `seq`, so the interruption that paused it pauses it no more
    /// (B15). Each line's failure goes with the pause.
    pub fn resume(&mut self, pane: &str, kind: &str, seq: Option<u64>) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        if !queue.paused {
            // ▶ behind a line that opened no turn: the next goes at the rest.
            if queue.stalled && !queue.lines.is_empty() {
                queue.typed = None;
                queue.stalled = false;
                return true;
            }
            return false;
        }
        queue.paused = false;
        queue.kind = kind.to_owned();
        queue.wait_from(seq);
        for line in &mut queue.lines {
            line.failure = None;
        }
        true
    }

    /// `모두 지우기`: every line not on its way goes, and can be put back for
    /// `UNDO_MS` (B17). An earlier clear not taken back is let go.
    pub fn clear(&mut self, pane: &str, now: u64) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        let typing = queue.typing;
        let (kept, taken): (Vec<_>, Vec<_>) = std::mem::take(&mut queue.lines)
            .into_iter()
            .partition(|line| Some(line.id) == typing);
        queue.lines = kept;
        if taken.is_empty() {
            return false;
        }
        queue.cleared = Some(Cleared {
            lines: taken,
            until_ms: now + UNDO_MS,
            refused: None,
        });
        // With the group gone, words sent next wait as a new line does.
        if queue.lines.is_empty() {
            queue.paused = false;
        }
        true
    }

    /// A `되돌리기` refused for `reason`: the screen says so beside it.
    pub fn refuse_restore(&mut self, pane: &str, reason: QueueRefusal) {
        if let Some(cleared) = self
            .panes
            .get_mut(pane)
            .and_then(|queue| queue.cleared.as_mut())
        {
            cleared.refused = Some(reason);
        }
    }

    /// `되돌리기`: the cleared lines come back first, in their order, paused
    /// (B17); refused once the line could not hold them.
    pub fn restore(&mut self, pane: &str, now: u64) -> Result<bool, QueueRefusal> {
        let saved = self.saved_bytes();
        let Some(queue) = self.panes.get_mut(pane) else {
            return Ok(false);
        };
        let Some(waiting) = queue.cleared.as_ref() else {
            return Ok(false);
        };
        if now >= waiting.until_ms {
            return Ok(false);
        }
        // Refused before anything moves: what was cleared stays to be put
        // back once there is room (B17).
        if waiting.lines.len() + queue.lines.len() > LINES_MAX {
            return Err(QueueRefusal::QueueFull);
        }
        let (files, bytes) = files_of(&queue.lines);
        let (more_files, more_bytes) = files_of(&waiting.lines);
        if files + more_files > FILES_MAX || bytes.saturating_add(more_bytes) > FILE_BYTES_MAX {
            return Err(QueueRefusal::QueueFilesFull);
        }
        if saved + waiting.lines.iter().map(|line| line.size).sum::<usize>() > SAVED_BYTES_MAX {
            return Err(QueueRefusal::QueueFull);
        }
        let Some(cleared) = queue.cleared.take() else {
            return Ok(false);
        };
        let mut lines = cleared.lines;
        lines.append(&mut queue.lines);
        queue.lines = lines;
        queue.paused = true;
        Ok(true)
    }

    /// The line due to go now in `pane`: `id` when the operator pressed a
    /// paused line's `보내기`, else the head of a line that waits, once the
    /// last typed line showed its turn. Marks it on its way.
    pub fn take(&mut self, pane: &str, id: Option<u64>, seq: Option<u64>) -> Option<Line> {
        let queue = self.panes.get_mut(pane)?;
        if queue.typing.is_some() || queue.interrupting {
            return None;
        }
        let line = match id {
            Some(id) => queue.lines.iter().find(|line| line.id == id)?,
            None if queue.holds_head() || queue.settling(seq) => return None,
            None => queue.lines.first()?,
        }
        .clone();
        queue.typing = Some(line.id);
        Some(line)
    }

    /// Marks the line `id` of `pane` as a task start's first prompt
    /// ([`Line::start`]). Whether it was there to mark.
    pub fn mark_start(&mut self, pane: &str, id: u64) -> bool {
        let line = self
            .panes
            .get_mut(pane)
            .and_then(|queue| queue.lines.iter_mut().find(|line| line.id == id));
        line.map(|line| {
            line.start = true;
            line.size = line_size(line);
        })
        .is_some()
    }

    /// Puts Hide's `text`, the first words of the `kind` agent that takes over
    /// the work of the one before it in `pane`, at the head of its line
    /// ([`Self::push_go_on`], [`Line::start`]). The operator's own lines were
    /// written to the one before, so they pause for it as for any other agent
    /// there (D-15).
    pub fn push_taking_over(
        &mut self,
        pane: &str,
        kind: &str,
        text: String,
        seq: Option<u64>,
        now: u64,
    ) -> Result<u64, &'static str> {
        if let Some(queue) = self.panes.get_mut(pane) {
            queue.pause();
            queue.kind = kind.to_owned();
            queue.typed = None;
            queue.stalled = false;
        }
        self.forget_empty();
        let id = self.push_go_on(pane, kind, text, seq, now)?;
        self.mark_start(pane, id);
        Ok(id)
    }

    /// The agent whose first words in `pane`, where it takes over another's
    /// work, still wait ([`Self::push_taking_over`]).
    pub fn taking_over(&self, pane: &str) -> Option<&str> {
        let queue = self.panes.get(pane)?;
        let waits = queue.go_on().is_some_and(|line| line.start);
        waits.then_some(queue.kind.as_str())
    }

    /// Takes those words back: the agent did not take the work over.
    pub fn drop_taking_over(&mut self, pane: &str) {
        if let Some(queue) = self.panes.get_mut(pane) {
            queue.lines.retain(|line| !(line.go_on && line.start));
        }
        self.forget_empty();
    }

    /// Whether the line `id` of `pane`, or with no `id` the one `take`
    /// would type next, is a task start's first prompt ([`Line::start`]).
    pub fn starts(&self, pane: &str, id: Option<u64>) -> bool {
        self.line(pane, id).is_some_and(|line| line.start)
    }

    /// The line `id` of `pane`, or with no `id` its first.
    pub fn line(&self, pane: &str, id: Option<u64>) -> Option<&Line> {
        let queue = self.panes.get(pane)?;
        match id {
            Some(id) => queue.lines.iter().find(|line| line.id == id),
            None => queue.lines.first(),
        }
    }

    /// The line `id` of `pane` answers questions of `session`
    /// ([`Line::answers`]).
    pub fn mark_answers(&mut self, pane: &str, id: u64, session: String) {
        if let Some(line) = self
            .panes
            .get_mut(pane)
            .and_then(|queue| queue.lines.iter_mut().find(|line| line.id == id))
        {
            line.answers = Some(session);
            line.size = line_size(line);
        }
    }

    /// `pane`'s agent began a turn of its own: its start prompt is an
    /// ordinary line from now on. Whether one was marked.
    pub fn end_start(&mut self, pane: &str) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        let mut ended = false;
        for line in queue.lines.iter_mut().filter(|line| line.start) {
            line.start = false;
            line.size = line_size(line);
            ended = true;
        }
        ended
    }

    /// Whether `pane` has a line due at its next rest, without taking it.
    pub fn due(&self, pane: &str, seq: Option<u64>) -> bool {
        self.panes.get(pane).is_some_and(|queue| {
            !queue.holds_head()
                && !queue.interrupting
                && queue.typing.is_none()
                && !queue.lines.is_empty()
                && !queue.settling(seq)
        })
    }

    /// Follows the agent after a typed line (D-02): a state past the one the
    /// line was typed under shows its turn, and the next goes at the rest
    /// after it. Under that same state, a pass laid at least two after the
    /// one the line landed in (the pass in flight then may have read the
    /// pane before it) that finds the agent at rest with its composer empty
    /// (`at_rest`, the doorbell's verdict) found a line that opens no turn:
    /// the group offers ▶ (`stalled`). Whether what the group shows changed.
    pub fn follow_typed(
        &mut self,
        pane: &str,
        seq: Option<u64>,
        observed: u64,
        at_rest: bool,
    ) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        let Some(typed) = queue.typed else {
            return false;
        };
        let stalled = if typed.seq == seq {
            at_rest && observed >= typed.observed.saturating_add(2)
        } else {
            queue.typed = None;
            false
        };
        let changed = queue.stalled != stalled;
        queue.stalled = stalled;
        changed
    }

    /// ■ is on its way to `pane` (`true`), or answered: its line holds
    /// meanwhile, and pauses only when the keys may have landed (D-24).
    pub fn interrupting(&mut self, pane: &str, on: bool) {
        if let Some(queue) = self.panes.get_mut(pane) {
            queue.interrupting = on;
        }
    }

    /// How the line `id` on its way to `pane` ended; the turn's state
    /// `seq` is the one it was typed under. Whether anything changed.
    pub fn settle(
        &mut self,
        pane: &str,
        id: u64,
        sent: Sent,
        seq: Option<u64>,
        observed: u64,
    ) -> bool {
        let Some(queue) = self
            .panes
            .get_mut(pane)
            .filter(|queue| queue.typing == Some(id))
        else {
            return false;
        };
        queue.typing = None;
        match sent {
            Sent::Taken => {
                queue.lines.retain(|line| line.id != id);
                queue.typed = Some(Typed { seq, observed });
                queue.stalled = false;
            }
            Sent::NotNow => {}
            // The operator's from here: Hide does not try its own line to
            // go on again either.
            Sent::Held | Sent::Failed(_) => {
                if let Some(line) = queue.lines.iter_mut().find(|line| line.id == id) {
                    line.go_on = false;
                    if let Sent::Failed(failure) = sent {
                        line.failure = Some(failure);
                    }
                    line.size = line_size(line);
                }
                queue.paused = true;
            }
        }
        self.forget_empty();
        true
    }

    /// Follows the agent in `pane`: another kind there, or none, pauses its
    /// line (D-15, B26); a turn the agent reports interrupted at a sequence
    /// past the line's start pauses it too (D-08, B13). The same agent's new
    /// session goes on. Whether it changed.
    pub fn follow(&mut self, pane: &str, kind: Option<&str>, interrupted_at: Option<u64>) -> bool {
        let Some(queue) = self.panes.get_mut(pane) else {
            return false;
        };
        if queue.holds_head() || queue.lines.is_empty() {
            return false;
        }
        let gone = kind.is_none_or(|kind| {
            hide_agent_adapter::canonical_kind(kind)
                != hide_agent_adapter::canonical_kind(&queue.kind)
        });
        if !gone && std::mem::take(&mut queue.undated) {
            queue.waits_from = interrupted_at;
        }
        let interrupted =
            interrupted_at.is_some_and(|at| queue.waits_from.is_none_or(|from| at > from));
        if gone || interrupted {
            queue.pause();
            self.forget_empty();
            return true;
        }
        false
    }

    /// Lets go of what `모두 지우기` took once it can no longer come back, and
    /// of an emptied line. Whether anything went.
    pub fn expire(&mut self, now: u64) -> bool {
        let mut changed = false;
        for queue in self.panes.values_mut() {
            if queue
                .cleared
                .as_ref()
                .is_some_and(|cleared| now >= cleared.until_ms)
            {
                queue.cleared = None;
                changed = true;
            }
        }
        self.forget_empty() || changed
    }

    /// Lets go of the lines of every pane `keep` does not keep: the pane
    /// closed, and its line goes with it (D-15, B27). Whether any went.
    pub fn follow_panes(&mut self, keep: impl Fn(&str) -> bool) -> bool {
        let before = self.panes.len();
        self.panes.retain(|pane, _| keep(pane));
        self.panes.len() != before
    }

    /// Whether a line waits in `pane` (not paused): a letter's bell waits
    /// behind the operator's own words (D-13, B29).
    pub fn waits(&self, pane: &str) -> bool {
        self.panes.get(pane).is_some_and(|queue| {
            !queue.paused && (!queue.lines.is_empty() || queue.typing.is_some())
        })
    }

    /// Every file a waiting or cleared line attaches, which hided's folder
    /// for waiting input never removes.
    pub fn files_in_use(&self) -> Vec<String> {
        self.panes
            .values()
            .flat_map(|queue| {
                queue.lines.iter().chain(
                    queue
                        .cleared
                        .iter()
                        .flat_map(|cleared| cleared.lines.iter()),
                )
            })
            .flat_map(|line| line.paths.iter().cloned())
            .collect()
    }

    /// What a screen draws of `pane`'s line; none while it holds nothing to
    /// draw.
    pub fn snapshot(&self, pane: &str) -> Option<InputQueueSnapshot> {
        let queue = self.panes.get(pane)?;
        if queue.lines.is_empty() && queue.cleared.is_none() {
            return None;
        }
        Some(InputQueueSnapshot {
            state: if queue.paused {
                InputQueueState::Paused
            } else {
                InputQueueState::Waiting
            },
            lines: queue
                .lines
                .iter()
                .map(|line| InputQueueLine {
                    id: line.id,
                    text: line.text.clone(),
                    files: line.paths.iter().map(|path| file_name(path)).collect(),
                    sending: queue.typing == Some(line.id),
                    failure: line.failure,
                })
                .collect(),
            max: LINES_MAX,
            full: queue.lines.len() >= LINES_MAX,
            stalled: queue.stalled && !queue.paused && !queue.lines.is_empty(),
            // The runtime's to say (`Runtime::input_queue_snapshot`).
            halted: false,
            cleared: queue.cleared.as_ref().map(|cleared| InputQueueCleared {
                count: cleared.lines.len(),
                until_unix_ms: cleared.until_ms,
                refused: cleared.refused,
            }),
        })
    }

    fn forget_empty(&mut self) -> bool {
        let before = self.panes.len();
        self.panes.retain(|_, queue| {
            !queue.lines.is_empty() || queue.cleared.is_some() || queue.typing.is_some()
        });
        self.panes.len() != before
    }

    /// The lines as a restart takes them from the file: a line that was on
    /// its way may have landed, so it comes back paused as uncertain and is
    /// never typed again on its own (D-14, B23).
    fn bounded(mut self) -> Self {
        self.panes.retain(|pane, queue| {
            queue
                .lines
                .retain(|line| !line.text.trim().is_empty() || !line.paths.is_empty());
            let go_on = usize::from(queue.go_on().is_some());
            queue.lines.truncate(LINES_MAX + go_on);
            if let Some(id) = queue.typing.take()
                && let Some(line) = queue.lines.iter_mut().find(|line| line.id == id)
            {
                line.failure = Some(Failure::Uncertain);
                line.go_on = false;
                queue.paused = true;
            }
            for line in &mut queue.lines {
                line.size = line_size(line);
            }
            queue.undated = queue.waits_from.is_none();
            pane.len() <= 512 && !queue.lines.is_empty()
        });
        self
    }
}

impl Queue {
    /// The line starts waiting under the turn's state `since`.
    fn wait_from(&mut self, since: Option<u64>) {
        self.waits_from = since;
        self.undated = false;
    }

    /// Hide's line to go on, which stands at the head while it waits.
    fn go_on(&self) -> Option<&Line> {
        self.lines.first().filter(|line| line.go_on)
    }

    /// Whether a pause holds the head line: every one but Hide's own to go
    /// on.
    fn holds_head(&self) -> bool {
        self.paused && self.go_on().is_none()
    }

    /// Stops the operator's lines, and drops Hide's own to go on, which a
    /// stop after it takes back. Whether anything changed.
    fn pause(&mut self) -> bool {
        let before = self.lines.len();
        self.lines.retain(|line| !line.go_on);
        let paused = !self.paused && !self.lines.is_empty();
        self.paused |= paused;
        paused || self.lines.len() != before
    }

    /// Whether the last typed line has not shown its turn yet: the agent's
    /// state has not moved past the one it was typed under (D-02).
    fn settling(&self, seq: Option<u64>) -> bool {
        self.typed.is_some_and(|typed| typed.seq == seq)
    }
}

/// The files `lines` attach, and their bytes.
fn files_of(lines: &[Line]) -> (usize, u64) {
    lines.iter().fold((0, 0), |(files, bytes), line| {
        (files + line.paths.len(), bytes.saturating_add(line.bytes))
    })
}

/// Room a line's id and a failure written later take beyond what it encodes
/// to when held.
const LINE_ROOM: usize = 96;
/// What a pane's own fields take in the file beside its key and lines.
const PANE_ROOM: usize = 256;
/// The file's own fields.
const ENVELOPE_SIZE: usize = 128;

/// What `line` takes in the file at most: its JSON, escapes included.
fn line_size(line: &Line) -> usize {
    serde_json::to_vec(line).map_or(usize::MAX / 4, |bytes| bytes.len()) + LINE_ROOM
}

/// What a pane's key and fields take in the file, its lines apart.
fn pane_size(pane: &str) -> usize {
    serde_json::to_vec(pane).map_or(usize::MAX / 4, |bytes| bytes.len()) + PANE_ROOM
}

/// The name a file had, from its kept path: hided keeps a file as
/// `<stage>-<name>`, the stage a 36-character UUID.
fn file_name(path: &str) -> String {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match base.split_at_checked(37) {
        Some((stage, name))
            if stage.ends_with('-')
                && hide_node_link::attachments::valid_request_id(&stage[..36])
                && !name.is_empty() =>
        {
            name.to_owned()
        }
        _ => base.to_owned(),
    }
}

const SCHEMA_VERSION: u32 = 1;
/// What a restart reads of the file at most.
const READ_CAP: u64 = 4 * 1024 * 1024;
/// What every pane's lines take in the file together at most, counted as
/// their encoded JSON (PRD desk-queue D-03): kept under `READ_CAP`, so a
/// file Hide wrote is always read back whole. A send or a `되돌리기` past it
/// is refused as a full line is, its words staying in the box.
pub const SAVED_BYTES_MAX: usize = 3 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    schema_version: u32,
    #[serde(flatten)]
    queues: Queues,
}

fn encode(queues: &Queues) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&File {
        schema_version: SCHEMA_VERSION,
        queues: queues.clone(),
    })
    .map_err(|error| format!("could not be encoded: {error}"))
}

fn decode(bytes: &[u8]) -> Result<Queues, String> {
    let file: File =
        serde_json::from_slice(bytes).map_err(|error| format!("could not be decoded: {error}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "has schema version {}, expected {SCHEMA_VERSION}",
            file.schema_version
        ));
    }
    Ok(file.queues.bounded())
}

/// The lines' file (`hide_kit::layout::input_queue`), written off the lock,
/// so a restart of hided keeps them (D-12, B21).
pub(crate) struct InputQueueStore {
    path: PathBuf,
    file: LatestFile<Queues>,
}

impl InputQueueStore {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            file: LatestFile::new(
                path.clone(),
                "hide-input-queue-save",
                "input_queue",
                "input_queue",
                encode,
            ),
            path,
        }
    }

    /// The last run's lines, read before the runtime lock is taken. A file
    /// that cannot be read is kept, starts with none and says why in
    /// the log.
    pub(crate) fn restore(&self) -> Queues {
        match read_or_set_aside(&self.path, READ_CAP, decode) {
            Ok(queues) => queues.unwrap_or_default(),
            Err(unread) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "input_queue",
                    "kind": "input_queue.restore_failed",
                    "message": unread.to_string(),
                }));
                Queues::default()
            }
        }
    }

    pub(crate) fn save(&self, queues: Queues) {
        self.file.save(queues);
    }

    /// [`Self::save`], with the wait for it to reach the disk.
    pub(crate) fn save_written(&self, queues: Queues) -> crate::latest_file::Written {
        self.file.save_written(queues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANE: &str = "pane";
    const STAGE: &str = "0b9f6c1e-4a3d-4c2b-9d8e-7f6a5b4c3d2e";

    fn push(queues: &mut Queues, text: &str) -> Result<u64, &'static str> {
        queues.push(
            PANE,
            "claude",
            text.to_owned(),
            Vec::new(),
            0,
            STAGE.to_owned(),
            Some(1),
            0,
        )
    }

    fn texts(queues: &Queues) -> Vec<String> {
        queues.panes[PANE]
            .lines
            .iter()
            .map(|line| line.text.clone())
            .collect()
    }

    /// A line an older Hide saved is dated by its engine's count of states and
    /// not by when the turn came to stand: the interruption the agent rested in
    /// already does not pause it, and one after it does.
    #[test]
    fn a_line_an_older_hide_saved_is_not_paused_by_what_came_before_it() {
        const RESTED: u64 = 1_798_700_000_000;
        let mut queues = Queues::default();
        push(&mut queues, "이어서 해줘").unwrap();
        let mut file: serde_json::Value =
            serde_json::from_slice(&encode(&queues).unwrap()).unwrap();
        let saved = file["queues"]["panes"][PANE].as_object_mut().unwrap();
        saved.remove("waits_from");
        saved.insert("baseline_seq".to_owned(), 41.into());
        let mut queues = decode(file.to_string().as_bytes()).unwrap();
        assert!(!queues.follow(PANE, Some("claude"), Some(RESTED)));
        assert!(!queues.follow(PANE, Some("claude"), Some(RESTED)));
        assert!(queues.follow(PANE, Some("claude"), Some(RESTED + 60_000)));
    }

    /// B1, B2, B19, D-09, D-23: words wait behind a working agent and behind
    /// a line still waiting; an agent at rest or asking takes them now; a
    /// paused line holds nothing back from an agent at rest.
    #[test]
    fn words_wait_behind_a_turn_or_a_waiting_line_and_go_now_otherwise() {
        let mut queues = Queues::default();
        assert_eq!(queues.route(PANE, Agent::AtRest, Some(1)), Route::Now);
        assert_eq!(queues.route(PANE, Agent::Asking, Some(1)), Route::Now);
        assert_eq!(queues.route(PANE, Agent::Working, Some(1)), Route::Queue);
        push(&mut queues, "first").unwrap();
        assert_eq!(queues.route(PANE, Agent::Asking, Some(1)), Route::Queue);
        assert_eq!(queues.route(PANE, Agent::AtRest, Some(1)), Route::Queue);
        assert!(queues.pause(PANE));
        assert_eq!(queues.route(PANE, Agent::AtRest, Some(1)), Route::Now);
        assert_eq!(queues.route(PANE, Agent::Working, Some(1)), Route::Queue);
    }

    /// Hide's line to go on after a stop goes before what waits and past the
    /// operator's pause, which holds the rest still; a stop after it takes
    /// it back, and one that did not go is the operator's to send.
    #[test]
    fn hides_line_to_go_on_goes_first_and_past_a_pause_that_holds_the_rest() {
        let go_on = |queues: &mut Queues| {
            queues
                .push_go_on(PANE, "pi", "go on".into(), Some(4), 0)
                .unwrap()
        };
        for paused in [false, true] {
            let mut queues = Queues::default();
            for at in 0..LINES_MAX {
                push(&mut queues, &format!("line {at}")).unwrap();
            }
            if paused {
                assert!(queues.pause(PANE));
            }
            let id = go_on(&mut queues);
            assert_eq!(go_on(&mut queues), id, "one stands for a second");
            // A restart keeps it and every line of the operator's.
            let mut queues = decode(&encode(&queues).unwrap()).unwrap();
            assert_eq!(texts(&queues).len(), LINES_MAX + 1);
            // The turn the stop cut was seen before it.
            assert!(!queues.follow(PANE, Some("claude"), Some(4)));
            assert!(queues.due(PANE, Some(5)));
            assert_eq!(queues.take(PANE, None, Some(5)).unwrap().id, id);
            assert!(queues.settle(PANE, id, Sent::Taken, Some(5), 1));
            assert_eq!(queues.due(PANE, Some(6)), !paused);
            assert_eq!(queues.panes[PANE].paused, paused);
        }
        for undone in [None, Some(Sent::Held), Some(Sent::Failed(Failure::Refused))] {
            let mut queues = Queues::default();
            push(&mut queues, "docs").unwrap();
            queues.pause(PANE);
            let id = go_on(&mut queues);
            match undone {
                None => assert!(queues.pause(PANE), "the operator's ■"),
                Some(sent) => {
                    queues.take(PANE, None, Some(5)).unwrap();
                    assert!(queues.settle(PANE, id, sent, Some(5), 1));
                }
            }
            assert!(!queues.due(PANE, Some(6)), "{undone:?}");
            let left = if undone.is_none() { 1 } else { 2 };
            assert_eq!(texts(&queues).len(), left, "{undone:?}");
        }
    }

    /// The first words of an agent that takes a pane over go before the lines
    /// written to the one before it, which wait for the operator.
    #[test]
    fn an_agent_that_takes_a_pane_over_gets_its_first_words_and_none_left_for_another() {
        let mut queues = Queues::default();
        push(&mut queues, "for the one before").unwrap();
        let id = queues
            .push_taking_over(PANE, "codex", "take over".into(), Some(4), 0)
            .unwrap();
        assert_eq!(queues.taking_over(PANE), Some("codex"));
        assert!(!queues.follow(PANE, Some("codex"), None));
        assert_eq!(queues.take(PANE, None, Some(5)).unwrap().id, id);
        assert!(queues.settle(PANE, id, Sent::Taken, Some(5), 1));
        assert_eq!(texts(&queues), ["for the one before"]);
        assert!(!queues.due(PANE, Some(6)), "it is for the operator to send");

        let mut queues = Queues::default();
        queues
            .push_taking_over(PANE, "codex", "take over".into(), None, 0)
            .unwrap();
        queues.drop_taking_over(PANE);
        assert!(queues.panes.is_empty());
    }

    /// B3: the head goes first, one at a time; the next waits until the
    /// typed line shows its turn, however long that takes (D-02).
    #[test]
    fn lines_go_one_at_a_time_in_order_after_the_turn_before_shows() {
        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        let second = push(&mut queues, "second").unwrap();
        let line = queues.take(PANE, None, Some(1)).unwrap();
        assert_eq!(line.id, first);
        assert!(
            queues.take(PANE, None, Some(1)).is_none(),
            "one on its way at a time"
        );
        assert!(queues.settle(PANE, first, Sent::Taken, Some(1), 10));
        assert_eq!(texts(&queues), ["second"]);
        assert!(
            !queues.due(PANE, Some(1)),
            "the turn it started has not shown"
        );
        assert_eq!(
            queues.route(PANE, Agent::AtRest, Some(1)),
            Route::Queue,
            "new words wait behind it too"
        );
        assert!(queues.due(PANE, Some(3)), "the agent's state moved");
        assert_eq!(queues.take(PANE, None, Some(3)).unwrap().id, second);
        assert!(queues.settle(PANE, second, Sent::Taken, Some(3), 20));
        assert!(
            queues.snapshot(PANE).is_none(),
            "the last line gone, the group goes"
        );
    }

    /// B8, B9: the ninth line is refused, and so is a line whose files would
    /// take the pane past one send's files.
    #[test]
    fn a_full_line_refuses_and_files_count_together() {
        let mut queues = Queues::default();
        for index in 0..LINES_MAX {
            push(&mut queues, &format!("line {index}")).unwrap();
        }
        assert_eq!(push(&mut queues, "ninth"), Err(FULL));
        assert!(queues.snapshot(PANE).unwrap().full);
        let mut queues = Queues::default();
        let paths = |count: usize| {
            (0..count)
                .map(|index| format!("/f{index}"))
                .collect::<Vec<_>>()
        };
        queues
            .push(
                PANE,
                "claude",
                "a".into(),
                paths(6),
                10,
                STAGE.into(),
                None,
                0,
            )
            .unwrap();
        assert_eq!(
            queues.push(
                PANE,
                "claude",
                "b".into(),
                paths(3),
                10,
                STAGE.into(),
                None,
                0
            ),
            Err(FILES_FULL)
        );
        assert_eq!(
            queues.push(
                PANE,
                "claude",
                "c".into(),
                paths(1),
                FILE_BYTES_MAX,
                STAGE.into(),
                None,
                0
            ),
            Err(FILES_FULL)
        );
    }

    /// B7: ✕ takes a line out; the line on its way has none.
    #[test]
    fn a_removed_line_never_goes_and_the_line_on_its_way_stays() {
        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        let second = push(&mut queues, "second").unwrap();
        queues.take(PANE, None, Some(1)).unwrap();
        assert!(!queues.remove(PANE, first));
        assert!(queues.remove(PANE, second));
        assert_eq!(texts(&queues), ["first"]);
    }

    /// B13, B15, B26: an interrupted turn and another agent pause the line;
    /// resuming starts from the sequence then, so the same interruption
    /// pauses it no more.
    #[test]
    fn an_interrupt_or_another_agent_pauses_and_resume_waits_again() {
        let mut queues = Queues::default();
        push(&mut queues, "first").unwrap();
        assert!(
            !queues.follow(PANE, Some("claude"), Some(1)),
            "seen when the line started"
        );
        assert!(queues.follow(PANE, Some("claude"), Some(2)));
        assert!(queues.panes[PANE].paused);
        assert!(
            queues.take(PANE, None, Some(2)).is_none(),
            "a paused line does not go"
        );
        assert!(queues.resume(PANE, "claude", Some(2)));
        assert!(!queues.follow(PANE, Some("claude"), Some(2)));
        assert!(queues.follow(PANE, Some("codex"), None), "another agent");
        assert!(queues.resume(PANE, "claude", Some(2)));
        assert!(queues.follow(PANE, None, None), "no agent");
    }

    /// B16: a paused line's `보내기` sends that line alone, and the rest stay
    /// paused.
    #[test]
    fn a_paused_lines_send_takes_that_line_alone() {
        let mut queues = Queues::default();
        push(&mut queues, "first").unwrap();
        let second = push(&mut queues, "second").unwrap();
        queues.pause(PANE);
        let line = queues.take(PANE, Some(second), Some(1)).unwrap();
        assert_eq!(line.text, "second");
        queues.settle(PANE, second, Sent::Taken, Some(1), 0);
        assert_eq!(texts(&queues), ["first"]);
        assert!(queues.panes[PANE].paused);
    }

    /// B22, B23, B24: a line the agent moved ahead of stays first and
    /// waiting; one whose landing is not known, or that failed, pauses the
    /// line with its reason and is never typed on its own again.
    #[test]
    fn a_line_not_typed_stays_first_and_a_failure_pauses_with_its_reason() {
        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        queues.take(PANE, None, Some(1)).unwrap();
        queues.settle(PANE, first, Sent::NotNow, Some(1), 0);
        assert!(!queues.panes[PANE].paused);
        assert_eq!(queues.take(PANE, None, Some(1)).unwrap().id, first);
        queues.settle(PANE, first, Sent::Failed(Failure::Uncertain), Some(1), 0);
        let snapshot = queues.snapshot(PANE).unwrap();
        assert_eq!(snapshot.state, InputQueueState::Paused);
        assert_eq!(snapshot.lines[0].failure, Some(Failure::Uncertain));
        assert!(queues.take(PANE, None, Some(5)).is_none());
        queues.resume(PANE, "claude", Some(5));
        assert_eq!(queues.snapshot(PANE).unwrap().lines[0].failure, None);
    }

    /// B17: 모두 지우기 can be taken back for ten seconds, the same lines in
    /// the same order, paused.
    #[test]
    fn cleared_lines_come_back_in_order_within_the_undo_window() {
        let mut queues = Queues::default();
        push(&mut queues, "first").unwrap();
        push(&mut queues, "second").unwrap();
        assert!(queues.clear(PANE, 1_000));
        let snapshot = queues.snapshot(PANE).unwrap();
        assert!(snapshot.lines.is_empty());
        assert_eq!(snapshot.cleared.unwrap().count, 2);
        assert_eq!(queues.restore(PANE, 1_000 + UNDO_MS - 1), Ok(true));
        assert_eq!(texts(&queues), ["first", "second"]);
        assert!(queues.panes[PANE].paused);
        queues.clear(PANE, 2_000);
        assert!(queues.expire(2_000 + UNDO_MS));
        assert!(queues.snapshot(PANE).is_none());
        assert_eq!(queues.restore(PANE, 2_000 + UNDO_MS), Ok(false));
    }

    /// B21, B23: the file keeps the lines and whether they were paused; a
    /// line that was on its way may have landed, so a restart brings it back
    /// paused as uncertain and never types it on its own.
    #[test]
    fn the_file_keeps_the_lines_and_a_line_on_its_way_comes_back_uncertain() {
        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        push(&mut queues, "second").unwrap();
        queues.take(PANE, None, Some(1)).unwrap();
        let mut read = decode(&encode(&queues).unwrap()).unwrap();
        assert_eq!(read.next_id, queues.next_id);
        assert_eq!(texts(&read), ["first", "second"]);
        assert!(read.panes[PANE].paused, "nothing goes on its own");
        assert_eq!(read.panes[PANE].typing, None);
        assert_eq!(
            read.panes[PANE].lines[0].failure,
            Some(Failure::Uncertain),
            "보냈는지 확인하지 못했어요"
        );
        assert_eq!(read.panes[PANE].lines[1].failure, None);
        assert!(read.take(PANE, None, Some(1)).is_none());
        assert_eq!(read.take(PANE, Some(first), Some(1)).unwrap().id, first);
    }

    /// The Conductor's call for R8 (D-02): a typed line whose turn shows
    /// lets the next go at the rest after it, with no ▶; one that moves
    /// nothing, found at rest two passes after it landed, offers ▶, and the
    /// next waits for it or for the agent's next move.
    #[test]
    fn a_line_that_opens_no_turn_offers_resume_and_one_that_does_never_does() {
        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        push(&mut queues, "second").unwrap();
        queues.take(PANE, None, Some(1)).unwrap();
        queues.settle(PANE, first, Sent::Taken, Some(1), 10);
        assert!(
            !queues.follow_typed(PANE, Some(1), 11, true),
            "the pass in flight"
        );
        assert!(!queues.snapshot(PANE).unwrap().stalled);
        assert!(queues.follow_typed(PANE, Some(1), 12, true));
        assert!(queues.snapshot(PANE).unwrap().stalled, "▶ 이어 보내기");
        assert!(!queues.due(PANE, Some(1)), "the next waits for it");
        assert!(queues.resume(PANE, "claude", Some(1)));
        assert!(!queues.snapshot(PANE).unwrap().stalled);
        assert!(queues.due(PANE, Some(1)), "▶ let it go");

        let mut queues = Queues::default();
        let first = push(&mut queues, "first").unwrap();
        push(&mut queues, "second").unwrap();
        queues.take(PANE, None, Some(1)).unwrap();
        queues.settle(PANE, first, Sent::Taken, Some(1), 10);
        assert!(
            !queues.follow_typed(PANE, Some(1), 12, false),
            "at work, no ▶"
        );
        assert!(
            !queues.follow_typed(PANE, Some(2), 13, true),
            "its turn showed"
        );
        assert!(!queues.snapshot(PANE).unwrap().stalled);
        assert!(queues.due(PANE, Some(2)));
        assert!(!queues.resume(PANE, "claude", Some(2)), "nothing to resume");
    }

    /// D-03, B9, B17: `되돌리기` past one send's files is refused, what was
    /// cleared stays with the reason beside it, and comes back once the new
    /// line is gone.
    #[test]
    fn a_restore_past_the_caps_keeps_what_was_cleared_until_there_is_room() {
        let mut queues = Queues::default();
        let paths = |name: &str| -> Vec<String> {
            (0..FILES_MAX)
                .map(|index| format!("/{name}{index}"))
                .collect()
        };
        queues
            .push(
                PANE,
                "claude",
                "a".into(),
                paths("a"),
                10,
                STAGE.into(),
                None,
                0,
            )
            .unwrap();
        assert!(queues.clear(PANE, 0));
        let second = queues
            .push(
                PANE,
                "claude",
                "b".into(),
                paths("b"),
                10,
                STAGE.into(),
                None,
                0,
            )
            .unwrap();
        assert_eq!(queues.restore(PANE, 1), Err(QueueRefusal::QueueFilesFull));
        queues.refuse_restore(PANE, QueueRefusal::QueueFilesFull);
        let cleared = queues.snapshot(PANE).unwrap().cleared.unwrap();
        assert_eq!(
            (cleared.count, cleared.refused),
            (1, Some(QueueRefusal::QueueFilesFull))
        );
        assert!(queues.remove(PANE, second));
        assert_eq!(queues.restore(PANE, 2), Ok(true));
        assert_eq!(texts(&queues), ["a"]);
    }

    /// D-03 (the Conductor's call for R5): every pane's lines together stay
    /// under the saved-size cap, which stays under the read cap, so a file
    /// Hide wrote at its fullest, every text escaped and every line on its
    /// way or failed, is read back whole.
    #[test]
    fn the_fullest_file_the_caps_allow_is_read_back_whole() {
        const _: () = assert!((SAVED_BYTES_MAX as u64) < READ_CAP);
        let text = "\u{1}\"".repeat(16 * 1024 / 2);
        let mut queues = Queues::default();
        let mut refused = false;
        'panes: for pane in 0.. {
            let key = format!("remote:{}:pane:{pane}", "d".repeat(400));
            for line in 0..LINES_MAX {
                // A pane's lines share one send's files, so its first carries them all.
                let paths = if line == 0 {
                    (0..FILES_MAX)
                        .map(|index| format!("/{}/{index}", "f".repeat(200)))
                        .collect()
                } else {
                    Vec::new()
                };
                match queues.push(
                    &key,
                    "claude",
                    text.clone(),
                    paths,
                    0,
                    STAGE.into(),
                    Some(u64::MAX),
                    u64::MAX,
                ) {
                    Ok(_) => {}
                    Err(FULL) => {
                        refused = true;
                        break 'panes;
                    }
                    Err(other) => panic!("{other}"),
                }
            }
        }
        assert!(refused, "the cap refuses before the file outgrows the read");
        for queue in queues.panes.values_mut() {
            queue.typing = queue.lines.first().map(|line| line.id);
            queue.paused = true;
            queue.waits_from = Some(u64::MAX);
            for line in &mut queue.lines {
                line.failure = Some(Failure::DeviceUnreachable);
            }
        }
        let bytes = encode(&queues).unwrap();
        assert!(bytes.len() <= SAVED_BYTES_MAX, "{}", bytes.len());
        assert_eq!(decode(&bytes).unwrap().panes.len(), queues.panes.len());
    }

    #[test]
    fn a_file_shows_the_name_it_was_attached_by() {
        assert_eq!(
            file_name(&format!("/state/input/{STAGE}-notes.md")),
            "notes.md"
        );
        assert_eq!(file_name("C:\\held\\shot.png"), "shot.png");
    }
}
