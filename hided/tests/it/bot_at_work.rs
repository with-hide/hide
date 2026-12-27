//! A Hide Bot at work beside its daemon, on every system: the built `hided`,
//! started by `hide connect` on a home of its own, whose bot is a real agent
//! process in a room of the built holder. The daemon stays past its idle
//! window with no screen while the bot's turn runs, and ends after the window
//! as before once the bot rests (ADR 0007, Lifetime). One that is killed or
//! stopped leaves the bot working, and the daemon that starts next goes on
//! with the same turn (docs/adr/0073).
//!
//! These start the built `hide-holder`, which a run of this crate's own does
//! not build, so they are ignored and the lanes that have it run them
//! (docs/TESTING.md, `prepare-ignored-tests.sh`).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::access::Window;
use crate::always_on_update::build_package;
use crate::bot_stand_in::{AGENT, install};
use crate::connect_stop::{isolated_program, json as answered};

/// The idle window of the daemon under test, in seconds.
const IDLE_SECS: u64 = 2;

/// The first object in `value` that `is` takes.
fn object<'a>(value: &'a Value, is: &dyn Fn(&Value) -> bool) -> Option<&'a Value> {
    match value {
        Value::Object(map) => is(value)
            .then_some(value)
            .or_else(|| map.values().find_map(|value| object(value, is))),
        Value::Array(values) => values.iter().find_map(|value| object(value, is)),
        _ => None,
    }
}

async fn serving(port: u16) -> bool {
    tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_ok()
}

/// Ends `pid` alone and at once, as nothing it could answer to.
fn kill(pid: u32) {
    #[cfg(unix)]
    // SAFETY: a signal to a process this test started, by the pid it named.
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGKILL) }, 0);
    #[cfg(windows)]
    hide_platform::process::terminate(pid).unwrap();
}

/// An app of its own in a home of its own, whose bot is the stand-in agent.
pub(crate) struct App {
    app: PathBuf,
    pub(crate) home: PathBuf,
    pub(crate) state: PathBuf,
    agent: PathBuf,
    /// `HIDE_IDLE_SECS`.
    idle_secs: u64,
    _dir: tempfile::TempDir,
}

/// The daemon that runs, and a window of it.
pub(crate) struct Daemon {
    port: u16,
    pid: u32,
    started: u64,
    pub(crate) window: Window,
}

impl App {
    pub(crate) fn new(idle_secs: u64) -> Self {
        // Short, since a room's socket is a path under the state folder.
        let mut dir = tempfile::Builder::new();
        dir.prefix("hb");
        #[cfg(unix)]
        let dir = dir.tempdir_in("/tmp").unwrap();
        #[cfg(not(unix))]
        let dir = dir.tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        let home = root.join("home");
        // Only an app's own daemon has the kit that says an agent is on.
        let app = build_package(&root.join("app"));
        let holder = std::env::var_os("HIDE_TEST_HOLDER_BIN")
            .expect("HIDE_TEST_HOLDER_BIN names the built hide-holder");
        let suffix = std::env::consts::EXE_SUFFIX;
        std::fs::copy(holder, app.join(format!("hide-holder{suffix}"))).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        let agent = install(&home);
        let own = Self {
            state: root.join("state"),
            app,
            home,
            agent,
            idle_secs,
            _dir: dir,
        };
        // A Windows job's first start of a new build is slow (`isolated`).
        crate::stand_ins::ready_with_args(&own.program("hided"), &["node", "--version"]);
        own
    }

    fn stops(&self, words: &[&str]) {
        assert!(self.hide(words).status().unwrap().success(), "{words:?}");
    }

    pub(crate) fn program(&self, name: &str) -> PathBuf {
        let suffix = std::env::consts::EXE_SUFFIX;
        self.app.join(format!("{name}{suffix}"))
    }

    pub(crate) fn hide(&self, args: &[&str]) -> std::process::Command {
        let mut hide = isolated_program(self.program("hide"), &self.home, &self.state);
        hide.args(args);
        hide
    }

    /// Starts the daemon and opens a window of it once its bot can be asked.
    pub(crate) async fn start(&self) -> Daemon {
        let mut connect = self.hide(&["connect"]);
        connect.env("HIDE_IDLE_SECS", self.idle_secs.to_string());
        let (ok, connected) = answered(&mut connect);
        assert!(ok, "hide connect failed: {connected}");
        let port = connected["port"].as_u64().unwrap() as u16;
        let pid = connected["pid"].as_u64().unwrap() as u32;
        let kept = std::fs::read(self.state.join("hided.json")).unwrap();
        let kept: Value = serde_json::from_slice(&kept).unwrap();
        let mut window = Window::at(port, kept["token"].as_str().unwrap(), Some("web")).await;
        window
            .until("the bot's agent ready", |frame| {
                object(frame, &|one| one["id"] == AGENT && one["state"] == "ready").map(|_| ())
            })
            .await;
        // An agent the machine itself has would come before the stand-in.
        window
            .send(
                "desk_select",
                json!({"agent": AGENT, "model": null, "effort": null}),
            )
            .await;
        Daemon {
            port,
            pid,
            started: hide_platform::process::start_time(pid).unwrap(),
            window,
        }
    }

    /// The person says `text`, and the agent was given `count` turns by then.
    async fn says(&self, daemon: &mut Daemon, send: Value, count: usize) -> u64 {
        let sent = daemon.call(json!({ "send": send })).await;
        self.wait("the agent to be given its turn", || {
            (self.prompts().len() >= count).then_some(())
        })
        .await;
        sent["thread"].as_u64().unwrap()
    }

    /// The id of each prompt the agent got.
    fn prompts(&self) -> Vec<String> {
        let read = std::fs::read_to_string(self.agent.join("prompted"));
        let lines = read.unwrap_or_default();
        lines.lines().map(str::to_owned).collect()
    }

    /// The agent's process.
    fn agent(&self) -> u32 {
        let pid = std::fs::read_to_string(self.agent.join("pid")).unwrap();
        pid.parse().unwrap()
    }

    /// What the agent's own `hide thread list` answers.
    async fn agent_asks_hide(&self) -> String {
        let said = self.agent.join("hide-said");
        let _ = std::fs::remove_file(&said);
        std::fs::write(self.agent.join("ask-hide"), "").unwrap();
        self.wait("the agent's hide to answer", || {
            std::fs::read_to_string(&said).ok()
        })
        .await
    }

    pub(crate) async fn wait<T>(&self, what: &str, mut seen: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(seen) = seen() {
                return seen;
            }
            assert!(Instant::now() < deadline, "never: {what}");
            tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: a look at what other processes did, bounded above
        }
    }

    /// The room records of the state folder.
    fn rooms(&self) -> Vec<Value> {
        let Ok(entries) = std::fs::read_dir(self.state.join("bot-rooms")) else {
            return Vec::new();
        };
        entries
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|one| one == "json"))
            .filter_map(|path| serde_json::from_slice(&std::fs::read(path).ok()?).ok())
            .collect()
    }
}

impl Drop for App {
    /// Stops whatever daemon the test started, however it ends, and the rooms
    /// it left at work.
    fn drop(&mut self) {
        let _ = self.hide(&["stop", "--bots"]).status();
        for room in self.rooms() {
            if let Some(pid) = room["holder"]["pid"].as_u64() {
                let _ = hide_platform::process::kill_tree(pid as u32);
            }
        }
    }
}

impl Daemon {
    async fn call(&mut self, call: Value) -> Value {
        let asked = json!({"request_id": "r", "call": call});
        let answer = self
            .window
            .ask("desk_thread_call", asked, "desk_thread_result")
            .await;
        assert_eq!(answer["payload"]["ok"], true, "{answer}");
        answer["payload"]["value"].clone()
    }

    /// The words under the message that opened the thread: each message and
    /// reply, and whether a question of Hide's stands.
    async fn said(&mut self, thread: u64) -> Vec<String> {
        let page = self.call(json!({"read": {"thread": thread}})).await;
        let items = page["items"].as_array().unwrap().clone();
        items
            .iter()
            .filter_map(|item| match item["kind"].as_str()? {
                "user" => Some(format!("person: {}", item["text"].as_str()?)),
                "reply" => Some(format!(
                    "bot: {} ({})",
                    item["text"].as_str()?,
                    item["state"].as_str()?
                )),
                "ask" => Some("a question".into()),
                "notice" => Some(format!("notice: {}", item["notice"].as_str()?)),
                _ => None,
            })
            .collect()
    }

    /// The thread's turn goes on, and nothing is asked about it.
    async fn works_on(&mut self, thread: u64) {
        let page = self.call(json!({"read": {"thread": thread}})).await;
        assert_eq!(page["row"]["state"], "thinking", "{page}");
        assert_eq!(self.said(thread).await, Vec::<String>::new());
    }

    /// Waits until the thread's conversation reads `said`.
    async fn reads(&mut self, thread: u64, said: &[&str]) {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let now = self.said(thread).await;
            if now == said {
                return;
            }
            assert!(Instant::now() < deadline, "{now:?} and not {said:?}");
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the daemon hears the agent and writes its reply
        }
    }

    /// The daemon ends as a crash ends it: outright.
    async fn killed(self) {
        kill(self.pid);
        let runs = || {
            hide_platform::process::is_alive(self.pid)
                && hide_platform::process::start_time(self.pid).is_ok_and(|at| at == self.started)
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while runs() || serving(self.port).await {
            assert!(Instant::now() < deadline, "the killed daemon still runs");
            tokio::time::sleep(Duration::from_millis(20)).await; // wait-ok: the system ends the killed daemon
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the built pane holder: HIDE_TEST_HOLDER_BIN"]
async fn a_bot_at_work_keeps_an_idle_daemon_until_it_rests() {
    let app = App::new(IDLE_SECS);
    let mut daemon = app.start().await;
    app.says(&mut daemon, json!({"text": "work", "mentions": []}), 1)
        .await;
    let port = daemon.port;
    drop(daemon);

    tokio::time::sleep(Duration::from_secs(IDLE_SECS + 4)).await; // wait-ok: the idle window has passed with no screen and no pane
    assert!(serving(port).await, "the daemon ended under a bot's turn");

    std::fs::write(app.agent.join("finish"), "").unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while serving(port).await {
        assert!(
            Instant::now() < deadline,
            "the daemon outlived its idle window with its bot at rest"
        );
        tokio::time::sleep(Duration::from_millis(200)).await; // wait-ok: the daemon has ended and closed its port
    }
    // A daemon that ends takes its resting bots with it.
    app.wait("the resting bot's room to end", || {
        app.rooms().is_empty().then_some(())
    })
    .await;
}

/// The daemon is killed under a bot's turn, and then stopped as an update
/// stops it: each time the agent works on, the next daemon goes on with its
/// turn, and at the end it was given one prompt and its answer is whole. Its
/// own `hide` acts as before, and says that Hide is not there in between, as a
/// terminal agent's does.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the built pane holder: HIDE_TEST_HOLDER_BIN"]
async fn a_bot_at_work_goes_on_when_its_daemon_is_killed_or_stopped() {
    let app = App::new(600);
    let mut daemon = app.start().await;
    let send = json!({"text": "work", "mentions": [], "start": "new"});
    let thread = app.says(&mut daemon, send, 1).await;
    let agent = app.agent();
    let before = app.agent_asks_hide().await;
    assert!(before.contains("\"ok\":true"), "{before}");

    daemon.killed().await;
    let away = app.agent_asks_hide().await;
    assert!(away.contains("hide_unavailable"), "{away}");
    let mut daemon = app.start().await;
    assert_eq!(app.agent(), agent, "the same process works on");
    daemon.works_on(thread).await;
    let after = app.agent_asks_hide().await;
    assert!(after.contains("\"ok\":true"), "{after}");

    app.stops(&["stop"]);
    drop(daemon);
    assert!(hide_platform::process::is_alive(agent), "stop left it");
    // Its turn ends with no Hide there.
    std::fs::write(app.agent.join("finish"), "").unwrap();
    let mut daemon = app.start().await;
    daemon.reads(thread, &["bot: half and whole (done)"]).await;
    assert_eq!(app.prompts().len(), 1, "one prompt reached the agent");

    // The next message opens the session again, in a room of its own.
    let send = json!({"thread": thread, "text": "more", "mentions": []});
    app.says(&mut daemon, send, 2).await;
    assert!(app.agent.join("loaded").exists(), "its session was loaded");
    assert_ne!(app.agent(), agent);
    let done = "bot: half and whole (done)";
    daemon.reads(thread, &[done, "person: more", done]).await;
    assert_eq!(app.rooms().len(), 1, "the room of before is gone");
}

/// The room goes with the daemon, as in a reboot, or as `hide stop --bots`
/// ends it: the work was cut, and the person is asked about it; nothing goes
/// by itself.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the built pane holder: HIDE_TEST_HOLDER_BIN"]
async fn work_whose_room_went_with_the_daemon_is_asked_about() {
    let app = App::new(600);
    for asked_to_end in [false, true] {
        let mut daemon = app.start().await;
        let before = app.prompts().len();
        let send = json!({"text": "work", "mentions": [], "start": "new"});
        let thread = app.says(&mut daemon, send, before + 1).await;
        // The turn's mark says its prompt went, as the end leaves it.
        let index = app.state.join("desk").join("threads").join("index.json");
        app.wait("the mark of the prompt", || {
            let read = std::fs::read_to_string(&index).ok()?;
            read.contains("\"prompted\":true").then_some(())
        })
        .await;
        if asked_to_end {
            let agent = app.agent();
            app.stops(&["stop", "--bots"]);
            assert_eq!(app.rooms(), Vec::<Value>::new());
            assert!(!hide_platform::process::is_alive(agent));
        } else {
            daemon.killed().await;
            let holder = &app.rooms()[0]["holder"]["pid"];
            kill(holder.as_u64().unwrap() as u32);
        }
        let mut daemon = app.start().await;
        daemon.reads(thread, &["a question"]).await;
        assert_eq!(app.prompts().len(), before + 1);
        daemon.killed().await;
    }
}
