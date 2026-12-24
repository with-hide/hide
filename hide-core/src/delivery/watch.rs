use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hide_session::session_activity::SessionActivity;

use super::ledger::{Ledger, encoded_len};
use super::{Actor, FILE_LIMIT, INACTIVITY_MS, QUESTION_WINDOW_MS, SECOND_WARNING_MS, WATCH_LIMIT};

/// The inactivity episode and external notification reservation survive the
/// watch itself, so stopping/restarting or sibling watches cannot resend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WarningReceipt {
    pub target: Actor,
    pub activity_at_unix_ms: u64,
    pub ordinal: u8,
    #[serde(default)]
    pub parent_notified: bool,
}

impl WarningReceipt {
    pub(crate) fn valid(&self) -> bool {
        self.target.valid() && matches!(self.ordinal, 1 | 2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Watch {
    pub id: String,
    pub parent: Actor,
    pub target: Actor,
    pub last_activity_at_unix_ms: u64,
    pub first_warning_at_unix_ms: Option<u64>,
    pub warning_count: u8,
    pub activity_failures: u32,
    pub last_status: crate::agent_state::agent_turn::Screen,
    pub last_state_change_seq: Option<u64>,
    pub status_changed_at_unix_ms: u64,
    #[serde(default)]
    pub generation: u64,
    /// The operator was told that the observer did not look at this quiet
    /// episode's first warning (`human::claim`); the episode's activity
    /// clears it. Left out of the file while false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub operator_notified: bool,
    /// When the target began resting in this stretch without movement
    /// ([`Reading::resting`]): set on its first resting tick while no warning
    /// stands, kept through a lapse of the rest, and cleared only by the
    /// target's own movement or by a quiet or question warning. A stretch
    /// still resting [`SECOND_WARNING_MS`] from here is told once, as the
    /// waiting notice ([`waiting`]). Left out of the file while none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resting_since_unix_ms: Option<u64>,
    /// The target's session's write mark at the last look that answered
    /// ([`SessionActivity::mark`]): only a look whose mark moved is the
    /// target's writing ([`SessionActivity::wrote_since`]). Left out of the
    /// file while none; a watch with none (a new one, or one an older core
    /// saved) takes its first look as where the session stands, not as
    /// activity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_write_mark: Option<u64>,
    /// The engine connection `last_status` and `last_state_change_seq` were
    /// read on ([`StateRead::engine`]). Memory only: a core that starts again
    /// connects to every engine anew, so a loaded watch has none, and its first
    /// reading compares by status alone.
    #[serde(skip)]
    #[schemars(skip)]
    pub last_engine: Option<String>,
}

/// One engine's reading of an agent's state: the connection it was read on
/// (`agent_state::ReadConnection::mark`), its status and its state sequence.
/// The one rule for whether an agent's state moved between two readings,
/// the watch's activity and the delivery observation's clock alike.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StateRead<'a> {
    pub engine: Option<&'a str>,
    pub status: &'a crate::agent_state::agent_turn::Screen,
    pub seq: Option<u64>,
}

impl StateRead<'_> {
    /// Whether the reading says where the agent is. A restored pane reports
    /// sequence 0, then `unknown` until its holder has read the screen again
    /// (status-model.md, Across an engine restart); neither is a state.
    pub(crate) fn settled(&self) -> bool {
        self.seq != Some(0) && crate::agent_state::agent_turn::screen_known(self.status)
    }

    /// Whether this reading is another state than `last`: another status, or
    /// another sequence on the same engine. A sequence compares only with one
    /// read on the same engine, since the next engine counts from the start
    /// again; a watch loaded from the file names no engine, so its first
    /// reading compares by status.
    pub(crate) fn moved_from(&self, last: &StateRead<'_>) -> bool {
        self.status != last.status || (self.engine == last.engine && self.seq != last.seq)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DeliveryWatch"))]
pub struct View {
    pub id: String,
    pub parent_pane_id: String,
    pub target_pane_id: String,
    pub warning_count: u8,
    pub first_warning_at_unix_ms: Option<u64>,
    pub last_activity_at_unix_ms: u64,
}

impl Watch {
    /// The watch as an answer to `reader` shows it, its parent's and
    /// target's panes as that reader uses them (`Actor::read_by`).
    pub(crate) fn read_by(&self, reader: crate::address::Reader<'_>) -> Watch {
        Watch {
            parent: self.parent.read_by(reader),
            target: self.target.read_by(reader),
            ..self.clone()
        }
    }

    /// The last settled reading the watch took of its target.
    pub(crate) fn last_read(&self) -> StateRead<'_> {
        StateRead {
            engine: self.last_engine.as_deref(),
            status: &self.last_status,
            seq: self.last_state_change_seq,
        }
    }

    pub fn view(&self) -> View {
        View {
            id: self.id.clone(),
            parent_pane_id: self.parent.pane_id.clone(),
            target_pane_id: self.target.pane_id.clone(),
            warning_count: self.warning_count,
            first_warning_at_unix_ms: self.first_warning_at_unix_ms,
            last_activity_at_unix_ms: self.last_activity_at_unix_ms,
        }
    }

    pub fn valid(&self) -> bool {
        super::valid_key(&self.id)
            && self.parent.valid()
            && self.target.valid()
            && self.warning_count <= 2
            && crate::agent_state::agent_turn::screen_valid_as(&self.last_status, super::valid_key)
            && (self.warning_count == 0) == self.first_warning_at_unix_ms.is_none()
    }
}

/// What a watch's observer reads of its quiet target in its status cell
/// (`runtime::status_cells`), read from the stored warning alone: the same
/// sentence and minutes whenever and by whom it is read.
pub(crate) fn warning_line(watch: &Watch) -> String {
    let first = watch.first_warning_at_unix_ms.unwrap_or_default();
    let warned = warned_at(watch).unwrap_or_default();
    // The first line is what a bell names after the target's name.
    let summary = if let Some(since) = watch.resting_since_unix_ms.filter(|_| waiting(watch)) {
        format!(
            "Still waiting for {} minutes (watch {}).",
            first.saturating_sub(since) / 60_000,
            watch.id
        )
    } else if watch.warning_count == 1 && warned_on_question(watch) {
        format!("Stopped with a question (watch {}).", watch.id)
    } else {
        format!(
            "No activity for {} minutes (watch {}).",
            warned.saturating_sub(watch.last_activity_at_unix_ms) / 60_000,
            watch.id
        )
    };
    format!(
        "{summary}\nTarget {} in pane {}: read it with `hide pane read {}` before deciding whether it is blocked.",
        watch.target.name, watch.target.pane_id, watch.target.pane_id
    )
}

/// When the episode's latest warning fell due, from the stored warning alone:
/// the first when it was made, the second [`SECOND_WARNING_MS`] after the
/// first or after the rest's last tick, whichever is later
/// ([`second_warning_from`]). The status cell's revision and the line's
/// minutes.
pub(crate) fn warned_at(watch: &Watch) -> Option<u64> {
    let first = watch.first_warning_at_unix_ms?;
    Some(if watch.warning_count == 2 {
        second_warning_from(watch, first).saturating_add(SECOND_WARNING_MS)
    } else {
        first
    })
}

/// Whether the episode's one warning is the waiting notice: made on a tick
/// that rests, [`SECOND_WARNING_MS`] after the rest began, standing until the
/// target itself moves. While it
/// stands a rest carries the quiet clock, so no second warning is due while
/// the rest goes on or lapses ([`tick`]), and the operator is not told
/// (`human::claim`).
pub(crate) fn waiting(watch: &Watch) -> bool {
    watch.warning_count == 1 && watch.resting_since_unix_ms.is_some()
}

/// Where the second warning's hour counts from: the first warning, or the
/// rest's last tick when a waiting notice stood past it. A quiet or question
/// warning carries no rest, so its activity is behind it and the hour counts
/// from the warning, as it always has.
fn second_warning_from(watch: &Watch, first: u64) -> u64 {
    first.max(watch.last_activity_at_unix_ms)
}

/// Code-owned observers keep their existing thirty-minute window.
pub fn inactivity_window(watch: &Watch) -> u64 {
    if watch.parent.code_owned() {
        30 * 60_000
    } else {
        INACTIVITY_MS
    }
}

/// Whether the first warning of `watch`'s quiet episode is due at `at`:
/// counted from the episode's own activity, the watch's one clock, one tick
/// for a target stopped on a question asked only in its own pane
/// ([`asks_early`]) and the full window for any other. The one rule that
/// makes the warning ([`tick`]) and names it ([`warned_on_question`]).
fn first_warning_due(watch: &Watch, asking: bool, at: u64) -> bool {
    let window = if asking {
        QUESTION_WINDOW_MS
    } else {
        inactivity_window(watch)
    };
    at.saturating_sub(watch.last_activity_at_unix_ms) >= window
}

/// Whether the episode's first warning was the question's: one the full
/// window had not yet made due when it was made. A question first noticed
/// only after the full window (a tick that ran late) is told as the quiet it
/// also is.
fn warned_on_question(watch: &Watch) -> bool {
    watch
        .first_warning_at_unix_ms
        .is_some_and(|first| !first_warning_due(watch, false, first))
}

pub fn start(
    ledger: &mut Ledger,
    parent: &Actor,
    target: &Actor,
    activity: u64,
) -> Result<Watch, String> {
    parent.require_native_identity()?;
    if let Some(watch) = ledger
        .watches
        .iter()
        .find(|watch| watch.parent.same_identity(parent) && watch.target.same_identity(target))
    {
        return Ok(watch.clone());
    }
    if ledger.watches.len() >= WATCH_LIMIT {
        return Err("capacity".into());
    }
    let sequence = ledger.next_id;
    ledger.next_id = sequence.checked_add(1).ok_or("capacity")?;
    let watch = Watch {
        id: format!("watch-{sequence}"),
        parent: crate::coordination::named(ledger, parent),
        target: crate::coordination::named(ledger, target),
        last_activity_at_unix_ms: activity,
        first_warning_at_unix_ms: None,
        warning_count: 0,
        activity_failures: 0,
        last_status: crate::agent_state::agent_turn::Screen::default(),
        last_state_change_seq: None,
        status_changed_at_unix_ms: activity,
        generation: 0,
        operator_notified: false,
        resting_since_unix_ms: None,
        last_write_mark: None,
        last_engine: None,
    };
    ledger.watches.push(watch.clone());
    Ok(watch)
}

pub fn stop(ledger: &mut Ledger, parent: &Actor, id: &str) -> Result<(), String> {
    let index = ledger
        .watches
        .iter()
        .position(|watch| watch.id == id && watch.parent.same_identity(parent))
        .ok_or("watch_unavailable")?;
    ledger.watches.remove(index);
    Ok(())
}

pub fn assign(
    ledger: &mut Ledger,
    parent: &Actor,
    id: &str,
    observer: &Actor,
    expected_generation: Option<u64>,
    approval: Option<&str>,
) -> Result<Watch, String> {
    observer.require_native_identity()?;
    if approval.is_some_and(|text| !valid_approval(text)) {
        return Err("invalid_approval".into());
    }
    let approved_observer = parent.same_identity(observer) && approval.is_some();
    if approved_observer && expected_generation.is_none() {
        return Err("expected_generation_required".into());
    }
    // A target key is read as every command reads one
    // (`coordination::resolve_key`): an exact registration id wins.
    let registered = match crate::coordination::resolve_key(ledger, Some(parent), id, id) {
        Ok(Some(crate::coordination::Named::Agent(record))) => Some(record.actor.clone()),
        _ => None,
    };
    let mut matches = ledger.watches.iter().enumerate().filter(|(_, watch)| {
        (watch.parent.same_identity(parent) || approved_observer)
            && (watch.id == id
                || registered
                    .as_ref()
                    .is_some_and(|target| watch.target.same_identity(target)))
    });
    let index = matches
        .next()
        .map(|(index, _)| index)
        .ok_or("watch_unavailable")?;
    if matches.next().is_some() {
        return Err("watch_ambiguous".into());
    }
    let watch = &mut ledger.watches[index];
    if expected_generation.is_some_and(|expected| expected != watch.generation) {
        return Err("stale_generation".into());
    }
    if !watch.parent.same_identity(observer) {
        watch.generation = watch.generation.checked_add(1).ok_or("capacity")?;
        watch.parent = observer.clone();
    }
    Ok(watch.clone())
}

/// Approval permits only the attested new observer to accept a handover.
/// The explicit text is bounded input and is never emitted to diagnostics.
pub fn valid_approval(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= 256 && !value.chars().any(char::is_control)
}

#[derive(Clone)]
pub struct Reading {
    pub id: String,
    pub status: crate::agent_state::agent_turn::Screen,
    pub status_available: bool,
    pub state_change_seq: Option<u64>,
    /// The engine connection the status was read on ([`StateRead::engine`]).
    pub engine: Option<String>,
    pub status_changed_at_unix_ms: u64,
    /// The look at the target's session, when one answered this tick.
    pub session: Option<SessionActivity>,
    pub failure: Option<String>,
    pub gone: bool,
    /// The target's own row says it stopped on a question of its own,
    /// neither working nor held by an engine-blocked prompt.
    pub asking: bool,
    /// The target rests on work in progress that will move it on (its row's
    /// proven wait, or a mission node waiting on someone else): no warning
    /// is due while it rests, unless it asks ([`Reading::resting`]).
    pub rests: bool,
    /// The operator holds the target's mission stopped: nothing of it is
    /// judged, and with no warning standing its quiet and its rest count
    /// from when the mission goes on.
    pub held: bool,
}

impl Reading {
    /// Whether the target rests: on work in progress, and asking nothing. A
    /// target that asks never rests, so its question is told once, one tick
    /// after it stopped, whatever its work waits on.
    fn resting(&self) -> bool {
        self.rests && !self.asking
    }

    pub(crate) fn read(&self) -> StateRead<'_> {
        StateRead {
            engine: self.engine.as_deref(),
            status: &self.status,
            seq: self.state_change_seq,
        }
    }
}

/// A target whose activity read failed this many ticks in a row is reported.
/// The stored count stops here: past it a read that keeps failing changes
/// nothing the ledger holds, so the store does not rewrite the file for it.
pub const READ_FAILURES_REPORTED: u32 = 3;

#[derive(Default)]
pub struct Tick {
    pub transitions: bool,
    pub failures: Vec<(String, u32)>,
    pub rejections: Vec<(String, String)>,
}

/// The episode is the highest activity accepted so far, and both warnings
/// count quiet from it: a reading behind it (a failed metadata read, which
/// has only this tick's status evidence, among them) moves no clock back.
/// Each warning and its ordinal are admitted together; a rejected warning
/// cannot undo another target's exit or activity reset.
pub fn tick(ledger: &mut Ledger, readings: &[Reading], now: u64) -> Result<Tick, String> {
    let mut result = Tick::default();
    // The file's size is encoded in full once, when a row first changes, and
    // followed from there by bounded row encodings; a tick that changes
    // nothing encodes nothing.
    let mut size = None::<usize>;
    for reading in readings.iter().filter(|reading| reading.gone) {
        if let Some(index) = ledger
            .watches
            .iter()
            .position(|watch| watch.id == reading.id)
        {
            if let Some(size) = &mut size {
                *size -=
                    encoded_len(&ledger.watches[index])? + usize::from(ledger.watches.len() > 1);
            }
            ledger.watches.remove(index);
            result.transitions = true;
        }
    }
    let mut admitted = Vec::with_capacity(readings.len());
    for reading in readings.iter().filter(|reading| !reading.gone) {
        let Some(index) = ledger
            .watches
            .iter()
            .position(|watch| watch.id == reading.id)
        else {
            continue;
        };
        let before = ledger.watches[index].clone();
        let watch = &mut ledger.watches[index];
        let read = reading.read();
        // The target's last settled reading is kept whole, engine, status and
        // sequence: a reconnect's restore steps leave it as it was, and only
        // a state that moved from it is activity.
        if reading.status_available && read.settled() {
            if read.moved_from(&watch.last_read()) {
                watch.status_changed_at_unix_ms = reading.status_changed_at_unix_ms.min(now);
            }
            watch.last_status = reading.status.clone();
            watch.last_state_change_seq = reading.state_change_seq;
            watch.last_engine = reading.engine.clone();
        }
        // The session is activity only when the agent wrote to it since the
        // last look that answered, and then at this tick: a file time is
        // never compared (`SessionActivity::wrote_since`).
        let wrote = reading.session.as_ref().is_some_and(|session| {
            watch
                .last_write_mark
                .is_some_and(|mark| session.wrote_since(mark))
        });
        if let Some(session) = &reading.session {
            watch.last_write_mark = Some(session.mark());
        }
        let activity = if !reading.status_available {
            watch.last_activity_at_unix_ms
        } else if wrote {
            now
        } else {
            watch.status_changed_at_unix_ms.min(now)
        };
        watch.activity_failures = if reading.failure.is_some() {
            watch
                .activity_failures
                .saturating_add(1)
                .min(READ_FAILURES_REPORTED)
        } else {
            0
        };
        // Only the target's own movement starts a new episode and a new
        // stretch.
        if activity > watch.last_activity_at_unix_ms {
            watch.last_activity_at_unix_ms = activity;
            watch.first_warning_at_unix_ms = None;
            watch.warning_count = 0;
            watch.operator_notified = false;
            watch.resting_since_unix_ms = None;
        }
        // A rest is not activity: while no warning stands, or its waiting
        // notice does, it carries the quiet clock to its last tick, so quiet
        // counts from the rest's end, and it marks when the stretch began
        // resting; a lapse of the rest restarts neither. A quiet or question
        // warning that stands it leaves standing, never lifted to be raised
        // again.
        if reading.held {
            if watch.warning_count == 0 {
                watch.resting_since_unix_ms = None;
                watch.last_activity_at_unix_ms = watch.last_activity_at_unix_ms.max(now);
            }
        } else if reading.resting() && (watch.warning_count == 0 || waiting(watch)) {
            watch.resting_since_unix_ms.get_or_insert(now);
            watch.last_activity_at_unix_ms = watch.last_activity_at_unix_ms.max(now);
        }
        let (valid, changed) = (watch.valid(), *watch != before);
        let updated_size = if !valid {
            Err("ledger_unavailable".into())
        } else if !changed {
            Ok(size)
        } else if let Some(size) = size {
            resized(
                size,
                encoded_len(&before)?,
                encoded_len(&ledger.watches[index])?,
            )
            .map(Some)
        } else {
            full_size(ledger).map(Some)
        };
        match updated_size {
            Ok(updated_size) => size = updated_size,
            Err(code) => {
                ledger.watches[index] = before;
                result.rejections.push((reading.id.clone(), code));
                continue;
            }
        }
        let watch = &ledger.watches[index];
        if watch.activity_failures >= READ_FAILURES_REPORTED {
            result
                .failures
                .push((watch.id.clone(), watch.activity_failures));
        }
        admitted.push(reading);
    }
    for reading in admitted {
        let Some(index) = ledger
            .watches
            .iter()
            .position(|watch| watch.id == reading.id)
        else {
            continue;
        };
        let watch = &ledger.watches[index];
        // A stretch still resting an hour after its rest began is told once.
        // A lapse stays under the quiet rule: a rest that ended before the
        // hour is told as quiet once the window has passed, and an hour that
        // passes inside a lapse is told on the next tick that rests.
        let rested = watch.warning_count == 0
            && reading.resting()
            && watch
                .resting_since_unix_ms
                .is_some_and(|since| now.saturating_sub(since) >= SECOND_WARNING_MS);
        // Quiet is counted from the episode's activity the loop above kept,
        // never from this reading's own: a reading that brings no movement
        // (a session read that failed, a look whose write mark stayed) moves
        // no clock back.
        let due = !reading.held
            && (rested
                || !reading.resting()
                    && match (watch.warning_count, watch.first_warning_at_unix_ms) {
                        (0, _) => first_warning_due(watch, asks_early(ledger, watch, reading), now),
                        (1, Some(first)) => {
                            now.saturating_sub(second_warning_from(watch, first))
                                >= SECOND_WARNING_MS
                        }
                        _ => false,
                    });
        if !due {
            continue;
        }
        // The warning is the observer's status cell about its target
        // (`runtime::status_cells`), read from these counts; no letter is
        // written (PRD letters-missions-simplify D-16).
        let before = watch.clone();
        let count = watch.warning_count + 1;
        let watch = &mut ledger.watches[index];
        watch.first_warning_at_unix_ms.get_or_insert(now);
        watch.warning_count = count;
        if count == 1 && !rested {
            // A quiet or question warning ends the stretch's rest.
            watch.resting_since_unix_ms = None;
        }
        let resized_now = match size {
            Some(size) => resized(size, encoded_len(&before)?, encoded_len(watch)?),
            None => full_size(ledger),
        };
        match resized_now {
            Ok(updated_size) => {
                size = Some(updated_size);
                result.transitions = true;
            }
            Err(code) => {
                ledger.watches[index] = before;
                result.rejections.push((reading.id.clone(), code));
            }
        }
    }
    Ok(result)
}

/// Whether a pane observer hears after [`QUESTION_WINDOW_MS`] instead of the
/// full window: the target stopped on a question asked only in its own pane.
/// Code-owned observers use their full window, and a question the target
/// sent the observer by letter, still awaiting its answer, already rang the
/// observer's doorbell. A blocked prompt is not the watch's: its parent is
/// told at once (`runtime/blocked_children.rs`).
fn asks_early(ledger: &Ledger, watch: &Watch, reading: &Reading) -> bool {
    if watch.parent.code_owned() || !reading.asking {
        return false;
    }
    !ledger.letters.iter().any(|letter| {
        letter.waiting_answer
            && letter.sender.same_identity(&watch.target)
            && letter.recipient.same_identity(&watch.parent)
    })
}

/// The size of the whole file `ledger` would be, within its limit.
fn full_size(ledger: &Ledger) -> Result<usize, String> {
    ledger.bytes().map(|bytes| bytes.len())
}

fn resized(size: usize, removed: usize, added: usize) -> Result<usize, String> {
    size.checked_sub(removed)
        .and_then(|size| size.checked_add(added))
        .filter(|size| *size <= FILE_LIMIT)
        .ok_or_else(|| "capacity".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::TICK_MS;
    fn actor(id: &str) -> Actor {
        Actor {
            pane_id: id.into(),
            name: id.into(),
            kind: "codex".into(),
            device_id: "local".into(),
            session: Some(format!("session-{id}")),
        }
    }
    /// A look at a session whose write mark is `mark`.
    fn look(modified_at_unix_ms: u64, mark: u64) -> SessionActivity {
        SessionActivity {
            modified_at_unix_ms,
            bytes: mark,
            write_mark: Some(mark),
        }
    }

    fn reading(id: &str, activity: u64) -> Reading {
        Reading {
            id: id.into(),
            status: "idle".into(),
            status_available: true,
            state_change_seq: Some(activity),
            engine: None,
            status_changed_at_unix_ms: activity,
            session: None,
            failure: None,
            gone: false,
            asking: false,
            rests: false,
            held: false,
        }
    }

    #[test]
    fn reassigning_a_watch_preserves_activity_and_rejects_stale_or_wrong_observers() {
        let mut ledger = Ledger::default();
        let parent = actor("parent");
        let next = actor("next");
        let target = actor("target");
        let watch = start(&mut ledger, &parent, &target, 10).unwrap();
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        let before = ledger.watches[0].clone();
        let changed = assign(&mut ledger, &parent, &watch.id, &next, Some(0), None).unwrap();
        assert_eq!(changed.generation, 1);
        assert_eq!(
            changed.last_activity_at_unix_ms,
            before.last_activity_at_unix_ms
        );
        assert_eq!(
            changed.first_warning_at_unix_ms,
            before.first_warning_at_unix_ms
        );
        assert_eq!(changed.warning_count, before.warning_count);
        assert_eq!(
            assign(&mut ledger, &next, &watch.id, &parent, Some(0), None).unwrap_err(),
            "stale_generation"
        );
        assert_eq!(
            assign(&mut ledger, &parent, &watch.id, &parent, Some(1), None).unwrap_err(),
            "watch_unavailable"
        );
        let restored: Ledger = serde_json::from_slice(&ledger.bytes().unwrap()).unwrap();
        assert_eq!(restored.watches[0], changed);
    }

    #[test]
    fn the_current_new_observer_accepts_handover_only_with_approval_and_current_generation() {
        let mut ledger = Ledger::default();
        let parent = actor("parent");
        let next = actor("next");
        let stranger = actor("stranger");
        let watch = start(&mut ledger, &parent, &actor("target"), 10).unwrap();
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        let before = ledger.watches[0].clone();
        for (caller, observer, generation, approval, expected) in [
            (&next, &next, Some(0), None, "watch_unavailable"),
            (
                &next,
                &next,
                None,
                Some("approved"),
                "expected_generation_required",
            ),
            (&next, &next, Some(1), Some("approved"), "stale_generation"),
            (
                &stranger,
                &next,
                Some(0),
                Some("approved"),
                "watch_unavailable",
            ),
            (&next, &next, Some(0), Some(" "), "invalid_approval"),
        ] {
            assert_eq!(
                assign(
                    &mut ledger,
                    caller,
                    &watch.id,
                    observer,
                    generation,
                    approval
                )
                .unwrap_err(),
                expected
            );
            assert_eq!(ledger.watches[0], before);
        }
        let changed = assign(
            &mut ledger,
            &next,
            &watch.id,
            &next,
            Some(0),
            Some("approved"),
        )
        .unwrap();
        let mut expected = before;
        expected.parent = next;
        expected.generation = 1;
        assert_eq!(changed, expected);
        assert_eq!(ledger.watches[0], expected);
        assert!(
            !String::from_utf8(ledger.bytes().unwrap())
                .unwrap()
                .contains("approved")
        );
    }

    #[test]
    fn missing_target_reference_keeps_status_only_watch_without_mailbox_authority() {
        let mut ledger = Ledger::default();
        let parent = actor("parent");
        let mut target = actor("target");
        target.session = None;
        let watch = start(&mut ledger, &parent, &target, 1).unwrap();
        let mut sample = reading(&watch.id, 1);
        sample.failure = Some("session_reference_missing".into());
        let outcome = tick(&mut ledger, &[sample], 1 + INACTIVITY_MS).unwrap();
        assert!(outcome.rejections.is_empty());
        assert_eq!(ledger.watches[0].warning_count, 1);
        assert_eq!(ledger.watches[0].target.session, None);
        assert!(
            ledger.letters.is_empty(),
            "a warning is the parent's status cell, not a letter"
        );
        assert_eq!(
            super::super::mailbox::pull(&ledger, &target).unwrap_err(),
            "native_identity_required"
        );
        let before = ledger.clone();
        assert_eq!(
            start(&mut ledger, &target, &parent, 1).unwrap_err(),
            "native_identity_required"
        );
        assert_eq!(ledger, before);
    }

    /// The first line of each watch's warning standing now, as its
    /// observer's status cell shows it (`runtime::status_cells`).
    fn summaries(ledger: &Ledger) -> Vec<String> {
        ledger
            .watches
            .iter()
            .filter(|watch| watch.warning_count > 0)
            .filter_map(|watch| warning_line(watch).lines().next().map(str::to_owned))
            .collect()
    }

    /// The target as the engine connection `engine` reads it, `status` at
    /// state `seq`, with the observation's clock of that state at `changed`.
    fn read_on(id: &str, engine: &str, status: &str, seq: u64, changed: u64) -> Reading {
        Reading {
            status: status.into(),
            state_change_seq: Some(seq),
            engine: Some(engine.into()),
            ..reading(id, changed)
        }
    }

    /// A device's link coming back at `at`: its new engine restores the
    /// target's pane in steps, sequence 0, then unknown until its holder has
    /// read the screen, then `status` at a sequence of its own, each one new
    /// to the observation, so its clock reads the reconnect.
    fn reconnect(ledger: &mut Ledger, id: &str, link: &str, status: &str, at: u64) {
        for reading in [
            read_on(id, link, status, 0, at),
            read_on(id, link, "unknown", 1, at),
            read_on(id, link, status, 2, at),
        ] {
            tick(ledger, &[reading], at).unwrap();
        }
    }

    /// A target that rested through any number of its device's reconnects is
    /// one quiet episode: its parent gets the first warning at its hour from
    /// the target's last move, the second at its own, and the human notice
    /// stays owed; none of them starts again on a reconnect.
    #[test]
    fn a_resting_target_whose_device_reconnects_warns_its_parent_once_per_quiet() {
        let mut ledger = Ledger::default();
        let id = start(&mut ledger, &actor("parent"), &actor("child"), 10)
            .unwrap()
            .id;
        tick(&mut ledger, &[read_on(&id, "link-1", "done", 57, 10)], 10).unwrap();
        reconnect(&mut ledger, &id, "link-2", "done", 5 * 60_000);
        reconnect(&mut ledger, &id, "link-3", "done", 12 * 60_000);
        let first = 10 + INACTIVITY_MS;
        tick(
            &mut ledger,
            &[read_on(&id, "link-3", "done", 2, 12 * 60_000)],
            first - 1,
        )
        .unwrap();
        assert!(
            summaries(&ledger).is_empty(),
            "no reconnect moved the quiet"
        );
        tick(
            &mut ledger,
            &[read_on(&id, "link-3", "done", 2, 12 * 60_000)],
            first,
        )
        .unwrap();
        assert_eq!(summaries(&ledger).len(), 1);

        reconnect(&mut ledger, &id, "link-4", "done", first + 60_000);
        let watch = &ledger.watches[0];
        assert_eq!(
            (
                watch.warning_count,
                watch.first_warning_at_unix_ms,
                watch.last_activity_at_unix_ms
            ),
            (1, Some(first), 10),
            "the episode and its first warning stand"
        );
        let second = first + SECOND_WARNING_MS;
        tick(
            &mut ledger,
            &[read_on(&id, "link-4", "done", 2, first + 60_000)],
            second,
        )
        .unwrap();
        let watch = &ledger.watches[0];
        assert_eq!(
            (watch.warning_count, watch.last_activity_at_unix_ms),
            (2, 10),
            "two warnings of one episode"
        );
        assert_eq!(
            super::super::human::claim(&mut ledger, second).len(),
            1,
            "the unanswered first warning still owes the operator its notice"
        );
    }

    /// A target that finished while its device was away is seen finished on
    /// the next link: that change is activity once, and the quiet after it
    /// is warned once, at its hour, however often the link comes back.
    #[test]
    fn a_target_seen_finished_after_its_device_reconnects_warns_its_parent_once() {
        let mut ledger = Ledger::default();
        let id = start(&mut ledger, &actor("parent"), &actor("child"), 10)
            .unwrap()
            .id;
        tick(
            &mut ledger,
            &[read_on(&id, "link-1", "working", 57, 10)],
            10,
        )
        .unwrap();
        // Back within the hour: a longer outage is warned while it lasts, by
        // the last state read, a letter of its own.
        let back = 15 * 60_000;
        reconnect(&mut ledger, &id, "link-2", "done", back);
        assert_eq!(ledger.watches[0].last_activity_at_unix_ms, back);
        reconnect(&mut ledger, &id, "link-3", "done", back + 10 * 60_000);
        let hour = back + INACTIVITY_MS;
        let last = read_on(&id, "link-3", "done", 2, back + 10 * 60_000);
        tick(&mut ledger, std::slice::from_ref(&last), hour - 1).unwrap();
        assert!(summaries(&ledger).is_empty());
        tick(&mut ledger, std::slice::from_ref(&last), hour).unwrap();
        reconnect(&mut ledger, &id, "link-4", "done", hour + 60_000);
        tick(&mut ledger, std::slice::from_ref(&last), hour + 2 * 60_000).unwrap();
        assert_eq!(summaries(&ledger).len(), 1);
        assert_eq!(ledger.watches[0].last_activity_at_unix_ms, back);
    }

    /// A sequence compares only with one read on the same engine: the same
    /// status at another sequence is activity on the engine that moved it
    /// (a whole turn between two ticks), and nothing on the next link's
    /// engine, which counts from the start again. A watch loaded from its
    /// file names no engine, and its first reading compares by status.
    #[test]
    fn a_sequence_moves_a_watch_only_on_the_engine_that_counted_it() {
        let mut ledger = Ledger::default();
        let id = start(&mut ledger, &actor("parent"), &actor("child"), 10)
            .unwrap()
            .id;
        tick(&mut ledger, &[read_on(&id, "link-1", "done", 57, 10)], 10).unwrap();
        tick(&mut ledger, &[read_on(&id, "link-1", "done", 60, 50)], 60).unwrap();
        assert_eq!(ledger.watches[0].last_activity_at_unix_ms, 50);
        tick(&mut ledger, &[read_on(&id, "link-2", "done", 3, 70)], 80).unwrap();
        assert_eq!(ledger.watches[0].last_activity_at_unix_ms, 50);

        let mut loaded: Ledger = serde_json::from_slice(&ledger.bytes().unwrap()).unwrap();
        assert_eq!(loaded.watches[0].last_engine, None);
        tick(&mut loaded, &[read_on(&id, "core-2", "done", 4, 90)], 100).unwrap();
        assert_eq!(loaded.watches[0].last_activity_at_unix_ms, 50);
        tick(
            &mut loaded,
            &[read_on(&id, "core-2", "working", 5, 110)],
            120,
        )
        .unwrap();
        assert_eq!(loaded.watches[0].last_activity_at_unix_ms, 110);
    }

    /// docs/delivery.md, Watch activity and completion: a child that
    /// stopped on a question asked only in its pane is told to its parent
    /// one tick later, once per episode, and the second warning keeps its
    /// hour; new activity starts a new episode.
    #[test]
    fn a_target_stopped_on_a_question_warns_its_parent_after_one_tick_once_per_episode() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        let asking = |activity: u64| Reading {
            asking: true,
            ..reading(&watch.id, activity)
        };
        tick(&mut ledger, &[asking(10)], 10 + QUESTION_WINDOW_MS - 1).unwrap();
        assert!(summaries(&ledger).is_empty());
        tick(&mut ledger, &[asking(10)], 10 + QUESTION_WINDOW_MS).unwrap();
        let first = format!("Stopped with a question (watch {}).", watch.id);
        assert_eq!(summaries(&ledger), std::slice::from_ref(&first));
        let second = 10 + QUESTION_WINDOW_MS + SECOND_WARNING_MS;
        tick(&mut ledger, &[asking(10)], second - 1).unwrap();
        assert_eq!(summaries(&ledger), std::slice::from_ref(&first));
        tick(&mut ledger, &[asking(10)], second).unwrap();
        assert_eq!(
            summaries(&ledger),
            [format!("No activity for 61 minutes (watch {}).", watch.id)],
            "the second warning updates the one cell"
        );
        let active = second + 1;
        tick(&mut ledger, &[asking(active)], active + QUESTION_WINDOW_MS).unwrap();
        assert_eq!(summaries(&ledger), [first], "a new episode asks again");
    }

    #[test]
    fn a_stopped_target_with_no_question_waits_the_full_twenty_minutes() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + QUESTION_WINDOW_MS,
        )
        .unwrap();
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + INACTIVITY_MS - 1,
        )
        .unwrap();
        assert!(summaries(&ledger).is_empty());
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        assert_eq!(
            summaries(&ledger),
            [format!("No activity for 20 minutes (watch {}).", watch.id)]
        );
    }

    /// with-hide/hide#3144: a reading whose activity is behind the
    /// episode's moves no clock back. Its two forms at the tick: a session
    /// look whose time is behind the episode with nothing new written (a
    /// device's clock behind this machine's), and a session read that failed
    /// (a device helper busy or down, a capacity refusal), which leaves only
    /// the older status time. Neither is a question or a quiet: a backward
    /// reading that comes and goes tells the parent nothing however often,
    /// and one that stays is told once, as quiet, when the full window has
    /// passed since the episode's last activity.
    #[test]
    fn a_reading_whose_activity_goes_backwards_is_neither_a_question_nor_quiet() {
        let backwards = [
            ("session time behind", true, None),
            ("session read failed", false, Some("helper_busy")),
        ];
        for (source, looked, failure) in backwards {
            // A look that reaches where the last one did, its time behind.
            let back = |reading: Reading, bytes: u64| Reading {
                session: looked.then_some(look(30 * 60_000, bytes)),
                failure: failure.map(str::to_owned),
                ..reading
            };
            let mut ledger = Ledger::default();
            let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
            // The child writes to its session on every tick but the lapsed ones.
            let active = |now: u64| Reading {
                session: Some(look(now, now)),
                ..reading(&watch.id, 10)
            };
            let mut now = 60 * 60_000;
            for _ in 0..6 {
                for _ in 0..12 {
                    now += TICK_MS;
                    tick(&mut ledger, &[active(now)], now).unwrap();
                }
                now += TICK_MS;
                tick(
                    &mut ledger,
                    &[back(reading(&watch.id, 10), now - TICK_MS)],
                    now,
                )
                .unwrap();
                assert!(
                    summaries(&ledger).is_empty(),
                    "{source} at {now} is told: {:?}",
                    summaries(&ledger)
                );
            }
            let last = now - TICK_MS;
            assert_eq!(ledger.watches[0].last_activity_at_unix_ms, last, "{source}");
            let stays = back(reading(&watch.id, 10), last);
            tick(
                &mut ledger,
                std::slice::from_ref(&stays),
                last + INACTIVITY_MS - 1,
            )
            .unwrap();
            assert!(summaries(&ledger).is_empty(), "{source}");
            tick(
                &mut ledger,
                std::slice::from_ref(&stays),
                last + INACTIVITY_MS,
            )
            .unwrap();
            assert_eq!(
                summaries(&ledger),
                [format!("No activity for 20 minutes (watch {}).", watch.id)],
                "{source}"
            );
        }
    }

    /// with-hide/hide#3144: a rest is not activity. A worker resting on work
    /// in progress whose rest lapses for a tick (a GitHub read that does not
    /// hold its pull request) and comes back, again and again, tells its
    /// parent nothing, and once its rest ends it is told as quiet when the
    /// full window has passed since the rest's last tick. One that asks never
    /// rests ([`Reading::resting`]), so its question is told once,
    /// one tick after it stopped, and stands through every lapse: never
    /// lifted and raised again.
    #[test]
    fn a_rest_that_lapses_tells_nothing_and_a_question_beside_it_is_told_once() {
        for asking in [false, true] {
            let mut ledger = Ledger::default();
            let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
            // The child stopped at 10; its work waits on every tick but the
            // lapsed ones.
            let read = |rests: bool| Reading {
                asking,
                rests,
                held: false,
                ..reading(&watch.id, 10)
            };
            let mut now = 10;
            let mut first = None;
            for _ in 0..4 {
                for _ in 0..12 {
                    now += TICK_MS;
                    tick(&mut ledger, &[read(true)], now).unwrap();
                    first = first.or(ledger.watches[0].first_warning_at_unix_ms);
                }
                now += TICK_MS;
                tick(&mut ledger, &[read(false)], now).unwrap();
                if asking {
                    assert_eq!(
                        summaries(&ledger),
                        [format!("Stopped with a question (watch {}).", watch.id)],
                        "at {now}"
                    );
                    assert_eq!(ledger.watches[0].first_warning_at_unix_ms, first);
                    assert_eq!(
                        first,
                        Some(10 + QUESTION_WINDOW_MS),
                        "told one tick after it stopped"
                    );
                } else {
                    assert!(summaries(&ledger).is_empty(), "a lapse at {now} is told");
                }
            }
            if asking {
                continue;
            }
            // A lapse of the full window is told once, as quiet, ending the
            // stretch's rest, and stands when the rest comes back.
            let rested = now - TICK_MS;
            tick(&mut ledger, &[read(false)], rested + INACTIVITY_MS - 1).unwrap();
            assert!(summaries(&ledger).is_empty());
            now = rested + INACTIVITY_MS;
            tick(&mut ledger, &[read(false)], now).unwrap();
            let quiet = [format!("No activity for 20 minutes (watch {}).", watch.id)];
            assert_eq!(summaries(&ledger), quiet);
            let warned = ledger.watches[0].first_warning_at_unix_ms;
            for _ in 0..12 {
                now += TICK_MS;
                tick(&mut ledger, &[read(true)], now).unwrap();
                assert_eq!(summaries(&ledger), quiet, "at {now}");
                assert_eq!(ledger.watches[0].first_warning_at_unix_ms, warned);
            }
        }
    }

    /// A rest that begins after a warning was made leaves it standing: the
    /// same cell, never lifted to be raised again, no second warning while
    /// the target rests, and the operator's notice it already owed kept.
    #[test]
    fn a_rest_after_a_warning_leaves_the_warning_standing() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        // The observer did not look within the hour, so the operator was told.
        ledger.watches[0].operator_notified = true;
        let warned = ledger.watches[0].clone();
        assert_eq!(warned.warning_count, 1);
        let resting = Reading {
            rests: true,
            held: false,
            ..reading(&watch.id, 10)
        };
        let mut now = 10 + INACTIVITY_MS;
        while now < 10 + INACTIVITY_MS + 2 * SECOND_WARNING_MS {
            now += TICK_MS;
            tick(&mut ledger, std::slice::from_ref(&resting), now).unwrap();
            assert_eq!(
                (
                    ledger.watches[0].warning_count,
                    ledger.watches[0].first_warning_at_unix_ms,
                    ledger.watches[0].last_activity_at_unix_ms,
                    ledger.watches[0].operator_notified
                ),
                (1, warned.first_warning_at_unix_ms, 10, true),
                "at {now}"
            );
        }
    }

    /// The operator's rule for a rest (with-hide/hide#3144): a target resting
    /// on work in progress an hour from when its rest began is told once,
    /// `Still waiting for 60 minutes`, and nothing more while it rests. A wait
    /// that flaps every ten minutes for two hours restarts neither the hour
    /// nor the notice, no second warning climbs from it, and the operator is
    /// never told while it stands.
    #[test]
    fn a_rest_is_told_once_at_the_hour_however_its_wait_flaps() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        let waiting = [format!(
            "Still waiting for 60 minutes (watch {}).",
            watch.id
        )];
        let began = 10 + TICK_MS;
        let mut now = 10;
        // Ten minutes resting, ten lapsed, for two hours; then two hours of a
        // rest that holds.
        while now < 10 + 4 * SECOND_WARNING_MS {
            now += TICK_MS;
            let minute = (now - 10) / TICK_MS;
            let rests = minute > 120 || ((minute - 1) / 10).is_multiple_of(2);
            let reading = Reading {
                rests,
                held: false,
                ..reading(&watch.id, 10)
            };
            tick(&mut ledger, &[reading], now).unwrap();
            if now - began < SECOND_WARNING_MS {
                assert!(summaries(&ledger).is_empty(), "minute {minute}");
            } else {
                assert_eq!(summaries(&ledger), waiting, "minute {minute}");
                assert_eq!(
                    ledger.watches[0].first_warning_at_unix_ms,
                    Some(began + SECOND_WARNING_MS),
                    "told once, at the hour"
                );
            }
            assert!(
                crate::delivery::human::claim(&mut ledger, now).is_empty(),
                "the operator is told at minute {minute}"
            );
        }
    }

    /// Mission-119 file-time: a resting target whose session file's time
    /// moves with nothing new at its end (Claude Code 2.1.332 moved a resting
    /// session's time an hour in, its size and last record unchanged) has not
    /// moved: its rest's hour stands and is told once. A record at the end
    /// does end the rest, and so does one whose file time is behind the
    /// episode (a device's clock behind this machine's): no file time is
    /// compared.
    #[test]
    fn a_session_time_that_moves_with_no_new_record_keeps_the_rest_and_a_record_ends_it() {
        // (bytes the session reaches from minute 59, its time from then)
        let behind = 5;
        for (bytes, modified) in [
            (772_159, 10 + 59 * TICK_MS - 1),
            (774_224, 10 + 59 * TICK_MS - 1),
            (774_224, behind),
        ] {
            let mut ledger = Ledger::default();
            let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
            let mut told = Vec::new();
            for minute in 1..=90 {
                let now = 10 + minute * TICK_MS;
                let session = if minute < 59 {
                    look(10, 772_159)
                } else {
                    look(modified, bytes)
                };
                let reading = Reading {
                    rests: true,
                    held: false,
                    session: Some(session),
                    ..reading(&watch.id, 10)
                };
                tick(&mut ledger, &[reading], now).unwrap();
                if told.is_empty() && ledger.watches[0].warning_count == 1 {
                    told.push((minute, summaries(&ledger)));
                }
            }
            if bytes == 772_159 {
                assert_eq!(
                    told,
                    [(
                        61,
                        vec![format!(
                            "Still waiting for 60 minutes (watch {}).",
                            watch.id
                        )]
                    )],
                    "a time that moves with nothing written is not movement"
                );
            } else {
                assert!(told.is_empty(), "{modified}: {told:?}");
                assert_eq!(
                    ledger.watches[0].resting_since_unix_ms,
                    Some(10 + 59 * TICK_MS),
                    "{modified}: the new record starts a new stretch"
                );
            }
        }
    }

    /// Across a core restart: what the target wrote while the core was down
    /// is its movement, dated at the first tick after the start, so a notice
    /// can come later, never earlier or falsely; and a watch an older core
    /// saved, which holds no write mark, takes its first look as where the
    /// session stands, so its rest's hour still comes once.
    #[test]
    fn across_a_restart_a_write_counts_at_the_first_tick_and_an_older_watch_starts_from_its_first_look()
     {
        let resting = |id: &str, mark: u64| Reading {
            rests: true,
            held: false,
            session: Some(look(10, mark)),
            ..reading(id, 10)
        };
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        for minute in 1..=30 {
            tick(
                &mut ledger,
                &[resting(&watch.id, 100)],
                10 + minute * TICK_MS,
            )
            .unwrap();
        }
        let saved = ledger.bytes().unwrap();

        // Down for twenty minutes, while the target wrote once.
        let mut restarted: Ledger = serde_json::from_slice(&saved).unwrap();
        let back = 10 + 50 * TICK_MS;
        tick(&mut restarted, &[resting(&watch.id, 200)], back).unwrap();
        assert_eq!(restarted.watches[0].last_activity_at_unix_ms, back);
        assert_eq!(restarted.watches[0].resting_since_unix_ms, Some(back));

        // The same file as an older core wrote it, with no write mark.
        let mut value: serde_json::Value = serde_json::from_slice(&saved).unwrap();
        for watch in value["watches"].as_array_mut().unwrap() {
            watch
                .as_object_mut()
                .unwrap()
                .remove("last_write_mark")
                .unwrap();
        }
        let mut older: Ledger = serde_json::from_value(value).unwrap();
        let mut told = Vec::new();
        for minute in 50..=70 {
            tick(
                &mut older,
                &[resting(&watch.id, 200)],
                10 + minute * TICK_MS,
            )
            .unwrap();
            if told.is_empty() && older.watches[0].warning_count == 1 {
                told.push((minute, summaries(&older)));
            }
        }
        assert_eq!(older.watches[0].last_write_mark, Some(200));
        assert_eq!(
            told,
            [(
                61,
                vec![format!(
                    "Still waiting for 60 minutes (watch {}).",
                    watch.id
                )]
            )],
            "the first look after the load is not movement"
        );
    }

    /// The notice is made only on a tick that rests. A rest that ends before
    /// its hour and does not come back (the wait ended and nothing woke the
    /// target) waits on nothing, so it tells nothing at the hour and is told
    /// as quiet once the window has passed since its last tick; an hour that
    /// passes inside a lapse is told on the next tick that rests, once.
    #[test]
    fn a_rest_that_ends_before_its_hour_is_quiet_and_an_hour_inside_a_lapse_waits_for_a_rest() {
        // (last minute resting before the lapse, first resting minute after
        // it, or none, and the line expected at minute 70)
        for (rests_until, rests_again) in [(50, None), (55, Some(66))] {
            let mut ledger = Ledger::default();
            let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
            let mut told = Vec::new();
            for minute in 1..=90 {
                let now = 10 + minute * TICK_MS;
                let rests = minute <= rests_until || rests_again.is_some_and(|m| minute >= m);
                let reading = Reading {
                    rests,
                    held: false,
                    ..reading(&watch.id, 10)
                };
                tick(&mut ledger, &[reading], now).unwrap();
                if told.is_empty() && ledger.watches[0].warning_count == 1 {
                    told.push((minute, summaries(&ledger)));
                }
            }
            let expected = match rests_again {
                None => (
                    rests_until + 20,
                    format!("No activity for 20 minutes (watch {}).", watch.id),
                ),
                Some(again) => (
                    again,
                    format!("Still waiting for 65 minutes (watch {}).", watch.id),
                ),
            };
            assert_eq!(
                told,
                [(expected.0, vec![expected.1])],
                "rest until {rests_until}, again {rests_again:?}"
            );
            assert_eq!(ledger.watches[0].warning_count, 1, "told once");
        }
    }

    /// While the operator holds the target's mission stopped its quiet and
    /// its rest count nothing, and both count again from when it goes on.
    #[test]
    fn a_target_of_a_stopped_mission_is_told_only_for_the_quiet_after_it_goes_on() {
        for rests in [false, true] {
            let mut ledger = Ledger::default();
            let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
            let read = |held: bool| Reading {
                rests,
                held,
                ..reading(&watch.id, 10)
            };
            let mut now = 10;
            while now < 10 + 3 * SECOND_WARNING_MS {
                now += TICK_MS;
                tick(&mut ledger, &[read(true)], now).unwrap();
                assert_eq!(ledger.watches[0].warning_count, 0, "rests {rests} at {now}");
            }
            let went_on = now;
            let window = if rests {
                SECOND_WARNING_MS
            } else {
                INACTIVITY_MS
            };
            while ledger.watches[0].warning_count == 0 {
                now += TICK_MS;
                tick(&mut ledger, &[read(false)], now).unwrap();
                assert!(now <= went_on + window + 2 * TICK_MS, "rests {rests}");
            }
            assert!(now >= went_on + window, "rests {rests}");
        }
    }

    /// With the waiting notice standing and the target still not moving once
    /// its rest ends, the ladder goes on from it: the second warning comes an
    /// hour after the rest's last tick, as the quiet it now is, and an
    /// observer that never looked has the operator told. The target's own
    /// movement lifts the notice and starts a new stretch, whose hour counts
    /// from its own rest.
    #[test]
    fn a_waiting_notice_stands_until_the_target_moves_and_the_ladder_goes_on_from_it() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        let read = |rests: bool, activity: u64| Reading {
            rests,
            held: false,
            ..reading(&watch.id, activity)
        };
        let mut now = 10;
        while now < 10 + 90 * TICK_MS {
            now += TICK_MS;
            tick(&mut ledger, &[read(true, 10)], now).unwrap();
        }
        assert!(waiting(&ledger.watches[0]));
        let rest_ended = now;
        while now < rest_ended + SECOND_WARNING_MS - TICK_MS {
            now += TICK_MS;
            tick(&mut ledger, &[read(false, 10)], now).unwrap();
            assert_eq!(ledger.watches[0].warning_count, 1, "at {now}");
            assert!(crate::delivery::human::claim(&mut ledger, now).is_empty());
        }
        now += TICK_MS;
        tick(&mut ledger, &[read(false, 10)], now).unwrap();
        assert_eq!(
            summaries(&ledger),
            [format!("No activity for 60 minutes (watch {}).", watch.id)]
        );
        assert_eq!(crate::delivery::human::claim(&mut ledger, now).len(), 1);
        // The target moves: the episode and the stretch start again, and the
        // new rest is told an hour after it began.
        let moved = now + TICK_MS;
        tick(&mut ledger, &[read(true, moved)], moved).unwrap();
        assert_eq!(
            (
                ledger.watches[0].warning_count,
                ledger.watches[0].resting_since_unix_ms,
                ledger.watches[0].operator_notified
            ),
            (0, Some(moved), false)
        );
        now = moved;
        while now < moved + SECOND_WARNING_MS {
            now += TICK_MS;
            tick(&mut ledger, &[read(true, moved)], now).unwrap();
        }
        assert_eq!(
            summaries(&ledger),
            [format!(
                "Still waiting for 60 minutes (watch {}).",
                watch.id
            )]
        );
        assert_eq!(
            ledger.watches[0].first_warning_at_unix_ms,
            Some(moved + SECOND_WARNING_MS)
        );
    }

    /// The rest's beginning is the one stored addition, and an older file
    /// reads it as none: it is left out of the file while none.
    #[test]
    fn a_watch_with_no_rest_writes_and_reads_none() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        let written = serde_json::to_value(&watch).unwrap();
        assert!(written.get("resting_since_unix_ms").is_none());
        let read: Watch = serde_json::from_value(written).unwrap();
        assert_eq!(read.resting_since_unix_ms, None);
    }

    /// A warning's line comes from the stored warning alone, never from the
    /// time a caller reads it: the status cell, the human notice and the
    /// delivery worker read it at different ticks
    /// (`status_cells::watch_cells`, `worker`), and every tick after a warning
    /// reads the same line, the question, the quiet, the waiting notice (whose
    /// rest goes on carrying the quiet clock) and the second warning.
    #[test]
    fn a_warnings_sentence_does_not_depend_on_when_it_is_read() {
        let mut ledger = Ledger::default();
        let asked = start(&mut ledger, &actor("parent"), &actor("asker"), 10).unwrap();
        let quiet = start(&mut ledger, &actor("parent"), &actor("quiet"), 10).unwrap();
        let rests = start(&mut ledger, &actor("parent"), &actor("rests"), 10).unwrap();
        let readings = [
            Reading {
                asking: true,
                ..reading(&asked.id, 10)
            },
            reading(&quiet.id, 10),
            Reading {
                rests: true,
                held: false,
                ..reading(&rests.id, 10)
            },
        ];
        // Each watch's line for its warning count, from the stored warning.
        let expected = |count: &[u8]| {
            [
                if count[0] == 1 {
                    format!("Stopped with a question (watch {}).", asked.id)
                } else {
                    format!("No activity for 61 minutes (watch {}).", asked.id)
                },
                if count[1] == 1 {
                    format!("No activity for 20 minutes (watch {}).", quiet.id)
                } else {
                    format!("No activity for 80 minutes (watch {}).", quiet.id)
                },
                format!("Still waiting for 60 minutes (watch {}).", rests.id),
            ]
        };
        let mut now = 10;
        while now < 10 + 3 * SECOND_WARNING_MS {
            now += TICK_MS;
            tick(&mut ledger, &readings, now).unwrap();
            if now < 10 + TICK_MS + SECOND_WARNING_MS {
                continue;
            }
            let count: Vec<u8> = ledger.watches.iter().map(|w| w.warning_count).collect();
            assert_eq!(summaries(&ledger), expected(&count), "at {now}");
        }
        assert_eq!(
            ledger
                .watches
                .iter()
                .map(|w| w.warning_count)
                .collect::<Vec<_>>(),
            [2, 2, 1]
        );
    }

    /// A target asking a question that the watch first sees only after the
    /// full window (a tick that ran late, a core that was not running) is
    /// told as the quiet it also is, with its minutes: the question sentence
    /// is for the early warning, the one the full window had not yet made
    /// due, and a late one says more by saying for how long nothing moved.
    #[test]
    fn a_question_first_noticed_after_the_full_window_reads_as_quiet() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("child"), 10).unwrap();
        let asking = Reading {
            asking: true,
            ..reading(&watch.id, 10)
        };
        tick(&mut ledger, &[asking], 10 + INACTIVITY_MS + 5 * 60_000).unwrap();
        assert_eq!(
            summaries(&ledger),
            [format!("No activity for 25 minutes (watch {}).", watch.id)]
        );
    }

    /// A question sent by letter already rang the parent's doorbell.
    #[test]
    fn a_question_sent_by_letter_waits_its_full_window() {
        let mut ledger = Ledger::default();
        let (parent, child) = (actor("parent"), actor("child"));
        let watch = start(&mut ledger, &parent, &child, 10).unwrap();
        let asked = super::super::mailbox::send(
            &mut ledger,
            &child,
            &parent,
            "which-branch",
            "Which branch?",
            "request",
            None,
            10,
        )
        .unwrap();
        let asking = Reading {
            asking: true,
            ..reading(&watch.id, 10)
        };
        tick(
            &mut ledger,
            std::slice::from_ref(&asking),
            10 + QUESTION_WINDOW_MS,
        )
        .unwrap();
        assert!(summaries(&ledger).is_empty());
        super::super::mailbox::apply(
            &mut ledger,
            &child,
            None,
            &super::super::Command::Cancel { id: asked.id },
            20,
        )
        .unwrap();
        tick(&mut ledger, &[asking], 10 + QUESTION_WINDOW_MS).unwrap();
        assert_eq!(
            summaries(&ledger).len(),
            1,
            "a cancelled letter asks nothing"
        );
    }

    #[test]
    fn two_warnings_keep_the_first_deadline_across_restart_and_reset_on_activity() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("target"), 10).unwrap();
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + INACTIVITY_MS - 1,
        )
        .unwrap();
        assert_eq!(ledger.watches[0].warning_count, 0);
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        assert_eq!(ledger.watches[0].warning_count, 1);
        let mut ledger: Ledger = serde_json::from_slice(&ledger.bytes().unwrap()).unwrap();
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + INACTIVITY_MS + SECOND_WARNING_MS - 1,
        )
        .unwrap();
        assert_eq!(ledger.watches[0].warning_count, 1);
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + INACTIVITY_MS + SECOND_WARNING_MS,
        )
        .unwrap();
        tick(
            &mut ledger,
            &[reading(&watch.id, 10)],
            10 + INACTIVITY_MS + SECOND_WARNING_MS * 2,
        )
        .unwrap();
        assert_eq!(ledger.watches[0].warning_count, 2, "two warnings at most");
        let active = 10 + INACTIVITY_MS + SECOND_WARNING_MS * 2 + 1;
        tick(&mut ledger, &[reading(&watch.id, active)], active).unwrap();
        assert_eq!(ledger.watches[0].warning_count, 0);
        assert_eq!(ledger.watches[0].first_warning_at_unix_ms, None);
        tick(
            &mut ledger,
            &[reading(&watch.id, active)],
            active + INACTIVITY_MS,
        )
        .unwrap();
        assert_eq!(ledger.watches[0].warning_count, 1);
        assert!(ledger.letters.is_empty(), "no warning is a letter");
    }

    #[test]
    fn bootstrap_of_unchanged_status_keeps_the_durable_activity_clock() {
        let mut ledger = Ledger::default();
        let watch = start(&mut ledger, &actor("parent"), &actor("target"), 10).unwrap();
        tick(&mut ledger, &[reading(&watch.id, 10)], 10 + INACTIVITY_MS).unwrap();
        let mut restored: Ledger = serde_json::from_slice(&ledger.bytes().unwrap()).unwrap();
        let mut bootstrap = reading(&watch.id, 10);
        bootstrap.status_changed_at_unix_ms = 10 + INACTIVITY_MS + SECOND_WARNING_MS;
        tick(
            &mut restored,
            &[bootstrap],
            10 + INACTIVITY_MS + SECOND_WARNING_MS,
        )
        .unwrap();
        assert_eq!(restored.watches[0].warning_count, 2);
        assert_eq!(
            restored.watches[0].first_warning_at_unix_ms,
            Some(10 + INACTIVITY_MS)
        );
    }

    #[test]
    fn reply_does_not_stop_watch_and_failed_reads_do_not_suppress_it() {
        let mut ledger = Ledger::default();
        let parent = actor("parent");
        let target = actor("target");
        let watch = start(&mut ledger, &parent, &target, 1).unwrap();
        let request = super::super::mailbox::send(
            &mut ledger,
            &parent,
            &target,
            "request",
            "work",
            "request",
            None,
            1,
        )
        .unwrap();
        super::super::mailbox::apply(
            &mut ledger,
            &target,
            None,
            &super::super::Command::Reply {
                id: request.id,
                intent: "reply".into(),
                body: "done".into(),
                now: false,
            },
            2,
        )
        .unwrap();
        assert_eq!(ledger.watches.len(), 1);
        let mut reading = reading(&watch.id, 1);
        reading.failure = Some("session_activity_unavailable".into());
        tick(&mut ledger, &[reading], 1 + INACTIVITY_MS).unwrap();
        assert_eq!(
            ledger.watches[0].warning_count, 1,
            "a failed read does not hold the warning back"
        );
        let mut reading = Reading {
            id: watch.id.clone(),
            status: "unknown".into(),
            status_available: true,
            state_change_seq: None,
            engine: None,
            status_changed_at_unix_ms: 1,
            session: None,
            failure: None,
            gone: false,
            asking: false,
            rests: false,
            held: false,
        };
        reading.gone = true;
        tick(&mut ledger, &[reading], 2 + INACTIVITY_MS).unwrap();
        assert!(ledger.watches.is_empty());
    }

    fn closed_letter(
        ledger: &mut Ledger,
        body: String,
        open: bool,
        now: u64,
    ) -> super::super::ledger::Letter {
        let sequence = ledger.next_id;
        ledger.next_id += 1;
        super::super::ledger::Letter {
            id: format!("letter-{sequence}"),
            intent: format!("fill-{sequence}"),
            sender: actor("filler"),
            recipient: actor("filler"),
            kind: "request".into(),
            body,
            written: None,
            state: if open {
                super::super::ledger::State::Delivered
            } else {
                super::super::ledger::State::Acknowledged
            },
            hook_confirmed: Some(true),
            waiting_answer: open,
            reply_to: None,
            answers: None,
            created_at_unix_ms: now,
            finished_at_unix_ms: (!open).then_some(now),
            bell_errors: 0,
            bell_sent: false,
            bell_attempts: Some(0),
            human_notified: false,
            watch_warning: None,
            answer_wait_ended: None,
            bell_line: None,
            bell_turn: None,
            handed: false,
            handed_at_unix_ms: None,
            from: None,
            sent_to: None,
            to: None,
            immediate: false,
            forced: false,
            tool_handovers: 0,
            bell_typed_at_unix_ms: None,
            bell_route: Default::default(),
            input_noticed: 0,
            input_noticed_at_unix_ms: 0,
            bell_failure: None,
            bell_ended: Some(0),
            core_id: None,
            return_acknowledged_at_unix_ms: None,
        }
    }

    fn fill_file_cap(ledger: &mut Ledger, now: u64) {
        let limit = 16 * 1024 * 1024 - 1;
        let mut size = ledger.bytes().unwrap().len();
        while size < limit {
            let sequence = ledger.next_id;
            let mut letter = closed_letter(ledger, "x".into(), false, now);
            let overhead = encoded_len(&letter).unwrap()
                + usize::from(!ledger.letters.is_empty())
                + ledger.next_id.to_string().len()
                - sequence.to_string().len();
            let mut room = limit - size;
            if room < overhead {
                let removed = overhead - room;
                let last = ledger.letters.last_mut().unwrap();
                last.body.truncate(last.body.len() - removed);
                size -= removed;
                room += removed;
            }
            letter.body = "x".repeat(1 + (room - overhead).min(16 * 1024 - 1));
            size += overhead + letter.body.len() - 1;
            ledger.letters.push(letter);
        }
        assert_eq!(ledger.bytes().unwrap().len(), limit);
    }

    #[test]
    fn warning_capacity_preserves_other_target_exit_and_activity_reset() {
        for cap in ["open", "file"] {
            for reverse in [false, true] {
                let mut ledger = Ledger::default();
                let parent = actor("parent");
                let gone = start(&mut ledger, &parent, &actor("gone"), 1).unwrap();
                let reset = start(&mut ledger, &parent, &actor("resumed"), 1).unwrap();
                let due = start(&mut ledger, &parent, &actor("inactive"), 1).unwrap();
                for watch in &mut ledger.watches {
                    watch.last_status = "idle".into();
                    watch.last_state_change_seq = Some(1);
                    watch.last_write_mark = Some(1);
                }
                ledger.watches[1].warning_count = 1;
                ledger.watches[1].first_warning_at_unix_ms = Some(10);
                let now = 1 + INACTIVITY_MS;
                match cap {
                    "open" => {
                        for _ in 0..1024 {
                            let letter = closed_letter(&mut ledger, "retained".into(), true, now);
                            ledger.letters.push(letter);
                        }
                    }
                    "file" => fill_file_cap(&mut ledger, now),
                    _ => unreachable!(),
                }
                let original_letters = ledger.letters.clone();
                let original_sequence = ledger.next_id;
                let mut exit = reading(&gone.id, 1);
                exit.gone = true;
                let mut resumed = reading(&reset.id, 1);
                resumed.session = Some(look(now, 2));
                let mut readings = vec![exit, resumed, reading(&due.id, 1)];
                if reverse {
                    readings.reverse();
                }
                let outcome = tick(&mut ledger, &readings, now).unwrap();
                assert!(outcome.transitions);
                // A warning writes no letter, so neither cap refuses it.
                assert!(outcome.rejections.is_empty(), "{cap}");
                assert!(!ledger.watches.iter().any(|watch| watch.id == gone.id));
                let reset = ledger
                    .watches
                    .iter()
                    .find(|watch| watch.id == reset.id)
                    .unwrap();
                assert_eq!(reset.warning_count, 0);
                assert_eq!(reset.first_warning_at_unix_ms, None);
                assert_eq!(reset.last_activity_at_unix_ms, now);
                let due = ledger
                    .watches
                    .iter()
                    .find(|watch| watch.id == due.id)
                    .unwrap();
                assert_eq!(due.warning_count, 1, "{cap}");
                assert!(due.first_warning_at_unix_ms.is_some(), "{cap}");
                assert_eq!(ledger.letters, original_letters);
                assert_eq!(ledger.next_id, original_sequence);
                ledger.bytes().unwrap();
            }
        }
    }

    /// A watch due for its first warning on a ledger already at the total
    /// cap, with the target's own reading.
    fn due_watch_at_the_total_cap(now: u64) -> (Ledger, Reading) {
        let mut ledger = Ledger::default();
        let due = start(&mut ledger, &actor("parent"), &actor("inactive"), 1).unwrap();
        ledger.watches[0].last_status = "idle".into();
        ledger.watches[0].last_state_change_seq = Some(1);
        for _ in 0..super::super::LETTER_LIMIT {
            let letter = closed_letter(&mut ledger, "x".into(), false, now);
            ledger.letters.push(letter);
        }
        (ledger, reading(&due.id, 1))
    }

    #[test]
    fn a_warning_at_the_total_letter_cap_writes_no_letter_and_drops_none() {
        let now = 1 + INACTIVITY_MS;
        let (mut ledger, due) = due_watch_at_the_total_cap(now);
        let letters = ledger.letters.clone();
        let outcome = tick(&mut ledger, &[due], now).unwrap();
        assert!(outcome.rejections.is_empty());
        assert_eq!(ledger.letters, letters);
        assert_eq!(ledger.watches[0].warning_count, 1);
        ledger.bytes().unwrap();
    }

    #[test]
    fn a_warning_the_file_cap_refuses_at_the_total_cap_puts_the_dropped_letter_back() {
        let now = 1 + INACTIVITY_MS;
        let (mut ledger, due) = due_watch_at_the_total_cap(now);
        let limit = 16 * 1024 * 1024 - 1;
        let mut room = limit - ledger.bytes().unwrap().len();
        for letter in ledger.letters.iter_mut().skip(1) {
            let add = room.min(16 * 1024 - letter.body.len());
            letter.body.push_str(&"x".repeat(add));
            room -= add;
        }
        assert_eq!(room, 0);
        assert_eq!(ledger.bytes().unwrap().len(), limit);
        let original_letters = ledger.letters.clone();
        let original_sequence = ledger.next_id;
        let outcome = tick(&mut ledger, std::slice::from_ref(&due), now).unwrap();
        assert!(
            outcome
                .rejections
                .contains(&(due.id.clone(), "capacity".into()))
        );
        assert_eq!(ledger.letters, original_letters);
        assert_eq!(ledger.next_id, original_sequence);
    }

    #[test]
    fn file_only_activity_reset_and_failed_read_start_a_distinct_durable_warning_episode() {
        let mut ledger = Ledger::default();
        let parent = actor("parent");
        let watch = start(&mut ledger, &parent, &actor("target"), 1).unwrap();
        ledger.watches[0].last_write_mark = Some(1);
        let first = 1 + INACTIVITY_MS;
        tick(&mut ledger, &[reading(&watch.id, 1)], first).unwrap();
        assert_eq!(ledger.watches[0].first_warning_at_unix_ms, Some(first));
        ledger.watches[0].operator_notified = true;
        let accepted_activity = first + 1;
        let mut resumed = reading(&watch.id, 1);
        resumed.session = Some(look(1, 2));
        tick(&mut ledger, &[resumed], accepted_activity).unwrap();
        assert_eq!(ledger.watches[0].warning_count, 0);
        assert!(
            !ledger.watches[0].operator_notified,
            "a new episode owes again"
        );
        let mut failed = reading(&watch.id, 1);
        failed.failure = Some("session_activity_unavailable".into());
        let new_first = accepted_activity + INACTIVITY_MS;
        tick(&mut ledger, &[failed.clone()], new_first).unwrap();
        assert_eq!(ledger.watches[0].first_warning_at_unix_ms, Some(new_first));
        let mut restored: Ledger = serde_json::from_slice(&ledger.bytes().unwrap()).unwrap();
        tick(
            &mut restored,
            &[failed.clone()],
            new_first + SECOND_WARNING_MS - 1,
        )
        .unwrap();
        assert_eq!(restored.watches[0].warning_count, 1);
        tick(
            &mut restored,
            &[failed.clone()],
            new_first + SECOND_WARNING_MS,
        )
        .unwrap();
        tick(&mut restored, &[failed], new_first + SECOND_WARNING_MS * 2).unwrap();
        assert_eq!(
            restored.watches[0].first_warning_at_unix_ms,
            Some(new_first)
        );
        assert_eq!(restored.watches[0].warning_count, 2);
        assert!(restored.letters.is_empty());
    }
}
