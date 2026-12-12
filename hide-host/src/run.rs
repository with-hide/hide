//! One run of a command line a wait names (`Call::RunLine`, mission-151):
//! the line runs once in its folder through the account's shell
//! (`hide_platform::programs::line_command`), with no input, and the run's
//! whole tree is ended at its timeout, when the node closes, and when this
//! process ends without returning (`run_to_end_tied`). The answer is how it
//! ended; what it wrote stays here, its last bytes in the diagnostic log.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use hide_node_link::run::{RUN_TIMEOUT_MAX, RUN_TIMEOUT_MIN, RunEnd, valid_line};
use hide_platform::process::RunFailure;

use crate::error::{ErrorCode, HostError, HostResult};

/// The most of each of a run's outputs the log keeps: its last bytes, where
/// a failing command says why. The run itself reads at most
/// `hide_platform::process::RUN_OUTPUT_CAP` of each.
const LOGGED_OUTPUT_BYTES: usize = 1024;

/// Runs `line` once in `folder`, ended after `timeout_ms` or when `stop` is
/// raised. A line or timeout a run does not take is refused unrun; a shell
/// that cannot start (the folder gone included) is `StartFailed`.
pub fn run(
    line: &str,
    folder: &Path,
    timeout_ms: u64,
    subject: &str,
    stop: &AtomicBool,
) -> HostResult<RunEnd> {
    let timeout = Duration::from_millis(timeout_ms);
    if !valid_line(line) || !(RUN_TIMEOUT_MIN..=RUN_TIMEOUT_MAX).contains(&timeout) {
        return Err(HostError::new(
            ErrorCode::InvalidRequest,
            "A run takes one line of at most 4 KiB and a timeout from 1s to 1h",
        ));
    }
    let started = Instant::now();
    let log =
        |end: &str, code: Option<i32>, outputs: Option<(&str, &str)>, error: Option<String>| {
            hide_platform::diagnostic!(serde_json::json!({
                "component": "host", "kind": "run.ended", "subject": subject,
                "end": end, "code": code,
                "elapsed_ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "stdout_tail": outputs.map(|(out, _)| tail(out)),
                "stderr_tail": outputs.map(|(_, err)| tail(err)),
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
    match hide_platform::process::run_to_end_tied(&mut command, timeout, stop) {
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
                "The node closed before the run ended",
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
        run(line, folder, timeout_ms, "test", &AtomicBool::new(false))
    }

    /// A line's exit code is the answer, read in its folder: `0` for a file
    /// that is there, another code for one that is not.
    #[test]
    fn a_run_answers_its_exit_code_in_its_folder() {
        let folder = folder();
        std::fs::write(folder.path().join("there"), "").unwrap();
        let (present, absent, three) = if cfg!(windows) {
            (
                "if (Test-Path there) { exit 0 } else { exit 1 }",
                "if (Test-Path gone) { exit 0 } else { exit 1 }",
                "exit 3",
            )
        } else {
            ("test -f there", "test -f gone", "exit 3")
        };
        assert_eq!(
            run_in(folder.path(), present, 10_000).unwrap(),
            RunEnd::Exited { code: Some(0) }
        );
        assert_eq!(
            run_in(folder.path(), absent, 10_000).unwrap(),
            RunEnd::Exited { code: Some(1) }
        );
        assert_eq!(
            run_in(folder.path(), three, 10_000).unwrap(),
            RunEnd::Exited { code: Some(3) }
        );
    }

    /// A run past its timeout is ended with what it started: a child the
    /// line started in the background no longer runs once the answer is
    /// back. The child writes its pid first; the line sleeps until then.
    #[test]
    fn a_run_past_its_timeout_ends_with_its_tree() {
        let folder = folder();
        let pid_file = folder.path().join("child.pid");
        let line = if cfg!(windows) {
            format!(
                "$child = Start-Process -NoNewWindow -PassThru powershell -ArgumentList '-NoProfile','-Command','Start-Sleep 60'; Set-Content -NoNewline -Path '{}' -Value $child.Id; Start-Sleep 60",
                pid_file.display()
            )
        } else {
            format!("sleep 60 & echo $! > '{}'; sleep 60", pid_file.display())
        };
        let started = Instant::now();
        assert_eq!(
            run_in(folder.path(), &line, 5_000).unwrap(),
            RunEnd::TimedOut
        );
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "{:?}",
            started.elapsed()
        );
        let child: u32 = std::fs::read_to_string(&pid_file)
            .expect("the line wrote its child's pid before its timeout")
            .trim()
            .parse()
            .unwrap();
        wait_for_end(child);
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
            std::thread::sleep(Duration::from_millis(20));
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
