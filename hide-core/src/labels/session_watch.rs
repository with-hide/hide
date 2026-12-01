//! The session files whose stopped turn waits for its record, watched for
//! their next write by the node that holds them (`Call::SessionWatch`).
//!
//! The engine reads a stop from the agent's screen, and the agent writes the
//! record of it after: Claude Code writes `[Request interrupted by user]`
//! about 90 ms after its screen rests (mission-115 stop-restore, measured on
//! Claude Code 2.1.332), so the read made for the stop can find the turn's
//! end not written yet. The next read then comes when the node says the file
//! was written, the agent's own record being the event, rather than on a
//! clock (`LabelWorker::await_answer`). The core reaches no machine itself:
//! this Mac's files are watched by its own node and a device's by that
//! device's, on the same call.
//!
//! One call follows the files waited on now; a change of that set stops it
//! and starts another, whose first report has every waiting stop read again,
//! since a write may have fallen between the two. A stopped call ends on the
//! node's next report (one comes every second), and its thread is joined
//! once it has, or when the worker ends.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::node_access::{LinkError, NodeLink};
use hide_node_link::protocol::Call;
use hide_node_link::sessions::SessionWatchReport;

/// A session watch runs until it is stopped; this only bounds a node that
/// never answers at all.
const WATCH_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

/// What a watch tells the worker.
pub(super) enum Told {
    /// A written path, or `None` when any watched file may have been
    /// written: changes were lost, or the watch just began.
    Written(Option<String>),
    /// The session files the node could not watch, each with why: their
    /// stops are read on the clock instead.
    Unwatched(Vec<(String, String)>),
    /// The watch ended; `unsupported` when the node does not know the call
    /// (a node older than protocol 107), which no later watch would change.
    Ended { reason: String, unsupported: bool },
}

/// The running watch and the threads of the ones stopped, until each ends.
#[derive(Default)]
pub(super) struct SessionWatches {
    running: Option<Running>,
    stopping: Vec<JoinHandle<()>>,
}

struct Running {
    paths: BTreeSet<String>,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl SessionWatches {
    /// The files the running watch follows; empty when none runs.
    pub(super) fn paths(&self) -> Option<&BTreeSet<String>> {
        self.running.as_ref().map(|running| &running.paths)
    }

    /// Follows exactly `wanted` on `node`, telling `told` what it sees;
    /// an empty set stops the running watch. A thread that cannot start is
    /// an error the caller falls back from.
    pub(super) fn follow(
        &mut self,
        wanted: &BTreeSet<String>,
        node: impl FnOnce() -> Result<Arc<dyn NodeLink>, String>,
        told: impl Fn(Told) + Send + 'static,
    ) -> Result<(), String> {
        self.stopping.retain(|thread| !thread.is_finished());
        if self.paths() == Some(wanted) || (wanted.is_empty() && self.running.is_none()) {
            return Ok(());
        }
        self.stop();
        if wanted.is_empty() {
            return Ok(());
        }
        let node = node()?;
        let stop = Arc::new(AtomicBool::new(false));
        let paths = wanted.iter().cloned().collect();
        let thread = std::thread::Builder::new()
            .name("hide-core-session-watch".to_owned())
            .spawn({
                let stop = Arc::clone(&stop);
                move || watch(node.as_ref(), paths, &stop, &told)
            })
            .map_err(|error| error.to_string())?;
        self.running = Some(Running {
            paths: wanted.clone(),
            stop,
            thread,
        });
        Ok(())
    }

    /// Stops the running watch; its thread ends on the node's next report.
    pub(super) fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::Release);
            self.stopping.push(running.thread);
        }
    }
}

impl Drop for SessionWatches {
    fn drop(&mut self) {
        self.stop();
        for thread in self.stopping.drain(..) {
            let _ = thread.join();
        }
    }
}

/// Runs one watch until it is stopped or ends, telling each report.
fn watch(node: &dyn NodeLink, paths: Vec<String>, stop: &AtomicBool, told: &dyn Fn(Told)) {
    let ended = crate::node_access::call_as_with_progress::<(), SessionWatchReport>(
        node,
        Call::SessionWatch { paths },
        WATCH_TIMEOUT,
        |report| {
            if stop.load(Ordering::Acquire) {
                return false;
            }
            match report {
                SessionWatchReport::Watching { unwatched } => {
                    told(Told::Written(None));
                    if !unwatched.is_empty() {
                        told(Told::Unwatched(unwatched));
                    }
                }
                SessionWatchReport::Overflow { .. } => told(Told::Written(None)),
                SessionWatchReport::Written { paths } => {
                    for path in paths {
                        told(Told::Written(Some(path)));
                    }
                }
                SessionWatchReport::Quiet => {}
            }
            true
        },
    );
    if stop.load(Ordering::Acquire) {
        return;
    }
    told(match ended {
        Ok(()) => Told::Ended {
            reason: "the session watch ended".to_owned(),
            unsupported: false,
        },
        Err(error) => Told::Ended {
            unsupported: matches!(
                &error,
                LinkError::Refused(refused)
                    if refused.code == hide_node_link::ErrorCode::InvalidRequest
            ),
            reason: error.to_string(),
        },
    });
}
