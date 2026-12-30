//! Hide's plugin for OpenCode as the kit writes it: its two halves run in Node
//! by `tests/opencode-plugin/*.test.mjs` on a stand-in for OpenCode's shared
//! server and its terminals, with a stand-in helper that answers for each pane
//! and fails in every way one can, and once on every system with the real
//! helper.
//!
//! Node is required, not optional: the plugin is JavaScript and a run without
//! Node proves nothing about it, so a missing `node` fails here.

use std::path::{Path, PathBuf};
use std::process::Command;

use hide_agent_hooks::opencode_plugin::PLUGIN;
use hide_agent_hooks::route::{APP_INSTALL, HookTarget};

/// A home with the plugin installed, the helper's folder and the program that
/// runs a test file in Node.
struct Installed {
    _dir: tempfile::TempDir,
    root: PathBuf,
    helper: PathBuf,
    plugin: PathBuf,
}

impl Installed {
    /// The plugin in a home of its own, asking `helper` in the kit's folder of
    /// the Hide whose state folder is `state`.
    fn new(helper: &str, state: &Path) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
        // What a shell could take for a wildcard or a variable: the halves
        // start the helper with none.
        let helper = root.join("it's [1] $x here").join(helper);
        std::fs::create_dir_all(helper.parent().unwrap()).unwrap();
        std::fs::create_dir_all(PLUGIN.config_directory(root.as_path())).unwrap();
        let target = HookTarget::new(&helper, state)
            .unwrap()
            .of_install(APP_INSTALL)
            .unwrap();
        PLUGIN.install(root.as_path(), target).unwrap();
        let plugin = PLUGIN.path(root.as_path(), None);
        Self {
            _dir: dir,
            root,
            helper,
            plugin: plugin.parent().unwrap().to_path_buf(),
        }
    }

    fn node(&self, arguments: &[&str], file: &str) -> Command {
        let mut command = Command::new("node");
        command
            .args(arguments)
            .arg(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/opencode-plugin")
                    .join(file),
            )
            .current_dir(&self.root);
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("HIDE_") {
                command.env_remove(name);
            }
        }
        command
            .env(hide_platform::host::HOME_VARIABLE, &self.root)
            .env_remove("XDG_STATE_HOME")
            .env("HIDE_TEST_PLUGIN", &self.plugin)
            .env("HIDE_TEST_KIT", self.helper.parent().unwrap());
        command
    }
}

/// Runs a test file against the plugin and the stand-in helper.
fn run_in_node(file: &str) {
    let installed = Installed::new("hide-agent-hooks", Path::new(crate::HOOK_STATE));
    crate::stand_ins::program(
        &installed.helper,
        include_str!("../opencode-plugin/stand_in.py"),
    );
    let output = installed
        .node(&["--test", "--test-timeout=120000"], file)
        .output()
        .expect("node runs Hide's OpenCode plugin test; install Node 22 or later");
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in helper is started by its `#!` line; both_halves_run_the_real_helper_on_every_system runs there"
)]
fn the_plugin_gives_each_panes_conversation_its_own() {
    run_in_node("plugin.test.mjs");
}

#[test]
#[cfg_attr(
    windows,
    ignore = "the stand-in helper is started by its `#!` line; both_halves_run_the_real_helper_on_every_system runs there"
)]
fn no_failure_of_hides_and_no_end_of_its_server_reaches_opencode() {
    run_in_node("failures.test.mjs");
}

/// The halves start the real helper by the path they name, which asks the
/// daemon for the pane that shows the conversation, on macOS, Linux and
/// Windows alike: the first prompt carries the guidance and the letter due, a
/// protected file is refused, a letter stands after a result, and the turn is
/// told from its start to its end.
#[test]
fn both_halves_run_the_real_helper_on_every_system() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};

    let told: Arc<Mutex<Vec<Value>>> = Arc::default();
    let (tells, heard) = std::sync::mpsc::channel();
    let tells = Mutex::new(tells);
    let kept = Arc::clone(&told);
    let daemon = crate::stand_in_daemon::StandInDaemon::serve_table(move |command| {
        let mut kept = kept.lock().unwrap();
        kept.push(command.clone());
        let result = match command["kind"].as_str()? {
            "registration" => json!({"pane_id": "w1:p1"}),
            "letter_pull" => json!({"context": "LETTER-BODY", "ids": ["letter-1"], "remaining": 0}),
            "letter_confirm" => json!({"confirmed": command["ids"]}),
            "status" => {
                if let Some(turn) = command["report"]["turn"].as_str() {
                    let _ = tells.lock().unwrap().send(turn.to_owned());
                }
                json!({"recorded": true})
            }
            _ => return Some(json!({"ok": false, "reason": "not_in_this_fixture"})),
        };
        Some(json!({"ok": true, "result": result}))
    });
    let installed = Installed::new(hide_agent_hooks::HELPER_BINARY_NAME, daemon.state());
    crate::stand_ins::place(crate::programs::hook(), &installed.helper);
    let project = installed.root.join("project");
    std::fs::create_dir_all(project.join(".git")).unwrap();
    std::fs::write(project.join(".git/HEAD"), "ref: refs/heads/topic\n").unwrap();

    let mut node = installed
        .node(&[], "real-helper.mjs")
        .env("HIDE_TEST_PROJECT", &project)
        .env("HIDE_TEST_STATE", daemon.state())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("node runs Hide's OpenCode plugin; install Node 22 or later");
    let mut line = String::new();
    BufReader::new(node.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let mut input = node.stdin.take().unwrap();
    let hears = |turn: &str| {
        heard
            .recv_timeout(std::time::Duration::from_secs(60))
            .is_ok_and(|told| told == turn)
    };
    let ended =
        !line.is_empty() && hears("working") && input.write_all(b"rest\n").is_ok() && hears("done");
    drop(input);
    let mut errors = String::new();
    let _ = node.stderr.take().unwrap().read_to_string(&mut errors);
    let _ = node.wait();
    assert!(ended, "{line}\n{errors}\n{:?}", told.lock().unwrap());

    let given: Value = serde_json::from_str(&line).unwrap();
    let prompt = given["prompt"].as_str().unwrap_or_default();
    assert!(
        prompt.contains("Inside Hide, read more when you need it:")
            && prompt.contains("LETTER-BODY"),
        "{given}"
    );
    let refused = |call: &str| {
        given[call]
            .as_str()
            .is_some_and(|reason| reason.contains("\"Guard files\" protection is on"))
    };
    assert!(refused("written") && refused("removed"), "{given}");
    assert_eq!(given["free"], Value::Null);
    let reports: Vec<Value> = told
        .lock()
        .unwrap()
        .iter()
        .filter(|command| command["kind"] == "status")
        .map(|command| command["report"].clone())
        .collect();
    assert!(
        reports.iter().any(|report| report["session_start"] == true),
        "{reports:?}"
    );
    let turns: Vec<_> = reports
        .iter()
        .filter_map(|report| report["turn"].as_str())
        .collect();
    assert_eq!(turns, ["working", "done"]);
    assert!(
        reports
            .iter()
            .all(|report| report["session"] == "ses_a" && report["runtime"] == "opencode"),
        "{reports:?}"
    );
}
