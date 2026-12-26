//! A state folder's panes and their holders, owned through their records
//! (PRD engine-bundle-2-pane-holder D-13, D-14, D-17).
//!
//! A pane's holder outlives the node that started it, so its owner is its
//! record (`hide_holder_protocol::record`), kept in the state folder, not the
//! node. This is the node's side of that contract, as a library hide-node
//! calls (and, in a later bundle, the core): starting a pane, ending one,
//! forgetting an ended one, and, when a node starts, reconciling the records
//! with the holders that run.
//!
//! - Every change of a record, the start's reservation and the count of
//!   holders against [`HOLDER_CAP`] happen under one lock per state folder,
//!   so starts at once never pass the cap, and a start asked again with the
//!   same pane id and command comes back as the pane already started rather
//!   than a second holder.
//! - Nothing that waits on another process runs under the lock: the start of
//!   a holder, the end of a tree and a connection to a holder happen outside
//!   it, and their outcome is written under it after a fresh read.
//! - The records are the only way to a holder: a node starts one only with
//!   its record's path, and the holder writes itself into that record under
//!   the lock before it starts its program, so every holder a node started is
//!   named by a record. A reconcile reads the records and nothing else. A
//!   record it cannot read, of a format it does not know, of another state
//!   folder or of a holder version too old to speak to is left as it is and
//!   reported with the reason, never taken for "no record".
//!
//! Diagnostics go to the sink the caller gives (`hide_node::diagnostic!` in
//! the node), one JSON record per event, naming the pane, the start's
//! incarnation and the holder's pid, never what a pane's program wrote.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use hide_holder_protocol::record::{
    self, End, EndReason, Identity, Liveness, PaneRecord, Phase, Unreadable,
};
use hide_holder_protocol::{
    ClientMessage, CloseReason, FrameError, HolderMessage, OLDEST_HOLDER_VERSION, OpenError,
    PROTOCOL_VERSION, Size, Theme, read_holder, write_client,
};
use hide_platform::process::{Resident, ResidentCommand, start_resident};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::{holders, layout};

mod ownership;
pub use ownership::Owner;
mod requests;
mod reservation;
pub mod rooms;
#[cfg(test)]
use hide_holder_protocol::record::RECORD_FORMAT;
pub use requests::Request;

/// The most holders a state folder keeps: every record that is not ended
/// counts, and so does one that cannot be read, since it may name a holder.
pub const HOLDER_CAP: usize = 128;

/// The most ended records kept for their reasons; past it the oldest go.
pub const ENDED_KEPT: usize = 128;

/// The most record files a reconcile or a start reads; a folder holding more
/// is reported rather than read.
pub const MAX_RECORD_FILES: usize = HOLDER_CAP + ENDED_KEPT + 64;

/// How long a holder has to say it is ready, and how long a reservation
/// with no holder written in is taken as a start still under way.
pub const START_LIMIT: Duration = Duration::from_secs(10);

/// How long a holder asked to end has to say it ended: its tree's end (5 s),
/// its terminal's drain (5 s) and its last message.
pub const CLOSE_LIMIT: Duration = Duration::from_secs(20);

/// Whether `path` was last written before `booted`. A file whose time
/// cannot be read is not known to be old.
fn written_before(path: &Path, booted: std::time::SystemTime) -> bool {
    std::fs::metadata(path)
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|written| written < booted)
}

/// How many times `reserve` or `forget` re-checks outside `records/.lock` if
/// the same pane's record keeps changing between the unlocked check and the
/// locked compare before giving up with a diagnostic.
pub(super) const RECHECK_ROUNDS: usize = 8;

/// How many incarnations a process takes from the folder's file at once
/// ([`Panes::next_incarnation`]).
const INCARNATIONS_TAKEN: u64 = 64;

/// How many panes a reconcile judges at once.
pub const RECONCILE_WORKERS: usize = 8;

/// How long a node's reconcile takes up panes for; the judgments under way
/// then run to their own bounds, the longest a close's (connect, end and
/// exit, about 42 s), so a reconcile ends within about 72 s however many
/// panes it finds.
pub const RECONCILE_BUDGET: Duration = Duration::from_secs(30);

/// How long the lock of a holder known to have ended is waited out before
/// its socket is removed: Windows releases a dead process's file locks a
/// moment after the process ends.
const LOCK_RELEASE: Duration = Duration::from_secs(2);

/// How long a connection to a holder may take to be answered.
const CONNECT_LIMIT: Duration = Duration::from_secs(2);

/// How long ending what a lost holder left may take.
const LEFTOVER_LIMIT: Duration = Duration::from_secs(5);

/// Where diagnostics go: one JSON record each.
pub type Sink = fn(serde_json::Value);

/// What tells a holder to answer macOS's consent for itself; the holder
/// reads it as its first argument.
pub const ANSWER_FOR_ITSELF: &str = "--answer-for-itself";

/// The holders that still run among the panes `state_dir` records, by pid,
/// read without the records lock: a caller that only asks whose pane a
/// process runs in neither owns the folder nor waits on the node that does.
/// A record that does not read, or one of an ended pane, names none.
pub fn live_holders(state_dir: &Path) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir(layout::pane_records(state_dir)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
        .take(MAX_RECORD_FILES)
        .filter_map(|entry| record::read(&entry.path()).ok().flatten())
        .filter(|record| record.phase != Phase::Ended)
        .filter_map(|record| {
            let socket = layout::holder_socket(state_dir, &record.pane);
            record
                .holder
                .filter(|holder| holder.judge_holder(&socket) == Liveness::Runs)
        })
        .map(|holder| holder.pid)
        .collect()
}

/// A pane that runs, as its record names it: what [`running_panes`] answers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunningPane {
    /// The pane as the core names it.
    pub pane: String,
    /// The program the pane runs, its shell.
    pub shell: u32,
    /// What the pane was last said to show ([`note_shown`]).
    pub shown: Option<Shown>,
}

/// The conversation a pane shows by the word of a program in it: that of an
/// agent whose conversations run in no pane
/// (`hide_agent_adapter::definition::Shared`). It holds while the program
/// that was in front then is, which its pid and its start name together.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Shown {
    pub session: String,
    pub at_unix_ms: u64,
    pub pid: u32,
    pub started: u64,
}

/// The most of a [`Shown`] file that is read.
const SHOWN_BYTES: u64 = 16 * 1024;

/// Keeps `shown` for `pane` in `state_dir`, and takes out what is kept for a
/// pane that runs no more, so there is one file a running pane at most. The
/// same word from the same program again keeps its first time.
pub fn note_shown(state_dir: &Path, pane: &str, shown: &Shown) -> std::io::Result<()> {
    let path = layout::pane_shown(state_dir, &holder_pane(pane));
    if read_shown(&path).is_some_and(|kept| {
        Shown {
            at_unix_ms: shown.at_unix_ms,
            ..kept
        } == *shown
    }) {
        return Ok(());
    }
    let folder = path.parent().expect("a file in a folder");
    hide_platform::fs::private::create_dir_all(folder)?;
    let running: Vec<_> = running_panes(state_dir)
        .iter()
        .map(|running| layout::pane_shown(state_dir, &holder_pane(&running.pane)))
        .collect();
    for entry in std::fs::read_dir(folder)?.flatten() {
        let kept = entry.path();
        // Not another pane's word that is just being written.
        let word = kept.extension().is_some_and(|name| name == "json");
        if word && kept != path && !running.contains(&kept) {
            let _ = std::fs::remove_file(kept);
        }
    }
    hide_platform::fs::atomic::write_file(
        &path,
        &serde_json::to_vec(shown)?,
        hide_platform::fs::Access::Private,
    )
    .map(|_| ())
}

fn read_shown(path: &Path) -> Option<Shown> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(SHOWN_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// The panes `state_dir` records whose program still runs, read without the
/// records lock as [`live_holders`] reads them. A record names its program
/// with the start the system gave it, so a pid another process took since is
/// no pane's.
pub fn running_panes(state_dir: &Path) -> Vec<RunningPane> {
    let Ok(entries) = std::fs::read_dir(layout::pane_records(state_dir)) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
        .take(MAX_RECORD_FILES)
        .filter_map(|entry| record::read(&entry.path()).ok().flatten())
        .filter(|record| record.phase == Phase::Running && record.end.is_none())
        .filter_map(|record| {
            let program = record.program?;
            (hide_platform::process::start_time(program.pid).ok()? == program.started).then(|| {
                RunningPane {
                    pane: core_pane(&record.pane),
                    shell: program.pid,
                    shown: read_shown(&layout::pane_shown(state_dir, &record.pane)),
                }
            })
        })
        .collect()
}

/// The id a pane's holder record, socket and log carry for the pane a core
/// names `pane`. The core's own engine names its panes `<workspace>:p<n>`
/// (PRD engine-bundle-3-core-owns D-4), and no Windows file name holds a
/// `:` (`hide_holder_protocol::record::check_pane`), so each is written `_`;
/// the core never names a pane with a `_`, so two of its panes never share a
/// holder. An id without a `:` is its own holder id.
pub fn holder_pane(pane: &str) -> String {
    pane.replace(':', "_")
}

/// The pane a core names by the holder id `holder`, [`holder_pane`] read
/// back: a record's file name is all a node finds of a holder when it
/// starts, and the core's pane ids hold no `_`.
pub fn core_pane(holder: &str) -> String {
    holder.replace('_', ":")
}

/// What a pane is started with.
#[derive(Clone, Debug)]
pub struct StartRequest {
    /// The pane's id, which is the start's key: the same id asked again
    /// with the same command converges on the same pane.
    pub pane: String,
    pub program: Vec<OsString>,
    pub cwd: PathBuf,
    /// Variables added to the node's environment for the pane's program.
    pub env: Vec<(OsString, OsString)>,
    pub size: Size,
    /// The colors the node draws the pane with, which the holder answers
    /// the program's color questions with from its first one. Not part of
    /// the start's key: the same pane asked again with another theme is the
    /// same pane, and its theme changes by a theme message.
    pub theme: Theme,
}

/// A start that has a pane to show for it.
#[derive(Clone, Debug)]
pub enum Started {
    /// This call started the holder.
    Started(PaneRecord),
    /// The pane was already started for this id and command (it may still
    /// be starting, or have ended since); no second holder was started.
    Existing(PaneRecord),
}

/// Why a start was refused. Each says what the caller can act on.
#[derive(Debug)]
pub enum StartRefusal {
    InvalidPane(String),
    /// [`HOLDER_CAP`] holders are recorded in this state folder.
    Cap {
        count: usize,
    },
    /// The pane id is started with another command.
    Conflict(Box<PaneRecord>),
    /// The pane's record exists and cannot be read; it is left as it is.
    RecordUnreadable(Unreadable),
    /// The pane's record belongs to another state folder.
    OtherOwner(Box<PaneRecord>),
    /// The holder could not be started, or said it failed.
    Failed(String),
    /// A record replacement or start may have happened; reconcile this
    /// exact request before trying another intent.
    Uncertain(String),
    /// An earlier start of the pane is over but these processes of it still
    /// run, so the pane's id is not free yet.
    EarlierRuns(Vec<u32>),
    /// The request was cancelled; nothing of it is written any more.
    Cancelled,
    /// The earlier start's holder can be told neither running nor gone
    /// ([`Liveness::Unknown`]), so the pane is not started again; why.
    HolderUnconfirmed(String),
}

impl StartRefusal {
    /// A start's record write that failed ([`Panes::write_record`]): one
    /// refused before it replaced anything left the record as it was, so the
    /// start failed; any other may have landed, and its outcome is unknown.
    fn unwritten(error: record::WriteError) -> Self {
        let why = format!("its record could not be written: {error}");
        match error {
            record::WriteError::BeforeReplace { .. } => Self::Failed(why),
            _ => Self::Uncertain(why),
        }
    }
}

impl std::fmt::Display for StartRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidPane(why) => write!(f, "{why}"),
            Self::Cap { count } => write!(
                f,
                "{count} holders are recorded in this state folder, the most it keeps ({HOLDER_CAP})"
            ),
            Self::Conflict(record) => write!(
                f,
                "pane {} is already started with another command",
                record.pane
            ),
            Self::RecordUnreadable(why) => write!(f, "{why}"),
            Self::OtherOwner(record) => write!(
                f,
                "pane {}'s record belongs to another state folder",
                record.pane
            ),
            Self::Failed(why) => write!(f, "the holder did not start: {why}"),
            Self::Uncertain(why) => write!(f, "the pane's outcome is unknown: {why}"),
            Self::EarlierRuns(left) => write!(
                f,
                "an earlier start of the pane is over and {left:?} of it still run"
            ),
            Self::Cancelled => write!(f, "the pane request was cancelled"),
            Self::HolderUnconfirmed(why) => write!(
                f,
                "the pane's earlier holder may still run, so it is not started again: {why}"
            ),
        }
    }
}

/// What a reconcile found of one record.
#[derive(Debug)]
pub enum Judgment {
    /// Its holder runs: adopt it.
    Alive(PaneRecord),
    /// Reserved, with no holder written in yet, within [`START_LIMIT`].
    Starting(PaneRecord),
    /// A former owner's accepted intent, with no holder claim. Recovery
    /// replaces its incarnation before starting a shell under the same ID.
    Recoverable(PaneRecord),
    /// The pane ended, now or before; the record says why.
    Ended(PaneRecord),
    /// The holder speaks a version older than this build speaks to; it is
    /// left running and its version folder kept.
    Unsupported(PaneRecord),
    /// The record belongs to another state folder; nothing was done.
    OtherOwner(PaneRecord),
    /// The record cannot be read; nothing was done.
    Unreadable(String),
    /// Its holder is gone and part of what it left could not be ended; the
    /// record stays `closing` for the next reconcile.
    LeftoversLeft(PaneRecord),
    /// What was found could not be written: the record changed meanwhile or
    /// the write failed. The next reconcile judges it again.
    Unsettled(String),
    /// Its holder was asked to end and still runs, or could not be asked;
    /// the record stays `closing` and the next reconcile asks again.
    Closing(PaneRecord, String),
    /// Not judged within the reconcile's budget; the next reconcile judges
    /// it.
    Pending(PaneRecord),
    /// Its holder can be told neither running nor gone
    /// ([`Liveness::Unknown`]): the record is kept as it is, and the pane is
    /// neither adopted nor started again; why.
    Unconfirmed(PaneRecord, String),
}

/// What a reconcile found and did.
#[derive(Debug, Default)]
pub struct Reconciled {
    pub panes: BTreeMap<String, Judgment>,
    /// Records that could not be listed at all.
    pub failed: Option<String>,
}

impl Reconciled {
    /// The panes left for the next reconcile.
    pub fn pending(&self) -> usize {
        self.panes
            .values()
            .filter(|judgment| matches!(judgment, Judgment::Pending(_)))
            .count()
    }

    /// Whether everything found was taken up, so no reconcile need follow.
    pub fn is_complete(&self) -> bool {
        self.failed.is_none() && self.pending() == 0
    }
}

/// Why a close could not be asked.
#[derive(Debug)]
pub enum CloseError {
    NoRecord,
    /// The pane's start is still under way, with no holder written in yet;
    /// it was told to stop, and the start answers how it ended.
    Starting,
    RecordUnreadable(Unreadable),
    OtherOwner,
    Failed(String),
}

impl std::fmt::Display for CloseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRecord => write!(f, "the pane has no record"),
            Self::Starting => write!(f, "the pane is still starting; its start was told to stop"),
            Self::RecordUnreadable(why) => write!(f, "{why}"),
            Self::OtherOwner => write!(f, "the pane's record belongs to another state folder"),
            Self::Failed(why) => write!(f, "{why}"),
        }
    }
}

/// Why an ended pane could not be forgotten.
#[derive(Debug)]
pub enum ForgetRefusal {
    NotEnded(Phase),
    HolderRuns(Identity),
    /// The holder is gone but processes of its pane still run.
    ProcessesRun(Vec<u32>),
    RecordUnreadable(Unreadable),
    Failed(String),
}

impl std::fmt::Display for ForgetRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotEnded(phase) => write!(f, "the pane is {phase:?}, not ended"),
            Self::HolderRuns(holder) => write!(f, "its holder {} still runs", holder.pid),
            Self::ProcessesRun(pids) => write!(f, "processes of the pane still run: {pids:?}"),
            Self::RecordUnreadable(why) => write!(f, "{why}"),
            Self::Failed(why) => write!(f, "{why}"),
        }
    }
}

/// A state folder's panes.
pub struct Panes {
    home: PathBuf,
    state_dir: PathBuf,
    owner: String,
    boot: Option<String>,
    sink: Sink,
    /// The version folder names this process took (`holders::prepare`).
    names: holders::VersionNames,
    /// Incarnations this process took from the folder's file and has not
    /// given yet ([`Panes::next_incarnation`]).
    incarnations: Mutex<std::ops::Range<u64>>,
    /// Serializes best-effort ended-record pruning outside `records/.lock` so
    /// concurrent starts do not repeat the same scan and unlink pass. Never
    /// acquired while holding `records/.lock`.
    pruning: Mutex<()>,
    /// How long [`Self::lock`] waits for `records/.lock`. Always
    /// [`record::LOCK_WAIT`] in production; tests inject a shorter bound.
    lock_wait: Duration,
}

impl Panes {
    /// The panes of `state_dir`, whose holders run from version folders
    /// under `home`. Makes the records' folder.
    pub fn open(home: &Path, state_dir: &Path, sink: Sink) -> Result<Self, String> {
        let records = layout::pane_records(state_dir);
        hide_platform::fs::private::create_dir_all(&records)
            .map_err(|error| format!("{} could not be made: {error}", records.display()))?;
        let owner = owner_of(state_dir)?;
        let boot = this_boot()?;
        let panes = Self {
            home: home.to_owned(),
            state_dir: state_dir.to_owned(),
            owner,
            boot,
            sink,
            names: holders::VersionNames::default(),
            incarnations: Mutex::new(0..0),
            pruning: Mutex::new(()),
            lock_wait: record::LOCK_WAIT,
        };
        Ok(panes)
    }

    /// Mends what a machine that stopped mid-write leaves, before anything
    /// reads the records. A record and the incarnation counter are replaced
    /// whole (`hide_platform::fs::atomic::write_file`) and flushed to the
    /// device but not past its cache, since a pane record need not outlive
    /// the machine: after a power loss every holder it names is gone too.
    /// What the device then kept may be an empty or cut-off file, or an
    /// older one, and none of it may stop the panes starting again:
    ///
    /// - a record that cannot be parsed and was last written before this
    ///   boot began names nothing that runs (no process outlives its boot),
    ///   so it is removed (`pane_holder.record_removed`) and its pane
    ///   starts again as one with no record; one written in this boot, or of
    ///   a format this build does not know (a newer build's), is left as it
    ///   is and reported, as before, since its holder may run;
    /// - an older readable record is one of an earlier boot, which the
    ///   reconcile ends `machine_restarted` without touching what it names;
    /// - a counter that cannot be read, or that is behind an incarnation a
    ///   record holds, is moved past every one of them
    ///   (`pane_holder.incarnations_mended`), so no start takes a number a
    ///   record still names.
    fn mend_after_a_crash(&self) -> Result<(), String> {
        let booted = match hide_platform::process::boot_time() {
            Ok(booted) => booted,
            Err(error) => {
                // Without the boot's start nothing is known to be old:
                // every record is left as it is, as before.
                self.emit(
                    "pane_holder.mend_skipped",
                    json!({ "reason": format!("this boot's start could not be read: {error}") }),
                );
                return Ok(());
            }
        };
        // Scan records outside `records/.lock` (this runs under the folder's
        // `.owner-lock`, so no other node connection creates records or takes
        // incarnations, and running holders replace their own records
        // atomically without changing their incarnation). Take `records/.lock`
        // only to unlink confirmed pre-boot corrupt files and mend `next`.
        let records = layout::pane_records(&self.state_dir);
        let entries = std::fs::read_dir(&records)
            .map_err(|error| format!("{} could not be listed: {error}", records.display()))?;
        let mut highest = 0_u64;
        let mut corrupt_pre_boot = Vec::new();
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("{} could not be listed: {error}", records.display()))?;
            let path = entry.path();
            if path.extension().is_none_or(|extension| extension != "json") {
                continue;
            }
            match record::read(&path) {
                Ok(Some(found)) => highest = highest.max(found.incarnation),
                Ok(None) => {}
                Err(Unreadable::Corrupt(why)) if written_before(&path, booted) => {
                    corrupt_pre_boot.push((path, why));
                }
                Err(_) => {}
            }
        }
        let mut removed = Vec::new();
        let mut mended = None;
        {
            let _lock = self.lock()?;
            for (path, why) in corrupt_pre_boot {
                if matches!(record::read(&path), Err(Unreadable::Corrupt(_)))
                    && written_before(&path, booted)
                {
                    std::fs::remove_file(&path).map_err(|error| {
                        format!("{} could not be removed: {error}", path.display())
                    })?;
                    removed.push((
                        path.file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned()),
                        why,
                    ));
                }
            }
            let counter = layout::pane_incarnations(&self.state_dir);
            let next = match std::fs::read_to_string(&counter) {
                Ok(text) => text.trim().parse::<u64>().ok(),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(1),
                Err(error) => {
                    return Err(format!("{} could not be read: {error}", counter.display()));
                }
            };
            let floor = highest.saturating_add(1);
            if next.is_none_or(|next| next < floor)
                && (next.is_some() || written_before(&counter, booted))
            {
                hide_platform::fs::atomic::write_file(
                    &counter,
                    floor.to_string().as_bytes(),
                    hide_platform::fs::atomic::WriteOptions::UntilReboot(
                        hide_platform::fs::Access::Private,
                    ),
                )
                .map_err(|error| format!("{} could not be written: {error}", counter.display()))?;
                mended = Some((next, floor));
            }
        }
        for (pane, detail) in removed {
            self.emit(
                "pane_holder.record_removed",
                json!({
                    "pane": pane,
                    "reason": "written before this boot and cannot be parsed",
                    "detail": detail,
                }),
            );
        }
        if let Some((found, next)) = mended {
            self.emit(
                "pane_holder.incarnations_mended",
                json!({ "found": found, "next": next }),
            );
        }
        Ok(())
    }

    /// The identity this state folder's records name as their owner.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The pane's record as it is now.
    pub fn record(&self, pane: &str) -> Result<Option<PaneRecord>, Unreadable> {
        record::read(&layout::pane_record(&self.state_dir, pane))
    }

    /// The version folder `source`'s holder runs from, by name: what a
    /// record's `version_folder` is compared with to tell a pane that runs
    /// another build's holder (with-hide/hide-private#646). The name is the
    /// folder's content hash, so a different name is a different build,
    /// never an older or newer one.
    pub fn folder_of(&self, source: &holders::Source) -> Result<String, String> {
        self.names
            .name(PROTOCOL_VERSION, source)
            .map_err(|error| format!("the holder's files could not be read: {error}"))
    }

    /// Makes or finds `source`'s version folder and holds it as used until
    /// the answer is dropped, as a start does ([`holders::prepare`]).
    pub fn prepare_folder(&self, source: &holders::Source) -> Result<holders::Reservation, String> {
        let reservation = holders::prepare(&self.home, PROTOCOL_VERSION, source, &self.names)?;
        self.say_identity(&reservation);
        Ok(reservation)
    }

    /// Writes whose name the holder of a folder just made answers macOS's
    /// consent under: once for a folder, and nothing for a source that names
    /// no app.
    fn say_identity(&self, reservation: &holders::Reservation) {
        if let Some(said) = identity_said(reservation) {
            self.emit("pane_holder.identity", said);
        }
    }

    fn emit(&self, event: &str, fields: serde_json::Value) {
        emit(self.sink, &self.state_dir, event, fields);
    }

    /// Writes `current` as its pane's record; the caller holds the records'
    /// lock. A failure is logged here, where it happened, with the point it
    /// failed at: before the replacement, the record is as it was.
    fn write_record(&self, current: &PaneRecord) -> Result<(), record::WriteError> {
        record::write(
            &layout::pane_record(&self.state_dir, &current.pane),
            current,
        )
        .inspect_err(|error| {
            self.emit(
                "pane_holder.record_unwritten",
                json!({
                    "pane": current.pane,
                    "incarnation": current.incarnation,
                    "file": "pane_record",
                    "phase": error.phase(),
                    "error": error.to_string(),
                }),
            );
        })
    }

    fn lock(&self) -> Result<hide_platform::fs::lock::Lock, String> {
        let path = layout::pane_records_lock(&self.state_dir);
        match record::lock(&path, self.lock_wait) {
            Ok(Some(lock)) => Ok(lock),
            Ok(None) => {
                #[cfg(test)]
                tests::on_lock_timeout();
                Err(format!(
                    "the records' lock was held for {} s",
                    self.lock_wait.as_secs()
                ))
            }
            Err(error) => Err(format!("the records' lock could not be taken: {error}")),
        }
    }

    /// Starts `request`'s pane from `source`'s version folder, or answers
    /// the pane its id already started. The pane id is the start's key: a
    /// live legacy pane is adopted; a new pane follows reserve and exact
    /// claim, and an ended reservation needs an explicit replacement. A late
    /// original request cannot restart a cancelled pane: the cancel fenced
    /// its number, which [`Self::reserve`] refuses.
    pub fn start(
        &self,
        owner: &Owner,
        request: &StartRequest,
        source: &holders::Source,
    ) -> Result<Started, StartRefusal> {
        self.check_owner(owner).map_err(StartRefusal::Failed)?;
        let digest = spec_of(request);
        let cwd = hide_platform::path::to_wire(&request.cwd)
            .map_err(|error| StartRefusal::Failed(error.to_string()))?;
        // Compatibility for records written before existence reservations.
        // New starts, including this synchronous API, use the one claim path.
        // Read lock-free (records are atomically replaced) and check process
        // liveness outside `records/.lock`; any write happens in `reserve()`,
        // which re-checks the exact record under `records/.lock`.
        let mut settled = false;
        let previous = loop {
            let Some(existing) = self
                .record(&request.pane)
                .map_err(StartRefusal::RecordUnreadable)?
            else {
                break None;
            };
            if existing.owner != self.owner {
                return Err(StartRefusal::OtherOwner(Box::new(existing)));
            }
            if existing.reservation.is_some() {
                break None;
            }
            match self.state_of(&existing) {
                Earlier::Lives if existing.spec == digest => {
                    return Ok(Started::Existing(existing));
                }
                Earlier::Lives => return Err(StartRefusal::Conflict(Box::new(existing))),
                Earlier::Unsettled if !settled => {
                    settled = true;
                    self.settle_earlier(owner, &existing);
                }
                Earlier::Unconfirmed(why) => return Err(StartRefusal::HolderUnconfirmed(why)),
                Earlier::Over | Earlier::Unsettled => break Some(existing.incarnation),
            }
        };
        // A concurrent synchronous caller joins the original numbered
        // request; after it retires, a running record answers without any
        // new start. Product callers carry their number over the node link.
        let existing = self
            .record(&request.pane)
            .map_err(StartRefusal::RecordUnreadable)?;
        if let Some(record) = &existing
            && record.phase == Phase::Running
            && record.spec == digest
        {
            return Ok(Started::Existing(record.clone()));
        }
        if let Some(record) = &existing
            && record.phase == Phase::Ended
            && record.reservation.is_some()
        {
            return Err(StartRefusal::Conflict(Box::new(record.clone())));
        }
        let number = existing
            .as_ref()
            .and_then(|record| record.reservation.as_ref())
            .filter(|intent| intent.owner == owner.incarnation() && intent.request == digest)
            .map(|intent| intent.number);
        let admitted = match number {
            Some(number) if number != 0 => {
                owner.admit(owner.incarnation(), number, &request.pane, &digest)
            }
            _ => owner.issue(&request.pane, &digest),
        };
        let guard = match admitted {
            Ok(guard) => guard,
            Err(why) if number.is_some() => {
                // The concurrent original may have completed and retired
                // after our Preparing read. Adoption performs no mutation.
                let current = self
                    .record(&request.pane)
                    .map_err(StartRefusal::RecordUnreadable)?;
                if let Some(current) = current
                    && current.phase == Phase::Running
                    && current.spec == digest
                {
                    return Ok(Started::Existing(current));
                }
                return Err(StartRefusal::Uncertain(why));
            }
            Err(why) => return Err(StartRefusal::Failed(why)),
        };
        let reserved = match self.reserve(&guard, &request.pane, &digest, &cwd, previous) {
            Ok(reserved) => reserved,
            Err(StartRefusal::Conflict(record))
                if record.phase != Phase::Ended
                    && record.reservation.as_ref().is_some_and(|intent| {
                        intent.owner == owner.incarnation() && intent.request == digest
                    }) =>
            {
                // Another synchronous caller admitted this intent first.
                // This number made no storage change and has no later work.
                owner
                    .retire(owner.incarnation(), guard.number())
                    .map_err(StartRefusal::Failed)?;
                return if record.phase == Phase::Running {
                    Ok(Started::Existing(*record))
                } else {
                    Err(StartRefusal::Uncertain(
                        "the original holder is still starting".to_owned(),
                    ))
                };
            }
            Err(error) => {
                if !matches!(error, StartRefusal::Uncertain(_)) {
                    owner
                        .retire(owner.incarnation(), guard.number())
                        .map_err(StartRefusal::Failed)?;
                }
                return Err(error);
            }
        };
        let result = self.start_reserved(
            &guard,
            &request.pane,
            reserved.incarnation,
            &digest,
            source,
            || Ok(request.clone()),
        );
        if !matches!(result, Err(StartRefusal::Uncertain(_))) {
            owner
                .retire(owner.incarnation(), guard.number())
                .map_err(StartRefusal::Failed)?;
        }
        result
    }

    /// Settle a legacy start before explicitly replacing its incarnation.
    fn settle_earlier(&self, owner: &Owner, existing: &PaneRecord) {
        match existing.holder {
            Some(holder)
                if existing.phase == Phase::Ended
                    && self.holder_liveness(&existing.pane, holder) == Liveness::Runs =>
            {
                self.end_unconfirmed_start(existing);
                wait_gone(|| self.holder_liveness(&existing.pane, holder), START_LIMIT);
            }
            _ => {
                let _ = self.judge(owner, existing);
            }
        }
    }

    /// Whether `record` was written in another boot of the machine, so
    /// nothing it names runs in this one. A record or a folder whose boot is
    /// not known is not of another boot.
    fn of_another_boot(&self, record: &PaneRecord) -> bool {
        record.boot.is_some() && self.boot.is_some() && record.boot != self.boot
    }

    /// Whether an earlier start of a pane still holds its id. Always called
    /// outside `records/.lock`, since `still_running` walks OS processes.
    fn state_of(&self, existing: &PaneRecord) -> Earlier {
        let other_boot = self.of_another_boot(existing);
        let holder = existing
            .holder
            .filter(|_| !other_boot)
            .map(|holder| self.holder_liveness(&existing.pane, holder));
        if let Some(Liveness::Unknown(why)) = holder {
            return Earlier::Unconfirmed(why);
        }
        let runs = holder == Some(Liveness::Runs);
        match existing.phase {
            Phase::Reserved => Earlier::Lives,
            Phase::Ended if self.still_running(existing).is_empty() => Earlier::Over,
            Phase::Ended => Earlier::Unsettled,
            _ if other_boot => Earlier::Unsettled,
            // Ended first, then started again as a new incarnation.
            Phase::Closing => Earlier::Unsettled,
            _ if runs => Earlier::Lives,
            _ if existing.holder.is_some() => Earlier::Unsettled,
            // Reserved with no holder written in yet: a start under way
            // within its bound.
            _ => {
                let age = record::now_unix_ms().saturating_sub(existing.reserved_at_unix_ms);
                if existing.phase == Phase::Preparing && Duration::from_millis(age) < START_LIMIT {
                    Earlier::Lives
                } else {
                    Earlier::Unsettled
                }
            }
        }
    }

    /// What of an earlier start still runs: its holder by pid and start
    /// time, and on Unix the members of its program's session, found by the
    /// program's recorded pid and start time; elsewhere, or when the session
    /// cannot be read, the pids its end says were left that are still alive.
    /// Nothing of another boot runs in this one.
    fn still_running(&self, existing: &PaneRecord) -> Vec<u32> {
        if self.of_another_boot(existing) {
            return Vec::new();
        }
        let left = || {
            existing
                .end
                .iter()
                .flat_map(|end| end.left.iter().copied())
                .filter(|pid| hide_platform::process::is_alive(*pid))
                .collect::<Vec<u32>>()
        };
        let mut running: Vec<u32> = existing
            .holder
            .filter(|holder| self.holder_liveness(&existing.pane, *holder) != Liveness::Gone)
            .map(|holder| holder.pid)
            .into_iter()
            .collect();
        #[cfg(unix)]
        let members = existing.program.map(|program| {
            hide_platform::process::Session::left_by(program.pid, program.started)
                .and_then(|session| session.members())
        });
        #[cfg(windows)]
        let members: Option<std::io::Result<Vec<u32>>> = None;
        match members {
            Some(Ok(members)) => running.extend(members),
            Some(Err(_)) | None => running.extend(left()),
        }
        running.sort_unstable();
        running.dedup();
        running
    }

    /// What may still run of an ended record, for keeping the record: what
    /// [`Self::still_running`] finds, and every pid its end left that is
    /// alive even when the program's session was read, since a survivor can
    /// leave the session before it is read. A pid is counted without its
    /// start time, so a reused one only keeps a record longer; this is not
    /// asked before a start, which a reused pid would then refuse.
    fn may_still_run(&self, record: &PaneRecord) -> Vec<u32> {
        let mut running = self.still_running(record);
        if !self.of_another_boot(record) {
            running.extend(
                record
                    .end
                    .iter()
                    .flat_map(|end| end.left.iter().copied())
                    .filter(|pid| hide_platform::process::is_alive(*pid)),
            );
            running.sort_unstable();
            running.dedup();
        }
        running
    }

    fn start_holder(
        &self,
        request: &StartRequest,
        reservation: &holders::Reservation,
        reserved: &PaneRecord,
        stages: &StartStages,
    ) -> Result<PaneRecord, StartRefusal> {
        let pane = &request.pane;
        let mut command = ResidentCommand::new(&reservation.program);
        command.current_dir(&reservation.dir);
        // First, where the holder looks for it before it reads anything
        // else (`hide-holder`, `answer_for_itself`): only a holder that has
        // the app's name answers for itself, because one that answered
        // under its own path would be asked about once per build as now.
        if reservation.as_app {
            command.arg(ANSWER_FOR_ITSELF);
        }
        command
            .arg("--socket")
            .arg(layout::holder_socket(&self.state_dir, pane))
            .arg("--rows")
            .arg(request.size.rows.to_string())
            .arg("--cols")
            .arg(request.size.cols.to_string())
            .arg("--cwd")
            .arg(&request.cwd)
            .arg("--log")
            .arg(layout::holder_log(&self.state_dir, pane))
            .arg("--id")
            .arg(pane)
            .arg("--record")
            .arg(layout::pane_record(&self.state_dir, pane))
            .arg("--record-lock")
            .arg(layout::pane_records_lock(&self.state_dir))
            .arg("--incarnation")
            .arg(reserved.incarnation.to_string())
            .arg("--theme")
            .arg(request.theme.to_arg())
            .arg("--")
            .args(&request.program);
        for (key, value) in &request.env {
            command.env(key, value);
        }
        let (resident, reader) = match start_reporting(&command, &reservation.program) {
            Ok(started) => started,
            Err(reason) => return self.settle_failed_start(reserved, None, reason),
        };
        let spawned = stages.begun.elapsed();
        let holder = Identity::of(resident.pid);
        if resident.outer_job {
            self.emit(
                "pane_holder.outer_job",
                json!({ "pane": pane, "incarnation": reserved.incarnation, "holder": resident.pid }),
            );
        }
        match first_line(reader, START_LIMIT) {
            Report::Line(line) if line.starts_with("ready ") => {
                let ready = stages.begun.elapsed();
                // Records are replaced atomically, as `record()` reads
                // them without the writer lock. This read changes nothing
                // and checks the reserved incarnation below; taking every
                // holder's writer lock here held a completed start behind
                // unrelated starts before its worker could take another.
                match record::read(&layout::pane_record(&self.state_dir, pane)) {
                    // A program that exits at once may have ended the pane
                    // by now; the start still took place.
                    Ok(Some(written))
                        if written.incarnation == reserved.incarnation
                            && written.phase != Phase::Preparing =>
                    {
                        // `job` names the Windows job above the node's that
                        // keeps the holder, if any (`ready ... job=<limits|none>`).
                        let job = line
                            .split_whitespace()
                            .find_map(|word| word.strip_prefix("job="));
                        self.emit(
                            "pane_holder.started",
                            json!({
                                "pane": pane,
                                "incarnation": written.incarnation,
                                "holder": resident.pid,
                                "job": job,
                                "prepared_ms": millis(stages.prepared),
                                "reserved_ms": millis(stages.reserved),
                                "spawned_ms": millis(spawned),
                                "ready_ms": millis(ready),
                                "took_ms": millis(stages.begun.elapsed()),
                            }),
                        );
                        Ok(written)
                    }
                    other => Err(StartRefusal::Uncertain(format!(
                        "the holder said it was ready but the record reads {other:?}"
                    ))),
                }
            }
            Report::Line(line) => {
                let reason = line.strip_prefix("failed ").unwrap_or(&line).to_owned();
                if let Some(holder) = holder {
                    wait_gone(|| self.holder_liveness(&request.pane, holder), START_LIMIT);
                }
                self.settle_failed_start(reserved, holder, reason)
            }
            Report::Closed => {
                if let Some(holder) = holder {
                    wait_gone(|| self.holder_liveness(&request.pane, holder), START_LIMIT);
                }
                let reason = "the holder ended before it said it was ready or why".to_owned();
                self.settle_failed_start(reserved, holder, reason)
            }
            Report::Unreadable(error) => {
                let reason = format!("the holder's report could not be read: {error}");
                self.settle_failed_start(reserved, holder, reason)
            }
            Report::Silent => {
                let reason = format!("the holder said nothing within {} s", START_LIMIT.as_secs());
                self.settle_failed_start(reserved, holder, reason)
            }
        }
    }

    /// After a start that did not say it was ready: a holder that wrote
    /// itself running meanwhile (a late `ready`) is taken as started; a
    /// reservation whose holder is gone, or never ran, is ended (or removed
    /// for a legacy record) and answered as a definite failure so the same
    /// pane can start again; one whose holder still runs is ended
    /// `start_unconfirmed` under the lock and its holder ended whole outside
    /// it, staying [`StartRefusal::Uncertain`]. When settlement cannot lock,
    /// read or write the record (another program holds its file), any
    /// confirmed-orphan live holder or stale socket is still cleaned up
    /// outside the lock. That start is a definite failure all the same when
    /// its holder had already ended, since nothing of it runs whatever the
    /// record says, and the reservation left in the record is ended by the
    /// request's cancel; one whose holder had to be ended here stays
    /// [`StartRefusal::Uncertain`].
    fn settle_failed_start(
        &self,
        reserved: &PaneRecord,
        holder: Option<Identity>,
        reason: String,
    ) -> Result<PaneRecord, StartRefusal> {
        let path = layout::pane_record(&self.state_dir, &reserved.pane);
        let decided = (|| -> Result<FailedStart, String> {
            let _lock = self.lock()?;
            let mut current = match record::read(&path) {
                Ok(Some(current)) => current,
                Ok(None) => {
                    return Ok(
                        match holder.filter(|holder| {
                            self.holder_liveness(&reserved.pane, *holder) != Liveness::Gone
                        }) {
                            None => FailedStart::Gone,
                            Some(holder) => FailedStart::Unconfirmed(holder),
                        },
                    );
                }
                Err(error) => return Err(error.to_string()),
            };
            if current.incarnation != reserved.incarnation {
                return Ok(FailedStart::MovedOn);
            }
            if start_took_place(&current, holder) {
                return Ok(FailedStart::Started(Box::new(current)));
            }
            let holder = current.holder.or(holder);
            let live = holder
                .filter(|holder| self.holder_liveness(&reserved.pane, *holder) != Liveness::Gone);
            if current.phase == Phase::Ended {
                // The holder itself (or an earlier cancel/settlement) already
                // ended this incarnation. Only once no holder runs is the
                // failure definite.
                return Ok(match live {
                    None => FailedStart::Recorded,
                    Some(holder) => FailedStart::Unconfirmed(holder),
                });
            }
            match live {
                None => {
                    if current.reservation.is_some() {
                        current.phase = Phase::Ended;
                        current.end = Some(End::new(EndReason::StartFailed, reason.as_str()));
                        self.write_record(&current)
                            .map_err(|error| error.to_string())?;
                        return Ok(FailedStart::Recorded);
                    }
                    std::fs::remove_file(&path).map_err(|error| error.to_string())?;
                    Ok(FailedStart::Removed)
                }
                Some(holder) => {
                    current.holder = Some(holder);
                    current.phase = Phase::Ended;
                    current.end = Some(End::new(EndReason::StartUnconfirmed, reason.as_str()));
                    self.write_record(&current)
                        .map_err(|error| error.to_string())?;
                    Ok(FailedStart::Unconfirmed(holder))
                }
            }
        })();
        let over = decided.is_err() && self.ended_unsettled(reserved, holder);
        let left = match &decided {
            // Ended outside the lock: the record no longer reserves its start,
            // so nothing writes it in meanwhile.
            Ok(FailedStart::Unconfirmed(holder)) => {
                end_holder_tree(*holder, &self.socket(&reserved.pane)).err()
            }
            // No record names the pane now, so its socket goes with the
            // reservation.
            Ok(FailedStart::Removed | FailedStart::Recorded) => {
                self.remove_stale_socket(&reserved.pane, LOCK_RELEASE);
                None
            }
            // Settlement could not acquire or write the record (e.g. a lock
            // timeout): still clean up a confirmed-orphan holder or stale
            // socket if the atomically replaced record did not advance to a
            // live start.
            Err(_) => self.cleanup_unsettled_start(reserved, holder),
            _ => None,
        };
        self.emit(
            "pane_holder.start_failed",
            json!({
                "pane": reserved.pane,
                "incarnation": reserved.incarnation,
                "holder": holder.map(|holder| holder.pid),
                "reason": reason,
                "record": decided.as_ref().map_or_else(|error| error.clone(), |done| done.name().to_owned()),
                "left": left,
            }),
        );
        match decided {
            Ok(FailedStart::Started(record)) => Ok(*record),
            Ok(FailedStart::Recorded | FailedStart::Removed | FailedStart::Gone) => {
                Err(StartRefusal::Failed(reason))
            }
            Err(_) if over => Err(StartRefusal::Failed(reason)),
            Ok(FailedStart::MovedOn | FailedStart::Unconfirmed(_)) | Err(_) => {
                Err(StartRefusal::Uncertain(reason))
            }
        }
    }

    /// Whether a start whose record could not be settled is over all the
    /// same: its holder ended, or none was made, and the record, as far as it
    /// can be read without the lock, does not say the start took place.
    fn ended_unsettled(&self, reserved: &PaneRecord, holder: Option<Identity>) -> bool {
        holder.is_none_or(|holder| self.holder_liveness(&reserved.pane, holder) == Liveness::Gone)
            && !matches!(
                record::read(&layout::pane_record(&self.state_dir, &reserved.pane)),
                Ok(Some(current)) if current.incarnation != reserved.incarnation
                    || start_took_place(&current, holder)
            )
    }

    /// Best-effort orphan cleanup when `settle_failed_start` could not lock or
    /// write the pane's record. Reads the atomically replaced record lock-free
    /// first so a holder that already wrote itself `running` is not killed.
    /// Note: a holder that acquires the records' lock between this lock-free
    /// read and `end_holder_tree` could write `running` right before being
    /// ended, leaving a `Running` record for a dead holder until the next
    /// reconcile reads it `Gone`; no second holder can start because the
    /// unresolved request and incarnation fence stay in place.
    fn cleanup_unsettled_start(
        &self,
        reserved: &PaneRecord,
        holder: Option<Identity>,
    ) -> Option<Vec<u32>> {
        let path = layout::pane_record(&self.state_dir, &reserved.pane);
        let current = match record::read(&path) {
            Ok(Some(current)) => Some(current),
            Ok(None) => None,
            Err(_) => return None,
        };
        if let Some(current) = &current
            && (current.incarnation != reserved.incarnation || start_took_place(current, holder))
        {
            return None;
        }
        let holder = current.as_ref().and_then(|record| record.holder).or(holder);
        match holder.map(|holder| (holder, self.holder_liveness(&reserved.pane, holder))) {
            Some((holder, Liveness::Runs)) => {
                end_holder_tree(holder, &self.socket(&reserved.pane)).err()
            }
            Some((_, Liveness::Gone)) | None => {
                self.remove_stale_socket(&reserved.pane, LOCK_RELEASE);
                None
            }
            Some((_, Liveness::Unknown(_))) => None,
        }
    }

    /// Asks the pane to end and waits until it has, within [`CLOSE_LIMIT`],
    /// and answers its record. A pane that already ended answers its record
    /// at once; one whose holder is gone is settled as a reconcile settles it.
    pub fn close(&self, owner: &Owner, pane: &str) -> Result<PaneRecord, CloseError> {
        self.check_owner(owner).map_err(CloseError::Failed)?;
        let path = layout::pane_record(&self.state_dir, pane);
        let current = {
            let _lock = self.lock().map_err(CloseError::Failed)?;
            let mut current = match record::read(&path) {
                Ok(Some(current)) => current,
                Ok(None) => return Err(CloseError::NoRecord),
                Err(error) => return Err(CloseError::RecordUnreadable(error)),
            };
            if current.owner != self.owner {
                return Err(CloseError::OtherOwner);
            }
            self.prepare_close(&mut current);
            self.write_record(&current)
                .map_err(|error| CloseError::Failed(error.to_string()))?;
            current
        };
        self.finish_close(owner, current)
    }

    // Called under the records lock, including by exact-intent cancellation.
    // No gap separates matching the key from committing its close decision.
    fn prepare_close(&self, current: &mut PaneRecord) {
        if let Some(intent) = &mut current.reservation {
            intent.cancelled = true;
        }
        if current.reservation.is_some() && current.holder.is_none() && current.program.is_none() {
            current.finish(End::new(
                EndReason::Terminated,
                "the pane was closed before its holder claimed it",
            ));
        } else {
            current.phase = Phase::Closing;
        }
    }

    fn finish_close(&self, owner: &Owner, current: PaneRecord) -> Result<PaneRecord, CloseError> {
        if current.phase == Phase::Ended {
            return Ok(current);
        }
        let pane = &current.pane;
        self.emit(
            "pane_holder.closing",
            json!({ "pane": pane, "incarnation": current.incarnation, "holder": current.holder.map(|h| h.pid) }),
        );
        // Use the same boot fence as recovery before any process operation.
        let judgment = self.judge(owner, &current);
        match judgment {
            Judgment::Ended(record) if record.incarnation == current.incarnation => Ok(record),
            Judgment::LeftoversLeft(record) => Err(CloseError::Failed(format!(
                "its holder is gone and left {:?} running",
                record.end.map(|end| end.left).unwrap_or_default()
            ))),
            Judgment::Closing(_, why) | Judgment::Unsettled(why) | Judgment::Unreadable(why) => {
                Err(CloseError::Failed(why))
            }
            Judgment::Starting(_) => Err(CloseError::Starting),
            other => Err(CloseError::Failed(format!(
                "the pane did not end; it was judged {other:?}"
            ))),
        }
    }

    /// Removes an ended pane's record, its log and any socket it left. A
    /// pane that has not ended, or whose holder still runs, is refused.
    /// Process checks and socket cleanup run outside `records/.lock`, and the
    /// record is removed under `records/.lock` only if it still equals the
    /// exact record checked.
    pub fn forget(&self, owner: &Owner, pane: &str) -> Result<(), ForgetRefusal> {
        self.check_owner(owner).map_err(ForgetRefusal::Failed)?;
        let path = layout::pane_record(&self.state_dir, pane);
        let mut checked = match record::read(&path) {
            Ok(Some(current))
                if current.phase == Phase::Ended && !self.is_pending_for(owner, &current) =>
            {
                self.check_forgettable(pane, &current)?;
                self.remove_stale_socket_if_present(pane, LOCK_RELEASE);
                Some(current)
            }
            _ => None,
        };
        let mut rounds = 0usize;
        loop {
            let current = {
                let _lock = self.lock().map_err(ForgetRefusal::Failed)?;
                let current = match record::read(&path) {
                    Ok(Some(current)) => current,
                    Ok(None) => return Ok(()),
                    Err(error) => return Err(ForgetRefusal::RecordUnreadable(error)),
                };
                if current.phase != Phase::Ended {
                    return Err(ForgetRefusal::NotEnded(current.phase));
                }
                if self.is_pending_for(owner, &current) {
                    return Err(ForgetRefusal::Failed(
                        "the current owner can still send this reservation".to_owned(),
                    ));
                }
                if checked.as_ref() == Some(&current) {
                    std::fs::remove_file(&path)
                        .map_err(|error| ForgetRefusal::Failed(error.to_string()))?;
                    self.remove_pane_logs(pane);
                    return Ok(());
                }
                current
            };
            rounds += 1;
            if rounds >= RECHECK_ROUNDS {
                self.emit(
                    "pane_holder.forget_unstable",
                    json!({ "pane": pane, "rounds": rounds }),
                );
                return Err(ForgetRefusal::Failed(
                    "the pane's record kept changing while forgetting it".to_owned(),
                ));
            }
            self.check_forgettable(pane, &current)?;
            self.remove_stale_socket_if_present(pane, LOCK_RELEASE);
            checked = Some(current);
        }
    }

    /// Checks outside `records/.lock` that an ended record has neither a
    /// running/unconfirmed holder nor leftover pane processes.
    fn check_forgettable(&self, pane: &str, current: &PaneRecord) -> Result<(), ForgetRefusal> {
        if let Some(holder) = current.holder
            && !self.of_another_boot(current)
            && self.holder_liveness(pane, holder) != Liveness::Gone
        {
            return Err(ForgetRefusal::HolderRuns(holder));
        }
        // A record goes only once nothing it names runs: a replacement that
        // finds its record gone starts afresh (`reserve`).
        let left = self.may_still_run(current);
        if !left.is_empty() {
            return Err(ForgetRefusal::ProcessesRun(left));
        }
        Ok(())
    }

    fn remove_stale_socket_if_present(&self, pane: &str, wait: Duration) {
        let socket = layout::holder_socket(&self.state_dir, pane);
        let mut lock = socket.clone().into_os_string();
        lock.push(".lock");
        if std::fs::symlink_metadata(&socket).is_err() && std::fs::symlink_metadata(&lock).is_err()
        {
            return;
        }
        let _ = hide_platform::ipc::remove_leftover(&socket, wait);
    }

    fn remove_pane_logs(&self, pane: &str) {
        let log = layout::holder_log(&self.state_dir, pane);
        let _ = std::fs::remove_file(&log);
        let mut aside = log.into_os_string();
        aside.push(".1");
        let _ = std::fs::remove_file(PathBuf::from(aside));
    }

    /// How many panes may still run: the records not ended and the ones that
    /// cannot be read, read lock-free over atomically replaced records so the
    /// idle watchdog never contends on `records/.lock`. A daemon of the
    /// core's own engine lives while this is above zero (PRD
    /// engine-bundle-3-core-owns D-10).
    pub fn live(&self) -> Result<usize, String> {
        self.live_ids().map(|panes| panes.len())
    }

    /// The panes [`Self::live`] counts, in the order their records list.
    /// Reads the atomically replaced record files without taking
    /// `records/.lock`; a record removed between listing and reading was an
    /// ended record and is skipped, while an unreadable record still counts
    /// as live.
    pub fn live_ids(&self) -> Result<Vec<String>, String> {
        // A liveness query does not own the connection and must not prune
        // records while a previous connection's workers are draining.
        Ok(self
            .scan_unlocked()?
            .into_iter()
            .filter(|(_, read)| {
                !read
                    .as_ref()
                    .is_ok_and(|record| record.phase == Phase::Ended)
            })
            .map(|(pane, _)| pane)
            .collect())
    }

    pub(super) fn is_pending_for(&self, owner: &Owner, record: &PaneRecord) -> bool {
        record.reservation.as_ref().is_some_and(|intent| {
            intent.owner == owner.incarnation() && owner.request_pending(intent.number)
        })
    }

    pub(super) fn needs_liveness_check(&self, record: &PaneRecord) -> bool {
        !self.of_another_boot(record)
            && (record.holder.is_some()
                || record.program.is_some()
                || record.end.as_ref().is_some_and(|end| !end.left.is_empty()))
    }

    /// Checks outside `records/.lock` that nothing of `existing` still runs
    /// and its holder is confirmed gone (never treating `Liveness::Unknown`
    /// as gone).
    pub(super) fn check_earlier_stopped(&self, pane: &str, existing: &PaneRecord) -> EarlierStop {
        if let Some(holder) = existing.holder
            && !self.of_another_boot(existing)
        {
            match self.holder_liveness(pane, holder) {
                Liveness::Gone => {}
                Liveness::Runs => return EarlierStop::EarlierRuns(vec![holder.pid]),
                Liveness::Unknown(why) => return EarlierStop::HolderUnconfirmed(why),
            }
        }
        let left = self.still_running(existing);
        if !left.is_empty() {
            return EarlierStop::EarlierRuns(left);
        }
        EarlierStop::Stopped
    }

    /// Pre-scans `paths` outside `records/.lock`, recording each file's
    /// `(FileId, Stamp)` from the exact open handle that was parsed so the
    /// locked admission check can verify unchanged files without re-reading
    /// or parsing them under `records/.lock`.
    pub(super) fn prescan_stamped(
        &self,
        paths: &[(String, PathBuf)],
    ) -> BTreeMap<String, StampedEntry> {
        let mut map = BTreeMap::new();
        for (pane, path) in paths {
            let Ok(Some(stamped)) = record::read_stamped(path) else {
                continue;
            };
            let state = match stamped.read {
                Ok(record) if record.phase == Phase::Ended => StampedState::Ended(
                    record
                        .reservation
                        .as_ref()
                        .map(|intent| (intent.owner, intent.number)),
                ),
                _ => StampedState::Live,
            };
            map.insert(
                pane.clone(),
                StampedEntry {
                    id: stamped.id,
                    stamp: stamped.stamp,
                    state,
                },
            );
        }
        map
    }

    /// Counts live records under `records/.lock` using a lock-free pre-scan.
    /// Short-circuits in Pass 1 as soon as enough pre-scanned ended records are
    /// proven unchanged by `(FileId, Stamp)` to guarantee `live < HOLDER_CAP`,
    /// so normal admission never runs a full JSON scan under `records/.lock`.
    /// Pass 2 runs only near or at `HOLDER_CAP` when fewer than `needed_ended`
    /// unchanged ended records remain; it performs up to [`MAX_RECORD_FILES`]
    /// `id_and_stamp` metadata checks under `records/.lock` (one metadata-only
    /// `CreateFileW` per file on Windows), reading and parsing only files whose
    /// `(FileId, Stamp)` changed since the pre-scan or that are newly added.
    pub(super) fn count_live_under_lock(
        &self,
        owner: &Owner,
        paths: &[(String, PathBuf)],
        prescan: &BTreeMap<String, StampedEntry>,
    ) -> usize {
        let needed_ended = paths.len().saturating_sub(HOLDER_CAP - 1);
        let mut verified_ended = 0usize;
        let mut checked = vec![false; paths.len()];
        // Pass 1: verify pre-scanned ended files first so folders with many
        // ended records prove admission in O(needed_ended) metadata checks.
        for (idx, (pane, path)) in paths.iter().enumerate() {
            let Some(entry) = prescan.get(pane) else {
                continue;
            };
            if !entry.is_ended_for(owner) {
                continue;
            }
            if hide_platform::fs::identity::id_and_stamp(path)
                .is_ok_and(|pair| pair == (entry.id, entry.stamp))
            {
                checked[idx] = true;
                verified_ended += 1;
                if verified_ended >= needed_ended {
                    return paths.len() - verified_ended;
                }
            }
        }
        // Pass 2: near or at `HOLDER_CAP` — count exact live records, reusing
        // `(FileId, Stamp)` for unchanged entries and reading only changed or
        // newly added files.
        let mut live = 0usize;
        for (idx, (pane, path)) in paths.iter().enumerate() {
            if checked[idx] {
                continue;
            }
            if let Some(entry) = prescan.get(pane)
                && hide_platform::fs::identity::id_and_stamp(path)
                    .is_ok_and(|pair| pair == (entry.id, entry.stamp))
            {
                if !entry.is_ended_for(owner) {
                    live += 1;
                }
                continue;
            }
            match record::read(path) {
                Ok(Some(record))
                    if record.phase == Phase::Ended && !self.is_pending_for(owner, &record) => {}
                _ => live += 1,
            }
        }
        live
    }

    /// Drops ended records past [`ENDED_KEPT`], oldest first, without holding
    /// `records/.lock` across record scans, process walks or socket cleanup.
    /// Only the final compare-and-unlink of proven-idle records takes
    /// `records/.lock`. Any failure (`scan`, `lock`, or `remove`) is logged as
    /// `pane_holder.prune_failed` instead of being swallowed silently, and a
    /// poisoned pruning mutex is recovered rather than disabling future prunes.
    pub(super) fn prune_ended(&self, owner: &Owner) {
        let _pruning = match self.pruning.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return,
        };
        let scan = match self.scan_unlocked() {
            Ok(scan) => scan,
            Err(error) => {
                self.emit(
                    "pane_holder.prune_failed",
                    json!({ "stage": "scan", "error": error }),
                );
                return;
            }
        };
        let mut ended = Vec::new();
        for (pane, read) in scan {
            if let Ok(record) = read
                && record.phase == Phase::Ended
                && !self.is_pending_for(owner, &record)
            {
                ended.push((
                    record.end.as_ref().map_or(0, |end| end.at_unix_ms),
                    pane,
                    record,
                ));
            }
        }
        if ended.len() <= ENDED_KEPT {
            return;
        }
        ended.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
        let mut removable = Vec::new();
        for (_, pane, record) in &ended[..ended.len() - ENDED_KEPT] {
            // A holder still exiting keeps its record until it is gone.
            if let Some(holder) = record
                .holder
                .filter(|_| !self.of_another_boot(record))
                .filter(|holder| self.holder_liveness(pane, *holder) != Liveness::Gone)
            {
                self.emit(
                    "pane_holder.ended_kept",
                    json!({ "pane": pane, "holder": holder.pid, "reason": "holder_runs" }),
                );
                continue;
            }
            // So does one whose pane left processes running: a record goes
            // only once nothing it names runs, which lets a replacement
            // that finds its record gone start afresh (`reserve`).
            let left = self.may_still_run(record);
            if !left.is_empty() {
                self.emit(
                    "pane_holder.ended_kept",
                    json!({ "pane": pane, "left": left, "reason": "processes_run" }),
                );
                continue;
            }
            // Non-blocking socket cleanup outside `records/.lock`: a busy
            // socket lock is left alone rather than stalling starts for
            // `LOCK_RELEASE` (with-hide/hide#4197).
            self.remove_stale_socket_if_present(pane, Duration::ZERO);
            removable.push((pane.clone(), record.clone()));
        }
        if removable.is_empty() {
            return;
        }
        #[cfg(test)]
        tests::on_before_prune_lock();
        let mut dropped = Vec::new();
        let mut failed_removes = Vec::new();
        {
            let _lock = match self.lock() {
                Ok(lock) => lock,
                Err(error) => {
                    self.emit(
                        "pane_holder.prune_failed",
                        json!({ "stage": "lock", "error": error }),
                    );
                    return;
                }
            };
            for (pane, expected) in removable {
                let path = layout::pane_record(&self.state_dir, &pane);
                let Ok(Some(now)) = record::read(&path) else {
                    continue;
                };
                if now != expected || self.is_pending_for(owner, &now) {
                    continue;
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        self.remove_pane_logs(&pane);
                        dropped.push(pane);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => failed_removes.push((pane, error.to_string())),
                }
            }
        }
        for pane in dropped {
            self.emit(
                "pane_holder.ended_dropped",
                json!({ "pane": pane, "kept": ENDED_KEPT }),
            );
        }
        for (pane, error) in failed_removes {
            self.emit(
                "pane_holder.prune_failed",
                json!({ "stage": "remove", "pane": pane, "error": error }),
            );
        }
    }

    /// Every record file, by pane, read without taking `records/.lock`.
    /// Records are replaced atomically, so a concurrent writer leaves either
    /// the whole old record or the whole new one; a record removed between
    /// listing and opening was an ended record and is skipped.
    fn scan_unlocked(&self) -> Result<Vec<(String, RecordRead)>, String> {
        let paths = self.record_paths()?;
        let mut found = Vec::with_capacity(paths.len());
        for (pane, path) in paths {
            match record::read(&path) {
                Ok(Some(record)) => found.push((pane, Ok(record))),
                Ok(None) => {}
                Err(unreadable) => found.push((pane, Err(unreadable))),
            }
        }
        Ok(found)
    }

    #[cfg(test)]
    fn scan(&self) -> Result<Vec<(String, RecordRead)>, String> {
        self.scan_unlocked()
    }

    /// Lists record file paths with the same bound for admission and scans.
    /// Counting names alone never understates live panes.
    pub(super) fn record_paths(&self) -> Result<Vec<(String, PathBuf)>, String> {
        let dir = layout::pane_records(&self.state_dir);
        let entries = std::fs::read_dir(&dir)
            .map_err(|error| format!("{} could not be listed: {error}", dir.display()))?;
        let mut scan = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pane) = name.strip_suffix(".json") else {
                continue;
            };
            if scan.len() >= MAX_RECORD_FILES {
                return Err(format!(
                    "{} holds more than {MAX_RECORD_FILES} records",
                    dir.display()
                ));
            }
            scan.push((pane.to_owned(), entry.path()));
        }
        scan.sort_by(|left, right| left.0.cmp(&right.0));
        Ok(scan)
    }

    /// The next incarnation, kept in a file of its own so a pane forgotten
    /// and started again never has an earlier start's number. The caller
    /// holds the lock. The file is moved on by [`INCARNATIONS_TAKEN`] at a
    /// time and this process gives those out itself, so one start in that
    /// many writes it rather than every start: each write is flushed, and
    /// it stood in front of every new pane. A number is never given twice,
    /// whichever process takes the next ones, and one taken but not given
    /// (the process ended) is simply never used.
    fn next_incarnation(&self) -> Result<u64, String> {
        let mut taken = self
            .incarnations
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if taken.is_empty() {
            let path = layout::pane_incarnations(&self.state_dir);
            let next = match std::fs::read_to_string(&path) {
                Ok(text) => text
                    .trim()
                    .parse::<u64>()
                    .map_err(|_| format!("{} does not hold a number", path.display()))?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => 1,
                Err(error) => {
                    return Err(format!("{} could not be read: {error}", path.display()));
                }
            };
            let end = next
                .checked_add(INCARNATIONS_TAKEN)
                .ok_or_else(|| format!("{} holds no next number", path.display()))?;
            hide_platform::fs::atomic::write_file(
                &path,
                end.to_string().as_bytes(),
                hide_platform::fs::atomic::WriteOptions::UntilReboot(
                    hide_platform::fs::Access::Private,
                ),
            )
            .map_err(|error| format!("{} could not be written: {error}", path.display()))?;
            *taken = next..end;
        }
        taken
            .next()
            .ok_or_else(|| "no incarnation was taken".to_owned())
    }

    /// Reads every record, adopts the holders they name and settles what
    /// lost holders left. See the module documentation.
    ///
    /// Panes are judged by up to [`RECONCILE_WORKERS`] at once, and none is
    /// taken up after `budget` has passed: a judgment already under way runs
    /// to its own bound, and what was not taken up is answered `Pending` for
    /// the next reconcile, which the
    /// caller asks for while [`Reconciled::is_complete`] says no.
    pub fn reconcile(&self, owner: &Owner, budget: Duration) -> Reconciled {
        if let Err(why) = self.check_owner(owner) {
            return Reconciled {
                failed: Some(why),
                ..Reconciled::default()
            };
        }
        let started = Instant::now();
        let deadline = started + budget;
        let mut found = Reconciled::default();
        // Records are replaced atomically, and every write in `judge()` uses
        // exact-record CAS under `records/.lock`, so the initial scan does
        // not need to hold `records/.lock` across every record file.
        let scan = match self.scan_unlocked() {
            Ok(scan) => scan,
            Err(why) => {
                self.emit("pane_holder.reconcile_failed", json!({ "error": why }));
                found.failed = Some(why);
                return found;
            }
        };
        let mut readable = Vec::new();
        for (pane, read) in scan {
            match read {
                Ok(current) => readable.push(current),
                Err(why) => {
                    self.emit(
                        "pane_holder.record_unreadable",
                        json!({ "pane": pane, "reason": why.name(), "error": why.to_string() }),
                    );
                    found
                        .panes
                        .insert(pane, Judgment::Unreadable(why.to_string()));
                }
            }
        }
        let judged = self.bounded(&readable, deadline, |current| self.judge(owner, current));
        for (current, judgment) in readable.into_iter().zip(judged) {
            let judgment = judgment.unwrap_or_else(|| Judgment::Pending(current.clone()));
            found.panes.insert(current.pane, judgment);
        }
        self.emit(
            "pane_holder.reconciled",
            json!({
                "panes": found.panes.len(),
                "pending": found.pending(),
                "took_ms": started.elapsed().as_millis() as u64,
            }),
        );
        found
    }

    /// Whether `pane`'s record still says its holder runs while the holder's
    /// pid and start time, or its listener's lock, confirm it gone
    /// (`Identity::judge_holder`; a process table that cannot be read is not
    /// proof): the holder was killed or crashed
    /// without saying why. It reads and changes nothing, and a record that is
    /// not `running`, is another folder's, or names a holder that runs (one
    /// that is only slow or busy) answers `false`; the next start of a node
    /// ends the record as `holder_lost` (`reconcile`).
    pub fn holder_gone(&self, pane: &str) -> bool {
        self.record(pane).ok().flatten().is_some_and(|current| {
            current.phase == Phase::Running
                && current.end.is_none()
                && current.owner == self.owner
                && current
                    .holder
                    .is_some_and(|holder| self.holder_liveness(pane, holder) == Liveness::Gone)
        })
    }

    /// Runs `work` on each item on up to [`RECONCILE_WORKERS`] threads,
    /// taking up no item once `deadline` has passed; an item not taken up
    /// answers `None`. Every thread ends before this returns.
    fn bounded<T: Sync, R: Send>(
        &self,
        items: &[T],
        deadline: Instant,
        work: impl Fn(&T) -> R + Sync,
    ) -> Vec<Option<R>> {
        let next = AtomicUsize::new(0);
        let answers: Vec<Mutex<Option<R>>> = items.iter().map(|_| Mutex::new(None)).collect();
        std::thread::scope(|scope| {
            for _ in 0..RECONCILE_WORKERS.min(items.len()) {
                let started = std::thread::Builder::new()
                    .name("pane-reconcile".to_owned())
                    .spawn_scoped(scope, || {
                        while Instant::now() < deadline {
                            let at = next.fetch_add(1, Ordering::Relaxed);
                            let Some(item) = items.get(at) else {
                                return;
                            };
                            let answer = work(item);
                            *answers[at].lock().unwrap_or_else(PoisonError::into_inner) =
                                Some(answer);
                        }
                    });
                // Its share goes to the other workers, or to the next
                // reconcile.
                if let Err(error) = started {
                    self.emit(
                        "pane_holder.reconcile_worker_failed",
                        json!({ "error": error.to_string() }),
                    );
                }
            }
        });
        answers
            .into_iter()
            .map(|answer| answer.into_inner().unwrap_or_else(PoisonError::into_inner))
            .collect()
    }

    /// Judges one record and does what it calls for.
    fn judge(&self, owner: &Owner, current: &PaneRecord) -> Judgment {
        let pane = current.pane.clone();
        let judgment = if self.of_another_boot(current) {
            // Nothing a record of another boot names runs in this one; its
            // pids and start times may name processes of this boot. With no
            // process left to guard, the record is this folder's to settle
            // whatever owner it names: the owner is the folder's volume and
            // number, and macOS may number a volume anew at each boot, which
            // left every record of the earlier boot unjudged.
            let mine = PaneRecord {
                owner: self.owner.clone(),
                ..current.clone()
            };
            let ended = if current.phase == Phase::Ended && !current.cancelled() {
                // A boot fence forbids process cleanup, not the completed
                // outcome: changing ProgramExited to MachineRestarted would
                // make node recovery start a shell the user already ended.
                if mine == *current {
                    Judgment::Ended(mine)
                } else {
                    match self.write_if_unchanged(current, &mine) {
                        Ok(()) => Judgment::Ended(mine),
                        Err(why) => Judgment::Unsettled(why),
                    }
                }
            } else {
                self.finish_record(
                    current,
                    mine,
                    End::new(
                        EndReason::MachineRestarted,
                        "the record is from an earlier boot of the machine",
                    ),
                )
            };
            // No process of another boot holds a lock in this one.
            self.remove_stale_socket(&pane, Duration::ZERO);
            ended
        } else if current.owner != self.owner {
            Judgment::OtherOwner(current.clone())
        } else if current.protocol < OLDEST_HOLDER_VERSION {
            Judgment::Unsupported(current.clone())
        } else if current.phase == Phase::Ended && current.cancelled() {
            let mut closing = current.clone();
            closing.phase = Phase::Closing;
            match self.write_if_unchanged(current, &closing) {
                Ok(()) => match closing
                    .holder
                    .map(|holder| (holder, self.holder_liveness(&pane, holder)))
                {
                    Some((holder, Liveness::Runs)) => self.end_closing(&pane, holder),
                    Some((_, Liveness::Unknown(why))) => self.unconfirmed(&closing, why),
                    _ => self.settle_lost(&closing),
                },
                Err(why) => Judgment::Unsettled(why),
            }
        } else if current.phase == Phase::Ended {
            self.end_unconfirmed_start(current);
            let gone = current
                .holder
                .is_none_or(|holder| self.holder_liveness(&pane, holder) == Liveness::Gone);
            self.remove_stale_socket(&pane, if gone { LOCK_RELEASE } else { Duration::ZERO });
            Judgment::Ended(current.clone())
        } else if matches!(current.phase, Phase::Reserved | Phase::Preparing)
            && current.holder.is_none()
            && current
                .reservation
                .as_ref()
                .is_some_and(|intent| intent.owner != owner.incarnation())
        {
            Judgment::Recoverable(current.clone())
        } else if current.phase == Phase::Reserved {
            // Accepted existence is not an expired attempt to start a holder.
            // Only explicit cancellation or a fenced recovery consumes it.
            Judgment::Starting(current.clone())
        } else {
            match current
                .holder
                .map(|holder| (holder, self.holder_liveness(&pane, holder)))
            {
                // A close a node asked for and did not see through.
                Some((holder, Liveness::Runs)) if current.phase == Phase::Closing => {
                    self.end_closing(&pane, holder)
                }
                Some((_, Liveness::Runs)) => Judgment::Alive(current.clone()),
                Some((_, Liveness::Unknown(why))) => self.unconfirmed(current, why),
                Some((_, Liveness::Gone)) => self.settle_lost(current),
                None if current.cancelled() => self.settle_lost(current),
                None => {
                    let age = record::now_unix_ms().saturating_sub(current.reserved_at_unix_ms);
                    if Duration::from_millis(age) < START_LIMIT {
                        Judgment::Starting(current.clone())
                    } else {
                        self.end_record(current, End::new(
                            EndReason::StartInterrupted,
                            "the start was reserved and no holder wrote itself in within its bound",
                        ))
                    }
                }
            }
        };
        if let Judgment::Ended(record) = &judgment
            && current.phase != Phase::Ended
        {
            self.emit(
                "pane_holder.ended",
                json!({
                    "pane": pane,
                    "incarnation": record.incarnation,
                    "holder": record.holder.map(|h| h.pid),
                    "reason": record.end.as_ref().map(|end| end.reason.name()),
                    "left": record.end.as_ref().map(|end| end.left.clone()),
                }),
            );
        }
        judgment
    }

    /// The record of a pane whose holder was asked to end and given its
    /// bound: ended, lost without writing its end, or still closing.
    fn after_close(&self, pane: &str, holder: Identity, refused: Option<String>) -> Judgment {
        match self.record(pane) {
            Ok(Some(after)) if after.phase == Phase::Ended && !after.cancelled() => {
                Judgment::Ended(after)
            }
            Ok(Some(after)) if self.holder_liveness(pane, holder) == Liveness::Gone => {
                self.settle_lost(&after)
            }
            Ok(Some(after)) => {
                let why = refused.unwrap_or_else(|| {
                    format!(
                        "it was asked to end and still runs after {} s",
                        CLOSE_LIMIT.as_secs()
                    )
                });
                let mut closing = after.clone();
                closing.phase = Phase::Closing;
                let mut end = closing
                    .end
                    .take()
                    .unwrap_or_else(|| End::new(EndReason::Terminated, &why));
                end.detail = why.clone();
                if !end.left.contains(&holder.pid) {
                    end.left.push(holder.pid);
                }
                closing.end = Some(end);
                match self.write_if_unchanged(&after, &closing) {
                    Ok(()) => Judgment::Closing(closing, why),
                    Err(why) => Judgment::Unsettled(why),
                }
            }
            Ok(None) => Judgment::Unsettled("the record was removed while it was settled".into()),
            Err(error) => Judgment::Unreadable(error.to_string()),
        }
    }

    /// A start given up on whose holder still runs, stuck before it read
    /// the record again: the record names it by pid and start time in this
    /// boot, so it is this node's to end.
    fn end_unconfirmed_start(&self, current: &PaneRecord) {
        let unconfirmed = current
            .end
            .as_ref()
            .is_some_and(|end| end.reason == EndReason::StartUnconfirmed);
        let this_boot = current.boot.is_none() || current.boot == self.boot;
        if !unconfirmed || !this_boot {
            return;
        }
        let Some(holder) = current
            .holder
            .filter(|holder| self.holder_liveness(&current.pane, *holder) == Liveness::Runs)
        else {
            return;
        };
        let left = end_holder_tree(holder, &self.socket(&current.pane))
            .err()
            .unwrap_or_default();
        self.emit(
            "pane_holder.unconfirmed_start_ended",
            json!({ "pane": current.pane, "incarnation": current.incarnation, "holder": holder.pid, "left": left }),
        );
    }

    /// A record whose holder ended without ending it: `holder_lost`; on Unix what its pane's session left is ended by the
    /// program's recorded identity (on Windows the holder's job ended it).
    fn settle_lost(&self, current: &PaneRecord) -> Judgment {
        // A holder that ended its pane since the record was read wrote why.
        match self.record(&current.pane) {
            Ok(Some(now)) if now.phase == Phase::Ended && !now.cancelled() => {
                return Judgment::Ended(now);
            }
            Ok(Some(now)) if now == *current => {}
            Ok(_) => return Judgment::Unsettled("the record changed while it was settled".into()),
            Err(error) => return Judgment::Unsettled(error.to_string()),
        }
        let mut end = End::new(
            EndReason::HolderLost,
            "the holder ended without saying why (killed or crashed)",
        );
        end_leftovers(current, &mut end);
        self.remove_stale_socket(&current.pane, LOCK_RELEASE);
        if end.left.is_empty() {
            self.end_record(current, end)
        } else {
            self.emit(
                "pane_holder.leftovers_unconfirmed",
                json!({ "pane": current.pane, "incarnation": current.incarnation, "left": end.left }),
            );
            let mut closing = current.clone();
            closing.phase = Phase::Closing;
            closing.end = Some(end);
            match self.write_if_unchanged(current, &closing) {
                Ok(()) => Judgment::LeftoversLeft(closing),
                Err(why) => Judgment::Unsettled(why),
            }
        }
    }

    /// Writes `current` as ended with `end`, if it has not changed since it
    /// was read, and answers its judgment.
    fn end_record(&self, current: &PaneRecord, end: End) -> Judgment {
        self.finish_record(current, current.clone(), end)
    }

    /// [`Self::end_record`] writing `base` ended in place of `current`, as
    /// long as the record is still `current`.
    fn finish_record(&self, current: &PaneRecord, base: PaneRecord, end: End) -> Judgment {
        let mut ended = base;
        ended.finish(end);
        // Every caller established that no holder of this boot remains and
        // completed its leftover cleanup before this exact-record CAS.
        ended.phase = Phase::Ended;
        match self.write_if_unchanged(current, &ended) {
            Ok(()) => Judgment::Ended(ended),
            Err(why) => Judgment::Unsettled(why),
        }
    }

    fn write_if_unchanged(&self, read: &PaneRecord, new: &PaneRecord) -> Result<(), String> {
        let path = layout::pane_record(&self.state_dir, &read.pane);
        let _lock = self.lock()?;
        match record::read(&path) {
            Ok(Some(now)) if now == *read => {
                self.write_record(new).map_err(|error| error.to_string())
            }
            Ok(_) => Err("the record changed while it was settled".to_owned()),
            Err(error) => Err(error.to_string()),
        }
    }

    fn socket(&self, pane: &str) -> PathBuf {
        layout::holder_socket(&self.state_dir, pane)
    }

    /// Whether `pane`'s holder `holder` runs, by the one judgment every
    /// reader of a record makes ([`Identity::judge_holder`]).
    fn holder_liveness(&self, pane: &str, holder: Identity) -> Liveness {
        #[cfg(test)]
        if let Some(why) = tests::unreadable(holder.pid) {
            return Liveness::Unknown(why).or_listener(&self.socket(pane));
        }
        holder.judge_holder(&self.socket(pane))
    }

    /// A record whose holder can be told neither running nor gone: kept as
    /// it is, never ended as lost, so its pane is not started a second
    /// holder while the first may run.
    fn unconfirmed(&self, current: &PaneRecord, why: String) -> Judgment {
        self.emit(
            "pane_holder.holder_unconfirmed",
            json!({
                "pane": current.pane,
                "incarnation": current.incarnation,
                "holder": current.holder.map(|holder| holder.pid),
                "why": why,
            }),
        );
        Judgment::Unconfirmed(current.clone(), why)
    }

    /// Removes the pane's socket when no listener holds it, waiting up to
    /// `wait` for the lock of a holder known to have ended.
    fn remove_stale_socket(&self, pane: &str, wait: Duration) {
        let socket = layout::holder_socket(&self.state_dir, pane);
        match hide_platform::ipc::remove_leftover(&socket, wait) {
            Ok(true) => self.emit("pane_holder.stale_socket_removed", json!({ "pane": pane })),
            Ok(false) => {}
            // Kept: a listener still answers or holds its lock, or the
            // system refused the removal; the next reconcile tries again.
            Err(error) => self.emit(
                "pane_holder.stale_socket_kept",
                json!({ "pane": pane, "error": error.to_string() }),
            ),
        }
    }

    /// Asks the holder at the pane's socket to end the pane, once that
    /// holder is `holder` (when the system names a connection's peer), and
    /// waits for its answer.
    fn terminate(&self, pane: &str, holder: Identity) -> Result<String, NotAsked> {
        let socket = layout::holder_socket(&self.state_dir, pane);
        let deadline = Instant::now() + CLOSE_LIMIT;
        loop {
            let (mut stream, _) = match hide_holder_protocol::open(
                &socket,
                Vec::new(),
                (Instant::now() + CONNECT_LIMIT).min(deadline),
            ) {
                Ok(opened) => opened,
                Err(OpenError::Io(error)) if unreachable(&error, &socket) => {
                    return Err(NotAsked::Unreachable(format!(
                        "nothing answers at its socket: {error}"
                    )));
                }
                Err(error) => return Err(NotAsked::Refused(error.to_string())),
            };
            if let Ok(peer) = stream.peer_pid()
                && peer != holder.pid
            {
                return Err(NotAsked::Unreachable(format!(
                    "its socket is held by {peer}, not {}",
                    holder.pid
                )));
            }
            let answer = match write_client(&mut stream, &ClientMessage::Terminate) {
                Ok(()) => {
                    stream.set_deadline(deadline);
                    loop {
                        match read_holder(&mut stream) {
                            Ok(HolderMessage::Closed(closed)) => {
                                break asked_to_end(closed.reason);
                            }
                            Ok(_) => {}
                            Err(error) => break dropped_connection(error),
                        }
                    }
                }
                Err(error) => dropped_connection(FrameError::Io(error)),
            };
            let why = match answer {
                Asked::Ended(reason) => return Ok(reason.name().to_owned()),
                Asked::Again(why) => why,
                Asked::Refused(why) => return Err(NotAsked::Refused(why)),
            };
            if Instant::now() >= deadline || holder.judge_holder(&socket) == Liveness::Gone {
                return Err(NotAsked::Refused(why));
            }
            self.emit(
                "pane_holder.terminate_again",
                json!({ "pane": pane, "holder": holder.pid, "why": why }),
            );
        }
    }

    /// Ends a closing pane's holder: asked over its socket, or, when nothing
    /// answers there for it, by its pids; then judges what is left.
    fn end_closing(&self, pane: &str, holder: Identity) -> Judgment {
        match self.terminate(pane, holder) {
            Ok(_) => {
                wait_gone(|| self.holder_liveness(pane, holder), CLOSE_LIMIT);
                self.after_close(pane, holder, None)
            }
            Err(NotAsked::Unreachable(why)) => {
                let left = end_holder_tree(holder, &self.socket(pane)).err();
                self.emit(
                    "pane_holder.closed_by_pids",
                    json!({ "pane": pane, "holder": holder.pid, "why": why, "left": left }),
                );
                let refused =
                    left.map(|left| format!("{why}; ending it by its pids left {left:?}"));
                self.after_close(pane, holder, refused)
            }
            Err(NotAsked::Refused(why)) => self.after_close(pane, holder, Some(why)),
        }
    }
}

/// A record file as read: the record, or why it cannot be.
type RecordRead = Result<PaneRecord, Unreadable>;

/// What a lock-free pre-scan found for one record file, paired with its
/// `(FileId, Stamp)` from the exact open handle that was read.
pub(super) struct StampedEntry {
    pub(super) id: hide_platform::fs::identity::FileId,
    pub(super) stamp: hide_platform::fs::identity::Stamp,
    pub(super) state: StampedState,
}

pub(super) enum StampedState {
    Ended(Option<(u64, u64)>),
    Live,
}

impl StampedEntry {
    pub(super) fn is_ended_for(&self, owner: &Owner) -> bool {
        match self.state {
            StampedState::Ended(Some((intent_owner, number))) => {
                !(intent_owner == owner.incarnation() && owner.request_pending(number))
            }
            StampedState::Ended(None) => true,
            StampedState::Live => false,
        }
    }
}

/// Outcome of checking outside `records/.lock` whether an earlier start of a
/// pane has finished stopping.
#[derive(Clone)]
pub(super) enum EarlierStop {
    Stopped,
    EarlierRuns(Vec<u32>),
    HolderUnconfirmed(String),
}

/// Why a holder was not asked to end over its socket.
enum NotAsked {
    /// Nothing listens at its socket, or another process does.
    Unreachable(String),
    /// It was reached and refused, answered out of protocol or did not say
    /// it ended.
    Refused(String),
}

/// What one ask of a holder to end a pane said.
enum Asked {
    /// The pane ended, with the reason the holder named.
    Ended(CloseReason),
    /// This ask is not the pane's end and the pane still runs: ask again.
    Again(String),
    /// The holder answered something this ask cannot retry: asking again
    /// sends the same bytes and is refused the same way.
    Refused(String),
}

/// The close reason a `Terminate` was answered with, read from what
/// [`CloseReason`] says each one means.
///
/// Every reason is named, so a new one stops this from compiling until
/// someone decides which it is.
///
/// - The pane went: the holder ended it as asked (`terminated`), its program
///   exited (`program_exited`), or it ended it and some of its processes
///   outlived the bound (`tree_end_unconfirmed`). That last one is a final
///   answer: the holder wrote the end, with the pids left, and exits, so
///   asking again finds nothing to ask. The caller reads the record, whose
///   end carries `left`, as it does for any other end.
/// - The pane runs on and the close was only the connection's: asking again
///   on a new connection can end it. A pane's terminal attaches as its close
///   is asked for, and the holder closes the connection that carried the
///   `Terminate` with `taken_over` before it reads the message; reading that
///   as the end reported a pane that still ran (with-hide/hide-private#912).
///   `released`, `size_invalid`, `resize_failed`, `input_failed` and
///   `input_queue_full` close the connection that sent the input, size or
///   release while the pane runs on, and a new connection that sends none of
///   them is answered. `hello_timeout` and `opening_full` closed it before
///   anything of it was read. `holder_failed` is both a connection the
///   holder could not serve and an end whose processes it could not end; a
///   holder that is ending answers a new connection from its record or is
///   unreachable, which ends the pane by its pids, so asking again is right
///   for either.
/// - The holder refused what this build sent, and the same bytes on a new
///   connection are refused the same way: `hello_invalid`,
///   `unsupported_version`, `frame_too_large`, `protocol_error`,
///   `ask_invalid` and `ask_failed`.
fn asked_to_end(reason: CloseReason) -> Asked {
    match reason {
        CloseReason::Terminated | CloseReason::ProgramExited | CloseReason::TreeEndUnconfirmed => {
            Asked::Ended(reason)
        }
        CloseReason::TakenOver
        | CloseReason::Released
        | CloseReason::SizeInvalid
        | CloseReason::ResizeFailed
        | CloseReason::InputFailed
        | CloseReason::InputQueueFull
        | CloseReason::HelloTimeout
        | CloseReason::OpeningFull
        | CloseReason::HolderFailed => Asked::Again(reason.name().to_owned()),
        CloseReason::HelloInvalid
        | CloseReason::UnsupportedVersion
        | CloseReason::FrameTooLarge
        | CloseReason::ProtocolError
        | CloseReason::AskInvalid
        | CloseReason::AskFailed => Asked::Refused(reason.name().to_owned()),
    }
}

/// What a connection that failed mid-ask says of the pane's end.
///
/// A holder closes a connection whose output it could not hand over with no
/// `Closed`, and a `Terminate` it had not read yet goes with that connection:
/// one that still runs is asked again on a new connection until the bound.
/// The same close is an end of the stream to a read, a broken pipe to the
/// write of a `Terminate` that came after it, and a reset where the holder
/// left that `Terminate` unread (with-hide/hide#3489).
/// Any other failure is the ask's.
fn dropped_connection(error: FrameError) -> Asked {
    use std::io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
    match error {
        FrameError::Io(error)
            if matches!(error.kind(), UnexpectedEof | BrokenPipe | ConnectionReset) =>
        {
            Asked::Again(error.to_string())
        }
        error => Asked::Refused(error.to_string()),
    }
}

/// When a start reached each of its steps, for its `pane_holder.started`
/// event: the version folder found or made, the record reserved under the
/// lock, then (in `start_holder`) the holder process started and its
/// `ready` read. A new tab or split on the core's own engine is answered
/// once the start returns, so these are where its time goes.
struct StartStages {
    begun: Instant,
    prepared: Duration,
    reserved: Duration,
}

/// `elapsed` in milliseconds to a tenth, as the diagnostics give times.
fn millis(elapsed: Duration) -> f64 {
    (elapsed.as_secs_f64() * 10_000.0).round() / 10.0
}

/// How an earlier start of a pane stands to a new start of it.
enum Earlier {
    /// It holds the pane's id: starting or running.
    Lives,
    /// It ended and nothing of it runs: its record goes.
    Over,
    /// It is closing, over but not written so, or something of it still
    /// runs.
    Unsettled,
    /// Its holder can be told neither running nor gone; why.
    Unconfirmed(String),
}

/// Whether `current` records that `holder` wrote itself in and moved past
/// reservation/preparation (including exiting on its own after running).
fn start_took_place(current: &PaneRecord, holder: Option<Identity>) -> bool {
    let written_in = current
        .holder
        .is_some_and(|named| holder.is_none_or(|holder| holder == named));
    let took_place = match current.phase {
        Phase::Reserved | Phase::Preparing => false,
        Phase::Running | Phase::Closing => true,
        Phase::Ended => !matches!(
            current.end.as_ref().map(|end| end.reason),
            Some(EndReason::StartFailed | EndReason::StartUnconfirmed)
        ),
    };
    written_in && took_place
}

/// What a start that did not say it was ready left in its record.
enum FailedStart {
    Recorded,
    /// The holder wrote itself running after all.
    Started(Box<PaneRecord>),
    Gone,
    /// Another start, or the holder's own end, holds the record now.
    MovedOn,
    Removed,
    /// Ended `start_unconfirmed` with this holder still running.
    Unconfirmed(Identity),
}

impl FailedStart {
    fn name(&self) -> &'static str {
        match self {
            Self::Started(_) => "started_late",
            Self::Gone => "record_gone",
            Self::MovedOn => "record_moved_on",
            Self::Removed => "removed",
            Self::Recorded => "recorded",
            Self::Unconfirmed(_) => "start_unconfirmed",
        }
    }
}

/// Whether nothing listens at `socket`: it is gone, or what is there is a
/// leftover no listener holds.
fn unreachable(error: &std::io::Error, socket: &Path) -> bool {
    match error.kind() {
        std::io::ErrorKind::NotFound => true,
        std::io::ErrorKind::ConnectionRefused => {
            // macOS refuses a live listener whose queue is full the same way.
            hide_platform::ipc::remove_leftover(socket, Duration::ZERO).is_ok()
        }
        _ => false,
    }
}

/// Ends a holder and its pane's tree by their pids: on Unix the holder's own
/// session and each session its children lead (the pane's program leads
/// one), whose members are found by their session id even once reparented;
/// on Windows the holder's tree, and its job ends the rest.
fn end_holder_tree(holder: Identity, socket: &Path) -> Result<(), Vec<u32>> {
    let liveness = || holder.judge_holder(socket);
    if liveness() == Liveness::Gone {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use hide_platform::process::{Session, SessionEnd};
        // A tree that cannot be read is not ended in part.
        let Ok(tree) = hide_platform::process::descendants(holder.pid) else {
            return Err(vec![holder.pid]);
        };
        let children: Vec<Identity> = tree
            .into_iter()
            .filter(|pid| hide_platform::process::parent_of(*pid).ok() == Some(holder.pid))
            .filter_map(Identity::of)
            .collect();
        let mut left = Vec::new();
        let mut end = |leader: Identity| match Session::left_by(leader.pid, leader.started)
            .and_then(|mut session| session.end(LEFTOVER_LIMIT))
        {
            Ok(SessionEnd::Ended) => {}
            Ok(SessionEnd::Unconfirmed { left: still }) => left.extend(still),
            Err(_) => left.push(leader.pid),
        };
        end(holder);
        for child in children {
            end(child);
        }
        if liveness() != Liveness::Gone {
            left.push(holder.pid);
        }
        left.sort_unstable();
        left.dedup();
        if left.is_empty() { Ok(()) } else { Err(left) }
    }
    #[cfg(windows)]
    {
        // A tree that cannot be read is not ended in part.
        let Ok(tree) = hide_platform::process::descendants(holder.pid) else {
            return Err(vec![holder.pid]);
        };
        let tree: Vec<Identity> = tree.into_iter().filter_map(Identity::of).collect();
        if liveness() == Liveness::Runs {
            let _ = hide_platform::process::kill_tree(holder.pid);
        }
        wait_gone(liveness, LEFTOVER_LIMIT);
        let mut left = Vec::new();
        if liveness() != Liveness::Gone {
            left.push(holder.pid);
        }
        for member in tree {
            wait_gone(|| member.judge(), LEFTOVER_LIMIT);
            if member.judge() != Liveness::Gone {
                left.push(member.pid);
            }
        }
        if left.is_empty() { Ok(()) } else { Err(left) }
    }
}

/// Ends what a lost holder's pane left and puts in `end` what is still
/// left: on Unix the program's session, found by the program's recorded pid
/// and start time.
#[cfg(unix)]
fn end_leftovers(current: &PaneRecord, end: &mut End) {
    use hide_platform::process::{Session, SessionEnd};
    let Some(program) = current.program else {
        return;
    };
    match Session::left_by(program.pid, program.started)
        .and_then(|mut session| session.end(LEFTOVER_LIMIT))
    {
        Ok(SessionEnd::Ended) => {}
        Ok(SessionEnd::Unconfirmed { left }) => end.left = left,
        Err(error) => {
            end.detail = format!("{}; what it left could not be ended: {error}", end.detail);
            end.left = vec![program.pid];
        }
    }
}

/// On Windows the holder's kill-on-close job ended its pane with it.
#[cfg(windows)]
fn end_leftovers(_current: &PaneRecord, _end: &mut End) {}

/// Waits up to `limit` for `judge` to say the process is gone; one it
/// cannot tell is waited for to the end.
#[allow(clippy::disallowed_methods)] // a production wait for a process, bounded
fn wait_gone(judge: impl Fn() -> Liveness, limit: Duration) {
    let deadline = Instant::now() + limit;
    while judge() != Liveness::Gone && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Sends `event` with `fields` to `sink`, naming the state folder.
fn emit(sink: Sink, state_dir: &Path, event: &str, fields: serde_json::Value) {
    let mut value = json!({ "event": event, "state_dir": state_dir });
    if let (Some(target), Some(fields)) = (value.as_object_mut(), fields.as_object()) {
        target.extend(fields.clone());
    }
    sink(value);
}

/// Whose name the holder of a folder `reservation` just made answers macOS's
/// consent under, for the log; `None` for a folder found.
fn identity_said(reservation: &holders::Reservation) -> Option<serde_json::Value> {
    let given = reservation.made.as_ref()?;
    let folder = reservation
        .dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    Some(json!({
        "folder": folder,
        "state": given.state(),
        "reason": given.reason(),
        "detail": given.detail(),
    }))
}

/// Starts `command`, the holder `program`, as a resident child lent the pipe
/// it reports its start on, and answers it with the end [`first_line`]
/// reads.
fn start_reporting(
    command: &ResidentCommand,
    program: &Path,
) -> Result<(Resident, std::io::PipeReader), String> {
    let (reader, writer) = std::io::pipe().map_err(|error| format!("the report pipe: {error}"))?;
    #[cfg(unix)]
    let lent = [std::os::fd::AsFd::as_fd(&writer)];
    #[cfg(windows)]
    let lent = [std::os::windows::io::AsHandle::as_handle(&writer)];
    let resident = start_resident(command, &lent)
        .map_err(|error| format!("{} could not start: {error}", program.display()))?;
    Ok((resident, reader))
}

/// The first line `reader` gives within `limit`, without its line end.
/// What a holder's report pipe gave within a start's bound.
#[derive(Debug)]
enum Report {
    /// Its first line: `ready ...` or `failed <reason>`.
    Line(String),
    /// The pipe closed with no line: the holder ended before it said
    /// anything, which is not the same failure as a holder still silent.
    Closed,
    /// The pipe could not be read.
    Unreadable(std::io::Error),
    /// Nothing within the bound.
    Silent,
}

fn first_line(reader: impl std::io::Read + Send + 'static, limit: Duration) -> Report {
    let (sender, heard) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let report = match BufReader::new(reader).read_line(&mut line) {
            Ok(0) => Report::Closed,
            Ok(_) => Report::Line(line.trim().to_owned()),
            Err(error) => Report::Unreadable(error),
        };
        let _ = sender.send(report);
    });
    match heard.recv_timeout(limit) {
        Ok(report) => report,
        Err(mpsc::RecvTimeoutError::Timeout) => Report::Silent,
        Err(mpsc::RecvTimeoutError::Disconnected) => Report::Unreadable(std::io::Error::other(
            "the thread reading the report ended without an answer",
        )),
    }
}

/// This boot of the machine, as a record names the one it was made in;
/// `None` where the system names none.
fn this_boot() -> Result<Option<String>, String> {
    match hide_platform::process::boot_id() {
        Ok(boot) => Ok(Some(boot)),
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => Ok(None),
        Err(error) => Err(format!("this boot could not be named: {error}")),
    }
}

/// The state folder's identity as a record's owner: the folder's volume and
/// number, which a rename keeps and a copy does not.
fn owner_of(state_dir: &Path) -> Result<String, String> {
    let id = hide_platform::fs::identity::file_id(state_dir)
        .map_err(|error| format!("{} could not be named: {error}", state_dir.display()))?;
    Ok(format!("{:x}:{:x}", id.volume(), id.index()))
}

/// A digest of what a start runs: the program and its words, the working
/// folder and the environment it adds, each with its length.
fn spec_of(request: &StartRequest) -> String {
    let mut digest = Sha256::new();
    let mut add = |bytes: &[u8]| {
        digest.update((bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
    };
    add(b"program");
    for word in &request.program {
        add(word.as_encoded_bytes());
    }
    add(b"cwd");
    add(request.cwd.as_os_str().as_encoded_bytes());
    add(b"env");
    for (key, value) in &request.env {
        add(key.as_encoded_bytes());
        add(value.as_encoded_bytes());
    }
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet(_: serde_json::Value) {}

    /// A process standing in for a holder: this test's own child, ended
    /// through its handle however the test ends.
    struct StandIn(std::process::Child);

    impl StandIn {
        fn start() -> Self {
            #[cfg(unix)]
            let child = std::process::Command::new("/bin/sleep").arg("60").spawn();
            #[cfg(windows)]
            let child = std::process::Command::new(
                std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()),
            )
            .args(["/d", "/c", "ping -n 60 127.0.0.1 >NUL"])
            .spawn();
            Self(child.unwrap())
        }

        fn identity(&self) -> Identity {
            Identity::of(self.0.id()).expect("the stand-in runs")
        }
    }

    impl Drop for StandIn {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Pids the system is taken to refuse to describe, as Windows refuses a
    /// process of another account or an elevated one; see
    /// [`Panes::holder_liveness`]. Each test names its own pids.
    static UNREADABLE: Mutex<BTreeMap<u32, String>> = Mutex::new(BTreeMap::new());

    pub(super) fn unreadable(pid: u32) -> Option<String> {
        UNREADABLE.lock().unwrap().get(&pid).cloned()
    }

    /// Makes the system refuse to describe `pid` for the rest of the run.
    pub(super) fn refuse_to_describe(pid: u32) {
        UNREADABLE.lock().unwrap().insert(
            pid,
            format!("process {pid} cannot be read: Access is denied"),
        );
    }

    thread_local! {
        static ON_LOCK_TIMEOUT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            const { std::cell::RefCell::new(None) };
        static BEFORE_PRUNE_LOCK: std::cell::RefCell<Option<Box<dyn FnOnce()>>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(super) fn set_on_lock_timeout(hook: Option<Box<dyn FnOnce()>>) {
        ON_LOCK_TIMEOUT.with(|slot| *slot.borrow_mut() = hook);
    }

    pub(super) fn on_lock_timeout() {
        if let Some(hook) = ON_LOCK_TIMEOUT.with(|slot| slot.borrow_mut().take()) {
            hook();
        }
    }

    pub(super) fn set_before_prune_lock(hook: Option<Box<dyn FnOnce()>>) {
        BEFORE_PRUNE_LOCK.with(|slot| *slot.borrow_mut() = hook);
    }

    pub(super) fn on_before_prune_lock() {
        if let Some(hook) = BEFORE_PRUNE_LOCK.with(|slot| slot.borrow_mut().take()) {
            hook();
        }
    }

    fn reserved(panes: &Panes, holder: Option<Identity>, phase: Phase) -> PaneRecord {
        PaneRecord {
            format: RECORD_FORMAT,
            pane: "p1".to_owned(),
            owner: panes.owner().to_owned(),
            incarnation: 7,
            phase,
            protocol: PROTOCOL_VERSION,
            version_folder: String::new(),
            spec: String::new(),
            reservation: None,
            reserved_at_unix_ms: record::now_unix_ms(),
            boot: panes.boot.clone(),
            holder,
            program: None,
            end: None,
        }
    }

    #[test]
    fn a_report_pipe_that_closes_with_no_line_reads_as_ended_not_as_silent() {
        let limit = Duration::from_millis(200);
        assert!(matches!(
            first_line(std::io::empty(), limit),
            Report::Closed
        ));
        assert!(matches!(
            first_line(&b"ready holder=1\n"[..], limit),
            Report::Line(line) if line == "ready holder=1"
        ));
        let (reader, writer) = std::io::pipe().unwrap();
        assert!(matches!(first_line(reader, limit), Report::Silent));
        drop(writer);
    }

    /// Only a holder that still runs for a pane that has not ended is
    /// named: an ended pane's holder, and one whose process is gone, hold
    /// no caller.
    #[test]
    fn only_a_running_holder_of_a_pane_that_has_not_ended_is_live() {
        let home = crate::short_tempdir();
        let state = home.path().join("s");
        assert!(live_holders(&state).is_empty(), "no folder holds no pane");
        let panes = Panes::open(home.path(), &state, quiet).unwrap();
        let stand_in = StandIn::start();
        let holder = stand_in.identity();
        let write = |pane: &str, holder: Identity, phase: Phase| {
            let mut record = reserved(&panes, Some(holder), phase);
            record.pane = pane.to_owned();
            record::write(&layout::pane_record(&state, pane), &record).unwrap();
        };
        write("p1", holder, Phase::Running);
        write("p2", holder, Phase::Ended);
        let gone = Identity {
            pid: holder.pid,
            started: holder.started + 1,
        };
        write("p3", gone, Phase::Running);
        assert_eq!(live_holders(&state), vec![holder.pid]);
    }

    /// The word stays with its first time while the same program says the
    /// same, and goes once its pane runs no more.
    #[test]
    fn what_a_pane_shows_is_kept_until_another_word_or_the_panes_end() {
        let home = crate::short_tempdir();
        let state = home.path().join("s");
        let panes = Panes::open(home.path(), &state, quiet).unwrap();
        let stand_in = StandIn::start();
        let write = |pane: &str, phase: Phase| {
            let mut record = reserved(&panes, None, phase);
            record.pane = holder_pane(pane);
            record.program = Some(stand_in.identity());
            record::write(&layout::pane_record(&state, &record.pane), &record).unwrap();
        };
        write("w1:p1", Phase::Running);
        write("w1:p2", Phase::Running);
        let shown = |session: &str, at_unix_ms, pid| Shown {
            session: session.to_owned(),
            at_unix_ms,
            pid,
            started: 1,
        };
        let kept = |pane: &str| {
            let running = running_panes(&state);
            running
                .into_iter()
                .find(|one| one.pane == pane)
                .unwrap()
                .shown
        };
        assert_eq!(kept("w1:p1"), None);
        note_shown(&state, "w1:p2", &shown("other", 1, 7)).unwrap();
        note_shown(&state, "w1:p1", &shown("one", 1, 7)).unwrap();
        note_shown(&state, "w1:p1", &shown("one", 2, 7)).unwrap();
        assert_eq!(kept("w1:p1"), Some(shown("one", 1, 7)));
        assert_eq!(kept("w1:p2"), Some(shown("other", 1, 7)));
        for next in [shown("two", 3, 7), shown("two", 4, 8)] {
            note_shown(&state, "w1:p1", &next).unwrap();
            assert_eq!(kept("w1:p1"), Some(next));
        }
        write("w1:p2", Phase::Ended);
        note_shown(&state, "w1:p1", &shown("three", 5, 8)).unwrap();
        assert!(!layout::pane_shown(&state, &holder_pane("w1:p2")).exists());
        assert!(layout::pane_shown(&state, &holder_pane("w1:p1")).exists());
    }

    #[test]
    fn a_holder_that_wrote_itself_running_after_the_bound_is_taken_as_started() {
        let home = crate::short_tempdir();
        let panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        let stand_in = StandIn::start();
        let holder = stand_in.identity();
        let running = reserved(&panes, Some(holder), Phase::Running);
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &running).unwrap();

        let answer = panes.settle_failed_start(
            &reserved(&panes, None, Phase::Preparing),
            Some(holder),
            "the holder said nothing".to_owned(),
        );
        assert!(
            matches!(&answer, Ok(record) if record.phase == Phase::Running),
            "{answer:?}"
        );
        assert_eq!(panes.record("p1").unwrap(), Some(running));
        assert!(holder.judge() == Liveness::Runs);
    }

    #[test]
    fn cancellation_from_another_boot_never_ends_a_current_process() {
        for close_directly in [false, true] {
            let home = crate::short_tempdir();
            let mut panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
            panes.boot = Some("current-boot".to_owned());
            let owner = panes.acquire(Duration::ZERO).unwrap();
            let stand_in = StandIn::start();
            let holder = stand_in.identity();
            let mut current = reserved(&panes, Some(holder), Phase::Ended);
            current.boot = Some("previous-boot".to_owned());
            current.reservation = Some(
                serde_json::from_value(json!({
                    "owner": owner.incarnation(), "request": "a".repeat(64),
                    "cwd": hide_platform::path::to_wire(home.path()).unwrap(), "cancelled": true,
                }))
                .unwrap(),
            );
            current.end = Some(End::new(
                EndReason::Terminated,
                "previous boot cancellation",
            ));
            record::write(&layout::pane_record(&panes.state_dir, "p1"), &current).unwrap();
            let ended = if close_directly {
                panes.close(&owner, "p1").unwrap()
            } else {
                let Judgment::Ended(ended) = panes.judge(&owner, &current) else {
                    panic!("the previous boot did not settle without cleanup");
                };
                ended
            };
            assert_eq!(ended.phase, Phase::Ended);
            assert!(ended.cancelled());
            assert!(
                holder.judge() == Liveness::Runs,
                "a previous boot does not own this process"
            );
        }
    }

    /// 2026-11-06: macOS numbered the state folder's volume anew after a
    /// reboot, so every record named another owner and was left unjudged;
    /// the restore took the panes as running and started none. A record of
    /// an earlier boot is settled as this folder's whatever owner it names,
    /// and a process of this boot that reuses its pid is left alone.
    #[test]
    fn a_record_of_an_earlier_boot_is_settled_here_whatever_owner_it_names() {
        let home = crate::short_tempdir();
        let mut panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        panes.boot = Some("current-boot".to_owned());
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let stand_in = StandIn::start();
        let holder = stand_in.identity();
        let mut earlier = reserved(&panes, Some(holder), Phase::Running);
        earlier.boot = Some("previous-boot".to_owned());
        earlier.owner = "1000012:12a9ed47".to_owned();
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &earlier).unwrap();

        let found = panes.reconcile(&owner, Duration::from_secs(5));
        let Some(Judgment::Ended(ended)) = found.panes.get("p1") else {
            panic!("the earlier boot's record was not settled: {found:?}");
        };
        assert_eq!(
            ended.end.as_ref().unwrap().reason,
            EndReason::MachineRestarted
        );
        let kept = panes.record("p1").unwrap().unwrap();
        assert_eq!(kept.owner, panes.owner(), "the record is this folder's now");
        assert_eq!(kept.phase, Phase::Ended);
        assert!(
            holder.judge() == Liveness::Runs,
            "a process of this boot is not the record's"
        );
    }

    /// A replacement that finds its record gone starts afresh, so a record
    /// whose holder is gone but whose pane left processes running is never
    /// dropped by the ended-record cap nor forgotten: dropping it would let
    /// a restart run a second shell beside them.
    #[test]
    fn an_ended_record_whose_pane_left_processes_running_is_neither_dropped_nor_forgotten() {
        let home = crate::short_tempdir();
        let panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let stand_in = StandIn::start();
        let survivor = stand_in.identity().pid;
        let write = |pane: &str, at: u64, left: Vec<u32>| {
            let mut ended = reserved(&panes, None, Phase::Ended);
            ended.pane = pane.to_owned();
            let mut end = End::new(EndReason::HolderFailed, "test");
            end.at_unix_ms = at;
            end.left = left;
            ended.end = Some(end);
            record::write(&layout::pane_record(&panes.state_dir, pane), &ended).unwrap();
        };
        write("left", 1, vec![survivor]);
        // Its program is gone, so its session reads empty or not at all; the
        // survivor its end names keeps the record either way.
        let gone = StandIn::start();
        let program = gone.identity();
        drop(gone);
        let mut left = panes.record("left").unwrap().unwrap();
        left.program = Some(program);
        record::write(&layout::pane_record(&panes.state_dir, "left"), &left).unwrap();
        for n in 0..ENDED_KEPT {
            write(&format!("e{n}"), 2 + n as u64, Vec::new());
        }

        panes.prune_ended(&owner);
        assert_eq!(panes.live().unwrap(), 0);
        assert!(
            panes.record("left").unwrap().is_some(),
            "dropped over a survivor"
        );
        assert!(
            panes.record("e0").unwrap().is_some(),
            "kept past the cap, as a running holder's record is"
        );
        assert!(matches!(
            panes.forget(&owner, "left"),
            Err(ForgetRefusal::ProcessesRun(pids)) if pids == vec![survivor]
        ));
        drop(stand_in);
        panes.forget(&owner, "left").unwrap();
        assert!(panes.record("left").unwrap().is_none());
    }

    #[test]
    fn cancellation_never_records_completion_before_the_live_holder_leaves() {
        for cleanup_refused in [false, true] {
            let home = crate::short_tempdir();
            let panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
            let owner = panes.acquire(Duration::ZERO).unwrap();
            let stand_in = StandIn::start();
            let holder = stand_in.identity();
            let mut current = reserved(&panes, Some(holder), Phase::Ended);
            current.reservation = Some(
                serde_json::from_value(json!({
                    "owner": owner.incarnation(), "request": "a".repeat(64),
                    "cwd": hide_platform::path::to_wire(home.path()).unwrap(), "cancelled": false,
                }))
                .unwrap(),
            );
            current.end = Some(End::new(
                EndReason::ProgramExited,
                "the holder has not left yet",
            ));
            // Exactly the close decision, committed before cleanup can run.
            {
                let _lock = panes.lock().unwrap();
                panes.prepare_close(&mut current);
                record::write(&layout::pane_record(&panes.state_dir, "p1"), &current).unwrap();
            }
            assert_eq!(current.phase, Phase::Closing);
            assert!(holder.judge() == Liveness::Runs);
            if cleanup_refused {
                // Inject a cleanup refusal at its production result boundary;
                // the actual stand-in stays alive and must never be closed.
                assert!(matches!(
                    panes.after_close(
                        "p1",
                        holder,
                        Some("cleanup could not be confirmed".to_owned())
                    ),
                    Judgment::Closing(_, _)
                ));
                let pending = panes.record("p1").unwrap().unwrap();
                assert_eq!(pending.phase, Phase::Closing);
                assert!(pending.end.unwrap().left.contains(&holder.pid));
            }
            // The previous connection can disappear at either boundary. Its
            // successor must finish the actual process before reporting ended.
            drop(owner);
            let owner = panes.acquire(Duration::ZERO).unwrap();
            let current = panes.record("p1").unwrap().unwrap();
            let Judgment::Ended(ended) = panes.judge(&owner, &current) else {
                panic!("the successor did not finish the cancelled holder");
            };
            assert!(holder.judge() == Liveness::Gone);
            assert_eq!(ended.end.unwrap().reason, EndReason::Terminated);
        }
    }

    /// with-hide/hide-private#912: a pane's terminal attaches as its close is
    /// asked for, and the holder closes the connection that carried the
    /// `Terminate` with `taken_over` before reading it. That close says the
    /// connection was replaced, not that the pane ended: asking again is the
    /// only answer that can end it, and reading the close as the end left a
    /// running holder behind a close reported as done.
    ///
    /// Each reason's class is what `hide_holder_protocol::CloseReason` says it
    /// means, not what `asked_to_end` returns. The table has to name every
    /// reason, so one added to the protocol fails here until it is read.
    #[test]
    fn every_close_reason_is_read_as_the_protocol_says_it_means() {
        #[derive(Debug, PartialEq)]
        enum Class {
            /// "ended whole", "exited on its own", or an end some of its
            /// processes outlived: the pane went, and the holder is done.
            Ended,
            /// Only this connection closed and the pane runs on.
            Again,
            /// The same bytes are refused the same way.
            Refused,
        }
        use CloseReason::*;
        let table = [
            (Terminated, Class::Ended),
            (ProgramExited, Class::Ended),
            (TreeEndUnconfirmed, Class::Ended),
            (Released, Class::Again),
            (TakenOver, Class::Again),
            (HelloTimeout, Class::Again),
            (InputQueueFull, Class::Again),
            (SizeInvalid, Class::Again),
            (HolderFailed, Class::Again),
            (InputFailed, Class::Again),
            (ResizeFailed, Class::Again),
            (OpeningFull, Class::Again),
            (HelloInvalid, Class::Refused),
            (UnsupportedVersion, Class::Refused),
            (FrameTooLarge, Class::Refused),
            (ProtocolError, Class::Refused),
            (AskInvalid, Class::Refused),
            (AskFailed, Class::Refused),
        ];
        let named: Vec<_> = table.iter().map(|(reason, _)| *reason).collect();
        for reason in CloseReason::ALL {
            assert_eq!(
                named.iter().filter(|named| **named == reason).count(),
                1,
                "{reason:?} is not named exactly once"
            );
        }
        assert_eq!(named.len(), CloseReason::ALL.len());
        for (reason, expected) in table {
            let read = match asked_to_end(reason) {
                Asked::Ended(ended) => {
                    assert_eq!(ended, reason, "{reason:?} ended as another reason");
                    Class::Ended
                }
                Asked::Again(why) => {
                    assert_eq!(why, reason.name(), "{reason:?}");
                    Class::Again
                }
                Asked::Refused(why) => {
                    assert_eq!(why, reason.name(), "{reason:?}");
                    Class::Refused
                }
            };
            assert_eq!(read, expected, "{reason:?}");
        }
    }

    /// A holder that dropped the connection may not have read the ask: it
    /// goes again, and a failure that says anything else does not.
    #[test]
    fn a_dropped_connection_asks_again_and_any_other_failure_does_not() {
        use std::io::ErrorKind::{BrokenPipe, ConnectionReset, UnexpectedEof};
        for closed in [UnexpectedEof, BrokenPipe, ConnectionReset] {
            assert!(
                matches!(
                    dropped_connection(FrameError::Io(closed.into())),
                    Asked::Again(_)
                ),
                "{closed:?}"
            );
        }
        assert!(matches!(
            dropped_connection(FrameError::Malformed("not this build's".to_owned())),
            Asked::Refused(_)
        ));
    }

    #[test]
    fn a_start_given_up_on_is_recorded_and_its_holder_ended() {
        let home = crate::short_tempdir();
        let panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        let mut stand_in = StandIn::start();
        let holder = stand_in.identity();
        let preparing = reserved(&panes, Some(holder), Phase::Preparing);
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &preparing).unwrap();

        let answer = panes.settle_failed_start(
            &preparing,
            Some(holder),
            "the holder said nothing".to_owned(),
        );
        assert!(
            matches!(answer, Err(StartRefusal::Uncertain(_))),
            "{answer:?}"
        );
        let ended = panes.record("p1").unwrap().unwrap();
        assert_eq!(ended.phase, Phase::Ended);
        assert_eq!(
            ended.end.map(|end| end.reason),
            Some(EndReason::StartUnconfirmed)
        );
        // Ended, so its parent can collect it at once.
        let status = stand_in.0.wait().unwrap();
        assert!(!status.success(), "{status:?}");
    }

    #[test]
    fn confirmed_failed_start_outcomes_are_definite_failures() {
        let home = crate::short_tempdir();
        let panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let digest = "a".repeat(64);
        let gone_holder = {
            let mut stand_in = StandIn::start();
            let id = stand_in.identity();
            let _ = stand_in.0.kill();
            let _ = stand_in.0.wait();
            id
        };

        // 1) Format-2 reservation in Preparing with gone holder -> Recorded -> definite Failed.
        let mut preparing = reserved(&panes, Some(gone_holder), Phase::Preparing);
        preparing.reservation = Some(record::Reservation {
            owner: 1,
            request: digest.clone(),
            cwd: cwd.clone(),
            cancelled: false,
            number: 1,
        });
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &preparing).unwrap();
        let err = panes
            .settle_failed_start(&preparing, Some(gone_holder), "holder failed".to_owned())
            .unwrap_err();
        assert!(matches!(err, StartRefusal::Failed(_)), "{err:?}");
        let on_disk = panes.record("p1").unwrap().unwrap();
        assert_eq!(on_disk.phase, Phase::Ended);
        assert_eq!(
            on_disk.end.as_ref().map(|end| end.reason),
            Some(EndReason::StartFailed)
        );

        // 2) Format-2 reservation already written Ended(StartFailed) by the holder itself,
        //    with the holder gone -> Recorded -> definite Failed (not MovedOn/Uncertain).
        let err = panes
            .settle_failed_start(&preparing, Some(gone_holder), "holder failed".to_owned())
            .unwrap_err();
        assert!(matches!(err, StartRefusal::Failed(_)), "{err:?}");

        // 3) Legacy record (reservation: None) with gone holder -> Removed -> definite Failed.
        let legacy = reserved(&panes, Some(gone_holder), Phase::Preparing);
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &legacy).unwrap();
        let err = panes
            .settle_failed_start(&legacy, Some(gone_holder), "legacy failed".to_owned())
            .unwrap_err();
        assert!(matches!(err, StartRefusal::Failed(_)), "{err:?}");
        assert!(panes.record("p1").unwrap().is_none());

        // 4) Record already gone and holder gone -> Gone -> definite Failed.
        let err = panes
            .settle_failed_start(&preparing, Some(gone_holder), "gone failed".to_owned())
            .unwrap_err();
        assert!(matches!(err, StartRefusal::Failed(_)), "{err:?}");

        // 5) Record gone while holder still runs -> Uncertain and ends the holder.
        let mut live = StandIn::start();
        let live_id = live.identity();
        let err = panes
            .settle_failed_start(&preparing, Some(live_id), "live while gone".to_owned())
            .unwrap_err();
        assert!(matches!(err, StartRefusal::Uncertain(_)), "{err:?}");
        let status = live.0.wait().unwrap();
        assert!(!status.success(), "{status:?}");
    }

    /// Another program holds the pane's record, so a failed start cannot be
    /// written into it: the caller still hears the start failed, since its
    /// holder is gone, and not that its outcome is unknown, which leaves the
    /// pane on the screen (with-hide/hide#3847).
    #[test]
    fn a_start_whose_holder_ended_is_a_definite_failure_though_its_record_is_held() {
        let home = crate::short_tempdir();
        let mut panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        panes.lock_wait = Duration::from_millis(20);
        let mut stand_in = StandIn::start();
        let holder = stand_in.identity();
        stand_in.0.kill().unwrap();
        stand_in.0.wait().unwrap();
        let preparing = reserved(&panes, None, Phase::Preparing);
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &preparing).unwrap();

        let held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
            .unwrap()
            .expect("the test holds the records lock");
        for holder in [None, Some(holder)] {
            let answer = panes.settle_failed_start(&preparing, holder, "no terminal".to_owned());
            assert!(
                matches!(&answer, Err(StartRefusal::Failed(why)) if why == "no terminal"),
                "{answer:?}"
            );
        }
        drop(held);
    }

    #[test]
    fn settle_failed_start_lock_timeout_still_ends_an_orphan_holder() {
        let home = crate::short_tempdir();
        let mut panes = Panes::open(home.path(), &home.path().join("s"), quiet).unwrap();
        panes.lock_wait = Duration::from_millis(20);
        let mut stand_in = StandIn::start();
        let holder = stand_in.identity();
        let preparing = reserved(&panes, Some(holder), Phase::Preparing);
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &preparing).unwrap();

        let held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
            .unwrap()
            .expect("the test holds the records lock");
        let answer = panes.settle_failed_start(
            &preparing,
            Some(holder),
            "the holder said nothing".to_owned(),
        );
        drop(held);
        assert!(
            matches!(answer, Err(StartRefusal::Uncertain(_))),
            "{answer:?}"
        );
        // Even though the lock timed out, the orphan holder was still ended.
        let status = stand_in.0.wait().unwrap();
        assert!(!status.success(), "{status:?}");
    }
}
