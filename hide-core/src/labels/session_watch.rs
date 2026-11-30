//! The session files of this machine's panes whose stopped turn waits for
//! its record, watched for their next write.
//!
//! The engine reads a stop from the agent's screen, and the agent writes the
//! record of it after: Claude Code writes `[Request interrupted by user]`
//! about 90 ms after its screen rests (mission-115 stop-restore, measured on
//! Claude Code 2.1.332), so the read made for the stop can find the turn's
//! end not written yet. The next read then comes when the file is written,
//! the agent's own record being the event, rather than on a clock
//! (`LabelWorker::await_answer`).
//!
//! Only this machine's worker watches: a device's session files are read by
//! its helper, which says nothing when one is written (`docs/INSTALL.md`,
//! What each system supports). The folders watched are those of the panes
//! that wait, so they are bounded by the panes listed; a forwarder thread
//! hands each change to the worker's results and wakes it, and ends with the
//! watch.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use hide_platform::watch::{Change, Watcher};

/// How long the forwarder waits for a change before it looks whether the
/// watch has ended: a shutdown latency, not a read cadence.
const STOP_CHECK: Duration = Duration::from_secs(1);

/// A written path, or `None` when changes were lost and any watched file
/// may have been written.
pub(super) type Written = Option<PathBuf>;

pub(super) struct SessionWatch {
    watcher: Watcher,
    folders: BTreeSet<PathBuf>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SessionWatch {
    /// A watch with no folder yet, whose changes go to `written`.
    pub(super) fn start(written: impl Fn(Written) + Send + 'static) -> io::Result<Self> {
        let (watcher, changes) = Watcher::new()?;
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::Builder::new()
            .name("hide-core-session-watch".to_owned())
            .spawn({
                let stop = Arc::clone(&stop);
                move || {
                    while !stop.load(Ordering::Acquire) {
                        match changes.recv_timeout(STOP_CHECK) {
                            Some(Change::Path { path, .. }) => written(Some(path)),
                            Some(Change::Overflow { .. }) => written(None),
                            None => {}
                        }
                    }
                }
            })?;
        Ok(Self {
            watcher,
            folders: BTreeSet::new(),
            stop,
            thread: Some(thread),
        })
    }

    /// Watches exactly `wanted`, the folders of the files waited on now.
    pub(super) fn follow(&mut self, wanted: &BTreeSet<PathBuf>) -> io::Result<()> {
        let gone: Vec<PathBuf> = self.folders.difference(wanted).cloned().collect();
        for folder in gone {
            // A folder removed under the watch is unwatched already.
            let _ = self.watcher.unwatch(&folder);
            self.folders.remove(&folder);
        }
        for folder in wanted.difference(&self.folders.clone()) {
            self.watcher.watch(folder)?;
            self.folders.insert(folder.clone());
        }
        Ok(())
    }
}

impl Drop for SessionWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The folder a session file is watched through.
pub(super) fn folder_of(file: &str) -> Option<PathBuf> {
    Path::new(file).parent().map(Path::to_path_buf)
}
