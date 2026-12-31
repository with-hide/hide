//! A stand-in for hided's bootstrap service, which a hook's requests reach
//! (`hide_agent_hooks::hook_request`). Each request is answered by a table the
//! test keeps in code ([`serve`](StandInDaemon::serve)), in the test's own
//! process: the hook asks over a socket and starts no `hide`
//! (hide-private#663), so neither does its stand-in, and one table answers on
//! every system (with-hide/hide#4400). The service keeps every request it was
//! asked, in order, and a test reads them as words ([`Request::words`]).
//!
//! The service lives in a state folder of its own, which [`route`] hands the
//! hook through `HIDE_STATE_DIR`, so no test's hook can reach the account's
//! own daemon; a test of how the hook finds its state folder names the
//! folder ([`serve_at`](StandInDaemon::serve_at)).
//!
//! [`route`]: StandInDaemon::route

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use hide_platform::fs::private;
use hide_platform::ipc::{ListenerCloser, LocalListener, LocalStream};
use serde_json::Value;

/// One request as the daemon reads it: who asks, and what
/// (`hide_agent_hooks::hook_request::HookCommand`, as JSON).
#[derive(Clone, Debug)]
pub struct Request {
    pub command: Value,
    /// The pane the caller says it runs in; empty outside every pane.
    pub pane: String,
    pub install: Option<String>,
    /// The conversation a caller outside every pane speaks for.
    pub session: Option<String>,
}

impl Request {
    pub fn kind(&self) -> &str {
        self.command["kind"].as_str().unwrap_or_default()
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.command[key].as_str()
    }

    /// The request in one line, `hook <kind>` and what it names, as the tests
    /// compare it; `workspace bootstrap` for a registration, the `hide`
    /// command that asks the same.
    pub fn words(&self) -> String {
        let mut words = match self.kind() {
            "registration" => vec!["workspace", "bootstrap"],
            kind => vec!["hook", kind],
        };
        match self.kind() {
            "memory" => {
                for (name, key) in [
                    ("--event", "event"),
                    ("--runtime", "runtime"),
                    ("--session", "session"),
                ] {
                    words.extend([name, self.text(key).unwrap_or_default()]);
                }
            }
            "letter_pull" => {
                for (name, key) in [
                    ("--prompt-digest", "prompt_digest"),
                    ("--session", "session"),
                ] {
                    words.extend(self.text(key).into_iter().flat_map(|said| [name, said]));
                }
                match self.text("point") {
                    Some("tool") => words.push("--tool"),
                    Some("turn_end") => words.push("--turn-end"),
                    _ => {}
                }
            }
            "letter_confirm" => words.extend(
                self.command["ids"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str),
            ),
            _ => {}
        }
        words.join(" ")
    }
}

/// What a table does with one request.
pub enum Answer {
    Json(Value),
    /// The connection ends with no answer on it.
    Nothing,
    /// No answer comes while the caller waits: a daemon that is stuck.
    Never,
}

impl From<Value> for Answer {
    fn from(answer: Value) -> Self {
        Self::Json(answer)
    }
}

impl From<Option<Value>> for Answer {
    fn from(answer: Option<Value>) -> Self {
        answer.map_or(Self::Nothing, Self::Json)
    }
}

type Table = Arc<dyn Fn(&Request) -> Answer + Send + Sync>;

pub struct StandInDaemon {
    /// The folder the socket sits in, and the state folder when the test
    /// named none.
    _sockets: tempfile::TempDir,
    state: PathBuf,
    closer: ListenerCloser,
    asked: Arc<Mutex<Vec<Request>>>,
    accepting: Option<JoinHandle<()>>,
    answering: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl StandInDaemon {
    /// Serves every request with `table`'s answer to it.
    pub fn serve<A: Into<Answer>>(table: impl Fn(&Request) -> A + Send + Sync + 'static) -> Self {
        Self::serve_at(None, table)
    }

    /// [`serve`](Self::serve) with a table that reads the command alone;
    /// `None` ends the stream without an answer.
    pub fn serve_table(table: impl Fn(&Value) -> Option<Value> + Send + Sync + 'static) -> Self {
        Self::serve(move |request| table(&request.command))
    }

    /// [`serve`](Self::serve) for the daemon of the state folder `state`.
    pub fn serve_at<A: Into<Answer>>(
        state: Option<&Path>,
        table: impl Fn(&Request) -> A + Send + Sync + 'static,
    ) -> Self {
        let sockets = short_dir();
        let state = state.map_or_else(|| sockets.path().join("state"), Path::to_path_buf);
        let socket = sockets.path().join("s").join("b.sock");
        private::create_dir(socket.parent().unwrap()).unwrap();
        let listener = LocalListener::bind(&socket).unwrap();
        let record = hide_agent_hooks::hook_request::bootstrap_socket_record(&state);
        private::create_dir_all(record.parent().unwrap()).unwrap();
        private::create_new_file(&record)
            .unwrap()
            .write_all(socket.to_str().unwrap().as_bytes())
            .unwrap();
        let closer = listener.closer();
        let answering = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let table: Table = Arc::new(move |request: &Request| table(request).into());
        let kept = Arc::clone(&asked);
        let threads = Arc::clone(&answering);
        let accepting = std::thread::spawn(move || {
            while let Ok(stream) = listener.accept() {
                let (table, kept) = (Arc::clone(&table), Arc::clone(&kept));
                let thread = std::thread::spawn(move || answer(stream, &table, &kept));
                threads.lock().unwrap().push(thread);
            }
        });
        Self {
            _sockets: sockets,
            state,
            closer,
            asked,
            accepting: Some(accepting),
            answering,
        }
    }

    /// Withdraws the socket's record, as a daemon that is not running has
    /// published none: no request reaches this service from here on.
    pub fn withdraw(&self) {
        std::fs::remove_file(hide_agent_hooks::hook_request::bootstrap_socket_record(
            &self.state,
        ))
        .unwrap();
    }

    /// The state folder this service answers for.
    pub fn state(&self) -> &Path {
        &self.state
    }

    /// Every request so far, in the order they came.
    pub fn asked(&self) -> Vec<Request> {
        self.asked.lock().unwrap().clone()
    }

    /// [`asked`](Self::asked) as words, the status reports among them.
    pub fn words(&self) -> Vec<String> {
        self.asked().iter().map(Request::words).collect()
    }

    /// The reports the hooks sent of their pane, in order.
    pub fn reports(&self) -> Vec<Value> {
        self.asked()
            .into_iter()
            .filter(|request| request.kind() == "status")
            .map(|mut request| request.command["report"].take())
            .collect()
    }

    /// Points `command`'s hook at this service.
    pub fn route<'a>(&self, command: &'a mut Command) -> &'a mut Command {
        command.env("HIDE_STATE_DIR", &self.state)
    }

    /// The folder the hooks of this service keep their records in, beside the
    /// state folder it serves: where a test reads what a hook wrote for this
    /// daemon rather than for the account's own.
    pub fn records(&self) -> PathBuf {
        hide_agent_hooks::route::records_in(&self.state)
    }
}

impl Drop for StandInDaemon {
    fn drop(&mut self) {
        // No request is taken after this, and no answer thread is started.
        self.closer.close();
        if let Some(accepting) = self.accepting.take() {
            let _ = accepting.join();
        }
        // An answer that never comes ends with the hook that waits for it,
        // which the test ended before its daemon.
        for thread in self.answering.lock().unwrap().drain(..) {
            let _ = thread.join();
        }
    }
}

fn answer(mut stream: LocalStream, table: &Table, asked: &Mutex<Vec<Request>>) {
    let mut line = String::new();
    if BufReader::new(&mut stream).read_line(&mut line).is_err() {
        return;
    }
    let Ok(mut said) = serde_json::from_str::<Value>(&line) else {
        return;
    };
    let named = |key: &str| said[key].as_str().map(str::to_owned);
    let (install, session) = (named("install"), named("session"));
    let request = Request {
        pane: named("pane_id").unwrap_or_default(),
        install: install.clone(),
        session,
        command: said["hook"]["command"].take(),
    };
    asked.lock().unwrap().push(request.clone());
    let mut answer = match table(&request) {
        Answer::Json(answer) => answer,
        Answer::Nothing => return,
        Answer::Never => {
            let _ = stream.read_to_end(&mut Vec::new());
            return;
        }
    };
    if answer["ok"] == true && answer.get("request_id").is_none() {
        answer["request_id"] = said["hook"]["request_id"].take();
    }
    // It stands in for the daemon of the installation the pane names, if
    // any, which its answer names back (`hook_request::install`).
    if answer["ok"] == true && answer.get("install").is_none() {
        answer["install"] = install.into();
    }
    let _ = writeln!(stream, "{answer}");
}

/// A folder short enough for a socket path on every system.
fn short_dir() -> tempfile::TempDir {
    if cfg!(unix) {
        tempfile::Builder::new().prefix("hd").tempdir_in("/tmp")
    } else {
        tempfile::Builder::new().prefix("hd").tempdir()
    }
    .unwrap()
}
