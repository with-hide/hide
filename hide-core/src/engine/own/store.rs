//! The own engine's saved session (PRD engine-bundle-3-core-owns D-6): one
//! file, `hide_kit::layout::engine_session` (`<state>/engine/session.json`),
//! holding the workspaces, tabs, pane trees and panes (folder, name, Hide's
//! tokens, the agent and its session) and the id counters. It is the first
//! form of a user's session Hide saves itself and outlives bundle 4, so it
//! carries a format number from its first write: this build reads format
//! [`FORMAT`] and refuses any other, and a field added later comes with the
//! next number. What a pane was started with (its command and environment)
//! is not saved, since an environment can carry what is not the session's.
//!
//! One saving thread writes it ([`Saver`]): a change marks the session
//! changed and wakes it, it waits [`SETTLE`] for the changes of the same
//! operation to land, reads the session once under the topology lock and
//! replaces the file whole, durably, outside it; so an operation writes it
//! at most once, and the last change is written as the engine ends or the
//! core stops ([`SaveSignal::flush`]). A change that names an agent's session
//! is written at once instead, and the thread tells the engine's watcher of
//! it only after that write ([`SaveSignal::changed_now`]), no caller waiting
//! for the disk: a daemon can end without stopping its core (Windows' `hide
//! stop` ends it at once, as a crash does), and an agent whose session the
//! next daemon does not find has every `hide` command refused until it is
//! started again. A write that fails keeps the change and is tried again
//! [`RETRY`] later, its first failure and its recovery logged. A file
//! this build cannot read is never deleted or overwritten in place: it is
//! moved to `hide_kit::layout::engine_backups`, the newest [`BACKUPS_KEPT`]
//! kept, with the reason in the diagnostic log. One that only could not be
//! opened, or could not be moved, stays where it is and the engine does not
//! open, as a locked core state stops the daemon's start: an engine started
//! without it would show no pane and save that over it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use crate::recover::Resident;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::latest_file::{self, Capped};

/// The format this build writes and reads.
pub(super) const FORMAT: u32 = 1;

/// How long the saving thread lets one operation's changes land before it
/// writes them once.
pub(super) const SETTLE: Duration = Duration::from_millis(200);

/// How long the thread waits before it writes again after a failed write.
pub(super) const RETRY: Duration = Duration::from_secs(2);

/// How many unreadable saved sessions are kept.
pub(super) const BACKUPS_KEPT: usize = 3;

/// The largest saved session read: about 24 times what 128 panes with long
/// folders, names and tokens take.
const READ_CAP: u64 = 4 * 1024 * 1024;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    pub(super) format: u32,
    pub(super) workspace_numbers: usize,
    pub(super) focused_workspace: Option<String>,
    pub(super) workspaces: Vec<SavedWorkspace>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedWorkspace {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) tokens: BTreeMap<String, Value>,
    pub(super) worktree: Option<SavedWorktree>,
    pub(super) active_tab: String,
    pub(super) tab_numbers: usize,
    pub(super) pane_numbers: usize,
    pub(super) tabs: Vec<SavedTab>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedWorktree {
    pub(super) repo_key: String,
    pub(super) repo_name: String,
    pub(super) repo_root: String,
    pub(super) checkout_path: String,
    pub(super) linked: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedTab {
    pub(super) id: String,
    pub(super) label: String,
    pub(super) focused: String,
    pub(super) zoomed: bool,
    pub(super) root: SavedNode,
    pub(super) panes: Vec<SavedPane>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum SavedNode {
    Pane {
        id: String,
    },
    Split {
        direction: SavedDirection,
        ratio: f32,
        first: Box<SavedNode>,
        second: Box<SavedNode>,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SavedDirection {
    Right,
    Down,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedPane {
    pub(super) id: String,
    pub(super) cwd: String,
    pub(super) label: Option<String>,
    pub(super) tokens: BTreeMap<String, Value>,
    pub(super) agent: Option<SavedAgent>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SavedAgent {
    /// The agent definition's id.
    pub(super) kind: String,
    /// The name the engine started it under, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) name: Option<String>,
    /// Its session, an id or a session file's path, once known; an agent
    /// with none resumes its folder's last conversation when its definition
    /// says how.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) session: Option<String>,
}

/// The saved session at `path`, or `None` when there is none to restore: no
/// session was saved yet, or the file is none of this build's and was moved
/// to `backups` (the newest [`BACKUPS_KEPT`] kept) with why logged. Refused
/// when the file is still in its place: one that could not be opened may be
/// whole, and starting without it would save an empty session over it.
pub(super) fn read(path: &Path, backups: &Path) -> Result<Option<Saved>, String> {
    let bytes = match latest_file::read_within(path, READ_CAP) {
        Capped::Missing => return Ok(None),
        Capped::Failed { reason, .. } => return Err(format!("{} {reason}", path.display())),
        Capped::Over(length) => Err(format!(
            "the file is {length} bytes, past the {READ_CAP} byte cap"
        )),
        Capped::Bytes(bytes) => {
            String::from_utf8(bytes).map_err(|_| "the file is not text".to_owned())
        }
    };
    match bytes.and_then(|text| parse(&text)) {
        Ok(saved) => Ok(Some(saved)),
        Err(why) => set_aside_unusable(path, backups, &why).map(|()| None),
    }
}

/// Moves the saved session at `path`, which cannot be used for `why`, to
/// `backups` (the newest [`BACKUPS_KEPT`] kept) and logs why: a session
/// that reads but does not hold together is set aside as one that does not
/// read is. One that cannot be moved is refused, so it is not saved over.
pub(super) fn set_aside_unusable(path: &Path, backups: &Path, why: &str) -> Result<(), String> {
    let kept = set_aside(path, backups);
    crate::diagnostic!(serde_json::json!({
        "component": "own_engine",
        "kind": "engine.session_unreadable",
        "path": path.display().to_string(),
        "reason": why,
        "kept_as": kept.as_ref().ok().map(|kept| kept.display().to_string()),
        "keep_failed": kept.as_ref().err(),
    }));
    kept.map(drop)
        .map_err(|error| format!("{} cannot be used ({why}): {error}", path.display()))
}

/// The session `text` holds, refused when it names a format this build does
/// not read or does not have the shape of one.
pub(super) fn parse(text: &str) -> Result<Saved, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("the file is not JSON: {error}"))?;
    match value.get("format").and_then(Value::as_u64) {
        Some(format) if format == u64::from(FORMAT) => {}
        Some(format) => {
            return Err(format!(
                "the file is format {format}, this build reads format {FORMAT}"
            ));
        }
        None => return Err("the file names no format".to_owned()),
    }
    serde_json::from_value(value).map_err(|error| format!("the file is not a session: {error}"))
}

/// Moves `path` into `backups` under a name that sorts after every backup
/// already there, then removes all but the newest [`BACKUPS_KEPT`]: where it
/// went.
fn set_aside(path: &Path, backups: &Path) -> Result<PathBuf, String> {
    hide_platform::fs::private::create_dir_all(backups)
        .map_err(|error| format!("{} could not be made: {error}", backups.display()))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis());
    let newest = backup_names(backups)
        .last()
        .and_then(|name| backup_order(name));
    let kept = backups.join(backup_name(next_backup_order(now, newest)));
    std::fs::rename(path, &kept)
        .map_err(|error| format!("{} could not be moved: {error}", path.display()))?;
    let found = backup_names(backups);
    let excess = found.len().saturating_sub(BACKUPS_KEPT);
    for old in found.into_iter().take(excess) {
        let _ = std::fs::remove_file(backups.join(old));
    }
    Ok(kept)
}

/// The most turns one millisecond's name carries before the next backup
/// moves on to the following millisecond, so names keep their fixed width.
const BACKUP_TURNS: u32 = 1000;

/// The backup names in `backups`, oldest first.
fn backup_names(backups: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(backups)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| name.starts_with("session-") && name.ends_with(".json"))
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// The millisecond and turn a backup name carries.
fn backup_order(name: &str) -> Option<(u128, u32)> {
    let (stamp, turn) = name
        .strip_prefix("session-")?
        .strip_suffix(".json")?
        .split_once('-')?;
    Some((stamp.parse().ok()?, turn.parse().ok()?))
}

/// The order of the next backup: now, unless that would not sort after the
/// newest one already kept (several in one millisecond, or a clock set back),
/// and then one turn after it.
fn next_backup_order(now: u128, newest: Option<(u128, u32)>) -> (u128, u32) {
    match newest {
        Some((stamp, _)) if stamp < now => (now, 0),
        Some((stamp, turn)) if turn + 1 < BACKUP_TURNS => (stamp, turn + 1),
        Some((stamp, _)) => (stamp + 1, 0),
        None => (now, 0),
    }
}

fn backup_name((stamp, turn): (u128, u32)) -> String {
    format!("session-{stamp:015}-{turn:03}.json")
}

/// Replaces the saved session at `path` with `saved`, durably.
pub(super) fn write(path: &Path, saved: &Saved) -> Result<(), String> {
    let bytes = serde_json::to_vec(saved)
        .map_err(|error| format!("the session could not be written out: {error}"))?;
    if let Some(dir) = path.parent() {
        hide_platform::fs::private::create_dir_all(dir)
            .map_err(|error| format!("{} could not be made: {error}", dir.display()))?;
    }
    hide_platform::fs::atomic::write_file_durable(
        path,
        &bytes,
        hide_platform::fs::atomic::DurableAccess::Private,
    )
    .map(|_| ())
    .map_err(|error| format!("{} could not be replaced: {error}", path.display()))
}

#[derive(Default)]
struct Pending {
    changed: bool,
    /// A change names an agent's session: written without the settle, and
    /// told of after the write.
    now: bool,
    /// The last write failed: the next waits [`RETRY`].
    failing: bool,
    ending: bool,
    /// The saving thread has returned, and writes nothing more.
    ended: bool,
    /// How many times the thread has read the session to write it, and the
    /// last read whose write has finished (or failed, which is logged): a
    /// change marked while read `n` runs is in read `n + 1`.
    reads: u64,
    written: u64,
}

#[derive(Default)]
struct Saving {
    pending: Mutex<Pending>,
    /// Wakes the thread.
    wake: Condvar,
    /// Wakes whoever waits for a write ([`SaveSignal::flush`],
    /// [`SaveTicket::wait`]).
    written: Condvar,
}

impl Saving {
    fn pending(&self) -> std::sync::MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The one thread that saves the session: [`SaveSignal::changed`] wakes it,
/// and dropping the saver writes the last change and ends it.
pub(super) struct Saver {
    saving: Arc<Saving>,
    thread: Option<Resident>,
}

impl Saver {
    /// Starts the thread, which writes what `session` reads to `path`;
    /// `session` answers `None` once there is no session left to read.
    /// `written_now` is called after each write a change naming an agent's
    /// session asked for, failed or not, to tell the engine's watcher.
    pub(super) fn start(
        path: PathBuf,
        session: impl Fn() -> Option<Saved> + Send + 'static,
        written_now: impl Fn() + Send + 'static,
    ) -> Result<Self, String> {
        let saving: Arc<Saving> = Arc::default();
        let thread_saving = Arc::clone(&saving);
        let mut again = false;
        let thread = Resident::spawn("own-engine-save", move || {
            // The change a panic took unwritten is written now.
            if std::mem::replace(&mut again, true) {
                thread_saving.pending().changed = true;
            }
            save_loop(&path, &thread_saving, &session, &written_now);
            thread_saving.pending().ended = true;
            thread_saving.written.notify_all();
        })
        .map_err(|error| format!("the session's saving thread did not start: {error}"))?;
        Ok(Self {
            saving,
            thread: Some(thread),
        })
    }

    /// What marks the session changed, for every view of the engine; only
    /// the saver's owner ends the thread.
    pub(super) fn signal(&self) -> SaveSignal {
        SaveSignal(Arc::clone(&self.saving))
    }
}

/// Wakes the saving thread for a change; a change marked after the saver
/// ended is not written.
pub(super) struct SaveSignal(Arc<Saving>);

impl SaveSignal {
    /// Marks the session changed; the thread writes it once the operation's
    /// changes have landed.
    pub(super) fn changed(&self) {
        self.0.pending().changed = true;
        self.0.wake.notify_one();
    }

    /// Marks the session changed by naming an agent's session: the thread
    /// writes it without the settle and tells the watcher after the write.
    /// Returns at once.
    pub(super) fn changed_now(&self) {
        let mut held = self.0.pending();
        held.changed = true;
        held.now = true;
        drop(held);
        self.0.wake.notify_one();
    }

    /// What waits for the write that holds every change marked so far, or
    /// for the one under way when none is marked.
    pub(super) fn ticket(&self) -> SaveTicket {
        let held = self.0.pending();
        let read = if held.changed {
            held.reads + 1
        } else {
            held.reads
        };
        SaveTicket {
            saving: Arc::clone(&self.0),
            read,
        }
    }

    /// Writes what is marked changed now and returns once that write, or one
    /// already under way, has finished, at most `within` later: a stop's last
    /// write, which the process may not outlive.
    pub(super) fn flush(&self, within: Duration) {
        let mut held = self.0.pending();
        if held.ended {
            return;
        }
        let read = if held.changed {
            held.failing = false;
            held.now = true;
            held.reads + 1
        } else {
            held.reads
        };
        self.0.wake.notify_one();
        let (held, waited) = self
            .0
            .written
            .wait_timeout_while(held, within, |held| held.written < read && !held.ended)
            .unwrap_or_else(PoisonError::into_inner);
        drop(held);
        if waited.timed_out() {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.session_flush_unfinished",
                "waited_ms": within.as_millis() as u64,
            }));
        }
    }
}

/// A write to wait for ([`SaveSignal::ticket`]).
pub(super) struct SaveTicket {
    saving: Arc<Saving>,
    read: u64,
}

impl SaveTicket {
    /// Returns once that write has finished, failed or not, or the saver
    /// has ended: false when `within` passed first.
    pub(super) fn wait(self, within: Duration) -> bool {
        let held = self.saving.pending();
        let (held, waited) = self
            .saving
            .written
            .wait_timeout_while(held, within, |held| held.written < self.read && !held.ended)
            .unwrap_or_else(PoisonError::into_inner);
        drop(held);
        !waited.timed_out()
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.saving.pending().ending = true;
        self.saving.wake.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn save_loop(
    path: &Path,
    saving: &Saving,
    session: &dyn Fn() -> Option<Saved>,
    written_now: &dyn Fn(),
) {
    loop {
        let mut held = saving.pending();
        while !held.changed && !held.ending {
            held = saving
                .wake
                .wait(held)
                .unwrap_or_else(PoisonError::into_inner);
        }
        if !held.ending && !held.now {
            // The operation's other changes land meanwhile; an ending, or a
            // change naming a session, writes at once; a failed write waits
            // longer before it is tried again.
            let wait = if held.failing { RETRY } else { SETTLE };
            held = saving
                .wake
                .wait_timeout_while(held, wait, |held| !held.ending && !held.now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        let (changed, now, ending, failing) = (held.changed, held.now, held.ending, held.failing);
        held.changed = false;
        held.now = false;
        held.reads += 1;
        let read = held.reads;
        drop(held);
        let failed = match changed.then(session).flatten() {
            Some(saved) => write(path, &saved).err(),
            None => None,
        };
        match (&failed, failing) {
            (Some(why), false) => crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.session_save_failed",
                "path": path.display().to_string(),
                "message": why,
            })),
            (None, true) if changed => crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.session_saved_again",
                "path": path.display().to_string(),
            })),
            _ => {}
        }
        let mut held = saving.pending();
        held.written = read;
        if changed {
            held.failing = failed.is_some();
        }
        // A failed write's change stays to be tried again.
        held.changed |= failed.is_some() && !ending;
        drop(held);
        saving.written.notify_all();
        if now {
            written_now();
        }
        if ending {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Saved {
        Saved {
            format: FORMAT,
            workspace_numbers: 1,
            focused_workspace: Some("w1".to_owned()),
            workspaces: vec![SavedWorkspace {
                id: "w1".to_owned(),
                label: "w".to_owned(),
                tokens: BTreeMap::new(),
                worktree: None,
                active_tab: "w1:t1".to_owned(),
                tab_numbers: 1,
                pane_numbers: 1,
                tabs: vec![SavedTab {
                    id: "w1:t1".to_owned(),
                    label: String::new(),
                    focused: "w1:p1".to_owned(),
                    zoomed: false,
                    root: SavedNode::Pane {
                        id: "w1:p1".to_owned(),
                    },
                    panes: vec![SavedPane {
                        id: "w1:p1".to_owned(),
                        cwd: "/w".to_owned(),
                        label: None,
                        tokens: BTreeMap::new(),
                        agent: None,
                    }],
                }],
            }],
        }
    }

    #[test]
    fn a_session_written_reads_back_and_a_newer_format_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("engine/session.json");
        let backups = dir.path().join("engine/backups");
        write(&path, &session()).unwrap();
        assert!(matches!(read(&path, &backups), Ok(Some(saved)) if saved.workspaces.len() == 1));

        let mut newer: Value = serde_json::to_value(session()).unwrap();
        newer["format"] = 2.into();
        std::fs::write(&path, newer.to_string()).unwrap();
        let why = parse(&newer.to_string()).expect_err("a newer format is refused");
        assert!(why.contains("format 2"), "{why}");
        assert!(matches!(read(&path, &backups), Ok(None)));
        assert!(!path.exists(), "the refused file is moved, not left");
        assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
    }

    #[test]
    fn an_unreadable_session_is_kept_in_the_backups_the_newest_three() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let backups = dir.path().join("backups");
        for turn in 0..5 {
            std::fs::write(&path, format!("not a session {turn}")).unwrap();
            assert!(matches!(read(&path, &backups), Ok(None)));
        }
        let mut kept: Vec<String> = std::fs::read_dir(&backups)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        kept.sort();
        assert_eq!(
            kept,
            ["not a session 2", "not a session 3", "not a session 4"]
        );
        assert!(matches!(read(&path, &backups), Ok(None)));
    }

    #[test]
    fn a_backup_always_sorts_after_the_ones_already_kept() {
        assert_eq!(next_backup_order(7, None), (7, 0));
        assert_eq!(next_backup_order(7, Some((5, 4))), (7, 0));
        // Several in one millisecond, and a clock set back.
        assert_eq!(next_backup_order(7, Some((7, 0))), (7, 1));
        assert_eq!(next_backup_order(3, Some((7, 2))), (7, 3));
        assert_eq!(next_backup_order(7, Some((7, 999))), (8, 0));
        let names: Vec<String> = [(7, 2), (7, 3), (7, 999), (8, 0)]
            .into_iter()
            .map(backup_name)
            .collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(sorted, names);
        assert_eq!(backup_order(&names[2]), Some((7, 999)));
    }

    #[test]
    fn a_field_this_format_does_not_name_is_refused() {
        let mut value: Value = serde_json::to_value(session()).unwrap();
        value["workspaces"][0]["tabs"][0]["panes"][0]["shell"] = "zsh".into();
        assert!(parse(&value.to_string()).is_err());
    }

    /// A saver of [`session`] to `path`, and each telling of a write a
    /// change naming a session asked for.
    fn telling_saver(path: &Path) -> (Saver, std::sync::mpsc::Receiver<()>) {
        let (tell, told) = std::sync::mpsc::channel();
        let tell = Mutex::new(tell);
        let saver = Saver::start(
            path.to_owned(),
            || Some(session()),
            move || {
                let _ = tell.lock().unwrap().send(());
            },
        )
        .unwrap();
        (saver, told)
    }

    #[test]
    fn a_stop_writes_the_pending_change_before_the_settle_and_waits_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let (saver, told) = telling_saver(&path);
        let signal = saver.signal();
        signal.changed();
        signal.flush(Duration::from_secs(10));
        assert!(parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
        // A flush with nothing pending returns without writing.
        std::fs::remove_file(&path).unwrap();
        signal.flush(Duration::from_secs(10));
        assert!(!path.exists());
        drop(saver);
        assert_eq!(told.try_iter().count(), 1, "the stop's write is told once");
    }

    #[test]
    fn a_ticket_waits_for_the_write_of_the_changes_marked_before_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let (saver, _told) = telling_saver(&path);
        let signal = saver.signal();
        // Nothing marked: nothing to wait for.
        assert!(signal.ticket().wait(Duration::ZERO));
        signal.changed();
        assert!(signal.ticket().wait(Duration::from_secs(10)));
        assert!(parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
        drop(saver);
    }

    #[test]
    fn a_failed_write_is_tried_again_without_another_change() {
        let dir = tempfile::tempdir().unwrap();
        // The session's folder is a file at first, so the write fails.
        let blocked = dir.path().join("engine");
        std::fs::write(&blocked, "").unwrap();
        let path = blocked.join("session.json");
        let (saver, told) = telling_saver(&path);
        saver.signal().changed_now();
        told.recv_timeout(Duration::from_secs(10))
            .expect("a failed write is told of too");
        assert!(!path.exists());
        std::fs::remove_file(&blocked).unwrap();
        // No change is marked again: the failed one is retried.
        saver.signal().flush(RETRY * 5);
        assert!(parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
        drop(saver);
    }

    #[test]
    fn a_burst_of_changes_is_written_once_and_at_once_when_the_engine_ends() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&reads);
        let saver = Saver::start(
            path.clone(),
            move || {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Some(session())
            },
            || {},
        )
        .unwrap();
        let signal = saver.signal();
        for _ in 0..20 {
            signal.changed();
        }
        // Ending does not wait out the settle: the burst is written once,
        // now.
        drop(saver);
        assert_eq!(reads.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(parse(&std::fs::read_to_string(&path).unwrap()).is_ok());
    }
}
