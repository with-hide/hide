//! What the `hide` program writes when it cannot read a line, as a caller
//! sees it (`design.md` D1, U-, and its rule that exit status stays): a line
//! of a topic that answers in JSON prints the one shape's refusal on
//! standard output, any other prints its usage on standard error, and both
//! exit 2 before any daemon is asked; and an error a command returns is
//! printed as its code on standard error, in the code's new name (S14).
//! Each run points the account's home and `HIDE_STATE_DIR` into an empty
//! temporary folder.

use std::io::{Read, Write};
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
    hide_in(root, args, &[])
}

/// [`hide`] with `envs` set besides.
fn hide_in(root: &Path, args: &[&str], envs: &[(&str, &str)]) -> Ran {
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
        .envs(envs.iter().copied())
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

/// S14: an error a command returns is its code as text on standard error,
/// exit 2, and an old code there prints its new name. `hide bot join` in a
/// pane is refused before any daemon is asked and returns the core's
/// `access_from_pane`, which prints as `bot_from_pane` on standard error
/// and in the refusal the command prints on standard output.
#[test]
fn a_returned_old_code_prints_its_new_name_on_standard_error() {
    let root = tempfile::tempdir().unwrap();
    let ran = hide_in(
        root.path(),
        &["bot", "join", "ABCD-EFGH"],
        &[("HIDE_PANE_ID", "p1")],
    );
    assert_eq!(ran.code, Some(2), "{} {}", ran.stdout, ran.stderr);
    assert_eq!(ran.stderr, "bot_from_pane\n");
    let lines: Vec<&str> = ran.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{}", ran.stdout);
    let line: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(line["ok"], false);
    assert_eq!(line["error"]["code"], "bot_from_pane", "{line}");
}

/// Runs the real CLI against answers in both daemon formats. An ANSI answer
/// includes metadata too, to prove the CLI keeps it out of the screen.
#[test]
fn pane_read_prints_the_input_box_only_after_a_plain_new_answer() {
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{Value, json};
    use tokio_tungstenite::tungstenite::Message;

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("read-reference.json");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let token = "a".repeat(64);
    write!(
        hide_platform::fs::private::create_new_file(&path).unwrap(),
        "{}",
        json!({"token": token, "port": port, "origin_port": port})
    )
    .unwrap();
    let styled = "\u{1b}[2m❯ next\u{1b}[0m\n";
    let server = std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            tokio::time::timeout(HANG_GUARD, async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                let input = json!({"author": "suggestion", "text": "next"});
                for (op, result) in [
                    ("read", json!({"pane": "w1:p2", "text": "❯ next", "truncated": false, "input": input})),
                    ("agent_read", json!({"pane": "w1:p2", "text": "❯ next\n", "truncated": false})),
                    ("read_screen", json!({"pane": "w1:p2", "text": styled, "truncated": false, "input": input})),
                ] {
                    let (stream, _) = listener.accept().await.unwrap();
                    let mut socket = tokio_tungstenite::accept_async(stream).await.unwrap();
                    let hello: Value =
                        serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                            .unwrap();
                    assert_eq!(hello["token"], token);
                    let request: Value =
                        serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                            .unwrap();
                    assert_eq!(request["type"], "pane");
                    assert_eq!(request["command"]["op"], op);
                    socket.send(Message::Text(json!({
                        "type": "workspace_result",
                        "request_id": request["request_id"],
                        "ok": true,
                        "result": result
                    }).to_string().into())).await.unwrap();
                    let claim: Value =
                        serde_json::from_str(&socket.next().await.unwrap().unwrap().into_text().unwrap())
                            .unwrap();
                    assert_eq!(claim, json!({"type": "workspace_claim"}));
                    socket.send(Message::Text(r#"{"type":"workspace_claimed"}"#.into())).await.unwrap();
                }
            }).await.expect("all three CLI reads reached their fixture daemon");
        });
    });
    let env = [("HIDE_CAP_REF", path.to_str().unwrap())];
    for (args, expected) in [
        (
            &["pane", "read", "w1:p2"][..],
            "❯ next\n[hide: input box: the agent's own suggestion, which nobody typed: next]\n",
        ),
        (&["agent", "read", "w1:p2"][..], "❯ next\n"),
        (
            &[
                "pane", "read", "w1:p2", "--source", "visible", "--format", "ansi",
            ][..],
            styled,
        ),
    ] {
        let ran = hide_in(root.path(), args, &env);
        assert_eq!(ran.code, Some(0), "{args:?}: {} {}", ran.stdout, ran.stderr);
        assert_eq!(ran.stderr, "", "{args:?}");
        assert_eq!(ran.stdout, expected, "{args:?}");
    }
    server.join().unwrap();
}
