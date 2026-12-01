//! Watches session files for the core's label reader: one call holds one OS
//! watcher over the folders of the session files whose stopped turn waits
//! for the agent's record of the stop, reports each of those files written,
//! and ends the watcher when its caller stops it or the node closes
//! (`hide_node_link::sessions::SessionWatchReport`).
//!
//! The engine reads a stop from the agent's screen, and the agent writes its
//! record after: Claude Code writes `[Request interrupted by user]` about
//! 90 ms after its screen rests. The write is the event the core reads the
//! session again on, rather than a clock, on every machine alike.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use hide_node_link::sessions::{SESSION_WATCH_LIMIT, SessionWatchReport};
use hide_platform::watch::{Change, Watcher};

use crate::error::{ErrorCode, HostError, HostResult};
use crate::reporting::HEARTBEAT;

/// One session file to watch: the path its session read checked, and the
/// spelling its caller named it by, which the reports use.
pub struct Watched {
    pub file: PathBuf,
    pub named: String,
}

/// Watches `files` until `report` answers false or `stop` is set.
pub fn watch(
    files: &[Watched],
    stop: &AtomicBool,
    report: &mut dyn FnMut(SessionWatchReport) -> bool,
) -> HostResult<()> {
    if files.len() > SESSION_WATCH_LIMIT {
        return Err(HostError::new(
            ErrorCode::InvalidRequest,
            format!("At most {SESSION_WATCH_LIMIT} session files are watched at once"),
        ));
    }
    let (mut watcher, changes) = Watcher::new().map_err(|error| {
        HostError::new(
            ErrorCode::Io,
            format!("the session watch could not start: {error}"),
        )
    })?;
    // Each folder once, with why it could not be watched.
    let mut folders: BTreeMap<&Path, Option<String>> = BTreeMap::new();
    let mut unwatched = Vec::new();
    for watched in files {
        let Some(folder) = watched.file.parent() else {
            unwatched.push((watched.named.clone(), "the file has no folder".to_owned()));
            continue;
        };
        let failed = folders
            .entry(folder)
            .or_insert_with(|| watcher.watch(folder).err().map(|error| error.to_string()));
        if let Some(error) = failed {
            unwatched.push((watched.named.clone(), error.clone()));
        }
    }
    if !report(SessionWatchReport::Watching { unwatched }) {
        return Ok(());
    }
    while !stop.load(Ordering::Relaxed) {
        let mut written = BTreeSet::new();
        let mut overflow = None;
        let first = changes.recv_timeout(HEARTBEAT);
        for change in first
            .into_iter()
            .chain(std::iter::from_fn(|| changes.try_recv()))
        {
            match change {
                Change::Path { path, .. } => written.extend(
                    files
                        .iter()
                        .filter(|watched| watched.file == path)
                        .map(|watched| watched.named.clone()),
                ),
                Change::Overflow { reason, .. } => overflow = Some(reason),
            }
        }
        let next = match overflow {
            Some(reason) => SessionWatchReport::Overflow { reason },
            None if written.is_empty() => SessionWatchReport::Quiet,
            None => SessionWatchReport::Written {
                paths: written.into_iter().collect(),
            },
        };
        if !report(next) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A write to a watched session file reaches the caller under the name
    /// it gave, and a write to another file in the same folder does not.
    #[test]
    fn a_write_to_a_watched_session_file_is_reported_by_its_name() {
        let folder = tempfile::tempdir().unwrap();
        let folder = hide_platform::fs::identity::canonical(folder.path()).unwrap();
        let file = folder.join("session.jsonl");
        std::fs::write(&file, "{}\n").unwrap();
        let other = folder.join("other.jsonl");
        let files = [Watched {
            file: file.clone(),
            named: "named/session.jsonl".to_owned(),
        }];
        let stop = AtomicBool::new(false);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut reports = Vec::new();
        watch(&files, &stop, &mut |report| {
            if matches!(report, SessionWatchReport::Watching { .. }) {
                std::fs::write(&other, "{}\n").unwrap();
                std::fs::write(&file, "{}\n{}\n").unwrap();
            }
            let done = matches!(report, SessionWatchReport::Written { .. })
                || std::time::Instant::now() > deadline;
            reports.push(report);
            !done
        })
        .unwrap();
        assert_eq!(
            reports.first(),
            Some(&SessionWatchReport::Watching {
                unwatched: Vec::new()
            })
        );
        assert_eq!(
            reports.last(),
            Some(&SessionWatchReport::Written {
                paths: vec!["named/session.jsonl".to_owned()]
            })
        );
    }

    #[test]
    fn more_files_than_the_limit_are_refused() {
        let files: Vec<Watched> = (0..=SESSION_WATCH_LIMIT)
            .map(|index| Watched {
                file: PathBuf::from(format!("/s/{index}.jsonl")),
                named: index.to_string(),
            })
            .collect();
        let refused = watch(&files, &AtomicBool::new(false), &mut |_| true).unwrap_err();
        assert_eq!(refused.code, ErrorCode::InvalidRequest);
    }
}
