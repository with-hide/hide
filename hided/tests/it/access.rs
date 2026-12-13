//! A connection's journey (PRD hide-external-control c1, c2; PRD
//! external-connections c1): a fake tool, the built `hide` run with a home
//! of its own and no pane identity, asks to connect as one bot or the full
//! Hide, the operator's window approves it with the event Settings sends,
//! and the same request run again hands the tool its key. It then runs what
//! its kind allows and is refused the rest with a code and what to do; a
//! refusal, a disconnect, its own leave, a restart, a damaged key and a
//! connection an earlier build approved View only or for its own work each
//! answer as the tool can act on.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use futures_util::SinkExt;
use hided::env::Env;
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::ORIGIN;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub(crate) fn daemon_env(root: &Path) -> Env {
    let state = root.join("state");
    hide_platform::fs::private::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(root.join("operator")).unwrap();
    Env {
        home: root.join("operator"),
        state_dir: state,
        legacy_state_dir: None,
        account_state_folder: false,
        keep_alive: true,
        vite_origin: None,
        bind: "127.0.0.1:0".parse().unwrap(),
        idle_secs: 600,
        build: None,
        starter_program: None,
        open_command: None,
        host_helper_root: None,
        host_cli_dir: None,
        pane_id: None,
        install: None,
        access: None,
        tailscale_bin: Some(root.join("no-tailscale")),
        relay_url: "ws://127.0.0.1:9/ws".to_owned(),
        direct_check_loopback: false,
        peer_direct: None,
        peer_relay: None,
        peer_relay_only: false,
        screen_net_hosts: Default::default(),
        search_path: None,
    }
}

/// The operator's window: a web client, the one kind of connection that may
/// approve, refuse and disconnect a connection.
pub(crate) struct Window(Socket);

impl Window {
    pub(crate) async fn open(running: &hided::RunningDaemon) -> Self {
        Self::open_as(running, Some("web")).await
    }

    /// A screen connection of `kind`; only a `web` or `desktop` one is a
    /// window, and one that names no kind draws nothing.
    async fn open_as(running: &hided::RunningDaemon, kind: Option<&str>) -> Self {
        let mut request = format!("ws://127.0.0.1:{}/ws", running.port)
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            ORIGIN,
            format!("http://127.0.0.1:{}", running.port)
                .parse()
                .unwrap(),
        );
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket
            .send(Message::Text(
                {
                    let mut hello = json!({"token": running.token, "schema_version": 2});
                    if let Some(kind) = kind {
                        hello["client_kind"] = json!(kind);
                    }
                    hello
                }
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
        Self(socket)
    }

    pub(crate) async fn send(&mut self, kind: &str, payload: Value) {
        self.0
            .send(Message::Text(
                json!({"schema_version": hide_core::SCHEMA_VERSION, "kind": kind,
                    "payload": payload})
                .to_string()
                .into(),
            ))
            .await
            .unwrap();
    }

    /// Settings › Bots' `access_call`, and the `access_result` it is answered
    /// with, or the refusal the connection gets instead.
    async fn call(&mut self, call: Value) -> Value {
        use futures_util::StreamExt;
        self.send("access_call", json!({"request_id": "r1", "call": call}))
            .await;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.0.next())
                .await
                .expect("no answer came")
                .expect("the connection closed")
                .unwrap();
            let Message::Text(text) = frame else { continue };
            let value: Value = serde_json::from_str(&text).unwrap();
            if matches!(value["type"].as_str(), Some("access_result" | "refused")) {
                return value;
            }
        }
    }

    /// Sends `kind` with `payload` and waits for the frame of type `answer`.
    pub(crate) async fn ask(&mut self, kind: &str, payload: Value, answer: &str) -> Value {
        use futures_util::StreamExt;
        self.send(kind, payload).await;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.0.next())
                .await
                .expect("no answer came")
                .expect("the connection closed")
                .unwrap();
            let Message::Text(text) = frame else { continue };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == answer {
                return value;
            }
        }
    }

    /// The message of the next error the daemon answers this connection.
    async fn error(&mut self) -> String {
        use futures_util::StreamExt;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.0.next())
                .await
                .expect("no error came")
                .expect("the connection closed")
                .unwrap();
            let Message::Text(text) = frame else { continue };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "error" {
                return value["message"].as_str().unwrap().to_owned();
            }
            // A kind the connection may not send is refused on it alone
            // (PRD device-connect-iroh D-67).
            if value["type"] == "refused" {
                return format!(
                    "refused {} {}",
                    value["payload"]["kind"].as_str().unwrap(),
                    value["payload"]["reason"].as_str().unwrap()
                );
            }
        }
    }
}

/// A shell recorded as a pane's program, waiting to start `hide`.
#[cfg(unix)]
struct InAPane {
    child: std::process::Child,
    record: PathBuf,
}

#[cfg(unix)]
impl InAPane {
    /// Lets the shell start `hide`, and what it answered.
    fn finish(mut self) -> Ran {
        use std::io::Write;
        self.child.stdin.take().unwrap().write_all(b"go\n").unwrap();
        let output = self.child.wait_with_output().unwrap();
        std::fs::remove_file(&self.record).unwrap();
        Ran::of(output)
    }
}

/// A fake tool: the built `hide`, run with its own home, in that home, with
/// every `HIDE_*` of this process removed but the state folder
/// of the daemon it asks.
pub(crate) struct Tool {
    home: PathBuf,
    state: PathBuf,
}

/// What one `hide` run answered.
pub(crate) struct Ran {
    pub(crate) ok: bool,
    pub(crate) out: String,
}

impl Ran {
    fn of(output: std::process::Output) -> Self {
        Self {
            ok: output.status.success(),
            out: format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        }
    }

    /// The JSON line the run printed last.
    pub(crate) fn json(&self) -> Value {
        let line = self.out.lines().rev().find(|line| line.starts_with('{'));
        serde_json::from_str(line.unwrap_or_else(|| panic!("no JSON line: {}", self.out))).unwrap()
    }

    /// Asserts a refusal with the core's `code` and the next action that code
    /// says; the command line prints the code in its current spelling
    /// (`hided::cli_answer`), never in the old one.
    pub(crate) fn refused(&self, code: &str) {
        assert!(!self.ok, "{code} expected, the command ran: {}", self.out);
        let printed = hided::cli_answer::code(code);
        assert!(
            self.out.contains(printed),
            "{printed} expected: {}",
            self.out
        );
        if printed != code {
            assert!(!self.out.contains(code), "{code} printed: {}", self.out);
        }
        if let Some(next) = hided::access::next_action(code) {
            assert!(
                self.out.contains(next),
                "{code}'s next action: {}",
                self.out
            );
        }
    }
}

impl Tool {
    /// A tool whose home is `home` asking the daemon that runs from `state`.
    #[cfg(unix)]
    pub(crate) fn asking(home: &Path, state: &Path) -> Self {
        std::fs::create_dir_all(home).unwrap();
        Self {
            home: home.to_owned(),
            state: state.to_owned(),
        }
    }

    pub(crate) fn new(root: &Path, name: &str) -> Self {
        let home = root.join(name);
        std::fs::create_dir_all(&home).unwrap();
        Self {
            home,
            state: root.join("state"),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        self.command_of(Path::new(env!("CARGO_BIN_EXE_hide")), args)
    }

    fn command_of(&self, program: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(program);
        for (key, _) in std::env::vars_os() {
            let upper = key.to_string_lossy().to_uppercase();
            if upper.starts_with("HIDE_") {
                command.env_remove(key);
            }
        }
        command
            .args(args)
            .current_dir(&self.home)
            // The home the platform names: `USERPROFILE` on Windows.
            .env(hided::env::HOME, &self.home)
            .env_remove("XDG_STATE_HOME")
            .env("HIDE_STATE_DIR", &self.state)
            .stdin(Stdio::null());
        command
    }

    pub(crate) fn run(&self, args: &[&str]) -> Ran {
        self.run_with(args, &[])
    }

    fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Ran {
        let mut command = self.command(args);
        for (key, value) in env {
            command.env(key, value);
        }
        Ran::of(command.output().unwrap())
    }

    /// `hide args` started by a shell the core's engine records as a pane's
    /// program, as an agent in a pane that cleared its environment runs it:
    /// the shell waits until [`InAPane::finish`], so its record can be read
    /// meanwhile.
    #[cfg(unix)]
    fn in_a_pane(&self, args: &[&str]) -> InAPane {
        // `exit` after `hide` keeps the shell from becoming it, so `hide`
        // is the shell's child.
        let mut shell = vec![
            "-c",
            "read _ && \"$0\" \"$@\"; exit $?",
            env!("CARGO_BIN_EXE_hide"),
        ];
        shell.extend_from_slice(args);
        let child = self
            .command_of(Path::new("/bin/sh"), &shell)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let record =
            hide_kit::layout::pane_record(&self.state, &format!("in-a-pane-{}", child.id()));
        hide_platform::fs::private::create_dir_all(record.parent().unwrap()).unwrap();
        let program = hide_holder_protocol::record::Identity::of(child.id()).unwrap();
        hide_holder_protocol::record::write(
            &record,
            &hide_holder_protocol::record::PaneRecord {
                format: hide_holder_protocol::record::RECORD_FORMAT,
                pane: "in-a-pane".to_owned(),
                owner: "fixture".to_owned(),
                incarnation: 1,
                phase: hide_holder_protocol::record::Phase::Running,
                protocol: hide_holder_protocol::PROTOCOL_VERSION,
                version_folder: "fixture".to_owned(),
                spec: "fixture".to_owned(),
                reservation: None,
                reserved_at_unix_ms: 0,
                boot: None,
                holder: None,
                program: Some(program),
                end: None,
            },
        )
        .unwrap();
        InAPane { child, record }
    }

    /// Runs `args` until the command is refused, as a script does once the
    /// operator answered in the window, and asserts the refusal is `code`.
    pub(crate) async fn until_refused(&self, args: &[&str], code: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let ran = self.run(args);
            if !ran.ok {
                ran.refused(code);
                return;
            }
            assert!(Instant::now() < deadline, "not refused: {}", ran.out);
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the window's answer reached the core; the tool's next command reads it
        }
    }

    pub(crate) fn key_file(&self, name: &str, extension: &str) -> PathBuf {
        hide_kit::layout::access_keys(&self.home).join(format!("{name}.{extension}"))
    }

    /// `hide access request --name <name> --full --no-wait --json` until
    /// the answer is not pending, as a script polls after the operator was
    /// asked; a key the core knows is answered whatever the request asks.
    pub(crate) async fn request_until_answered(&self, name: &str) -> Ran {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let ran = self.run(&[
                "access",
                "request",
                "--name",
                name,
                "--full",
                "--no-wait",
                "--json",
            ]);
            if !(ran.ok && ran.json()["value"]["state"] == "pending") {
                return ran;
            }
            assert!(Instant::now() < deadline, "still pending: {}", ran.out);
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the window's approval reached the core; the tool's next request reads it
        }
    }

    /// Requests the full Hide without waiting and returns the pending
    /// request's id (B1).
    pub(crate) fn put_up(&self, name: &str) -> String {
        self.put_up_asking(name, &["--full"])
    }

    /// Requests what `asks` says (`--full`, or `--bot <id|name>`) without
    /// waiting and returns the pending request's id.
    pub(crate) fn put_up_asking(&self, name: &str, asks: &[&str]) -> String {
        let mut args = vec!["access", "request", "--name", name];
        args.extend_from_slice(asks);
        args.extend(["--no-wait", "--json"]);
        let ran = self.run(&args);
        assert!(ran.ok, "{}", ran.out);
        let value = &ran.json()["value"];
        assert_eq!(value["state"], "pending", "{}", ran.out);
        assert!(
            value["next_action"]
                .as_str()
                .unwrap()
                .contains(&format!("hide bot request --name {name}")),
            "{}",
            ran.out
        );
        value["id"].as_str().unwrap().to_owned()
    }
}

/// The operator makes a bot in Settings and an outside program takes it with
/// the one-time code: only this machine's own window gets the code, the key
/// is kept before it is sent so a join run again finishes with it, the code
/// joins once, and an agent in a pane is refused before any code is read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bot_the_operator_made_is_joined_once_with_the_code_its_window_alone_was_shown() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let mut window = Window::open(&running).await;
    let tool = Tool::new(root.path(), "tool-home");

    // A connection that draws no screen never makes a bot or reads a code.
    let mut not_a_window = Window::open_as(&running, None).await;
    let refused = not_a_window
        .call(json!({"call": "invite", "name": "hermes", "mode": {"kind": "full"}}))
        .await;
    assert_eq!(refused["type"], "refused", "{refused}");

    let made = window
        .call(json!({"call": "invite", "name": "hermes", "mode": {"kind": "full"}}))
        .await;
    assert_eq!(made["payload"]["ok"], true, "{made}");
    let code = made["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(code.len(), 14, "{code}");
    // The name is the bot's while it waits, in any case.
    let taken = window
        .call(json!({"call": "invite", "name": "Hermes", "mode": {"kind": "full"}}))
        .await;
    assert_eq!(taken["payload"]["code"], "access_name_taken", "{taken}");

    #[cfg(unix)]
    tool.in_a_pane(&["access", "join", &code, "--json"])
        .finish()
        .refused("access_from_pane");

    // As if a first try had kept its key and lost its answer: the join run
    // again sends that key.
    let kept = "7".repeat(64);
    let folder = hide_kit::layout::access_keys(&tool.home);
    hide_platform::fs::private::create_dir_all(&folder).unwrap();
    hide_platform::fs::atomic::write_file(
        &folder.join("join.pending"),
        json!({"schema_version": 1, "code": code.replace('-', ""), "key": kept})
            .to_string()
            .as_bytes(),
        hide_platform::fs::Access::Private,
    )
    .unwrap();
    let joined = tool.run(&["access", "join", &code.to_lowercase(), "--json"]);
    assert!(joined.ok, "{}", joined.out);
    let value = &joined.json()["value"];
    assert_eq!(
        (
            value["state"].as_str(),
            value["name"].as_str(),
            &value["mode"]
        ),
        (Some("connected"), Some("hermes"), &json!({"kind": "full"})),
        "{}",
        joined.out
    );
    assert_eq!(value["id"], made["payload"]["value"]["id"]);
    let key: Value =
        serde_json::from_slice(&std::fs::read(tool.key_file("hermes", "key")).unwrap()).unwrap();
    assert_eq!(key["key"], kept.as_str());
    assert!(!folder.join("join.pending").exists());
    let status = tool.run(&["access", "status", "--json"]);
    assert_eq!(status.json()["value"]["name"], "hermes", "{}", status.out);

    // The code is spent, and a code of the wrong shape says the same.
    let other = Tool::new(root.path(), "other-home");
    other
        .run(&["access", "join", &code])
        .refused("access_code_invalid");
    other
        .run(&["access", "join", "not-a-code"])
        .refused("access_code_invalid");
    assert!(
        !hide_kit::layout::access_keys(&other.home)
            .join("join.pending")
            .exists()
    );
}

/// c1: request, the window's approval, the key on the request run again;
/// a bot of the whole Hide runs the reads and the commands of B21, letters
/// and inbox among them; devices are the operator's to add or remove; and
/// B22, B23 are refused with their codes.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bot_asks_is_approved_for_the_whole_hide_and_runs_what_the_operator_does() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let mut window = Window::open(&running).await;
    let tool = Tool::new(root.path(), "tool-home");

    let id = tool.put_up("nightly");
    // Asked again, the same request, not a second one (B5, B9).
    assert_eq!(tool.put_up("nightly"), id);
    window.send("access_approve", json!({"id": id})).await;
    let connected = tool.request_until_answered("nightly").await;
    assert!(connected.ok, "{}", connected.out);
    assert_eq!(connected.json()["value"]["state"], "connected");
    assert_eq!(connected.json()["value"]["mode"], json!({"kind": "full"}));
    let key = tool.key_file("nightly", "key");
    assert!(
        hide_platform::fs::private::is_private(&key).unwrap(),
        "the key file is open to others"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&key).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "the key file is {mode:o}");
    }
    assert!(!tool.key_file("nightly", "request").exists());
    let human = tool.run(&["access", "request", "--name", "nightly", "--full"]);
    assert!(
        human.out.contains("Connected as nightly · full connection"),
        "{}",
        human.out
    );

    for args in [
        &["access", "status", "--json"][..],
        &["access", "list", "--json"],
        &["ps", "--json"],
        &["agent", "list"],
        &["mission", "list"],
        &["device", "list", "--json"],
        &["inbox"],
    ] {
        let ran = tool.run(args);
        assert!(ran.ok, "{args:?}: {}", ran.out);
    }
    // Outside every checkout it has no Project to narrow to, so the sessions
    // and links it reads are every Project's: it is not told to ask from
    // inside a checkout, whatever the record answers.
    for args in [
        &["session", "list", "--json"][..],
        &["links", "branch", "main"],
    ] {
        let ran = tool.run(args);
        assert!(
            !ran.out.contains("checkout_not_registered")
                && !ran.out.contains("workspace_unavailable"),
            "{args:?}: {}",
            ran.out
        );
    }
    // The connections, which `bot list` listed before it listed bots
    // (PRD external-connections B33).
    let list = tool.run(&["bot", "status", "--all", "--json"]).json();
    assert_eq!(list["value"]["connections"][0]["name"], "nightly");
    assert_eq!(
        list["value"]["connections"][0]["mode"],
        json!({"kind": "full"})
    );
    // A letter goes as far as the recipient: there is none, and the core
    // says so, not the mode.
    let send = tool.run(&[
        "request", "send", "someone", "--intent", "look", "--body", "please",
    ]);
    assert!(
        !send.ok && send.out.contains("target_unavailable"),
        "{}",
        send.out
    );
    assert!(!send.out.contains("access_"), "{}", send.out);
    // Adding or removing a device stays the operator's (operator decision
    // 2026-11-21).
    tool.run(&["device", "add", "mini"])
        .refused("access_operator_only");
    tool.run(&["device", "remove", "mini"])
        .refused("access_operator_only");

    // B22, B23.
    tool.run(&[
        "agent", "spawn", "--parent", "here", "--name", "helper", "--intent", "help", "--kind",
        "codex",
    ])
    .refused("access_spawn_parent");
    for args in [
        &["mission", "create", "--title", "tool's"][..],
        &["agent", "show", "here"],
        &["agent", "ask-human", "auth", "github"],
        &["task", "node", "one", "--status", "done"],
    ] {
        tool.run(args).refused("access_needs_agent");
    }
    running.stop();
}

/// c2: a refusal (B7), a disconnect (B13), the tool's own leave (B14), a
/// request over the pending cap (B9), a restart (B9, B38), a damaged key and
/// a stopped Hide (B32), and a pane's own caller (B8, B19).
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn refusals_disconnects_leave_restart_and_a_damaged_key_each_say_what_to_do() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let running = hided::start_daemon(env.clone()).await.unwrap();
    let mut window = Window::open(&running).await;

    // B7: refused, every command after says so and keeps the key (d3), and
    // the next request asks anew with a new key.
    let refused = Tool::new(root.path(), "refused-home");
    let first = refused.put_up("refused");
    window.send("access_refuse", json!({"id": first})).await;
    refused
        .until_refused(&["access", "status", "--json"], "access_refused")
        .await;
    for args in [&["ps"][..], &["inbox"], &["access", "status", "--json"]] {
        refused.run(args).refused("access_refused");
    }
    assert!(refused.key_file("refused", "request").exists());
    // A new request the core refuses (a bot it does not know) keeps the
    // ended key, so the next command still says why it ended.
    let unknown_bot = |tool: &Tool, name: &str| {
        tool.run(&[
            "access",
            "request",
            "--name",
            name,
            "--bot",
            "no-such-bot",
            "--no-wait",
            "--json",
        ])
    };
    let bad = unknown_bot(&refused, "refused");
    assert!(!bad.ok, "{}", bad.out);
    assert!(refused.key_file("refused", "request").exists());
    refused.run(&["ps"]).refused("access_refused");
    assert_ne!(refused.put_up("refused"), first, "a new request");

    // B13: disconnected, its next command is refused as such.
    let revoked = Tool::new(root.path(), "revoked-home");
    let id = revoked.put_up("revoked");
    window.send("access_approve", json!({"id": id})).await;
    assert!(revoked.request_until_answered("revoked").await.ok);
    window.send("access_revoke", json!({"id": id})).await;
    revoked.until_refused(&["inbox"], "access_revoked").await;
    // The ended key of an approved connection stays when its new request is
    // refused, and stays beside nothing else.
    let bad = unknown_bot(&revoked, "revoked");
    assert!(!bad.ok, "{}", bad.out);
    assert!(revoked.key_file("revoked", "key").exists());
    assert!(!revoked.key_file("revoked", "request").exists());
    revoked.run(&["inbox"]).refused("access_revoked");

    // B14: the tool leaves on its own; its key goes and so does its row.
    let leaving = Tool::new(root.path(), "leaving-home");
    let id = leaving.put_up("leaving");
    window.send("access_approve", json!({"id": id})).await;
    assert!(leaving.request_until_answered("leaving").await.ok);
    let left = leaving.run(&["access", "leave", "--json"]);
    assert!(left.ok, "{}", left.out);
    assert_eq!(left.json()["value"]["state"], "left");
    assert!(!leaving.key_file("leaving", "key").exists());
    let status = leaving.run(&["access", "status", "--json"]).json();
    assert_eq!(status["value"]["state"], "not_connected");

    // B9: a fifth waiting name drops the oldest, which hears it expired.
    let waiting: Vec<Tool> = (0..5)
        .map(|n| Tool::new(root.path(), &format!("waiting-{n}")))
        .collect();
    for (n, tool) in waiting.iter().enumerate() {
        tool.put_up(&format!("waiting-{n}"));
    }
    waiting[0]
        .run(&["access", "status", "--json"])
        .refused("access_request_expired");

    // A connected tool for the restart.
    let kept = Tool::new(root.path(), "kept-home");
    let id = kept.put_up("kept");
    window.send("access_approve", json!({"id": id})).await;
    assert!(kept.request_until_answered("kept").await.ok);
    drop(window);
    // Dropped, not only stopped: the drop saves the core's state and lets go
    // of the state folder's lock, as a daemon's exit does.
    drop(running);

    // B32: no Hide runs.
    let stopped = kept.run(&["access", "status", "--json"]);
    assert!(
        !stopped.ok && stopped.out.contains("hide_unavailable"),
        "{}",
        stopped.out
    );

    // B9, B38: after a restart the approved tool is still connected, and a
    // request that was waiting hears it expired.
    let running = hided::start_daemon(env).await.unwrap();
    let status = kept.run(&["access", "status", "--json"]);
    assert!(status.ok, "{}", status.out);
    assert_eq!(status.json()["value"]["state"], "connected");
    waiting[4]
        .run(&["access", "status", "--json"])
        .refused("access_request_expired");

    // B32: a damaged key file, and the way back its refusal names: the
    // request replaces the file, the core says the name is still
    // connected, the operator disconnects it, and the request asks anew.
    std::fs::write(kept.key_file("kept", "key"), "{not a key").unwrap();
    kept.run(&["ps"]).refused("access_key_unreadable");
    kept.run(&["access", "request", "--name", "kept", "--full", "--json"])
        .refused("access_name_taken");
    assert!(!kept.key_file("kept", "key").exists());
    let mut window = Window::open(&running).await;
    window.send("access_revoke", json!({"id": id})).await;
    let deadline = Instant::now() + Duration::from_secs(20);
    let again = loop {
        let ran = kept.run(&[
            "access",
            "request",
            "--name",
            "kept",
            "--full",
            "--no-wait",
            "--json",
        ]);
        if ran.ok {
            break ran;
        }
        ran.refused("access_name_taken");
        assert!(Instant::now() < deadline, "still taken: {}", ran.out);
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the window's disconnect reached the core; the tool's next request reads it
    };
    let renewed = again.json()["value"]["id"].as_str().unwrap().to_owned();
    assert_ne!(renewed, id, "a new key is a new connection");
    window.send("access_approve", json!({"id": renewed})).await;
    assert!(kept.request_until_answered("kept").await.ok);
    assert!(kept.run(&["ps", "--json"]).ok);

    // B8, B19: a caller that names a pane runs as a pane, never as a tool.
    kept.run_with(
        &["access", "request", "--name", "kept", "--full", "--json"],
        &[("HIDE_PANE_ID", "w1:p1")],
    )
    .refused("access_from_pane");
    running.stop();
}

/// D-56: a request stays until the operator answers it, approved or
/// refused, and a request whose wait ended becomes the key on the tool's
/// next command, with no second `hide access request`.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_request_waits_for_its_answer_and_a_later_command_picks_up_the_key() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let mut window = Window::open(&running).await;

    for (name, answer, state) in [
        ("approved", "access_approve", Some("connected")),
        ("refused", "access_refuse", None),
    ] {
        let tool = Tool::new(root.path(), &format!("{name}-home"));
        let waiting = tool
            .command(&["access", "request", "--name", name, "--full", "--json"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        let id = loop {
            let status = tool.run(&["access", "status", "--json"]);
            if status.ok && status.json()["value"]["state"] == "pending" {
                break status.json()["value"]["id"].as_str().unwrap().to_owned();
            }
            assert!(Instant::now() < deadline, "never put up: {}", status.out);
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the waiting request's own process puts it up
        };
        window.send(answer, json!({"id": id})).await;
        let ran = Ran::of(
            tokio::task::spawn_blocking(move || waiting.wait_with_output())
                .await
                .unwrap()
                .unwrap(),
        );
        assert!(
            ran.out
                .contains("Waiting up to 10 minutes for the operator to approve"),
            "{}",
            ran.out
        );
        match state {
            Some(state) => {
                assert!(ran.ok, "{}", ran.out);
                assert_eq!(ran.json()["value"]["state"], state, "{}", ran.out);
                assert!(tool.key_file(name, "key").exists());
                assert!(!tool.key_file(name, "request").exists());
            }
            // The refused key stays, so the next command says so too (d3).
            None => {
                ran.refused("access_refused");
                assert!(tool.key_file(name, "request").exists());
            }
        }
    }

    let later = Tool::new(root.path(), "later-home");
    let id = later.put_up("later");
    window.send("access_approve", json!({"id": id})).await;
    // `access status` reads where the request stands and keeps no key.
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let status = later.run(&["access", "status", "--json"]);
        if status.ok && status.json()["value"]["state"] == "connected" {
            break;
        }
        assert!(Instant::now() < deadline, "never approved: {}", status.out);
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the window's approval reached the core
    }
    assert!(later.key_file("later", "request").exists());
    // The first command after the approval already runs as the tool.
    let ps = later.run(&["ps", "--json"]);
    assert!(ps.ok, "{}", ps.out);
    assert!(later.key_file("later", "key").exists());
    assert!(!later.key_file("later", "request").exists());
    running.stop();
}

/// B19: a home with two keys runs as neither until `HIDE_BOT`, or its first
/// name `HIDE_ACCESS`, picks one; the two naming different bots refuse.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_home_with_two_keys_needs_hide_access_to_choose() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let mut window = Window::open(&running).await;
    let tool = Tool::new(root.path(), "shared-home");
    for name in ["first", "second"] {
        let id = tool.put_up(name);
        window.send("access_approve", json!({"id": id})).await;
        assert!(tool.request_until_answered(name).await.ok);
    }
    tool.run(&["ps"]).refused("access_ambiguous");
    // A Claude Code session its own supervisor runs in a pane (a
    // background one, or the pane's conversation taken up from a spare
    // process) names the pane and is its caller, never a bot that has to
    // be chosen (with-hide/hide#3902): out of every pane and checkout here,
    // it hears the pane caller's refusal, which on Windows, where no other
    // process's folder can be read, is that its folder is unknown.
    let session = tool.run_with(&["ps"], &in_a_claude_session("w1:p1"));
    session.refused(if cfg!(windows) {
        "caller_unavailable"
    } else {
        "checkout_not_registered"
    });
    assert!(!session.out.contains("HIDE_BOT"), "{}", session.out);
    let chosen = tool.run_with(
        &["access", "status", "--json"],
        &[("HIDE_ACCESS", "second")],
    );
    assert!(chosen.ok, "{}", chosen.out);
    assert_eq!(chosen.json()["value"]["name"], "second");
    let chosen = tool.run_with(&["bot", "status", "--json"], &[("HIDE_BOT", "first")]);
    assert!(chosen.ok, "{}", chosen.out);
    assert_eq!(chosen.json()["value"]["name"], "first");
    let both = tool.run_with(
        &["bot", "status", "--json"],
        &[("HIDE_BOT", "first"), ("HIDE_ACCESS", "second")],
    );
    both.refused("environment_invalid");
    let next = both.json()["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        next.contains("HIDE_BOT") && next.contains("HIDE_ACCESS"),
        "{next}"
    );
    running.stop();
}

/// B8 (D-31): an approval from a connection that is not an operator window
/// is refused, and the request still waits; a window's approval connects it.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_an_operator_window_approves_a_tool() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let tool = Tool::new(root.path(), "tool-home");

    let id = tool.put_up("nightly");
    let mut screen = Window::open_as(&running, None).await;
    screen.send("access_approve", json!({"id": id})).await;
    assert_eq!(screen.error().await, "refused access_approve not_here");
    let status = tool.run(&["access", "status", "--json"]);
    assert_eq!(status.json()["value"]["state"], "pending", "{}", status.out);

    let mut window = Window::open(&running).await;
    window.send("access_approve", json!({"id": id})).await;
    assert!(tool.request_until_answered("nightly").await.ok);
    running.stop();
}

/// B8 (D-08): a process that descends from a pane's program is never a
/// tool, with no pane in its environment and a valid key in its home: it
/// runs as its folder, as before, and cannot ask as a tool; any other
/// process with the key runs as the tool.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pane_programs_child_is_never_a_tool() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let tool = Tool::new(root.path(), "tool-home");
    let id = tool.put_up("paned");
    let mut window = Window::open(&running).await;
    window.send("access_approve", json!({"id": id})).await;
    assert!(tool.request_until_answered("paned").await.ok);

    let pane = tool.in_a_pane(&["ps", "--json"]);
    let outside = tool.run(&["ps", "--json"]);
    assert!(
        outside.ok,
        "a process outside every pane is the tool: {}",
        outside.out
    );
    let inside = pane.finish();
    inside.refused("checkout_not_registered");
    assert!(!inside.out.contains("access_"), "{}", inside.out);
    // A Claude Code session its own supervisor runs names its pane too, and
    // is never this home's one bot (with-hide/hide#3902).
    let session = tool.run_with(&["ps", "--json"], &in_a_claude_session("w1:p1"));
    session.refused("checkout_not_registered");
    assert!(!session.out.contains("access_"), "{}", session.out);
    tool.in_a_pane(&["access", "request", "--name", "paned", "--full", "--json"])
        .finish()
        .refused("access_from_pane");
    // `hide bot`'s talk is the outside program's: an agent in a pane reads
    // Hide Bot's threads with `hide thread` (PRD external-connections B32).
    // One that carries its pane is refused before it asks; one whose
    // environment was cleared is the pane all the same, never the tool.
    for args in [
        &["bot", "list", "--json"][..],
        &["bot", "list", "hide"],
        &["bot", "read", "1", "--wait"],
        &["bot", "send", "hide", "--body", "hi", "--intent", "k"],
        &["bot", "reply", "1", "--body", "hi", "--intent", "k"],
    ] {
        tool.run_with(args, &[(hided::env::HIDE_PANE_ID, "w1:p1")])
            .refused("access_from_pane");
        let cleared = tool.in_a_pane(args).finish();
        assert!(!cleared.ok, "{args:?}: {}", cleared.out);
        assert!(
            !cleared.out.contains("\"bots\""),
            "{args:?}: {}",
            cleared.out
        );
    }
    running.stop();
}

/// The environment of a Claude Code session its own supervisor runs in the
/// pane `pane`: the pane's name, and the job folder Claude Code sets in each
/// such session.
fn in_a_claude_session(pane: &str) -> [(&str, &str); 2] {
    [
        (hided::env::HIDE_PANE_ID, pane),
        (
            hide_agent_hooks::pane::CLAUDE_JOB_DIR,
            "/Users/example/.claude/jobs/fb383ae6",
        ),
    ]
}

/// The approved connection `name` of kind `mode`, its key in its own home.
pub(crate) async fn approved(
    root: &Path,
    window: &mut Window,
    name: &str,
    mode: Value,
) -> (Tool, String) {
    let tool = Tool::new(root, &format!("{name}-home"));
    let id = match mode["bot"].as_str() {
        Some(bot) => tool.put_up_asking(name, &["--bot", bot]),
        None => tool.put_up(name),
    };
    window.send("access_approve", json!({"id": id})).await;
    let connected = tool.request_until_answered(name).await;
    assert!(connected.ok, "{}", connected.out);
    assert_eq!(connected.json()["value"]["mode"], mode, "{}", connected.out);
    (tool, id)
}

/// mission-87 c3 (D4), PRD external-connections D-14: a store an earlier
/// build wrote loads with the connection of the whole Hide (schema 1's Act,
/// schema 2's `all`) as a full connection, which runs on with no new
/// approval, and the one that was neither (schema 1's View only, schema 2's
/// own space) ended: every command it sends, before and after a restart,
/// is refused with the reason that asks it to request again, whether its
/// home keeps the key or, as 1.3.2 leaves an approval its status read, the
/// request (the final e2e's S11, d3), and its request puts it up for the
/// operator with a new key.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_earlier_builds_whole_hide_tool_runs_as_full_and_its_other_tool_asks_again() {
    for schema in [1, 2] {
        let root = tempfile::tempdir().unwrap();
        let env = daemon_env(root.path());
        let running = hided::start_daemon(env.clone()).await.unwrap();
        let mut window = Window::open(&running).await;
        let full = json!({"kind": "full"});
        let (acting, _) = approved(root.path(), &mut window, "acting", full.clone()).await;
        let (other, _) = approved(root.path(), &mut window, "other", full.clone()).await;
        drop(window);
        // Dropped, not only stopped: the drop saves the core's state and
        // lets go of the state folder's lock, as a daemon's exit does.
        drop(running);

        // The file as the earlier schema kept the same two: a level, or a
        // mode of all or own, where a kind is now.
        let store = hide_kit::layout::access_store(&env.state_dir);
        let mut saved: Value = serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
        assert_eq!(saved["schema_version"], 3);
        saved["schema_version"] = json!(schema);
        for connection in saved["connections"].as_array_mut().unwrap() {
            let object = connection.as_object_mut().unwrap();
            object.remove("mode");
            let whole = object["name"] == "acting";
            let (key, value) = match (schema, whole) {
                (1, true) => ("level", json!("act")),
                (1, false) => ("level", json!("view")),
                (_, true) => ("mode", json!({"kind": "all"})),
                (_, false) => ("mode", json!({"kind": "own"})),
            };
            object.insert(key.into(), value);
        }
        std::fs::write(&store, serde_json::to_vec(&saved).unwrap()).unwrap();
        if schema == 2 {
            std::fs::rename(
                other.key_file("other", "key"),
                other.key_file("other", "request"),
            )
            .unwrap();
        }

        let running = hided::start_daemon(env.clone()).await.unwrap();
        let status = acting.run(&["access", "status", "--json"]);
        assert!(status.ok, "schema {schema}: {}", status.out);
        assert_eq!(status.json()["value"]["mode"], full, "{}", status.out);
        assert!(acting.run(&["ps", "--json"]).ok, "schema {schema}");

        let every = [
            &["ps", "--json"][..],
            &["inbox"],
            &["bot", "list", "--json"],
            &["access", "status", "--json"],
        ];
        for args in every {
            other.run(args).refused("access_reapprove");
        }
        // Another tool's request saves the list as schema 3, which keeps
        // the end through the restart after it.
        Tool::new(root.path(), "third").put_up("third");
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let saved: Value = serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
            if saved["schema_version"] == 3 {
                assert_eq!(saved["ended"][0]["ended"], "reapprove", "{saved}");
                break;
            }
            assert!(Instant::now() < deadline, "never saved: {saved}");
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the core saves the list off its lock
        }
        drop(running);
        let running = hided::start_daemon(env).await.unwrap();
        for args in every {
            other.run(args).refused("access_reapprove");
        }
        other.put_up("other");
        assert!(!other.key_file("other", "key").exists(), "schema {schema}");
        running.stop();
    }
}

/// mission-87, review F4: with connections between two Hides on, `hide
/// device` asks the daemon's pairing first; a bot's ask carries its key
/// there, so stopping or removing a machine is the operator's alone in
/// either mode, whether the bot is the one key its home keeps or is named
/// by `HIDE_ACCESS`. `hide phone` asks the same socket with the same key
/// (PRD device-connect-iroh D-70): the phones are the whole Hide's to
/// list, and removing one is the operator's alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bots_pairing_ask_is_judged_by_its_mode_at_the_daemon() {
    let root = tempfile::tempdir().unwrap();
    let mut env = daemon_env(root.path());
    env.peer_direct = Some("127.0.0.1:0".parse().unwrap());
    let running = hided::start_daemon(env).await.unwrap();
    let mut window = Window::open(&running).await;
    {
        let name = "runner";
        let (bot, _) = approved(root.path(), &mut window, name, json!({"kind": "full"})).await;
        for verb in ["pause", "remove"] {
            bot.run(&["device", verb, "mini"])
                .refused("access_operator_only");
            bot.run_with(&["device", verb, "mini"], &[("HIDE_ACCESS", name)])
                .refused("access_operator_only");
        }
        bot.run(&["phone", "remove", "Pixel"])
            .refused("access_operator_only");
        let listed = bot.run(&["phone", "list", "--json"]);
        assert!(listed.ok, "{name}");
    }
    running.stop();
}
