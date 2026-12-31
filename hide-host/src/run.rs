//! One run of a command line a wait names (`Call::RunLine`, mission-151):
//! the line runs once in its folder through the account's shell
//! (`hide_platform::programs::line_command`), with no input, and the run's
//! whole tree is ended at its timeout, when its wait lets go of it
//! (`Call::RunStop`), when the node closes, and when this process ends
//! without returning (`run_to_end_tied`). The answer is how it ended; what
//! it wrote stays here, its kept output's last bytes in the diagnostic log.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_node_link::run::{RUN_TIMEOUT_MAX, RUN_TIMEOUT_MIN, RunEnd, StopAnswer, valid_line};
use hide_platform::process::RunFailure;

use crate::error::{ErrorCode, HostError, HostResult};

/// The most of each of a run's outputs the log keeps: the last bytes of
/// what the run kept, which is the first
/// `hide_platform::process::RUN_OUTPUT_CAP` bytes of each output; a longer
/// output's end is not kept, and the log says it was cut.
const LOGGED_OUTPUT_BYTES: usize = 1024;

/// The runs of one link (or of this machine's own node), each by the name
/// its core gave it (`Call::RunLine`'s `run`): the ones read and waiting for
/// a worker, each with whether it was asked to stop; the ones going, with the
/// flag that ends each; the names of the last ones that ended; and the names
/// asked to stop that had not come yet, so that such a run never starts. It
/// lives as long as its link and is closed with it: every run going is ended
/// and no other starts.
#[derive(Debug, Default)]
pub struct Runs {
    going: Mutex<Going>,
}

/// The names of runs that ended a link keeps, oldest let go of first: a
/// stop for one is answered absent with nothing kept.
const ENDED_KEPT: usize = 1024;

/// The names of runs still to come a link keeps. None is ever let go of
/// while its run can still come, since its run would then start: past this
/// a stop is answered full, and its core asks again (engineering rule 15).
/// A run whose stop overtook it on the link comes right after, so only a
/// stop for a run that ended longer ago than [`ENDED_KEPT`] runs is kept
/// for nothing.
const COMING_KEPT: usize = 256;

#[derive(Debug, Default)]
struct Going {
    closed: bool,
    /// Read and waiting for a worker, and whether asked to stop.
    queued: HashMap<String, bool>,
    stops: HashMap<String, Arc<AtomicBool>>,
    ended: VecDeque<String>,
    coming: HashSet<String>,
}

impl Runs {
    fn going(&self) -> std::sync::MutexGuard<'_, Going> {
        self.going.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Notes run `run` read off the link and waiting for a worker.
    pub fn queue(&self, run: &str) {
        self.going().queued.entry(run.to_owned()).or_insert(false);
    }

    /// Lets go of a run `queue` noted that never reached a worker (its lane
    /// was full).
    pub fn unqueue(&self, run: &str) {
        self.going().queued.remove(run);
    }

    /// Ends run `run` (`Call::RunStop`), or keeps it from starting.
    pub fn stop(&self, run: &str) -> StopAnswer {
        let mut going = self.going();
        if let Some(stop) = going.stops.get(run) {
            stop.store(true, Ordering::Release);
            return StopAnswer::Going;
        }
        if let Some(stopped) = going.queued.get_mut(run) {
            *stopped = true;
            return StopAnswer::Stopped;
        }
        if going.ended.iter().any(|name| name == run) || going.coming.contains(run) {
            return StopAnswer::Absent;
        }
        if going.coming.len() >= COMING_KEPT {
            return StopAnswer::Full;
        }
        going.coming.insert(run.to_owned());
        StopAnswer::Absent
    }

    /// Ends every run going and refuses any other, as the node closes.
    pub fn close(&self) {
        let mut going = self.going();
        going.closed = true;
        for stop in going.stops.values() {
            stop.store(true, Ordering::Release);
        }
    }

    /// Holds a place for run `run`: its stop flag, given back when the run
    /// ends. Refused once the node closed, for a name asked to stop before
    /// it started, and for a name already going.
    fn hold<'a>(&'a self, run: &str) -> HostResult<Held<'a>> {
        let mut going = self.going();
        let stopped_queued = going.queued.remove(run) == Some(true);
        let stopped_coming = going.coming.remove(run);
        if going.closed {
            return Err(HostError::new(
                ErrorCode::Cancelled,
                "The node closed before the run started",
            ));
        }
        if stopped_queued || stopped_coming {
            return Err(HostError::new(
                ErrorCode::Cancelled,
                "The run was stopped before it started",
            ));
        }
        if going.stops.contains_key(run) {
            return Err(HostError::new(
                ErrorCode::InvalidRequest,
                format!("A run named {run} is already going"),
            ));
        }
        let stop = Arc::new(AtomicBool::new(false));
        going.stops.insert(run.to_owned(), Arc::clone(&stop));
        Ok(Held {
            runs: self,
            run: run.to_owned(),
            stop,
        })
    }

    #[cfg(test)]
    fn count(&self) -> usize {
        self.going().stops.len()
    }
}

/// A run's place among [`Runs`], given back on every way out.
struct Held<'a> {
    runs: &'a Runs,
    run: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let mut going = self.runs.going();
        going.stops.remove(&self.run);
        if going.ended.len() >= ENDED_KEPT {
            going.ended.pop_front();
        }
        going.ended.push_back(std::mem::take(&mut self.run));
    }
}

/// Runs `line` once in `folder` as run `run` of `runs`, ended after
/// `timeout_ms` or when [`Runs::stop`] or [`Runs::close`] reaches it. A line
/// or timeout a run does not take is refused unrun; a shell that cannot
/// start (the folder gone included) is `StartFailed`.
pub fn run(
    line: &str,
    folder: &Path,
    timeout_ms: u64,
    subject: &str,
    run: &str,
    runs: &Runs,
) -> HostResult<RunEnd> {
    let timeout = Duration::from_millis(timeout_ms);
    if !valid_line(line) || !(RUN_TIMEOUT_MIN..=RUN_TIMEOUT_MAX).contains(&timeout) {
        return Err(HostError::new(
            ErrorCode::InvalidRequest,
            "A run takes one line of at most 4 KiB and a timeout from 1s to 1h",
        ));
    }
    let held = runs.hold(run)?;
    let started = Instant::now();
    let log =
        |end: &str, code: Option<i32>, outputs: Option<(&str, &str)>, error: Option<String>| {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "host", "kind": "run.ended", "subject": subject,
                "end": end, "code": code,
                "elapsed_ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "stdout_tail": outputs.map(|(out, _)| tail(out)),
                "stderr_tail": outputs.map(|(_, err)| tail(err)),
                "stdout_cut": outputs.is_some_and(|(out, _)| cut(out)),
                "stderr_cut": outputs.is_some_and(|(_, err)| cut(err)),
                "error": error,
            }));
        };
    if !folder.is_dir() {
        log(
            "start_failed",
            None,
            None,
            Some("the folder is not a directory".into()),
        );
        return Ok(RunEnd::StartFailed);
    }
    let mut command = match hide_platform::programs::line_command(line) {
        Ok(command) => command,
        Err(error) => {
            log("start_failed", None, None, Some(error.to_string()));
            return Ok(RunEnd::StartFailed);
        }
    };
    command.current_dir(folder);
    match hide_platform::process::run_to_end_tied(&mut command, timeout, &held.stop) {
        Ok(finished) => {
            log(
                "exited",
                finished.code,
                Some((&finished.stdout, &finished.stderr)),
                None,
            );
            Ok(RunEnd::Exited {
                code: finished.code,
            })
        }
        Err(RunFailure::Start(error)) => {
            log("start_failed", None, None, Some(error.to_string()));
            Ok(RunEnd::StartFailed)
        }
        Err(RunFailure::TimedOut) => {
            log("timed_out", None, None, None);
            Ok(RunEnd::TimedOut)
        }
        Err(RunFailure::Stopped) => {
            log("stopped", None, None, None);
            Err(HostError::new(
                ErrorCode::Cancelled,
                "The run was stopped before it ended: its wait let go of it, or the node closed",
            ))
        }
        Err(RunFailure::Wait(error)) => {
            log("failed", None, None, Some(error.to_string()));
            Err(HostError::new(
                ErrorCode::Io,
                format!("The run could not be followed to its end: {error}"),
            ))
        }
    }
}

/// The last [`LOGGED_OUTPUT_BYTES`] of `text`, cut at a character's start.
/// Whether an output reached what a run keeps, so its end was not kept.
fn cut(text: &str) -> bool {
    text.len() >= hide_platform::process::RUN_OUTPUT_CAP
}

fn tail(text: &str) -> &str {
    let mut from = text.len().saturating_sub(LOGGED_OUTPUT_BYTES);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    &text[from..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> tempfile::TempDir {
        tempfile::tempdir().expect("folder")
    }

    fn run_in(folder: &Path, line: &str, timeout_ms: u64) -> HostResult<RunEnd> {
        run(line, folder, timeout_ms, "test", "test#1", &Runs::default())
    }

    /// A line that starts a child in the background, writes the child's
    /// pid to `pid_file` and sleeps a minute.
    fn tree_line(pid_file: &Path) -> String {
        if cfg!(windows) {
            format!(
                "$child = Start-Process -NoNewWindow -PassThru powershell -ArgumentList '-NoProfile','-Command','Start-Sleep 60'; Set-Content -NoNewline -Path '{}' -Value $child.Id; Start-Sleep 60",
                pid_file.display()
            )
        } else {
            format!("sleep 60 & echo $! > '{}'; sleep 60", pid_file.display())
        }
    }

    /// The pid `tree_line` wrote, once it is there.
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for a file the run writes"
    )]
    fn child_of(pid_file: &Path) -> u32 {
        let started = Instant::now();
        loop {
            if let Some(pid) = std::fs::read_to_string(pid_file)
                .ok()
                .and_then(|text| text.trim().parse().ok())
            {
                return pid;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the line never wrote its child's pid"
            );
            std::thread::sleep(Duration::from_millis(20)); // wait-ok: the pid file the line writes, at most 20 s
        }
    }

    /// A line's exit code is the answer, read in its folder: `0` for a file
    /// that is there, another code for one that is not. The folder's name is
    /// one Windows PowerShell 5.1 reads as a pattern, which the folder beside
    /// it matches, and a program the line starts looks for the file, since
    /// PowerShell's own `Test-Path` reads a relative path there as a pattern
    /// too.
    #[test]
    fn a_run_answers_its_exit_code_in_its_folder() {
        let root = folder();
        let folder = root.path().join("app[1]");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(root.path().join("app1")).unwrap();
        std::fs::write(folder.join("there"), "").unwrap();
        let (present, absent, three) = if cfg!(windows) {
            (
                "cmd /d /c 'if exist there (exit 0) else (exit 1)'; exit $LASTEXITCODE",
                "cmd /d /c 'if exist gone (exit 0) else (exit 1)'; exit $LASTEXITCODE",
                "exit 3",
            )
        } else {
            ("test -f there", "test -f gone", "exit 3")
        };
        assert_eq!(
            run_in(&folder, present, 10_000).unwrap(),
            RunEnd::Exited { code: Some(0) }
        );
        assert_eq!(
            run_in(&folder, absent, 10_000).unwrap(),
            RunEnd::Exited { code: Some(1) }
        );
        assert_eq!(
            run_in(&folder, three, 10_000).unwrap(),
            RunEnd::Exited { code: Some(3) }
        );
    }

    /// A run past its timeout is ended with what it started: a child the
    /// line started in the background no longer runs once the answer is
    /// back.
    #[test]
    fn a_run_past_its_timeout_ends_with_its_tree() {
        let folder = folder();
        let pid_file = folder.path().join("child.pid");
        let started = Instant::now();
        assert_eq!(
            run_in(folder.path(), &tree_line(&pid_file), 5_000).unwrap(),
            RunEnd::TimedOut
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{:?}",
            started.elapsed()
        );
        wait_for_end(child_of(&pid_file));
    }

    /// A run its wait let go of (`Call::RunStop`) ends at once with its
    /// tree and answers cancelled; a run whose stop came first never starts;
    /// a name runs once at a time; and a closed node starts no run.
    #[test]
    fn a_stopped_run_ends_with_its_tree_at_once() {
        let folder = folder();
        let pid_file = folder.path().join("child.pid");
        let runs = Arc::new(Runs::default());
        let going = {
            let (runs, folder, line) = (
                Arc::clone(&runs),
                folder.path().to_owned(),
                tree_line(&pid_file),
            );
            std::thread::spawn(move || run(&line, &folder, 600_000, "test", "wait-1#3", &runs))
        };
        let child = child_of(&pid_file);
        let twice = run("exit 0", folder.path(), 10_000, "test", "wait-1#3", &runs).unwrap_err();
        assert_eq!(twice.code, ErrorCode::InvalidRequest, "one run per name");
        // A stop that comes before its run, still queued or on the link:
        // the run never starts.
        assert_eq!(runs.stop("wait-1#9"), StopAnswer::Absent, "not come yet");
        let late = run("exit 0", folder.path(), 10_000, "test", "wait-1#9", &runs).unwrap_err();
        assert_eq!(late.code, ErrorCode::Cancelled, "stopped before it started");
        let started = Instant::now();
        // A run read and waiting for a worker is stopped there.
        runs.queue("wait-1#5");
        assert_eq!(runs.stop("wait-1#5"), StopAnswer::Stopped);
        let queued = run("exit 0", folder.path(), 10_000, "test", "wait-1#5", &runs).unwrap_err();
        assert_eq!(
            queued.code,
            ErrorCode::Cancelled,
            "a stopped queued run never starts"
        );
        assert_eq!(runs.stop("wait-1#3"), StopAnswer::Going);
        let stopped = going.join().unwrap().unwrap_err();
        assert_eq!(stopped.code, ErrorCode::Cancelled);
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{:?}",
            started.elapsed()
        );
        wait_for_end(child);
        assert_eq!(runs.count(), 0, "the place is given back");
        runs.close();
        let refused = run("exit 0", folder.path(), 10_000, "test", "wait-1#4", &runs).unwrap_err();
        assert_eq!(refused.code, ErrorCode::Cancelled);
    }

    /// A stopped run waiting for a worker never starts, however many other
    /// stops come; a stop for a run that ended keeps nothing; and stops for
    /// runs still to come past what the link keeps are answered full, never
    /// by letting go of one still to come.
    #[test]
    fn a_stop_keeps_a_waiting_run_from_starting_however_many_stops_come() {
        let folder = folder();
        let runs = Runs::default();
        run("exit 0", folder.path(), 10_000, "test", "ended#1", &runs).unwrap();
        runs.queue("waiting#1");
        assert_eq!(runs.stop("waiting#1"), StopAnswer::Stopped);
        assert_eq!(runs.stop("coming#0"), StopAnswer::Absent);
        for index in 1..COMING_KEPT {
            assert_eq!(runs.stop(&format!("coming#{index}")), StopAnswer::Absent);
        }
        assert_eq!(
            runs.stop("ended#1"),
            StopAnswer::Absent,
            "an ended run keeps nothing"
        );
        assert_eq!(runs.stop("coming#0"), StopAnswer::Absent, "asked again");
        assert_eq!(runs.stop("one-more#1"), StopAnswer::Full);
        for name in [
            "waiting#1",
            "coming#0",
            &format!("coming#{}", COMING_KEPT - 1),
        ] {
            let refused = run("exit 0", folder.path(), 10_000, "test", name, &runs).unwrap_err();
            assert_eq!(refused.code, ErrorCode::Cancelled, "{name} never starts");
        }
        // A run still to come that came frees its place.
        assert_eq!(runs.stop("one-more#1"), StopAnswer::Absent);
    }

    /// Waits until `pid` has ended; the tree's end is a state the system
    /// reaches after the kill (a Windows job ends its processes after
    /// `TerminateJobObject` returns).
    #[allow(
        clippy::disallowed_methods,
        reason = "a bounded poll for a process's state"
    )]
    fn wait_for_end(pid: u32) {
        let started = Instant::now();
        while hide_platform::process::is_alive(pid) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "the run's background child {pid} outlived it"
            );
            std::thread::sleep(Duration::from_millis(20)); // wait-ok: the run's background child ended, at most 10 s
        }
    }

    /// A folder that is gone is a start failure; a line or timeout a run
    /// does not take is refused unrun.
    #[test]
    fn a_gone_folder_fails_to_start_and_a_bad_ask_is_refused() {
        let gone = folder().path().join("gone");
        assert_eq!(
            run_in(&gone, "exit 0", 10_000).unwrap(),
            RunEnd::StartFailed
        );
        let folder = folder();
        for (line, timeout_ms) in [
            ("", 10_000),
            ("a\nb", 10_000),
            ("exit 0", 999),
            ("exit 0", 3_600_001),
        ] {
            let refused = run_in(folder.path(), line, timeout_ms).unwrap_err();
            assert_eq!(
                refused.code,
                ErrorCode::InvalidRequest,
                "{line:?} {timeout_ms}"
            );
        }
    }

    /// A run's `PATH` is the one a pane's program gets on this machine: the
    /// account's login environment (macOS and Linux: what the login shell
    /// exports; Windows: what a new sign-in gets), the read Hide keeps for
    /// the agents it starts, so `pnpm test` finds what it finds in a pane.
    #[test]
    fn a_run_gets_the_path_a_pane_gets() {
        let folder = folder();
        let line = if cfg!(windows) {
            "[IO.File]::WriteAllText((Join-Path (Get-Location) 'path'), $env:Path)"
        } else {
            "printf %s \"$PATH\" > path"
        };
        assert_eq!(
            run_in(folder.path(), line, 30_000).unwrap(),
            RunEnd::Exited { code: Some(0) }
        );
        let seen = std::fs::read_to_string(folder.path().join("path")).unwrap();
        let expected = hide_platform::programs::account_environment()
            .and_then(|environment| {
                environment
                    .iter()
                    .find(|(name, _)| name.to_string_lossy().eq_ignore_ascii_case("PATH"))
                    .map(|(_, value)| value.to_string_lossy().into_owned())
            })
            .or_else(|| {
                hide_platform::programs::account_path_now()
                    .map(|path| path.to_string_lossy().into_owned())
            })
            .expect("the account's search");
        assert_eq!(seen, expected);
    }

    #[test]
    fn the_log_keeps_the_last_bytes_of_an_output() {
        let long = format!(
            "{}é{}",
            "a".repeat(2000),
            "b".repeat(LOGGED_OUTPUT_BYTES - 1)
        );
        let kept = tail(&long);
        assert!(kept.len() <= LOGGED_OUTPUT_BYTES && kept.ends_with('b'));
        assert_eq!(tail("short"), "short");
    }
}
