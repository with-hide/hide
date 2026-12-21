//! What the hooks of each pane printed to their agent and Hide has not
//! confirmed (`docs/delivery.md`, A confirmation that missed its hook).
//!
//! A hook keeps a record of the letters it printed before it asks the core
//! to confirm them ([`keep`]), and drops it once they are confirmed
//! ([`Kept::confirmed`]), whatever became of the ask: so a letter with no
//! record was not printed, as far as this machine knows. The node of the
//! machine reads the pane's records when the core asks for them ([`owed`]);
//! the core confirms the letters they name and rings again for a letter none
//! of them names.
//!
//! Each handover has a file of its own, so two hooks of one pane never write
//! or drop each other's, and reading them changes nothing: an answer that is
//! lost on its way is asked for again. A file is dropped by any later
//! handover once it is [`OWED_KEPT_MS`] old, and the oldest goes past
//! [`OWED_RECORDS`]. The same code runs on every system and in a device's
//! hooks, under the hooks' own records folder.
//!
//! Two builds of one installation read this folder: the one that wrote a
//! record and the one an update or a rollback put in its place. A record a
//! build cannot read names no letter to it, and goes by its age.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use crate::delivery::{BUNDLE_LETTERS, OWED_KEPT_MS, valid_letter_ids};

/// The record's version; one of another version is not read.
const RECORD_VERSION: u32 = 1;
/// The largest record read: one bundle's ids and a session.
const RECORD_LIMIT: u64 = 64 * 1024;
/// The most records kept at once, one per handover not confirmed.
pub const OWED_RECORDS: usize = 256;

#[derive(Debug, Deserialize, Serialize)]
struct Record {
    version: u32,
    session: String,
    ids: Vec<String>,
    owed_at_unix_ms: u64,
}

/// What a pane owes: the letters its hooks printed to the agent of
/// `session` and did not see confirmed, as the node tells the core.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Owed {
    pub session: String,
    pub ids: Vec<String>,
}

/// The folder owed confirmations are kept in, under the hooks' records of
/// the pane this process runs in (`hide_kit::layout::owed_confirmations`
/// names it).
pub fn folder(home: &Path) -> std::io::Result<PathBuf> {
    Ok(folder_in(&crate::route::pane_records(home)?))
}

/// [`folder`] under a records folder a caller already resolved
/// ([`crate::route::records_of_state`]): only the name below it is decided
/// here, and the state folder and the installation are the caller's, applied
/// once by the route. A node, the core and `doctor` name what they own and
/// call this, never the process environment (engineering rules 5 and 7).
pub fn folder_in(records: &Path) -> PathBuf {
    records.join("owed-confirmations")
}

/// The record of one handover, until its letters are confirmed.
#[must_use = "a confirmed handover's record is dropped"]
pub struct Kept(PathBuf);

impl Kept {
    /// The core confirmed every letter of the handover.
    pub fn confirmed(self) {
        // One that stays is read as owed, and confirms them once more.
        let _ = std::fs::remove_file(self.0);
    }
}

/// Keeps that `ids` were printed to the agent of `session` in `pane`.
/// Refused with `owed_record` when the record is past [`RECORD_LIMIT`] or
/// cannot be written.
pub fn keep(
    home: &Path,
    pane: &str,
    session: &str,
    ids: &[String],
    now: u64,
) -> Result<Kept, &'static str> {
    let folder = folder(home).map_err(|_| "owed_record")?;
    keep_in(&folder, pane, session, ids, now)
}

/// [`keep`] in a records folder named directly, as a test or a stand-in node
/// keeps its records without reading this process's environment.
pub fn keep_in(
    folder: &Path,
    pane: &str,
    session: &str,
    ids: &[String],
    now: u64,
) -> Result<Kept, &'static str> {
    let bytes = serde_json::to_vec(&Record {
        version: RECORD_VERSION,
        session: session.to_owned(),
        ids: ids.to_vec(),
        owed_at_unix_ms: now,
    })
    .map_err(|_| "owed_record")?;
    if !valid_letter_ids(ids) || bytes.len() as u64 > RECORD_LIMIT {
        return Err("owed_record");
    }
    make_room(folder);
    hide_platform::fs::private::create_dir_all(folder).map_err(|_| "owed_record")?;
    let path = folder.join(format!("{}{}.json", prefix(pane), handover(session, ids)));
    // Written while the agent waits for its hook: without the full barrier
    // of a file that must outlive a power loss, since every pane ends then.
    hide_platform::fs::atomic::write_file(
        &path,
        &bytes,
        hide_platform::fs::atomic::WriteOptions::UntilReboot(hide_platform::fs::Access::Private),
    )
    .map_err(|_| "owed_record")?;
    Ok(Kept(path))
}

/// The start of the file names of `pane`'s records. A pane's own file name
/// has no `~`, so no pane's prefix starts another's.
fn prefix(pane: &str) -> String {
    let file = crate::route::pane_file(Path::new(""), pane);
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    format!("{stem}~")
}

/// Names a handover by its session and letters: the same letters printed
/// again are the same record.
fn handover(session: &str, ids: &[String]) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for part in std::iter::once(session).chain(ids.iter().map(String::as_str)) {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    hash.finalize()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// What `pane` owes by the records in `folder`: the letters of the session
/// it printed to last, newest first and one bundle at most. `None` says none
/// of its records names a letter. A record this build cannot read, or the
/// system does not let it read now, names none.
pub fn owed(folder: &Path, pane: &str) -> Option<Owed> {
    let mine = prefix(pane);
    // An earlier build kept one record per pane under the pane's own name.
    let earlier = format!("{}.json", mine.trim_end_matches('~'));
    let mut records: Vec<_> = files(folder)
        .into_iter()
        .filter(|(path, _)| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(&mine) || name == earlier)
        })
        .filter_map(|(path, _)| read(&path))
        .collect();
    records.sort_by_key(|record| std::cmp::Reverse(record.owed_at_unix_ms));
    let session = records.first()?.session.clone();
    let mut ids = Vec::new();
    for id in records
        .into_iter()
        .filter(|record| record.session == session)
        .flat_map(|record| record.ids)
    {
        if ids.len() < BUNDLE_LETTERS && !ids.contains(&id) {
            ids.push(id);
        }
    }
    Some(Owed { session, ids })
}

/// Drops every file [`OWED_KEPT_MS`] old, whatever wrote it, and then the
/// oldest until one more record fits.
fn make_room(folder: &Path) {
    let mut files = files(folder);
    files.sort_by_key(|(_, written)| *written);
    let past = SystemTime::now().checked_sub(Duration::from_millis(OWED_KEPT_MS));
    let over = (files.len() + 1).saturating_sub(OWED_RECORDS);
    for (at, (path, written)) in files.iter().enumerate() {
        if at < over || past.is_some_and(|past| *written <= past) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The files in the folder, each with when it was last written; one the
/// system does not say that of is taken as just written.
fn files(folder: &Path) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| {
            let written = entry.metadata().and_then(|metadata| metadata.modified());
            (entry.path(), written.unwrap_or_else(|_| SystemTime::now()))
        })
        .collect()
}

/// The record at `path`, when this build can read it.
fn read(path: &Path) -> Option<Record> {
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(RECORD_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > RECORD_LIMIT {
        return None;
    }
    serde_json::from_slice::<Record>(&bytes)
        .ok()
        .filter(|record| record.version == RECORD_VERSION && valid_letter_ids(&record.ids))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    fn ids(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    fn some(session: &str, names: &[&str]) -> Option<Owed> {
        Some(Owed {
            session: session.to_owned(),
            ids: ids(names),
        })
    }

    /// A printed handover is owed until it is confirmed, however often it is
    /// asked for, and only by its own pane: `w1:p1` is not `w1:p10`.
    #[test]
    fn a_printed_handover_is_owed_until_it_is_confirmed() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let kept = keep_in(folder, "w1:p1", "s1", &ids(&["letter-1", "letter-2"]), NOW).unwrap();
        for _ in 0..2 {
            assert_eq!(owed(folder, "w1:p1"), some("s1", &["letter-1", "letter-2"]));
        }
        assert_eq!(owed(folder, "w1:p10"), None);
        assert_eq!(owed(folder, "w1:p"), None);
        kept.confirmed();
        assert_eq!(owed(folder, "w1:p1"), None);
    }

    /// Two hooks of one pane keep a record each: confirming one leaves what
    /// the other printed. A new session's records stand alone.
    #[test]
    fn confirming_one_handover_leaves_the_panes_others() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let first = keep_in(folder, "w1:p1", "s1", &ids(&["letter-1"]), NOW).unwrap();
        let _second = keep_in(folder, "w1:p1", "s1", &ids(&["letter-2"]), NOW + 1).unwrap();
        assert_eq!(owed(folder, "w1:p1"), some("s1", &["letter-2", "letter-1"]));
        first.confirmed();
        assert_eq!(owed(folder, "w1:p1"), some("s1", &["letter-2"]));
        let _later = keep_in(folder, "w1:p1", "s2", &ids(&["letter-3"]), NOW + 2).unwrap();
        assert_eq!(owed(folder, "w1:p1"), some("s2", &["letter-3"]));
    }

    /// A record this build cannot read hides nothing the pane's others say,
    /// and stays for the build that wrote it; the one record per pane of an
    /// earlier build is still read.
    #[test]
    fn an_unreadable_record_does_not_hide_the_panes_others() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let newer = folder.join("w1_p1~newer.json");
        std::fs::write(&newer, r#"{"version":2,"printed":["letter-9"]}"#).unwrap();
        assert_eq!(owed(folder, "w1:p1"), None);
        std::fs::write(
            crate::route::pane_file(folder, "w1:p1"),
            format!(r#"{{"version":1,"session":"s1","ids":["letter-1"],"owed_at_unix_ms":{NOW}}}"#),
        )
        .unwrap();
        assert_eq!(owed(folder, "w1:p1"), some("s1", &["letter-1"]));
        let _kept = keep_in(folder, "w1:p1", "s1", &ids(&["letter-2"]), NOW + 1).unwrap();
        assert_eq!(owed(folder, "w1:p1"), some("s1", &["letter-2", "letter-1"]));
        assert!(newer.exists());
    }

    /// A handover drops the files an hour old, one no build can read too,
    /// and past the cap the oldest, never the one it keeps.
    #[test]
    fn a_handover_drops_hour_old_files_and_past_the_cap_the_oldest() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let aged = |name: &str, age_ms: u64| {
            let path = folder.join(name);
            std::fs::write(&path, "damaged").unwrap();
            let written = SystemTime::now() - Duration::from_millis(age_ms);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(written)
                .unwrap();
            path
        };
        let hour_old = aged("w1_p1~old.json", OWED_KEPT_MS);
        let recent = aged("w1_p1~recent.json", OWED_KEPT_MS / 2);
        let _kept = keep_in(folder, "w1:p1", "s1", &ids(&["letter-1"]), NOW).unwrap();
        assert!(!hour_old.exists() && recent.exists());
        for pane in 0..OWED_RECORDS {
            let _kept = keep_in(folder, &format!("w2:p{pane}"), "s1", &ids(&["l"]), NOW).unwrap();
        }
        assert!(!recent.exists(), "the oldest went first");
        assert_eq!(files(folder).len(), OWED_RECORDS);
        let last = format!("w2:p{}", OWED_RECORDS - 1);
        assert_eq!(owed(folder, &last), some("s1", &["l"]));
    }

    /// A record larger than a read takes is refused rather than written and
    /// never read.
    #[test]
    fn a_record_past_its_size_is_refused_when_written() {
        let folder = tempfile::tempdir().unwrap();
        let long: Vec<String> = (0..300).map(|n| format!("letter-{n:0>240}")).collect();
        let refused = keep_in(folder.path(), "w1:p1", "s1", &long, NOW);
        assert_eq!(refused.err(), Some("owed_record"));
        assert!(files(folder.path()).is_empty());
    }

    /// A node reads the folder of the installation that starts its panes by
    /// handing the route the state folder and the installation it owns: the
    /// app's folder's `owed-confirmations` is the hooks' own, and another
    /// installation's sits under its mark, decided once by the route
    /// (engineering rule 5).
    #[test]
    fn a_node_reads_the_records_of_its_own_installation() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let state = root.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let own = folder_in(&crate::route::records_of_state(&home, Some(&state), None).unwrap());
        assert_eq!(
            own,
            crate::route::records_in(&state).join("owed-confirmations")
        );
        assert_eq!(
            folder_in(
                &crate::route::records_of_state(
                    &home,
                    Some(&state),
                    Some(crate::route::APP_INSTALL)
                )
                .unwrap()
            ),
            own
        );
        assert_ne!(
            folder_in(
                &crate::route::records_of_state(&home, Some(&state), Some("candidate")).unwrap()
            ),
            own
        );
    }
}
