//! What the `hide` program writes when it cannot read a line, as a caller
//! sees it (`design.md` D1, U-, and its rule that exit status stays): a line
//! of a topic that answers in JSON prints the one shape's refusal on
//! standard output, any other prints its usage on standard error, and both
//! exit 2 before any daemon is asked. Each run points the account's home and
//! `HIDE_STATE_DIR` into an empty temporary folder.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use hide_platform::process::OwnedChild;

/// A line that cannot be read is refused at once.
const HANG_GUARD: Duration = Duration::from_secs(30);

struct Ran {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn hide(root: &Path, args: &[&str]) -> Ran {
    let home = root.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_hide"));
    command
        .args(args)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("HIDE_STATE_DIR", home.join(".hide").join("state"))
        .env_remove("HIDE_CAP_REF")
        .env_remove("HIDE_PANE_ID")
        .env_remove("HERDR_PANE_ID")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = OwnedChild::spawn(&mut command).unwrap();
    let read = |mut pipe: Box<dyn Read + Send>| {
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = pipe.read_to_string(&mut text);
            let _ = send.send(text);
        });
        receive
    };
    let stdout = read(Box::new(child.take_stdout().unwrap()));
    let stderr = read(Box::new(child.take_stderr().unwrap()));
    let stdout = stdout
        .recv_timeout(HANG_GUARD)
        .expect("hide refused the line and ended");
    let stderr = stderr.recv_timeout(HANG_GUARD).unwrap();
    let code = child.wait().unwrap().code();
    Ran {
        code,
        stdout,
        stderr,
    }
}

/// U-: `checkout` answers in JSON, so a line of it the parser cannot read
/// is `{"ok":false,"error":{"code":"invalid_arguments","message":<usage>}}`
/// on standard output, nothing on standard error, and exit 2.
#[test]
fn an_unreadable_line_of_a_json_topic_prints_the_one_shape_refusal() {
    let root = tempfile::tempdir().unwrap();
    let ran = hide(root.path(), &["checkout", "show", "--no-such-option"]);
    assert_eq!(ran.code, Some(2), "{} {}", ran.stdout, ran.stderr);
    assert_eq!(ran.stderr, "");
    let lines: Vec<&str> = ran.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{}", ran.stdout);
    let line: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    let keys: Vec<&String> = line.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["ok", "error"]);
    assert_eq!(line["ok"], false);
    assert_eq!(line["error"]["code"], "invalid_arguments");
    let message = line["error"]["message"].as_str().unwrap();
    assert!(message.contains("hide checkout show"), "{message}");
    assert_eq!(line["error"].as_object().unwrap().len(), 2, "{line}");
}

/// Any other unreadable line prints its reason and usage as text on
/// standard error, nothing on standard output, and exit 2, as 1.2.13 did
/// (the captured `mission plan '{}'`): a bare `--json` with no plan, and
/// `agent list` asked for both `--live` and `--all`.
#[test]
fn an_unreadable_line_of_another_topic_prints_its_usage_as_text() {
    let root = tempfile::tempdir().unwrap();
    for (args, reason) in [
        (
            &["mission", "plan", "--json"][..],
            "give the plan with --file or --inline",
        ),
        (
            &["agent", "list", "--live", "--all"][..],
            "hide agent list takes --live or --all, not both",
        ),
    ] {
        let ran = hide(root.path(), args);
        assert_eq!(ran.code, Some(2), "{args:?}: {} {}", ran.stdout, ran.stderr);
        assert_eq!(ran.stdout, "", "{args:?}");
        assert!(ran.stderr.starts_with(reason), "{args:?}: {}", ran.stderr);
        assert!(ran.stderr.contains("usage:"), "{args:?}: {}", ran.stderr);
    }
}
