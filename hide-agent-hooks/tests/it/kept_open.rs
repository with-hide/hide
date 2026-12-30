//! An agent kept open through an update of Hide runs the script it loaded
//! until it is started again. The scripts here are earlier ones the helper
//! still answers, in the bytes Hide wrote then, run by a stand-in for their
//! host against today's helper: a request or an answer that changed its
//! meaning fails here.

use std::path::PathBuf;
use std::process::Command;

use base64::Engine as _;
use hide_agent_hooks::{hermes_plugin, pi_extension};
use serde_json::Value;

use crate::plugin_helper::{Machine, PANE};

/// The versions of Pi's and omp's extension kept without a copy, and why.
const EXTENSIONS_WITHOUT: &[(u32, &str)] = &[
    (16, "asks as 18 does"),
    (17, "asks as 18 does"),
    (19, "never released"),
];

/// The versions of Hermes's plugin kept without a copy, and why.
const PLUGINS_WITHOUT: &[(u32, &str)] = &[
    (3, "never released, and asks as 2 does"),
    (5, "asks as 4 does"),
];

fn tests() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// The kept copies of `name` from the oldest answered version to the one
/// before today's. Raising a version asks for the copy of the one it follows.
fn kept(
    name: &str,
    extension: &str,
    versions: std::ops::Range<u32>,
    without: &[(u32, &str)],
) -> Vec<(u32, String)> {
    let mut copies = Vec::new();
    for version in versions {
        let file = tests().join(format!("fixtures/kept-open/{name}-{version}.{extension}"));
        let listed = without.iter().any(|(each, _)| *each == version);
        assert_ne!(
            file.is_file(),
            listed,
            "keep the text Hide wrote as {}, or say why that version needs no copy",
            file.display()
        );
        if !listed {
            let text = std::fs::read_to_string(&file).unwrap();
            let marker = text.lines().next().unwrap();
            assert!(marker.contains(&format!("@{version} ")), "{marker}");
            copies.push((version, text));
        }
    }
    copies
}

/// `script` with each limit of its own a `minute`: the words are tested here,
/// not a loaded machine's speed. A script of today has them in one table.
fn unhurried(script: &str, minute: &str) -> String {
    script
        .lines()
        .map(|line| match line.split_once(" = ") {
            Some((name, table)) if name.ends_with("BUDGETS") && table.starts_with('{') => {
                let table: String = table
                    .split_inclusive([',', '}'])
                    .map(|limit| match limit.split_once(':') {
                        Some((of, _)) => format!("{of}:60000{}", &limit[limit.len() - 1..]),
                        None => limit.to_owned(),
                    })
                    .collect();
                format!("{name} = {table}")
            }
            Some((name, _)) if name.contains("BUDGET") && !line.starts_with(' ') => {
                format!("{name} = {minute}")
            }
            _ => line.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// What a host was given and what Hide was told.
struct Turn {
    given: Value,
    calls: Vec<String>,
    reports: Vec<Value>,
}

impl Turn {
    fn text(&self, key: &str) -> &str {
        self.given[key].as_str().unwrap_or_default()
    }

    /// The project's protection refuses a protected file and nothing else.
    fn guarded(&self) {
        for call in ["guarded", "written"] {
            let refused = self.text(call).contains("\"Guard files\"");
            assert!(refused, "{call}: {}", self.given);
        }
        assert!(self.given["free"].is_null(), "{}", self.given);
    }

    /// The guidance, the letters at the prompt and at work, each confirmed
    /// once the host kept it, the opener guard, and the pane's own reports,
    /// which say that the script tells what covers the prompt only where it
    /// does.
    fn whole(&self, tells_cover: bool) {
        for (given, said) in [
            ("prompt", "LETTER-FOR-THIS-PANE"),
            ("prompt", "hide guide"),
            ("work", "LETTER-FOR-THIS-PANE"),
            ("opened", "browser open report.html"),
        ] {
            assert!(self.text(given).contains(said), "{given}: {}", self.given);
        }
        for letter in ["letter-1", "letter-2"] {
            let confirmed = format!("hook letter_confirm {letter}");
            assert!(
                self.calls.contains(&confirmed),
                "{letter}: {:?}",
                self.calls
            );
        }
        let turns: Vec<_> = self
            .reports
            .iter()
            .filter(|report| report["turn"].is_string() || report["session_start"] == true)
            .collect();
        assert!(turns.iter().any(|report| report["turn"] == "working"));
        for report in turns {
            assert_eq!(report["tells_cover"], tells_cover, "{report}");
        }
    }

    /// The subagent the script saw start is counted, and by its kind where the
    /// script names it.
    fn counted(&self, named: bool) {
        let counted = |report: &Value| {
            report["counts"]["working"] == 1
                && (!named || report["subagents"][0]["kind"] == "explore")
        };
        assert!(self.reports.iter().any(counted), "{:?}", self.reports);
    }
}

/// Plays one turn in a guarded project: `driver` is the host, run by the
/// program `finder` names, in the environment `env` adds.
#[allow(clippy::disallowed_methods)] // env_clear: the script and its helper see only what the host in this test gives
fn play(finder: &[&str], driver: &str, script: &str, file: &str, env: &[(&str, &str)]) -> Turn {
    // The program by its own path: the script runs with a PATH of its own.
    let found = Command::new(finder[0]).args(&finder[1..]).output();
    let found = found.unwrap_or_else(|error| panic!("{}: {error}", finder[0]));
    let found = String::from_utf8(found.stdout).unwrap();

    let machine = Machine::new();
    let project = machine.guarded_project(".env");
    let folder = machine.home.parent().unwrap();
    let path = folder.join(file);
    // Its helper and Hide's state folder, as the kit writes both into it.
    let route =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(machine.state().to_str().unwrap());
    let script = script
        .replace(
            "/kit path/it's/hide-agent-hooks",
            machine.helper.to_str().unwrap(),
        )
        .replace(
            "ROUTE = []",
            &format!("ROUTE = [\"--state-dir-b64\", \"{route}\"]"),
        );
    std::fs::write(&path, script).unwrap();
    let mut command = Command::new(found.trim());
    command
        .arg(tests().join(driver))
        .args([&path, &project, &folder.join("letter")])
        .current_dir(&project)
        .env_clear()
        .env("HOME", &machine.home)
        .env("PATH", "/usr/bin:/bin")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .envs(env.iter().copied());
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let reports = std::fs::read_to_string(folder.join("status")).unwrap_or_default();
    Turn {
        given: serde_json::from_slice(&output.stdout).unwrap(),
        calls: machine.calls(),
        // One after another, whatever stands between two told at once.
        reports: serde_json::Deserializer::from_str(&reports)
            .into_iter()
            .collect::<Result<_, _>>()
            .unwrap(),
    }
}

/// A turn of `script` as Pi or omp runs it, in a pane or outside every one.
fn hosted(script: &str, env: &[(&str, &str)]) -> Turn {
    play(
        &["node", "-p", "process.execPath"],
        "pi-extension/kept-open.mjs",
        &unhurried(script, "60000;"),
        "hide.mjs",
        env,
    )
}

#[test]
fn an_earlier_extension_still_gets_its_guards_letters_and_guidance() {
    let versions = pi_extension::OLDEST_ANSWERED..pi_extension::VERSION;
    let mut scripts = kept("pi-extension", "ts", versions, EXTENSIONS_WITHOUT);
    let today = include_str!("../fixtures/hook-bytes/pi-extension.ts");
    scripts.push((pi_extension::VERSION, today.to_owned()));
    for (version, pi) in scripts {
        // The two agents' files differ in the agent's name alone.
        let omp = pi.replace("const AGENT = \"pi\";", "const AGENT = \"omp\";");
        for (agent, script) in [("pi", &pi), ("omp", &omp)] {
            let turn = hosted(script, &[("HIDE_PANE_ID", PANE)]);
            turn.guarded();
            // 19 is the first that says what covers the prompt.
            turn.whole(version >= 19);
            if agent == "omp" {
                // 16 is the first that names the running ones.
                turn.counted(version >= 16);
            }
            // 20 is the first that names the files of a change to several. One
            // that names none is refused with the way on, and never told to
            // ask again.
            let several = turn.text("several");
            if version >= 20 {
                assert!(several.is_empty(), "{version}: {several}");
            } else {
                assert!(
                    several.contains("Change one file in each call"),
                    "{several}"
                );
                assert!(several.contains("start the agent again"), "{several}");
                assert!(!several.contains("Try again"), "{several}");
            }
        }
        // Outside every pane a session only guards.
        let outside = hosted(&pi, &[]);
        outside.guarded();
        for given in ["prompt", "work", "opened"] {
            assert!(outside.given[given].is_null(), "{}", outside.given);
        }
        assert!(outside.reports.is_empty(), "{:?}", outside.reports);
    }
}

#[test]
fn an_earlier_hermes_plugin_still_gets_its_guards_letters_and_guidance() {
    let versions = hermes_plugin::OLDEST_ANSWERED..hermes_plugin::VERSION;
    for (version, script) in kept("hermes-plugin", "py", versions, PLUGINS_WITHOUT) {
        let turn = play(
            &["python3", "-c", "import sys; print(sys.executable)"],
            "hermes-plugin/kept_open.py",
            &unhurried(&script, "60.0"),
            "__init__.py",
            &[],
        );
        turn.guarded();
        turn.whole(false);
        turn.counted(true);
        assert!(turn.given["several"].is_null(), "{version}: {}", turn.given);
    }
}
