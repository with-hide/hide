//! A wait on a command line (mission-151): `{"run": "<command>", "every":
//! "1m", "timeout": "5m"}` runs the command on the waiter's machine, in its
//! folder, every `every` after the previous run ended, and is met by a run
//! that exits with code 0. The run itself is the node's
//! (`hide_node_link::protocol::Call::RunLine`); when and how often is the
//! core's (`runtime/wait_runs.rs`).

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use hide_node_link::run::RUN_LINE_MAX_BYTES;

/// `every` when none is named: a minute.
pub const DEFAULT_EVERY_SECS: u32 = 60;
/// The shortest `every`: the wait clock's own ten seconds.
pub const MIN_EVERY_SECS: u32 = 10;
/// The longest `every`: an hour.
pub const MAX_EVERY_SECS: u32 = 60 * 60;
/// `timeout` when none is named: five minutes.
pub const DEFAULT_TIMEOUT_SECS: u32 = 5 * 60;
/// The shortest `timeout`: a second.
pub const MIN_TIMEOUT_SECS: u32 = 1;
/// The longest `timeout`: an hour.
pub const MAX_TIMEOUT_SECS: u32 = 60 * 60;

/// The most columns of display width of a command a list, a row or a
/// notice shows before `…`.
pub const SHORT_COMMAND_COLUMNS: usize = 48;

/// The columns `ch` takes on a terminal: two for Hangul, the CJK scripts and
/// full-width forms, one otherwise (the web's `shortCommand` counts the same).
fn columns(ch: char) -> usize {
    let code = u32::from(ch);
    let wide = (0x1100..=0x115f).contains(&code)
        || (0x2e80..=0xa4cf).contains(&code)
        || (0xac00..=0xd7a3).contains(&code)
        || (0xf900..=0xfaff).contains(&code)
        || (0xfe30..=0xfe4f).contains(&code)
        || (0xff00..=0xff60).contains(&code)
        || (0xffe0..=0xffe6).contains(&code)
        || (0x20000..=0x3fffd).contains(&code);
    if wide { 2 } else { 1 }
}

/// The form a run wait takes, which a refusal names.
pub const RUN_FORM: &str = "one line of at most 4 KiB, with \"every\" from 10s to 1h (default 1m) and \"timeout\" from 1s to 1h (default 5m), such as 30s, 5m or 1h";

/// What a run wait runs: the command exactly as written, how long after a
/// run ends the next starts, and how long one run may take before it is
/// ended with everything it started.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RunAsk {
    pub command: String,
    pub every_secs: u32,
    pub timeout_secs: u32,
}

impl RunAsk {
    /// The ask a plan entry or `hide wait run` writes: the command, and
    /// `every` and `timeout` as `30s`, `5m` or `1h`, each within its bounds;
    /// none for anything else.
    pub fn read(command: &str, every: Option<&str>, timeout: Option<&str>) -> Option<Self> {
        if !hide_node_link::run::valid_line(command) {
            return None;
        }
        let bounded = |span: Option<&str>, default: u32, min: u32, max: u32| match span {
            None => Some(default),
            Some(span) => span_seconds(span).filter(|secs| (min..=max).contains(secs)),
        };
        Some(Self {
            command: command.to_owned(),
            every_secs: bounded(every, DEFAULT_EVERY_SECS, MIN_EVERY_SECS, MAX_EVERY_SECS)?,
            timeout_secs: bounded(
                timeout,
                DEFAULT_TIMEOUT_SECS,
                MIN_TIMEOUT_SECS,
                MAX_TIMEOUT_SECS,
            )?,
        })
    }

    /// Whether it is one [`Self::read`] would make: one line of at most
    /// 4 KiB, its spans within their bounds.
    pub fn valid(&self) -> bool {
        hide_node_link::run::valid_line(&self.command)
            && (MIN_EVERY_SECS..=MAX_EVERY_SECS).contains(&self.every_secs)
            && (MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(&self.timeout_secs)
    }

    /// The ask in words, its command on one short line (operator decision
    /// d1, mission-151): `` command `make test` ``, a longer command cut to
    /// its start of [`SHORT_COMMAND_COLUMNS`] columns and `…`. Lists, rows and notices
    /// name it so; a node's detail and the approval card show it whole
    /// ([`Self::whole_words`]).
    pub fn words(&self) -> String {
        format!("command `{}`", self.short())
    }

    /// The ask in words with its command whole, for a node's detail.
    pub fn whole_words(&self) -> String {
        format!("command `{}`", self.command)
    }

    /// The command on one short line: whole up to [`SHORT_COMMAND_COLUMNS`]
    /// columns of display width, else its start cut there with `…`.
    pub fn short(&self) -> String {
        let mut used = 0;
        let mut cut = String::new();
        for ch in self.command.chars() {
            used += columns(ch);
            if used > SHORT_COMMAND_COLUMNS {
                cut.push('…');
                return cut;
            }
            cut.push(ch);
        }
        cut
    }

    /// `every` as it is written back, `1m`.
    pub fn every(&self) -> String {
        span_words(self.every_secs)
    }

    /// `timeout` as it is written back, `5m`.
    pub fn timeout(&self) -> String {
        span_words(self.timeout_secs)
    }
}

/// `30s`, `5m`, `2h` or `3d` in seconds; anything else is none. The same
/// shape a wait's `for` takes (`waits::span_minutes`), with seconds too.
pub fn span_seconds(span: &str) -> Option<u32> {
    let (digits, unit) = [('s', 1), ('m', 60), ('h', 60 * 60), ('d', 24 * 60 * 60)]
        .into_iter()
        .find_map(|(suffix, unit)| Some((span.strip_suffix(suffix)?, unit)))?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()?.checked_mul(unit)
}

/// `secs` written back in its largest whole unit: `1h`, `5m` or `90s`.
pub fn span_words(secs: u32) -> String {
    match secs {
        secs if secs > 0 && secs.is_multiple_of(3600) => format!("{}h", secs / 3600),
        secs if secs > 0 && secs.is_multiple_of(60) => format!("{}m", secs / 60),
        secs => format!("{secs}s"),
    }
}

/// How a wait's last run ended, as its screens show it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "ended", rename_all = "snake_case")]
pub enum RunResult {
    /// The command exited, with its code; none when a signal ended it.
    Exited { code: Option<i32> },
    /// Its timeout passed and the run was ended with what it started.
    TimedOut,
    /// It could not run: the shell did not start, the folder is gone or its
    /// machine could not be reached. Why is in the diagnostic log.
    NotRun,
}

impl RunResult {
    pub fn key(self) -> &'static str {
        match self {
            Self::Exited { .. } => "exited",
            Self::TimedOut => "timed_out",
            Self::NotRun => "not_run",
        }
    }

    /// Whether it meets the wait: an exit with code 0.
    pub fn met(self) -> bool {
        self == Self::Exited { code: Some(0) }
    }

    /// The result in words, after `last run`: `exit 1`, `timed out (5m)`,
    /// `could not run`.
    pub fn words(self, ask: &RunAsk) -> String {
        match self {
            Self::Exited { code: Some(code) } => format!("exit {code}"),
            Self::Exited { code: None } => "ended by a signal".to_owned(),
            Self::TimedOut => format!("timed out ({})", ask.timeout()),
            Self::NotRun => "could not run".to_owned(),
        }
    }
}

/// A wait's last run, which the screens show where its target is named:
/// when it ended and how. Memory only (`runtime/wait_runs.rs`).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct RunSeen {
    pub at_unix_ms: u64,
    #[serde(flatten)]
    pub result: RunResult,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_ask_reads_its_command_and_spans_within_their_bounds() {
        let ask = RunAsk::read("test -f x", None, None).unwrap();
        assert_eq!(
            (ask.every_secs, ask.timeout_secs, ask.every(), ask.timeout()),
            (60, 300, "1m".to_owned(), "5m".to_owned())
        );
        assert_eq!(ask.words(), "command `test -f x`");
        let long = RunAsk::read(&format!("pnpm test {}", "é".repeat(60)), None, None).unwrap();
        assert_eq!(long.short().chars().count(), SHORT_COMMAND_COLUMNS + 1);
        assert!(long.short().starts_with("pnpm test ") && long.words().ends_with("…`"));
        assert_eq!(long.whole_words(), format!("command `{}`", long.command));
        let exact = RunAsk::read(&"x".repeat(SHORT_COMMAND_COLUMNS), None, None).unwrap();
        assert_eq!(exact.short(), exact.command);
        // A wide character takes two columns.
        let korean = RunAsk::read(&"가".repeat(30), None, None).unwrap();
        assert_eq!(korean.short(), format!("{}…", "가".repeat(24)));
        let ask = RunAsk::read("  make  test ", Some("10s"), Some("1h")).unwrap();
        assert_eq!(ask.command, "  make  test ", "kept exactly as written");
        assert_eq!((ask.every_secs, ask.timeout_secs), (10, 3600));
        assert_eq!(
            RunAsk::read("x", Some("90s"), Some("1s")).unwrap().every(),
            "90s"
        );
        for (command, every, timeout) in [
            ("", None, None),
            ("a\nb", None, None),
            ("x", Some("9s"), None),
            ("x", Some("61m"), None),
            ("x", None, Some("0s")),
            ("x", None, Some("2h")),
            ("x", Some("1w"), None),
            ("x", Some("m"), None),
            ("x", Some("-1m"), None),
            ("x", Some("1.5m"), None),
            // A span that ends in a character of more than one byte.
            ("x", Some("5分"), None),
            ("x", None, Some("1é")),
            ("x", Some("é"), None),
        ] {
            assert_eq!(
                RunAsk::read(command, every, timeout),
                None,
                "{command:?} {every:?} {timeout:?}"
            );
        }
        assert_eq!(
            RunAsk::read(&"x".repeat(RUN_LINE_MAX_BYTES + 1), None, None),
            None
        );
    }

    #[test]
    fn a_result_meets_the_wait_only_by_exit_zero_and_says_how_it_ended() {
        let ask = RunAsk::read("x", None, Some("5m")).unwrap();
        assert!(RunResult::Exited { code: Some(0) }.met());
        for unmet in [
            RunResult::Exited { code: Some(1) },
            RunResult::Exited { code: None },
            RunResult::TimedOut,
            RunResult::NotRun,
        ] {
            assert!(!unmet.met(), "{unmet:?}");
        }
        assert_eq!(RunResult::Exited { code: Some(1) }.words(&ask), "exit 1");
        assert_eq!(RunResult::TimedOut.words(&ask), "timed out (5m)");
        assert_eq!(RunResult::NotRun.words(&ask), "could not run");
        let seen = RunSeen {
            at_unix_ms: 5,
            result: RunResult::Exited { code: Some(2) },
        };
        assert_eq!(
            serde_json::to_value(seen).unwrap(),
            json!({"at_unix_ms": 5, "ended": "exited", "code": 2})
        );
    }
}
