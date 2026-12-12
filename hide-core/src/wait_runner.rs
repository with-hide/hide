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
//! core later); the process holds at most [`THREAD_LIMIT`] run threads and
//! [`STOP_THREAD_LIMIT`] stop threads in all, however many coordinators came
//! and went, and a run or a stop
//! past it is not started (the run answers not run, nothing sent; the stop
//! is asked again). A coordinator that ends asks its node to stop every run
//! it has going and waits for those asks and those runs' answers for
//! [`STOP_WAIT`] in all, outside the runtime's lock: a stopped run answers at
//! once, and its link's close answers every call it holds. A worker whose
//! node answers nothing even then ends with its call, by the run's timeout
//! and [`ANSWER_GRACE`], and holds its place under [`THREAD_LIMIT`] until
//! then.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::sync::{Arc, LazyLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use hide_node_link::LinkError;
use hide_node_link::protocol::Call;
use hide_node_link::run::{RunEnd, StopAnswer};

use crate::node_access::{NodeLink, call_as};
use crate::runtime::wait_runs::{RunAnswer, RunJob, RunOwner};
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

/// The run threads, and apart from them the stop threads, the process holds
/// at once across every coordinator: sixteen machines' worth of each, so a
/// stop always has a place while runs fill theirs.
const THREAD_LIMIT: usize = 16 * hide_node_link::run::RUN_LANE;
const STOP_THREAD_LIMIT: usize = 16 * ASKING_LIMIT;

/// The places under [`THREAD_LIMIT`] and [`STOP_THREAD_LIMIT`] the process's
/// threads hold.
static RUN_THREADS: LazyLock<Threads> = LazyLock::new(|| Threads::new(THREAD_LIMIT));
static STOP_THREADS: LazyLock<Threads> = LazyLock::new(|| Threads::new(STOP_THREAD_LIMIT));

/// A count of threads and its limit, shared by every coordinator (a test's
/// own, in a test), and the owner of the threads a coordinator that ended
/// left waiting on a node that did not answer: every coordinator's pass
/// joins the ones that ended since.
#[derive(Clone)]
struct Threads {
    held: Arc<AtomicUsize>,
    limit: usize,
    left: Arc<std::sync::Mutex<Vec<JoinHandle<()>>>>,
}

/// One place under the limit, given back when its thread ends.
struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Threads {
    fn new(limit: usize) -> Self {
        Self {
            held: Arc::default(),
            limit,
            left: Arc::default(),
        }
    }

    /// Takes on a thread its coordinator ended before it did.
    fn keep(&self, thread: JoinHandle<()>) {
        self.left
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(thread);
    }

    /// Joins the threads taken on that have ended.
    fn reap(&self) {
        let mut left = self.left.lock().unwrap_or_else(|error| error.into_inner());
        let mut kept = Vec::with_capacity(left.len());
        for thread in left.drain(..) {
            if thread.is_finished() {
                let _ = thread.join();
            } else {
                kept.push(thread);
            }
        }
        *left = kept;
    }

    fn take(&self) -> Option<Place> {
        if self.held.fetch_add(1, Ordering::AcqRel) >= self.limit {
            self.held.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Place(Arc::clone(&self.held)))
    }
}

/// A thread's answer, and the thread, joined once it answered.
struct Worker<T> {
    answer: Receiver<T>,
    thread: Option<JoinHandle<()>>,
}

impl<T> Worker<T> {
    /// Starts `work` on a thread named `name` holding a place of `threads`;
    /// past the limit, or a thread the system refuses, answers `refused` at
    /// once, nothing started.
    fn start(
        name: &str,
        threads: &Threads,
        refused: T,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Self
    where
        T: Send + 'static,
    {
        let (sender, answer) = channel();
        let Some(place) = threads.take() else {
            crate::diagnostic!(serde_json::json!({
                "component": "waits", "kind": "wait.run_threads_full",
                "thread": name, "limit": threads.limit,
            }));
            let _ = sender.send(refused);
            return Self {
                answer,
                thread: None,
            };
        };
        let answered = sender.clone();
        let spawned = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let _place = place;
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
    worker: Worker<RunAnswer>,
}

/// One ask to stop a run, by the run's token.
struct Asking {
    token: u64,
    worker: Worker<Option<StopAnswer>>,
}

/// What came back since the last look: each run's answer with its owner and
/// token, and each stop's by token (`None` when the node did not answer).
#[derive(Default)]
pub(crate) struct Ended {
    pub(crate) runs: Vec<(RunOwner, u64, RunAnswer)>,
    pub(crate) stops: Vec<(u64, Option<StopAnswer>)>,
}

impl Ended {
    pub(crate) fn is_empty(&self) -> bool {
        self.runs.is_empty() && self.stops.is_empty()
    }
}

/// The runs one machine's coordinator has in flight, and its asks to stop.
pub(crate) struct RunWorkers {
    node: Arc<dyn NodeLink>,
    /// How long an ending coordinator waits for its asks and runs.
    stop_wait: Duration,
    run_threads: Threads,
    stop_threads: Threads,
    running: Vec<Running>,
    asking: Vec<Asking>,
}

impl RunWorkers {
    pub(crate) fn new(node: Arc<dyn NodeLink>) -> Self {
        Self::counted(node, RUN_THREADS.clone(), STOP_THREADS.clone(), STOP_WAIT)
    }

    fn counted(
        node: Arc<dyn NodeLink>,
        run_threads: Threads,
        stop_threads: Threads,
        stop_wait: Duration,
    ) -> Self {
        Self {
            node,
            stop_wait,
            run_threads,
            stop_threads,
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
            // Past the threads' limit nothing is sent: a settled not run.
            let worker = Worker::start(
                "hide-wait-run",
                &self.run_threads,
                RunAnswer::Settled(RunResult::NotRun),
                move || run_on(node.as_ref(), job),
            );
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
            let worker = Worker::start("hide-wait-run-stop", &self.stop_threads, None, move || {
                stop_on(node.as_ref(), run)
            });
            self.asking.push(Asking { token, worker });
        }
    }

    /// The answers that came since the last call. It also joins the
    /// threads an ended coordinator left that have ended since.
    pub(crate) fn finished(&mut self) -> Ended {
        self.run_threads.reap();
        self.stop_threads.reap();
        let mut ended = Ended::default();
        self.running.retain_mut(|running| {
            match running.worker.answered(None, RunAnswer::Unknown) {
                Some(result) => {
                    ended
                        .runs
                        .push((running.owner.clone(), running.token, result));
                    false
                }
                None => true,
            }
        });
        self.asking
            .retain_mut(|asking| match asking.worker.answered(None, None) {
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
    /// the asks and the runs' answers are waited for, [`STOP_WAIT`] in all;
    /// a thread still waiting then is handed to the threads' owner, which
    /// joins it once its call ended.
    fn drop(&mut self) {
        let going: Vec<(u64, String)> = self
            .running
            .iter()
            .map(|running| (running.token, running.run.clone()))
            .collect();
        self.stop(going);
        let until = Instant::now() + self.stop_wait;
        let left = || Some(until.saturating_duration_since(Instant::now()));
        for asking in &mut self.asking {
            if asking.worker.answered(left(), None).is_none()
                && let Some(thread) = asking.worker.thread.take()
            {
                self.stop_threads.keep(thread);
            }
        }
        for running in &mut self.running {
            if running
                .worker
                .answered(left(), RunAnswer::Unknown)
                .is_none()
                && let Some(thread) = running.worker.thread.take()
            {
                // Its node answers nothing: the thread ends with its call,
                // and the threads' owner joins it then.
                crate::diagnostic!(serde_json::json!({
                    "component": "waits", "kind": "wait.run_worker_left",
                    "run": running.run,
                }));
                self.run_threads.keep(thread);
            }
        }
        self.run_threads.reap();
        self.stop_threads.reap();
    }
}

/// Asks `node` to stop run `run`: what the node said of it, or `None` when
/// it did not answer.
fn stop_on(node: &dyn NodeLink, run: String) -> Option<StopAnswer> {
    match call_as::<StopAnswer>(node, Call::RunStop { run: run.clone() }, STOP_WAIT) {
        Ok(answer) => Some(answer),
        Err(error) => {
            crate::diagnostic!(serde_json::json!({
                "component": "waits", "kind": "wait.run_stop_unasked",
                "run": run,
                "failure": crate::node_access::link_failure_code(&error),
            }));
            None
        }
    }
}

/// Runs `job` on `node` and waits for its end. The node's answer is settled
/// (an end, or a refusal: the run is not going there), and so is a call
/// that sent nothing; a call that failed on the way or went unanswered is
/// unknown (why is logged), since the run may still be going or waiting on
/// the node.
fn run_on(node: &dyn NodeLink, job: RunJob) -> RunAnswer {
    let timeout = Duration::from_millis(job.timeout_ms) + ANSWER_GRACE;
    let subject = job.subject.clone();
    let call = Call::RunLine {
        line: job.line,
        folder: job.folder,
        timeout_ms: job.timeout_ms,
        subject: job.subject,
        run: job.run,
    };
    let failure = match call_as::<RunEnd>(node, call, timeout) {
        Ok(RunEnd::Exited { code }) => return RunAnswer::Settled(RunResult::Exited { code }),
        Ok(RunEnd::TimedOut) => return RunAnswer::Settled(RunResult::TimedOut),
        Ok(RunEnd::StartFailed) => return RunAnswer::Settled(RunResult::NotRun),
        Err(error) => error,
    };
    crate::diagnostic!(serde_json::json!({
        "component": "waits", "kind": "wait.run_unasked",
        "subject": subject,
        "failure": crate::node_access::link_failure_code(&failure),
    }));
    match failure {
        LinkError::NotConnected(_) | LinkError::Busy => RunAnswer::Settled(RunResult::NotRun),
        // A run whose end the node could not follow is not settled.
        LinkError::Refused(refused) if refused.code != hide_node_link::ErrorCode::Io => {
            RunAnswer::Settled(RunResult::NotRun)
        }
        LinkError::Refused(_) | LinkError::Unknown(_) => RunAnswer::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_node_link::{ErrorCode, HostError, LinkAnswer, LinkError};
    use std::sync::{Condvar, Mutex};

    /// A node that answers each run by its line: `exit <n>`, `slow` past its
    /// timeout, `gone` as a folder it cannot run in, `refused` as a run it
    /// refused unrun, `lost` with no known end, anything else as a link that
    /// sent nothing.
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
                "refused" => {
                    return Err(LinkError::Refused(HostError::new(
                        ErrorCode::Cancelled,
                        "stopped before it started",
                    )));
                }
                "lost" => return Err(LinkError::Unknown("the link closed".into())),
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

    fn threads(limit: usize) -> Threads {
        Threads::new(limit)
    }

    /// A node whose runs go until it is asked to stop them, as a node's
    /// runs do: the stop answers going, and the run's own call then answers
    /// cancelled. It counts the run calls still waiting.
    #[derive(Default)]
    struct Holding {
        stopped: Mutex<Vec<String>>,
        waiting: Mutex<usize>,
        moved: Condvar,
    }

    impl NodeLink for Holding {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            match call {
                Call::RunLine { run, .. } => {
                    *self.waiting.lock().unwrap() += 1;
                    let stopped = self.stopped.lock().unwrap();
                    let (stopped, _) = self
                        .moved
                        .wait_timeout_while(stopped, timeout, |stopped| !stopped.contains(&run))
                        .unwrap();
                    assert!(stopped.contains(&run), "the run was never stopped");
                    drop(stopped);
                    *self.waiting.lock().unwrap() -= 1;
                    Err(LinkError::Refused(HostError::new(
                        ErrorCode::Cancelled,
                        "stopped",
                    )))
                }
                Call::RunStop { run } => {
                    self.stopped.lock().unwrap().push(run);
                    self.moved.notify_all();
                    Ok(serde_json::to_value(StopAnswer::Going).unwrap().into())
                }
                call => panic!("only runs and stops are asked: {call:?}"),
            }
        }
    }

    /// A run its wait let go of is asked to stop on its node, which answers
    /// it going; its own call then settles. A coordinator that ends asks its
    /// node to stop every run it has going, and its workers have ended once
    /// it is gone.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the workers' answers"
    )]
    fn a_stopped_run_settles_by_its_own_answer_and_an_ending_coordinator_leaves_no_worker() {
        let node = Arc::new(Holding::default());
        let mut workers = RunWorkers::new(Arc::clone(&node) as Arc<dyn NodeLink>);
        workers.start(vec![job(1, "hold"), job(2, "hold")]);
        workers.stop(vec![(1, "wait-1#1".to_owned())]);
        let until = Instant::now() + Duration::from_secs(10);
        let (mut runs, mut stops) = (Vec::new(), Vec::new());
        while (runs.is_empty() || stops.is_empty()) && Instant::now() < until {
            let ended = workers.finished();
            runs.extend(ended.runs);
            stops.extend(ended.stops);
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the stop's and the run's answers, within 10 s
        }
        assert_eq!(
            stops,
            [(1, Some(StopAnswer::Going))],
            "going is not settled"
        );
        assert_eq!(
            runs.iter()
                .map(|(_, token, answer)| (*token, *answer))
                .collect::<Vec<_>>(),
            [(1, RunAnswer::Settled(RunResult::NotRun))],
            "its own call settles it"
        );
        let held = Arc::clone(&workers.run_threads.held);
        drop(workers);
        let mut stopped = node.stopped.lock().unwrap().clone();
        stopped.sort();
        assert_eq!(stopped, ["wait-1#1", "wait-2#2"]);
        assert_eq!(*node.waiting.lock().unwrap(), 0, "no run call left waiting");
        let until = Instant::now() + Duration::from_secs(5);
        while held.load(Ordering::Acquire) > 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the joined workers' places given back
        }
        assert_eq!(held.load(Ordering::Acquire), 0, "every worker ended");
    }

    /// Each run's answer comes back with its owner and token: an end the
    /// node settled, a refusal or a call that sent nothing as a settled not
    /// run, and a call with no known end as unknown.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the workers' answers"
    )]
    fn each_run_answers_its_end_and_a_lost_call_is_unknown() {
        let mut workers = RunWorkers::new(Arc::new(Node));
        workers.start(vec![
            job(1, "exit 0"),
            job(2, "exit 3"),
            job(3, "slow"),
            job(4, "gone"),
            job(5, "away"),
            job(6, "refused"),
            job(7, "lost"),
        ]);
        let mut answers = Vec::new();
        let until = Instant::now() + Duration::from_secs(10);
        while answers.len() < 7 && Instant::now() < until {
            answers.extend(workers.finished().runs);
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the workers' answers, each within its run's bound
        }
        answers.sort_by_key(|(_, token, _)| *token);
        let settled = RunAnswer::Settled;
        assert_eq!(
            answers
                .iter()
                .map(|(_, token, answer)| (*token, *answer))
                .collect::<Vec<_>>(),
            vec![
                (1, settled(RunResult::Exited { code: Some(0) })),
                (2, settled(RunResult::Exited { code: Some(3) })),
                (3, settled(RunResult::TimedOut)),
                (4, settled(RunResult::NotRun)),
                (5, settled(RunResult::NotRun)),
                (6, settled(RunResult::NotRun)),
                (7, RunAnswer::Unknown),
            ]
        );
        assert!(workers.finished().is_empty());
    }

    /// The process's run threads stay under their limit however many
    /// coordinators come: a run past it is a settled not run, nothing sent,
    /// and a stop still has a place of its own.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the workers' answers"
    )]
    fn runs_past_the_threads_limit_send_nothing_and_stops_keep_their_place() {
        let node = Arc::new(Holding::default());
        let (runs, stops) = (threads(2), threads(2));
        let mut first = RunWorkers::counted(
            Arc::clone(&node) as Arc<dyn NodeLink>,
            runs.clone(),
            stops.clone(),
            STOP_WAIT,
        );
        let mut second = RunWorkers::counted(
            Arc::clone(&node) as Arc<dyn NodeLink>,
            runs.clone(),
            stops,
            STOP_WAIT,
        );
        first.start(vec![job(1, "hold")]);
        second.start(vec![job(2, "hold"), job(3, "hold")]);
        let until = Instant::now() + Duration::from_secs(10);
        let mut refused = Vec::new();
        while refused.is_empty() && Instant::now() < until {
            refused.extend(second.finished().runs);
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the refused run's answer, at once
        }
        assert_eq!(
            refused
                .iter()
                .map(|(_, token, answer)| (*token, *answer))
                .collect::<Vec<_>>(),
            [(3, RunAnswer::Settled(RunResult::NotRun))]
        );
        assert_eq!(runs.held.load(Ordering::Acquire), 2);
        drop(first);
        drop(second);
        assert_eq!(*node.waiting.lock().unwrap(), 0, "both runs were stopped");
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

    /// A stop the node did not answer comes back unanswered, for the core
    /// to ask again.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the stop's answer"
    )]
    fn an_unanswered_stop_says_so() {
        let mut workers = RunWorkers::counted(Arc::new(Deaf), threads(4), threads(4), STOP_WAIT);
        workers.stop(vec![(9, "wait-9#9".to_owned())]);
        let until = Instant::now() + Duration::from_secs(30);
        let stops = loop {
            let ended = workers.finished();
            if !ended.stops.is_empty() || Instant::now() > until {
                break ended.stops;
            }
            std::thread::sleep(Duration::from_millis(20)); // wait-ok: the stop's answer, within its 10 s wait
        };
        assert_eq!(stops, [(9, None)]);
    }

    /// A node whose run calls wait until the test lets them go, and which
    /// answers each stop that the run is absent.
    #[derive(Default)]
    struct Gate {
        open: Mutex<bool>,
        waiting: Mutex<usize>,
        moved: Condvar,
    }

    impl NodeLink for Gate {
        fn call(&self, call: Call, timeout: Duration) -> Result<LinkAnswer, LinkError> {
            if let Call::RunStop { .. } = call {
                return Ok(serde_json::to_value(StopAnswer::Absent).unwrap().into());
            }
            *self.waiting.lock().unwrap() += 1;
            self.moved.notify_all();
            let open = self.open.lock().unwrap();
            let _ = self
                .moved
                .wait_timeout_while(open, timeout, |open| !*open)
                .unwrap();
            *self.waiting.lock().unwrap() -= 1;
            Err(LinkError::Unknown("the gate let it go".into()))
        }
    }

    /// A coordinator that ends waits its bounded time, never a run's own
    /// timeout; a worker its node leaves waiting then is handed to the
    /// threads' owner, which joins it once its call ended, at the next pass
    /// of any coordinator sharing it.
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for the threads' places"
    )]
    fn an_ending_coordinator_hands_a_waiting_worker_to_an_owner_that_joins_it() {
        let gate = Arc::new(Gate::default());
        let runs = threads(4);
        let wait = Duration::from_millis(200);
        let mut workers = RunWorkers::counted(
            Arc::clone(&gate) as Arc<dyn NodeLink>,
            runs.clone(),
            threads(4),
            wait,
        );
        let mut long = job(1, "hold");
        long.timeout_ms = 3_600_000;
        workers.start(vec![long]);
        let until = Instant::now() + Duration::from_secs(10);
        while *gate.waiting.lock().unwrap() == 0 && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the run's call reached the node
        }
        let started = Instant::now();
        drop(workers);
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(runs.left.lock().unwrap().len(), 1, "handed to the owner");
        assert_eq!(runs.held.load(Ordering::Acquire), 1);
        *gate.open.lock().unwrap() = true;
        gate.moved.notify_all();
        let mut next = RunWorkers::counted(
            Arc::clone(&gate) as Arc<dyn NodeLink>,
            runs.clone(),
            threads(4),
            wait,
        );
        let until = Instant::now() + Duration::from_secs(10);
        while !runs.left.lock().unwrap().is_empty() && Instant::now() < until {
            next.finished();
            std::thread::sleep(Duration::from_millis(5)); // wait-ok: the let-go worker's end, at once
        }
        assert!(runs.left.lock().unwrap().is_empty(), "joined");
        assert_eq!(runs.held.load(Ordering::Acquire), 0, "its place given back");
    }
}
