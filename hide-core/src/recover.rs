//! What the daemon does after a panic: it records it, gives up the one piece
//! of work that panicked and goes on, and never ends itself, since most
//! daemons have nobody who would start them again (ADR 0006, A panic in the
//! daemon). A lock a panic poisoned is taken all the same ([`lock`]), and a
//! worker that lives as long as its owner goes on after its own panic
//! ([`Resident`]).

use std::any::Any;
use std::collections::BTreeMap;
use std::io;
use std::panic::{self, AssertUnwindSafe, PanicHookInfo, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Takes `mutex`, whether or not a panic poisoned it.
pub fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How long a worker rests after its first panic; each panic that follows
/// doubles it, up to [`LONGEST_PAUSE`].
const FIRST_PAUSE: Duration = Duration::from_secs(1);
/// The longest rest, and how long a run lasts before the rests start over.
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// A thread whose work is run again when it panics, until the work returns
/// by itself. What the work keeps outside its closure's body stays between
/// two runs, as the panic left it.
pub struct Resident {
    thread: JoinHandle<()>,
    ending: Arc<AtomicBool>,
}

impl Resident {
    /// Starts `work` on a thread named `name`.
    pub fn spawn(name: impl Into<String>, work: impl FnMut() + Send + 'static) -> io::Result<Self> {
        let ending = Arc::new(AtomicBool::new(false));
        let ended = Arc::clone(&ending);
        let thread = thread::Builder::new()
            .name(name.into())
            .spawn(move || keep_running(&ended, work))?;
        Ok(Self { thread, ending })
    }

    /// Waits for the work to return, after its owner told it to stop. A rest
    /// ends at once, and the work a panic cut short runs once more for what
    /// it does last; a panic in that run ends it, and is the answer.
    pub fn join(self) -> thread::Result<()> {
        self.ending.store(true, Ordering::Release);
        self.thread.thread().unpark();
        self.thread.join()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Whether the caller runs on this thread, which cannot join itself.
    pub fn is_current(&self) -> bool {
        self.thread.thread().id() == thread::current().id()
    }
}

fn keep_running(ending: &AtomicBool, mut work: impl FnMut()) {
    let mut pause = Duration::ZERO;
    loop {
        let last = ending.load(Ordering::Acquire);
        let started = Instant::now();
        let Err(panicked) = catch_unwind(AssertUnwindSafe(&mut work)) else {
            return;
        };
        if last {
            resume_unwind(panicked);
        }
        pause = next_pause(pause, started.elapsed());
        let rested = Instant::now() + pause;
        while !ending.load(Ordering::Acquire) {
            let left = rested.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            thread::park_timeout(left);
        }
    }
}

/// The rest after a run that lasted `ran` and panicked, `last` being the
/// rest before that run.
fn next_pause(last: Duration, ran: Duration) -> Duration {
    if ran >= LONGEST_PAUSE {
        FIRST_PAUSE
    } else {
        (last * 2).clamp(FIRST_PAUSE, LONGEST_PAUSE)
    }
}

/// Runs `work`; a panic in it is an error its caller answers as any other
/// failure of that work.
pub fn caught<T>(work: impl FnOnce() -> T) -> Result<T, Box<dyn Any + Send>> {
    catch_unwind(AssertUnwindSafe(work))
}

/// Records every panic of this process in its diagnostic log, caught or not,
/// before the hook installed earlier runs.
pub(crate) fn record_panics() {
    let earlier = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        record(info);
        earlier(info);
    }));
}

/// One record names the thread and the place, never the panic's message,
/// which can hold a person's words. A place that panics again and again is
/// recorded at its 1st, 2nd, 4th, 8th... panic, so it cannot push the rest
/// of the log out.
fn record(info: &PanicHookInfo<'_>) {
    static SEEN: Mutex<BTreeMap<String, u64>> = Mutex::new(BTreeMap::new());
    let at = info
        .location()
        .map(|place| format!("{}:{}", place.file(), place.line()))
        .unwrap_or_default();
    let times = {
        let mut seen = lock(&SEEN);
        let times = seen.entry(at.clone()).or_default();
        *times += 1;
        *times
    };
    if times.is_power_of_two() {
        crate::diagnostic!(serde_json::json!({
            "component": "core",
            "kind": "core.panicked",
            "thread": thread::current().name(),
            "at": at,
            "times": times,
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_worker_that_panics_goes_on_with_what_it_kept() {
        let (jobs, received) = mpsc::channel::<u32>();
        let (done, answers) = mpsc::channel();
        let mut taken = 0;
        let worker = Resident::spawn("planted", move || {
            while let Ok(job) = received.recv() {
                taken += 1;
                assert_ne!(job, 1, "planted");
                done.send((job, taken)).unwrap();
            }
        })
        .unwrap();
        for job in [0, 1, 2] {
            jobs.send(job).unwrap();
        }
        assert_eq!(answers.recv().unwrap(), (0, 1));
        assert_eq!(answers.recv().unwrap(), (2, 3));
        drop(jobs);
        assert!(worker.join().is_ok());
    }

    #[test]
    fn the_rests_grow_to_a_minute_and_start_over_after_a_minute_of_work() {
        let at_once = Duration::ZERO;
        let mut rests = vec![next_pause(Duration::ZERO, at_once)];
        for _ in 0..7 {
            rests.push(next_pause(rests[rests.len() - 1], at_once));
        }
        let seconds: Vec<_> = rests.iter().map(Duration::as_secs).collect();
        assert_eq!(seconds, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(
            next_pause(Duration::from_secs(60), Duration::from_secs(59)),
            Duration::from_secs(60)
        );
        assert_eq!(
            next_pause(Duration::from_secs(60), Duration::from_secs(60)),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn a_join_gives_a_worker_a_panic_cut_short_one_last_run() {
        let runs = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&runs);
        let (started, starting) = mpsc::channel();
        let worker = Resident::spawn("planted", move || {
            started.send(()).unwrap();
            assert_ne!(counted.fetch_add(1, Ordering::SeqCst), 0, "planted");
        })
        .unwrap();
        starting.recv().unwrap();
        assert!(worker.join().is_ok());
        assert_eq!(runs.load(Ordering::SeqCst), 2);

        let worker = Resident::spawn("planted", || panic!("planted")).unwrap();
        assert!(worker.join().is_err(), "a work that only panics still ends");
    }
}
