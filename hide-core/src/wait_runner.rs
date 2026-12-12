//! The runs of a machine's waits on a command line, asked of its node off
//! the lock (mission-151). Each machine's session-sync coordinator holds one
//! [`RunWorkers`]: it starts the runs the core hands it
//! (`Runtime::take_wait_runs`), each on a worker thread that waits on the
//! node's answer (`Call::RunLine`), asks the node to stop the runs the core
//! names (`Call::RunStop`), and hands each run's answer and each stop's back
//! to be judged under the lock (`Runtime::ingest_wait_run`,
//! `Runtime::ingest_wait_run_stop`). The core caps the runs going per
//! machine at [`hide_node_link::run::RUN_LANE`], a run being stopped
//! included, so a coordinator holds at most that many run workers, and at
//! most [`ASKING_LIMIT`] stops at once (a stop past it is asked again by the
//! core later). A coordinator that ends asks its node to stop every run it
//! has going and waits for those asks and those runs' answers for
//! [`STOP_WAIT`] in all, outside the runtime's lock; a worker still waiting
//! after that ends with its call, bounded by the run's timeout and
//! [`ANSWER_GRACE`].

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hide_node_link::protocol::Call;
use hide_node_link::run::RunEnd;

use crate::node_access::{NodeLink, call_as};
use crate::runtime::wait_runs::{RunJob, RunOwner};
use crate::waits::RunResult;

/// How long past a run's own timeout its caller waits for the node's answer:
/// the node ends a timed-out run's tree in seconds, and the answer crosses
/// the link once.
const ANSWER_GRACE: Duration = Duration::from_secs(30);

/// How long an ask to stop a run waits for the node, which raises the run's
/// flag and answers at once; and how long an ending coordinator waits for
/// its asks and its runs' answers in all.
const STOP_WAIT: Duration = Duration::from_secs(10);

/// The asks to stop a coordinator has going at once.
const ASKING_LIMIT: usize = 2 * hide_node_link::run::RUN_LANE;

/// A thread's answer, and the thread, joined once it answered.
struct Worker<T> {
    answer: Receiver<T>,
    thread: Option<JoinHandle<()>>,
}

impl<T> Worker<T> {
    /// Starts `work` on a thread named `name`; a thread the system refuses
    /// answers `refused` at once.
    fn start(name: &str, refused: T, work: impl FnOnce() -> T + Send + 'static) -> Self
    where
        T: Send + 'static,
    {
        let (sender, answer) = channel();
        let answered = sender.clone();
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                // The receiver is gone once the coordinator ended.
                let _ = answered.send(work());
            });
        let thread = match spawned {
            Ok(thread) => Some(thread),
            Err(error) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "waits", "kind": "wait.run_worker_unstarted",
                    "thread": name, "message": error.to_string(),
                }));
                let _ = sender.send(refused);
                None
            }
        };
        Self { answer, thread }
    }

    /// Its answer once it came; a thread that ended with none (it
    /// panicked) answers `lost`.
    fn answered(&mut self, wait: Option<Duration>, lost: T) -> Option<T> {
        let answer = match wait {
            None => match self.answer.try_recv() {
                Ok(answer) => answer,
                Err(TryRecvError::Disconnected) => lost,
                Err(TryRecvError::Empty) => return None,
            },
            Some(wait) => match self.answer.recv_timeout(wait) {
                Ok(answer) => answer,
                Err(RecvTimeoutError::Disconnected) => lost,
                Err(RecvTimeoutError::Timeout) => return None,
            },
        };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        Some(answer)
    }
}

/// One run in flight on a worker.
struct Running {
    owner: RunOwner,
    token: u64,
    run: String,
    worker: Worker<RunResult>,
}

/// One ask to stop a run, by the run's token.
struct Asking {
    token: u64,
    worker: Worker<bool>,
}

/// What came back since the last look: each run's answer with its owner and
/// token, and each stop's, by token, answered or not.
#[derive(Default)]
pub(crate) struct Ended {
    pub(crate) runs: Vec<(RunOwner, u64, RunResult)>,
    pub(crate) stops: Vec<(u64, bool)>,
}

impl Ended {
    pub(crate) fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.stops.is_empty()
    }
}

/// The runs one machine's coordinator has in flight, and its asks to stop.
pub(crate) struct RunWorkers {
    node: Arc<dyn NodeLink>,
    running: Vec<Running>,
    asking: Vec<Asking>,
}

impl RunWorkers {
    pub(crate) fn new(node: Arc<dyn NodeLink>) -> Self {
        Self {
            node,
            running: Vec::new(),
            asking: Vec::new(),
        }
    }

    /// Starts `jobs`, each on a worker of its own. A worker the system
    /// refuses answers its run as not run at once.
    pub(crate) fn start(&mut self, jobs: Vec<RunJob>) {
        for job in jobs {
            let node = Arc::clone(&self.node);
            let (owner, token, run) = (job.owner.clone(), job.token, job.run.clone());
            let worker = Worker::start("hide-wait-run", RunResult::NotRun, move || {
                run_on(node.as_ref(), job)
            });
            self.running.push(Running {
                owner,
                token,
                run,
                worker,
            });
        }
    }

    /// Asks the node to stop each of `runs` (token and name), each on a
    /// thread of its own, so a slow link holds no coordinator pass. Past
    /// [`ASKING_LIMIT`] asks going, the rest are left for the core to ask
    /// again.
    pub(crate) fn stop(&mut self, runs: Vec<(u64, String)>) {
        for (token, run) in runs {
            if self.asking.len() >= ASKING_LIMIT {
                crate::diagnostic!(serde_json::json!({
                    "component": "waits", "kind": "wait.run_stop_deferred",
                    "run": run, "asking": ASKING_LIMIT,
                }));
                continue;
            }
            let node = Arc::clone(&self.node);
            let worker = Worker::start("hide-wait-run-stop", false, move || {
                stop_on(node.as_ref(), run)
            });
            self.asking.push(Asking { token, worker });
        }
    }

    /// The answers that came since the last call.
    pub(crate) fn finished(&mut self) -> Ended {
        let mut ended = Ended::default();
        self.running.retain_mut(
            |running| match running.worker.answered(None, RunResult::NotRun) {
                Some(result) => {
                    ended
                        .runs
                        .push((running.owner.clone(), running.token, result));
                    false
                }
                None => true,
            },
        );
        self.asking
            .retain_mut(|asking| match asking.worker.answered(None, false) {
                Some(answered) => {
                    ended.stops.push((asking.token, answered));
                    false
                }
                None => true,
            });
        ended
    }
}

impl Drop for RunWorkers {
    /// The coordinator ended: every run it has going is asked to stop, and
    /// the asks and the runs' answers are waited for, [`STOP_WAIT`] in all.
    fn drop(&mut self) {
        let going: Vec<(u64, String)> = self
            .running
            .iter()
            .map(|running| (running.token, running.run.clone()))
            .collect();
        self.stop(going);
        let until = Instant::now() + STOP_WAIT;
        let left = || Some(until.saturating_duration_since(Instant::now()));
        for asking in &mut self.asking {
            asking.worker.answered(left(), false);
        }
        for running in &mut self.running {
            if running.worker.answered(left(), RunResult::NotRun).is_none() {
                crate::diagnostic!(serde_json::json!({
                    "component": "waits", "kind": "wait.run_worker_left",
                    "run": running.run,
                }));
            }
        }
    }
}

/// Asks `node` to stop run `run`: whether the node answered, which means
/// the run is not going there and will not start.
fn stop_on(node: &dyn NodeLink, run: String) -> bool {
    match call_as::<bool>(node, Call::RunStop { run: run.clone() }, STOP_WAIT) {
        Ok(going) => {
            crate::diagnostic!(serde_json::json!({
                "component": "waits", "kind": "wait.run_stop_asked",
                "run": run, "going": going,
            }));
            true
        }
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "waits", "kind": "wait.run_stop_unasked",
                "run": run,
                "failure": crate::node_access::link_failure_code(&error),
            }));
            false
        }
    }
}

/// Runs `job` on `node` and waits for its end: the node's answer, or not
/// run when the node could not be asked or did not answer (why is logged).
fn run_on(node: &dyn NodeLink, job: RunJob) -> RunResult {
    let timeout = Duration::from_millis(job.timeout_ms) + ANSWER_GRACE;
    let subject = job.subject.clone();
    let call = Call::RunLine {
        line: job.line,
        folder: job.folder,
        timeout_ms: job.timeout_ms,
        subject: job.subject,
        run: job.run,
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

#[cfg(test)]
mod tests {
    use super::*;
    use hide_node_link::{LinkAnswer, LinkError};

    /// A node that answers each run by its line: `exit <n>`, `slow` past its
    /// timeout, `gone` as a folder it cannot run in, anything else not at all.
    struct Node;

    impl NodeLink for Node {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            let Call::RunLine {
                line, timeout_ms, ..
            } = call
            else {
                panic!("only runs are asked: {call:?}");
            };
            assert!(
                timeout > Duration::from_millis(timeout_ms),
                "the caller waits past the run's own timeout"
            );
            let end = match line.as_str() {
                "slow" => RunEnd::TimedOut,
                "gone" => RunEnd::StartFailed,
                line => match line.strip_prefix("exit ") {
                    Some(code) => RunEnd::Exited {
                        code: code.parse().ok(),
                    },
                    None => return Err(LinkError::NotConnected("the device is away".into())),
                },
            };
            Ok(serde_json::to_value(end).unwrap().into())
        }
    }

    fn job(token: u64, line: &str) -> RunJob {
        RunJob {
            owner: RunOwner::Agent(format!("wait-{token}")),
            token,
            line: line.into(),
            folder: "/repo".into(),
            timeout_ms: 1_000,
            subject: format!("wait-{token}"),
            run: format!("wait-{token}#{token}"),
        }
    }

    /// A node whose runs go until it is asked to stop them.
    #[derive(Default)]
    struct Holding {
        stopped: std::sync::Mutex<Vec<String>>,
        moved: std::sync::Condvar,
    }

    impl NodeLink for Holding {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            match call {
                Call::RunLine { run, .. } => {
                    let stopped = self.stopped.lock().unwrap();
                    let (stopped, _) = self
                        .moved
                        .wait_timeout_while(stopped, timeout, |stopped| !stopped.contains(&run))
                        .unwrap();
                    assert!(stopped.contains(&run), "the run was never stopped");
                    Err(LinkError::NotConnected("stopped".into()))
                }
                Call::RunStop { run } => {
                    self.stopped.lock().unwrap().push(run);
                    self.moved.notify_all();
                    Ok(serde_json::json!(true).into())
                }
                call => panic!("only runs and stops are asked: {call:?}"),
            }
        }
    }

    /// A run its wait let go of is asked to stop on its node, and a
    /// coordinator that ends asks its node to stop every run it has going.
    #[test]
    fn a_let_go_run_and_a_coordinators_end_stop_the_runs_going() {
        let node = Arc::new(Holding::default());
        let mut workers = RunWorkers::new(Arc::clone(&node) as Arc<dyn NodeLink>);
        workers.start(vec![job(1, "hold"), job(2, "hold")]);
        workers.stop(vec![(1, "wait-1#1".to_owned())]);
        drop(workers);
        let mut stopped = node.stopped.lock().unwrap().clone();
        stopped.sort();
        stopped.dedup();
        assert_eq!(stopped, ["wait-1#1", "wait-2#2"]);
    }

    /// Each run's answer comes back with its owner and token: the node's
    /// end as the wait reads it, and a node that cannot be asked as not run.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the workers' answers"
    )]
    fn each_run_answers_its_end_or_not_run() {
        let mut workers = RunWorkers::new(Arc::new(Node));
        workers.start(vec![
            job(1, "exit 0"),
            job(2, "exit 3"),
            job(3, "slow"),
            job(4, "gone"),
            job(5, "away"),
        ]);
        let mut answers = Vec::new();
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while answers.len() < 5 && std::time::Instant::now() < until {
            answers.extend(workers.finished().runs);
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the workers' answers, each within its run's bound
        }
        answers.sort_by_key(|(_, token, _)| *token);
        assert_eq!(
            answers
                .iter()
                .map(|(_, token, result)| (*token, *result))
                .collect::<Vec<_>>(),
            vec![
                (1, RunResult::Exited { code: Some(0) }),
                (2, RunResult::Exited { code: Some(3) }),
                (3, RunResult::TimedOut),
                (4, RunResult::NotRun),
                (5, RunResult::NotRun),
            ]
        );
        assert!(workers.finished().is_empty());
    }

    /// A node that never answers a run and holds each stop past its wait.
    struct Deaf;

    impl NodeLink for Deaf {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            let (_keep, never) = channel::<()>();
            let _ = never.recv_timeout(timeout); // wait-ok: a node that does not answer within the caller's bound
            Err(LinkError::Unknown(format!("no answer to {call:?}")))
        }
    }

    /// A coordinator that ends waits for its asks and its runs' answers
    /// [`STOP_WAIT`] in all, never for a run's own timeout, and a stop the
    /// node did not answer comes back unanswered for the core to ask again.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the stop's answer"
    )]
    fn an_ending_coordinator_waits_a_bounded_time_and_an_unanswered_stop_says_so() {
        let mut workers = RunWorkers::new(Arc::new(Deaf));
        workers.stop(vec![(9, "wait-9#9".to_owned())]);
        let until = Instant::now() + Duration::from_secs(30);
        let stops = loop {
            let ended = workers.finished();
            if !ended.stops.is_empty() || Instant::now() > until {
                break ended.stops;
            }
            std::thread::sleep(Duration::from_millis(20)); // wait-ok: the stop's answer, within its 10 s wait
        };
        assert_eq!(stops, [(9, false)]);
        let mut long = job(1, "hold");
        long.timeout_ms = 3_600_000;
        workers.start(vec![long]);
        let started = Instant::now();
        drop(workers);
        assert!(
            started.elapsed() < STOP_WAIT + Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
    }
}
