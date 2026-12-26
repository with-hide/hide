//! Facts a Claude, Codex, Pi or omp session file yields from its own bytes,
//! kept while the file's stamp holds.
//!
//! The catalog lists every session on each call, and each project's read
//! and each memory pass make that call, so an unchanged transcript would be
//! opened and parsed again every time. A Claude or Codex file whose stamp
//! moved is read on from where its last read stopped (`catalog::Transcript`),
//! a Pi or omp file is read whole again; a file whose stamp cannot be read is
//! read whole and nothing is kept. What does not follow from a file's bytes,
//! whether a Pi or omp file may still be listed as the session it names, is
//! never kept: the caller proves it each time ([`session`]'s `holds`).
//! Entries whose file
//! left the listing of their home are dropped, so a home holds no more files
//! than that listing's own `SESSION_DISCOVERY_LIMIT` cap admits per store.

use crate::Agent;
use crate::catalog::{HeaderError, ProjectSession, SessionAvailability, Transcript};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

type Kept<T> = Mutex<HashMap<PathBuf, (String, T)>>;

static HEADERS: OnceLock<Kept<Result<Option<PathBuf>, HeaderError>>> = OnceLock::new();
static SESSIONS: OnceLock<Kept<Option<Listed>>> = OnceLock::new();

/// A transcript's listed facts and where its read stopped; `None` for a file
/// the listing answers without reading it (one past the size cap) and for a
/// Pi or omp file, which is never read on.
pub(crate) type Listed = (ProjectSession, Option<Transcript>);

/// Whether a session's facts come from its own file alone, so its stamp
/// says whether they are current. Grok's title and checkout are in a file
/// beside it, and Antigravity's and Cursor's in a database only a read
/// proves, so theirs are read each time.
pub(crate) fn keeps(agent: Agent) -> bool {
    matches!(agent, Agent::Claude | Agent::Codex | Agent::Pi | Agent::Omp)
}

/// The working directory a file's header names, or the reason its header
/// is refused by rule, kept while `path` holds `stamp`. Only a header that
/// named a directory or was refused for its bytes is kept: a file that could
/// not be read, or named none yet, is read again on the next listing.
pub(crate) fn header_cwd(
    path: &Path,
    stamp: Option<String>,
    read: impl FnOnce() -> Result<Option<PathBuf>, HeaderError>,
) -> Result<Option<PathBuf>, HeaderError> {
    fetch(
        &HEADERS,
        path,
        stamp,
        |_| true,
        |_| read(),
        |cwd| matches!(cwd, Ok(Some(_)) | Err(HeaderError::Refused(_))),
    )
}

/// The listed facts of a session file, kept while `path` holds `stamp`, or
/// `None` when `read` lists no session. Kept facts answer only while `holds`
/// says they may; otherwise the file is read again. When the stamp moved, `read` is handed what the file's last read kept, so
/// it reads on from there. Only facts derived from bytes that were read are
/// kept: an `Unavailable` answer from a failed open, read or metadata call is
/// read again, from the start, on the next listing.
pub(crate) fn session(
    path: &Path,
    stamp: Option<String>,
    holds: impl FnOnce(&ProjectSession) -> bool,
    read: impl FnOnce(Option<Listed>) -> Option<Listed>,
) -> Option<ProjectSession> {
    fetch(
        &SESSIONS,
        path,
        stamp,
        |kept| kept.as_ref().is_some_and(|(session, _)| holds(session)),
        |earlier| read(earlier.flatten()),
        |listed| listed.as_ref().is_some_and(|(session, _)| settled(session)),
    )
    .map(|(session, _)| session)
}

/// Whether a session's answer follows from its bytes alone: readable, or a
/// file whose size or content the reader refused by rule.
fn settled(session: &ProjectSession) -> bool {
    match &session.availability {
        SessionAvailability::Available => true,
        SessionAvailability::Unavailable { reason } => {
            reason == "session_too_large" || reason == "session_malformed"
        }
    }
}

/// Drops the kept files under `under` (a home, or one agent's session
/// folder) that its listing no longer names. Entries elsewhere stay, so two
/// listings of different homes, or of two agents' folders, do not evict
/// each other's facts.
pub(crate) fn retain(under: &Path, listed: &HashSet<PathBuf>) {
    let gone = |path: &PathBuf| path.starts_with(under) && !listed.contains(path);
    if let Some(kept) = HEADERS.get() {
        lock(kept).retain(|path, _| !gone(path));
    }
    if let Some(kept) = SESSIONS.get() {
        lock(kept).retain(|path, _| !gone(path));
    }
}

/// The value kept for `path` while it holds `stamp` and `holds` accepts it;
/// otherwise `read`'s answer, which is handed the value kept before. Neither
/// runs under the map's lock.
fn fetch<T: Clone>(
    kept: &OnceLock<Kept<T>>,
    path: &Path,
    stamp: Option<String>,
    holds: impl FnOnce(&T) -> bool,
    read: impl FnOnce(Option<T>) -> T,
    keep: impl FnOnce(&T) -> bool,
) -> T {
    let Some(stamp) = stamp else {
        return read(None);
    };
    let kept = kept.get_or_init(|| Mutex::new(HashMap::new()));
    let earlier = lock(kept).get(path).cloned();
    let earlier = match earlier {
        Some((held, value)) if held == stamp && holds(&value) => return value,
        earlier => earlier.map(|(_, value)| value),
    };
    let value = read(earlier);
    if keep(&value) {
        lock(kept).insert(path.to_path_buf(), (stamp, value.clone()));
    } else {
        lock(kept).remove(path);
    }
    value
}

/// The kept header and session counts under `home`, for the tests that
/// check the listing's pruning.
#[cfg(test)]
pub(crate) fn kept(home: &Path) -> (usize, usize) {
    (count_under(&HEADERS, home), count_under(&SESSIONS, home))
}

#[cfg(test)]
fn count_under<T>(kept: &OnceLock<Kept<T>>, home: &Path) -> usize {
    kept.get().map_or(0, |kept| {
        lock(kept)
            .keys()
            .filter(|path| path.starts_with(home))
            .count()
    })
}

/// The map's values are plain data written whole, so a poisoned lock holds
/// nothing a reader could misread; it is taken as it stands.
fn lock<T>(kept: &Kept<T>) -> MutexGuard<'_, HashMap<PathBuf, (String, T)>> {
    kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
