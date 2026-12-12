//! One run of a command line a wait names (`waits::WaitTarget::Run` in the
//! core, mission-151): the node runs the line once in a folder of its
//! machine, with no input, and ends it with everything it started at the
//! run's timeout. The answer says how it ended and carries none of what it
//! wrote: the node keeps that, capped, in its own diagnostic log.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The longest line a run takes, in bytes: one line a person writes.
pub const RUN_LINE_MAX_BYTES: usize = 4 * 1024;
/// The shortest timeout a run takes.
pub const RUN_TIMEOUT_MIN: Duration = Duration::from_secs(1);
/// The longest timeout a run takes.
pub const RUN_TIMEOUT_MAX: Duration = Duration::from_secs(60 * 60);
/// Runs a node works on at once, on a lane of their own at both ends
/// ([`crate::protocol::Call::is_run`]), so an hour's run never holds a worker
/// an ordinary call needs; the core starts at most this many per machine.
pub const RUN_LANE: usize = 4;

/// Whether `line` is a line a run takes: not empty or blank, one line (no
/// line break), and at most [`RUN_LINE_MAX_BYTES`].
pub fn valid_line(line: &str) -> bool {
    !line.trim().is_empty()
        && line.len() <= RUN_LINE_MAX_BYTES
        && !line.contains(['\n', '\r', '\0'])
}

/// What a node says of a run it was asked to stop
/// ([`crate::protocol::Call::RunStop`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StopAnswer {
    /// It was going: its tree is being ended, and its own call answers once
    /// it ended.
    Going,
    /// It had come and was waiting for a worker: it will not start.
    Stopped,
    /// Neither going nor waiting here: it ended, or it has not come yet, and
    /// then it will not start.
    Absent,
    /// Not here, and the node keeps as many names of runs still to come as
    /// it holds: nothing is settled, and the stop is asked again later.
    Full,
}

impl StopAnswer {
    /// Whether the run is neither going nor able to start on that node.
    pub fn settled(self) -> bool {
        matches!(self, Self::Stopped | Self::Absent)
    }
}

/// How [`crate::protocol::Call::RunLine`] ended on the node.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "ended", rename_all = "snake_case")]
pub enum RunEnd {
    /// The line's shell exited, with its code; none when a signal ended it.
    Exited { code: Option<i32> },
    /// The timeout passed first, and the run's whole tree was ended.
    TimedOut,
    /// The shell could not start, the folder gone included.
    StartFailed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_line_is_one_line_with_text_within_its_cap() {
        assert!(valid_line("test -f /tmp/x"));
        assert!(valid_line(&"x".repeat(RUN_LINE_MAX_BYTES)));
        for refused in ["", "   ", "a\nb", "a\rb", "a\0b"] {
            assert!(!valid_line(refused), "{refused:?}");
        }
        assert!(!valid_line(&"x".repeat(RUN_LINE_MAX_BYTES + 1)));
    }

    /// A run crosses the link as a request a device answers, on the run
    /// lane alone.
    #[test]
    fn a_run_is_a_device_call_on_its_own_lane() {
        use crate::protocol::Call;
        let call = Call::RunLine {
            line: "test -f x".into(),
            folder: "/repo".into(),
            timeout_ms: 300_000,
            subject: "wait-1".into(),
            run: "wait-1#7".into(),
        };
        let text = serde_json::to_value(&call).unwrap();
        assert_eq!(
            text,
            json!({"op": "run_line", "line": "test -f x", "folder": "/repo", "timeout_ms": 300_000, "subject": "wait-1", "run": "wait-1#7"})
        );
        assert_eq!(serde_json::from_value::<Call>(text).unwrap(), call);
        assert!(call.answered_by_device() && call.is_run());
        assert!(!call.is_background() && !call.is_pane() && !call.is_control());
        assert!(!call.runs_until_stopped());
        assert!(!Call::MemoryPressure.is_run());
        // Its stop is control: it never waits behind the runs it ends.
        let stop = Call::RunStop {
            run: "wait-1#7".into(),
        };
        assert!(stop.answered_by_device() && stop.is_control() && !stop.is_run());
        let answers = [
            StopAnswer::Going,
            StopAnswer::Stopped,
            StopAnswer::Absent,
            StopAnswer::Full,
        ];
        assert_eq!(
            serde_json::to_value(answers).unwrap(),
            json!(["going", "stopped", "absent", "full"])
        );
        assert_eq!(answers.map(StopAnswer::settled), [false, true, true, false]);
    }

    #[test]
    fn an_end_crosses_the_link_by_its_tag() {
        for (end, wire) in [
            (
                RunEnd::Exited { code: Some(1) },
                json!({"ended": "exited", "code": 1}),
            ),
            (
                RunEnd::Exited { code: None },
                json!({"ended": "exited", "code": null}),
            ),
            (RunEnd::TimedOut, json!({"ended": "timed_out"})),
            (RunEnd::StartFailed, json!({"ended": "start_failed"})),
        ] {
            assert_eq!(serde_json::to_value(end).unwrap(), wire);
            assert_eq!(serde_json::from_value::<RunEnd>(wire).unwrap(), end);
        }
    }
}
