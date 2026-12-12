//! The runs of a machine's waits on a command line, asked of its node off
//! the lock (mission-151). Each machine's session-sync coordinator holds one
//! [`RunWorkers`]: it starts the runs the core hands it
//! (`Runtime::take_wait_runs`), each on a worker thread that waits on the
//! node's answer (`Call::RunLine`), and hands each answer back to be judged
//! under the lock (`Runtime::ingest_wait_run`). The core caps the runs in
//! flight per machine at [`hide_node_link::run::RUN_LANE`], so a coordinator
//! holds at most that many workers.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

use hide_node_link::protocol::Call;
use hide_node_link::run::RunEnd;

use crate::node_access::{NodeLink, call_as};
use crate::runtime::wait_runs::{RunJob, RunOwner};
use crate::waits::RunResult;

/// How long past a run's own timeout its caller waits for the node's answer:
/// the node ends a timed-out run's tree in seconds, and the answer crosses
/// the link once.
const ANSWER_GRACE: Duration = Duration::from_secs(30);

/// One run in flight on a worker.
struct Running {
    owner: RunOwner,
    token: u64,
    answer: Receiver<RunResult>,
}

/// The runs one machine's coordinator has in flight.
pub(crate) struct RunWorkers {
    node: Arc<dyn NodeLink>,
    running: Vec<Running>,
}

impl RunWorkers {
    pub(crate) fn new(node: Arc<dyn NodeLink>) -> Self {
        Self {
            node,
            running: Vec::new(),
        }
    }

    /// Starts `jobs`, each on a worker of its own. A worker the system
    /// refuses answers its run as not run at once.
    pub(crate) fn start(&mut self, jobs: Vec<RunJob>) {
        for job in jobs {
            let (sender, answer) = channel();
            let node = Arc::clone(&self.node);
            let (owner, token) = (job.owner.clone(), job.token);
            let spawned = std::thread::Builder::new()
                .name("hide-wait-run".to_owned())
                .spawn(move || {
                    // The receiver is gone once the coordinator ended; the
                    // core then takes the run as not run on its clock.
                    let _ = sender.send(run(node.as_ref(), job));
                });
            if let Err(error) = spawned {
                crate::diagnostic!(serde_json::json!({
                    "component": "waits", "kind": "wait.run_worker_unstarted",
                    "message": error.to_string(),
                }));
                let (sender, answer) = channel();
                let _ = sender.send(RunResult::NotRun);
                self.running.push(Running { owner, token, answer });
                continue;
            }
            self.running.push(Running {
                owner,
                token,
                answer,
            });
        }
    }

    /// The answers that came since the last call, each with its run's owner
    /// and token. A worker that ended with no answer (it panicked) answers
    /// not run.
    pub(crate) fn finished(&mut self) -> Vec<(RunOwner, u64, RunResult)> {
        let mut done = Vec::new();
        self.running.retain(|running| match running.answer.try_recv() {
            Ok(result) => {
                done.push((running.owner.clone(), running.token, result));
                false
            }
            Err(TryRecvError::Disconnected) => {
                done.push((running.owner.clone(), running.token, RunResult::NotRun));
                false
            }
            Err(TryRecvError::Empty) => true,
        });
        done
    }
}

/// Runs `job` on `node` and waits for its end: the node's answer, or not
/// run when the node could not be asked or did not answer (why is logged).
fn run(node: &dyn NodeLink, job: RunJob) -> RunResult {
    let timeout = Duration::from_millis(job.timeout_ms) + ANSWER_GRACE;
    let subject = job.subject.clone();
    let call = Call::RunLine {
        line: job.line,
        folder: job.folder,
        timeout_ms: job.timeout_ms,
        subject: job.subject,
    };
    match call_as::<RunEnd>(node, call, timeout) {
        Ok(RunEnd::Exited { code }) => RunResult::Exited { code },
        Ok(RunEnd::TimedOut) => RunResult::TimedOut,
        Ok(RunEnd::StartFailed) => RunResult::NotRun,
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "waits", "kind": "wait.run_unasked",
                "subject": subject,
                "failure": crate::node_access::link_failure_code(&error),
            }));
            RunResult::NotRun
        }
    }
}
