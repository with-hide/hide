//! How a Tokio runtime Hide starts ends: never by a plain drop.
//!
//! Tokio's own drop waits, with no bound, for every blocking task the
//! runtime still runs, and panics inside another runtime. An [`OwnedRuntime`]
//! let go ends without waiting, on any thread, in or out of a runtime and
//! under any lock, so a device link dropped while the core holds
//! `Mutex<Runtime>` cannot hold it (with-hide/hide#2635); [`OwnedRuntime::end`]
//! is the one bounded wait, for a process that exits after its roles ended
//! (with-hide/hide#2700).

use std::time::Duration;

use tokio::runtime::Runtime;

/// A runtime that ends within a bound and never blocks the code that lets it
/// go. Its clones of an `Arc` travel with channels, forwards and file routes
/// into other runtimes' tasks, so the last one may be dropped anywhere.
pub struct OwnedRuntime(Option<Runtime>);

impl OwnedRuntime {
    pub fn new(runtime: Runtime) -> Self {
        Self(Some(runtime))
    }

    /// Ends the runtime, waiting at most `within` for the blocking work it
    /// still runs; work past that is left to end with the process. Answers
    /// whether the bound ran out, so blocking work was left running: Tokio
    /// returns as soon as that work ends, and only at the bound otherwise.
    /// Called only where blocking is allowed, outside any runtime.
    #[must_use = "a bound that ran out left blocking work running; say so"]
    pub fn end(mut self, within: Duration) -> bool {
        let Some(runtime) = self.0.take() else {
            return false;
        };
        let started = std::time::Instant::now();
        runtime.shutdown_timeout(within);
        started.elapsed() >= within
    }
}

impl std::ops::Deref for OwnedRuntime {
    type Target = Runtime;

    fn deref(&self) -> &Runtime {
        self.0
            .as_ref()
            .expect("a runtime is taken only when it ends")
    }
}

impl Drop for OwnedRuntime {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Instant;

    use super::*;

    /// A runtime with one blocking task that runs until `release` is dropped.
    fn held_by_blocking_work() -> (OwnedRuntime, mpsc::Sender<()>) {
        let runtime = OwnedRuntime::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .expect("a runtime"),
        );
        let (release, held) = mpsc::channel::<()>();
        let (running, started) = mpsc::channel();
        runtime.spawn_blocking(move || {
            let _ = running.send(());
            let _ = held.recv();
        });
        started.recv().expect("the blocking work runs");
        (runtime, release)
    }

    /// The exit of a daemon whose blocking work does not end (an SSH step to
    /// a peer that stalls) returns within its bound, not when the work ends.
    #[test]
    fn an_end_returns_within_its_bound_while_blocking_work_runs() {
        let (runtime, release) = held_by_blocking_work();
        let within = Duration::from_millis(100);
        let (ended, returned) = mpsc::channel();
        let exit = std::thread::spawn(move || {
            let started = Instant::now();
            let ran_out = runtime.end(within);
            let _ = ended.send((started.elapsed(), ran_out));
        });
        // The state waited for is the end's return; five seconds is far past
        // the bound, so only a wait for the blocking work reaches it.
        let answer = returned.recv_timeout(Duration::from_secs(5));
        drop(release);
        exit.join().expect("the exit thread");
        let (elapsed, ran_out) = answer.expect("the end returned while the blocking work ran");
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        assert!(ran_out, "the end says it left blocking work running");
    }

    /// An end with no blocking work left returns at once and says its bound
    /// did not run out.
    #[test]
    fn an_end_with_nothing_left_says_its_bound_did_not_run_out() {
        let runtime = OwnedRuntime::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .enable_all()
                .build()
                .expect("a runtime"),
        );
        assert!(!runtime.end(Duration::from_secs(5)));
    }

    /// Let go inside another runtime's task, as a link's last clone may be,
    /// the runtime ends there without the panic of a plain drop.
    #[test]
    fn a_runtime_let_go_inside_another_runtime_ends_there() {
        let (runtime, release) = held_by_blocking_work();
        let outer = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        outer.block_on(async move { drop(runtime) });
        drop(release);
    }
}
