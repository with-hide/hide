//! Real CLI commands in separate private homes against the fixture daemon.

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
        conversation: None,
        access: None,
        tailscale_bin: Some(root.join("no-tailscale")),
        relay_url: "ws://127.0.0.1:9/ws".to_owned(),
        direct_check_loopback: false,
        peer_direct: None,
        peer_relay: None,
        peer_relay_only: false,
        screen_net_hosts: Default::default(),
        voice_test_model: None,
        search_path: None,
    }
}

/// The operator's window makes invitations and disconnects bots.
pub(crate) struct Window(Socket);

impl Window {
    pub(crate) async fn open(running: &hided::RunningDaemon) -> Self {
        Self::open_as(running, Some("web")).await
    }

    /// A screen connection of `kind`; only a `web` or `desktop` one is a
    /// window, and one that names no kind draws nothing.
    async fn open_as(running: &hided::RunningDaemon, kind: Option<&str>) -> Self {
        Self::at(running.port, &running.token, kind).await
    }

    /// The same of the daemon that listens on `port`, in this process or not.
    pub(crate) async fn at(port: u16, token: &str, kind: Option<&str>) -> Self {
        let mut request = format!("ws://127.0.0.1:{port}/ws")
            .into_client_request()
            .unwrap();
        request
            .headers_mut()
            .insert(ORIGIN, format!("http://127.0.0.1:{port}").parse().unwrap());
        let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
        socket
            .send(Message::Text(
                {
                    let mut hello = json!({"token": token, "schema_version": 2});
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
    pub(crate) async fn call(&mut self, call: Value) -> Value {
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

    /// Waits until this window is sent a phone state (`mobile`) `accept`
    /// takes; a window is sent the current one as it opens.
    pub(crate) async fn mobile(&mut self, accept: impl Fn(&Value) -> bool) {
        use futures_util::StreamExt;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.0.next())
                .await
                .expect("no such phone state came")
                .expect("the connection closed")
                .unwrap();
            let Message::Text(text) = frame else { continue };
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "mobile" && accept(&value["payload"]) {
                return;
            }
        }
    }

    /// Reads this window's frames until `found` finds what it looks for in
    /// one, a whole section riding the frame that carries it.
    pub(crate) async fn until<T>(&mut self, what: &str, found: impl Fn(&Value) -> Option<T>) -> T {
        use futures_util::StreamExt;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let frame = tokio::time::timeout(left, self.0.next())
                .await
                .unwrap_or_else(|_| panic!("never seen: {what}"))
                .expect("the connection closed")
                .unwrap();
            let Message::Text(text) = frame else { continue };
            if let Some(found) = found(&serde_json::from_str(&text).unwrap()) {
                return found;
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

    pub(crate) fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Ran {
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
}

/// The operator makes a bot connection from its overview and a program joins with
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
        .call(json!({"call": "invite", "name": "hermes", "mode": {"kind": "bot","bot":"hide"}}))
        .await;
    assert_eq!(refused["type"], "refused", "{refused}");

    let made = window
        .call(json!({"call": "invite", "name": "hermes", "mode": {"kind": "bot","bot":"hide"}}))
        .await;
    assert_eq!(made["payload"]["ok"], true, "{made}");
    let code = made["payload"]["value"]["code"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        code.starts_with(hide_relay_protocol::bot::INVITE_PREFIX)
            && hide_relay_protocol::bot::BotInvite::decode(&code).is_ok(),
        "{code}"
    );
    // The name is the bot's while it waits, in any case.
    let taken = window
        .call(json!({"call": "invite", "name": "Hermes", "mode": {"kind": "bot","bot":"hide"}}))
        .await;
    assert_eq!(taken["payload"]["code"], "access_name_taken", "{taken}");

    #[cfg(unix)]
    tool.in_a_pane(&["access", "join", &code, "--json"])
        .finish()
        .refused("access_from_pane");

    // As if a first try had kept its key and lost its answer: the join run
    // again sends that key.
    let kept = "7".repeat(64);
    put_join(&tool, &code, &kept);
    let other = window
        .call(json!({"call": "invite", "name": "other", "mode": {"kind":"bot","bot":"hide"}}))
        .await;
    let other_code = other["payload"]["value"]["code"].as_str().unwrap();
    let blocked = tool.run(&["bot", "join", other_code, "--json"]);
    assert!(!blocked.ok, "{}", blocked.out);
    assert_eq!(blocked.json()["error"]["code"], "bot_join_pending");
    assert!(
        !blocked.out.contains(&code),
        "pending error must not echo the invite code: {}",
        blocked.out
    );
    let joined = tool.run(&["access", "join", &code, "--json"]);
    assert!(joined.ok, "{}", joined.out);
    let value = &joined.json()["value"];
    assert_eq!(
        (
            value["state"].as_str(),
            value["name"].as_str(),
            &value["mode"]
        ),
        (
            Some("connected"),
            Some("hermes"),
            &json!({"kind": "bot","bot":"hide"})
        ),
        "{}",
        joined.out
    );
    assert_eq!(value["id"], made["payload"]["value"]["id"]);
    let key: Value =
        serde_json::from_slice(&std::fs::read(tool.key_file("hermes", "key")).unwrap()).unwrap();
    assert_eq!(key["key"], kept.as_str());
    assert!(!tool.key_file("join", "pending").exists());
    let status = tool.run(&["access", "status", "--json"]);
    assert_eq!(status.json()["value"]["name"], "hermes", "{}", status.out);

    // A spent code needs a new invite; malformed input also asks for a fresh copy.
    let other = Tool::new(root.path(), "other-home");
    let spent = other.run(&["access", "join", &code]);
    spent.refused("access_code_invalid");
    assert!(
        spent.out.contains("directly")
            && spent.out.contains("new one")
            && spent.out.contains("bot overview"),
        "{}",
        spent.out
    );
    other
        .run(&["access", "join", "not-a-code"])
        .refused("access_code_invalid");
    assert!(
        !hide_kit::layout::access_keys(&other.home)
            .join("join.pending")
            .exists()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_local_terminal_keeps_its_registered_checkouts_memory() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let tool = Tool::new(root.path(), "local");
    let project = hide_platform::fs::identity::canonical(&tool.home).unwrap();
    let device = hide_platform::host::machine_id().unwrap();
    let id = hide_project::project_id(&device, &project);
    {
        let store =
            hide_memory::MemoryStore::open(&hide_memory::database_path(&env.state_dir)).unwrap();
        store.ensure_project(&id, &project, &device).unwrap();
        store.set_enabled(&id, true, true).unwrap();
    }
    std::fs::write(
        env.state_dir.join(hide_core::node_migration::CORE_STATE),
        json!({"schema_version":1,"expanded_paths":[], "workspace_registrations":[
            {"id":"workspace:local","label":"local","path":project,
            "device_id":device,"pinned":true}
        ]})
        .to_string(),
    )
    .unwrap();
    let _running = hided::start_daemon(env).await.unwrap();
    let search = tool.run(&["memory", "search", "handoff"]);
    assert!(search.ok, "{}", search.out);
    // Both reads and changes reach the checkout, even for a card it lacks.
    for verb in ["show", "forget"] {
        tool.run(&["memory", verb, "m1", "--json"])
            .refused("memory_card_not_found");
    }
}

// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn local_commands_run_as_the_operator_without_requesting_a_connection() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let tool = Tool::new(root.path(), "tool-home");
    for (args, words) in [
        (&["bot", "request", "--full", "--json"][..], "directly"),
        (
            &["bot", "request", "--bot", "hide", "--no-wait", "--json"],
            "bot overview",
        ),
        (
            &["access", "request", "--name", "old", "--full", "--json"],
            "directly",
        ),
    ] {
        let ran = tool.run_with(args, &[(hided::env::HIDE_PANE_ID, "w1:p1")]);
        assert!(
            ran.ok
                && ran.json()["value"]["next_action"]
                    .as_str()
                    .unwrap()
                    .contains(words),
            "{}",
            ran.out
        );
    }
    assert!(!hide_kit::layout::access_keys(&tool.home).exists());
    let old_code = tool.run(&["bot", "join", "K7Q4-MZ2P-X3RD", "--json"]);
    old_code.refused("access_code_invalid");
    assert!(old_code.out.contains("directly") && old_code.out.contains("bot overview"));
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
    let list = tool.run(&["bot", "status", "--all", "--json"]).json();
    assert_eq!(list["value"]["connections"], json!([]));
    assert_eq!(list["value"]["pending"], json!([]));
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

fn put_join(tool: &Tool, code: &str, kept: &str) {
    let folder = hide_kit::layout::access_keys(&tool.home);
    hide_platform::fs::private::create_dir_all(&folder).unwrap();
    let parsed = hide_relay_protocol::bot::BotInvite::decode(code).unwrap();
    let payload = json!({"schema_version": 1, "code": parsed.code, "key": kept, "invite": code});
    hide_platform::fs::atomic::write_file(
        &folder.join("join.pending"),
        payload.to_string().as_bytes(),
        hide_platform::fs::Access::Private,
    )
    .unwrap();
}

pub(crate) fn put_key(tool: &Tool, name: &str, key: &str, extension: &str) {
    let path = tool.key_file(name, extension);
    hide_platform::fs::private::create_dir_all(path.parent().unwrap()).unwrap();
    hide_platform::fs::atomic::write_file(
        &path,
        json!({"schema_version":1,"name":name,"key":key})
            .to_string()
            .as_bytes(),
        hide_platform::fs::Access::Private,
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn earlier_keys_convert_on_the_first_command_without_claiming_a_bot_seat() {
    for (schema, kind) in [(1, "act"), (2, "all"), (3, "full")] {
        let root = tempfile::tempdir().unwrap();
        let env = daemon_env(root.path());
        let store = hide_kit::layout::access_store(&env.state_dir);
        std::fs::create_dir_all(store.parent().unwrap()).unwrap();
        let key = "a".repeat(64);
        let hash = hide_core::access::key_hash(&key);
        let bot_key = "b".repeat(64);
        let mut row = json!({"id":"0000000000000001","name":"nightly","created_ms":1,"last_used_ms":1,"key_sha256":hash});
        if schema == 1 {
            row["level"] = json!(kind);
        } else {
            row["mode"] = json!({"kind":kind});
        }
        let mut rows = vec![row];
        if schema == 3 {
            rows.push(json!({"id":"0000000000000002","name":"daily","mode":{"kind":"bot","bot":"hide"},"created_ms":1,"last_used_ms":2,"posts":5,"key_sha256":hide_core::access::key_hash(&bot_key)}));
        }
        std::fs::write(
            &store,
            json!({"schema_version":schema,"connections":rows}).to_string(),
        )
        .unwrap();
        let tool = Tool::new(root.path(), "tool-home");
        put_key(
            &tool,
            "nightly",
            &key,
            if schema == 2 { "request" } else { "key" },
        );
        put_key(&tool, "waiting", &"c".repeat(64), "request");
        let running = hided::start_daemon(env.clone()).await.unwrap();
        let first = tool.run(&["agent", "list"]);
        assert!(first.ok, "schema {schema}: {}", first.out);
        assert!(!tool.key_file("waiting", "request").exists());
        assert!(tool.key_file("nightly", "key").exists());
        let status = tool.run(&["bot", "status", "--json"]).json();
        assert_eq!(status["value"]["from"], "nightly", "{status}");
        let all = tool.run(&["bot", "status", "--all", "--json"]).json();
        assert_eq!(
            all["value"]["connections"].as_array().unwrap().len(),
            usize::from(schema == 3)
        );
        let phones = tool.run(&["phone", "list", "--json"]);
        assert!(phones.ok, "{}", phones.out);
        if schema == 3 {
            // Recovery must neither overwrite a complete key nor prevent
            // its home using it while a different request is recoverable.
            put_key(&tool, "nightly", &bot_key, "request");
            assert!(tool.run(&["agent", "list"]).ok);
            assert!(tool.key_file("nightly", "request").exists());
            put_key(&tool, "daily", &bot_key, "request");
            tool.run(&["agent", "list"]).refused("access_ambiguous");
            assert!(
                tool.run_with(&["agent", "list"], &[("HIDE_BOT", "nightly")])
                    .ok
            );
            tool.run_with(&["agent", "list"], &[("HIDE_ACCESS", "daily")])
                .refused("access_bot_talk_only");
            assert!(
                tool.run_with(&["bot", "leave", "--json"], &[("HIDE_BOT", "daily")])
                    .ok
            );
        }
        assert!(tool.run(&["bot", "leave", "--json"]).ok);
        assert!(!tool.key_file("nightly", "key").exists());
        assert!(tool.run(&["agent", "list"]).ok);
        drop(running);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn bot_keys_are_private_stay_scoped_and_end_on_disconnect_or_leave() {
    let root = tempfile::tempdir().unwrap();
    let env = daemon_env(root.path());
    let running = hided::start_daemon(env.clone()).await.unwrap();
    let mut window = Window::open(&running).await;
    let old = Tool::new(root.path(), "morning-home");
    let expired = window
        .call(json!({"call":"invite", "name":"expired", "mode":{"kind":"bot","bot":"hide"}}))
        .await;
    let expired_value = &expired["payload"]["value"];
    put_join(
        &old,
        expired_value["code"].as_str().unwrap(),
        &"3".repeat(64),
    );
    window
        .send("access_invite_cancel", json!({"id": expired_value["id"]}))
        .await;
    let (tool, id) = joined(
        root.path(),
        &mut window,
        "morning",
        json!({"kind":"bot","bot":"hide"}),
    )
    .await;
    let path = tool.key_file("morning", "key");
    assert!(hide_platform::fs::private::is_private(&path).unwrap());
    for args in [
        &["agent", "list"][..],
        &["phone", "list", "--json"],
        &["bot", "status", "--all", "--json"],
        &[
            "bot", "send", "hide", "--from", "other", "--body", "hi", "--intent", "a",
        ],
    ] {
        tool.run(args).refused("access_bot_talk_only");
    }
    window.send("access_revoke", json!({"id":id})).await;
    tool.until_refused(&["bot", "list", "--json"], "access_revoked")
        .await;
    drop(window);
    drop(running);
    let running = hided::start_daemon(env).await.unwrap();
    tool.run(&["agent", "list"]).refused("access_revoked");
    assert!(tool.run(&["bot", "leave", "--json"]).ok);
    assert!(!path.exists());
    put_key(&tool, "morning", "short", "key");
    tool.run(&["agent", "list"])
        .refused("access_key_unreadable");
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

/// B19: outside a pane, a home with two keys needs HIDE_BOT or HIDE_ACCESS
/// to select a connection. Conflicting selections are refused.
// The daemon runs on this test's runtime while a fake tool's `hide` blocks
// a thread of it, so it needs threads of its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_home_with_two_keys_needs_hide_access_to_choose() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let mut window = Window::open(&running).await;
    let tool = Tool::new(root.path(), "shared-home");
    for name in ["first", "second"] {
        join_in(&tool, &mut window, name, json!({"kind":"bot","bot":"hide"})).await;
        // A session that names a pane never takes the home's one key
        // or asks to choose between two (with-hide/hide#3902). Outside
        // any registered checkout it hears the pane caller's refusal.
        let session = tool.run_with(&["ps", "--json"], &in_a_claude_session("w1:p1"));
        session.refused(if cfg!(windows) {
            "caller_unavailable"
        } else {
            "checkout_not_registered"
        });
        assert!(!session.out.contains("HIDE_BOT"), "{}", session.out);
        assert!(!session.out.contains("access_"), "{}", session.out);
    }
    tool.run(&["ps"]).refused("access_ambiguous");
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

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_pane_programs_child_is_never_a_tool() {
    let root = tempfile::tempdir().unwrap();
    let running = hided::start_daemon(daemon_env(root.path())).await.unwrap();
    let tool = Tool::new(root.path(), "tool-home");

    let pane = tool.in_a_pane(&["ps", "--json"]);
    let outside = tool.run(&["ps", "--json"]);
    assert!(
        outside.ok,
        "a process outside every pane is the tool: {}",
        outside.out
    );
    let inside = pane.finish();
    inside.refused("checkout_not_registered");
    put_key(&tool, "pending", &"5".repeat(64), "request");
    tool.in_a_pane(&["ps", "--json"])
        .finish()
        .refused("checkout_not_registered");
    assert!(tool.key_file("pending", "request").exists());
    assert!(!inside.out.contains("access_"), "{}", inside.out);
    assert!(
        tool.in_a_pane(&["access", "request", "--full", "--json"])
            .finish()
            .ok
    );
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

pub(crate) async fn joined(
    root: &Path,
    window: &mut Window,
    name: &str,
    mode: Value,
) -> (Tool, String) {
    let tool = Tool::new(root, &format!("{name}-home"));
    let id = join_in(&tool, window, name, mode).await;
    (tool, id)
}

async fn join_in(tool: &Tool, window: &mut Window, name: &str, mode: Value) -> String {
    let made = window
        .call(json!({"call":"invite","name":name,"mode":mode}))
        .await;
    let code = made["payload"]["value"]["code"]
        .as_str()
        .unwrap_or_else(|| panic!("{made}"));
    let answer = tool.run(&["bot", "join", code, "--json"]);
    assert!(answer.ok, "{}", answer.out);
    let value = answer.json();
    assert_eq!(value["value"]["mode"], mode);
    value["value"]["id"].as_str().unwrap().into()
}
