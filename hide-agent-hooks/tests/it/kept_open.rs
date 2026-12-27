//! An agent kept open through an update of Hide runs the script it loaded
//! until it is started again. The scripts here are the oldest one the helper
//! still answers and the last released, in the bytes Hide wrote then, run by a
//! stand-in for their host against today's helper: a request or an answer that
//! changed its meaning fails here, and the oldest answered version is raised
//! with a new copy.

use std::path::PathBuf;
use std::process::Command;

use base64::Engine as _;
use serde_json::Value;

use crate::plugin_helper::Machine;

/// The kept copy of `name` at `version`, its helper this test's and its
/// budgets wide: the words are tested here, not a loaded machine's speed.
fn kept(name: &str, version: u32, extension: &str, budget: fn(&str) -> String) -> String {
    let file = tests().join(format!("fixtures/kept-open/{name}-{version}.{extension}"));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|error| {
        panic!("{}: {error}: keep the released script here", file.display())
    });
    let marker = text.lines().next().unwrap();
    assert!(marker.contains(&format!("@{version} ")), "{marker}");
    text.lines()
        .map(|line| {
            if line.contains("BUDGET") && line.contains(" = ") && !line.starts_with(' ') {
                budget(line)
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn tests() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests")
}

/// Checks what the host was given, run by `program` (Node or Python) in a guarded
/// project with `driver` playing the host.
fn run(program: &[&str], driver: &str, script: &str, file: &str, env: &[(&str, &str)]) {
    // The program by its own path: the script runs with a PATH of its own.
    let found = Command::new(program[0]).args(&program[1..]).output();
    let found = found.unwrap_or_else(|error| panic!("{}: {error}", program[0]));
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
    let given: Value = serde_json::from_slice(&output.stdout).unwrap();
    let text = |key: &str| given[key].as_str().unwrap_or_default().to_owned();

    // The guidance and the letter at the prompt, and the letter while it works.
    assert!(text("prompt").contains("LETTER-FOR-THIS-PANE"), "{given}");
    assert!(text("prompt").contains("hide guide"), "{given}");
    assert!(text("work").contains("LETTER-FOR-THIS-PANE"), "{given}");
    // Each is confirmed once the host kept it.
    let calls = machine.calls();
    for letter in ["letter-1", "letter-2"] {
        let confirmed = format!("hook letter_confirm {letter}");
        assert!(calls.contains(&confirmed), "{letter}: {calls:?}");
    }
    // The project's protection and the opener guard still refuse, and nothing else.
    assert!(text("guarded").contains("\"Guard files\""), "{given}");
    assert!(
        text("opened").contains("browser open report.html"),
        "{given}"
    );
    assert!(given["free"].is_null(), "{given}");
    // Its turns still reach Hide.
    let reports = std::fs::read_to_string(folder.join("status")).unwrap();
    assert!(reports.contains("\"turn\":\"working\""), "{reports}");
}

/// The extension of Hide 1.5.4, which an update past it finds in most panes.
const LAST_RELEASED: u32 = 18;

#[test]
fn an_earlier_extension_still_gets_its_guards_letters_and_guidance() {
    for version in [
        hide_agent_hooks::pi_extension::OLDEST_ANSWERED,
        LAST_RELEASED,
    ] {
        let pi = kept("pi-extension", version, "ts", |line| {
            format!("{} = 60000;", line.split(" = ").next().unwrap())
        });
        // The two agents' files differ in the agent's name alone.
        let omp = pi.replace("const AGENT = \"pi\";", "const AGENT = \"omp\";");
        for script in [&pi, &omp] {
            run(
                &["node", "-p", "process.execPath"],
                "pi-extension/kept-open.mjs",
                script,
                "hide.mjs",
                &[("HIDE_PANE_ID", crate::plugin_helper::PANE)],
            );
        }
    }
}

#[test]
fn the_oldest_answered_hermes_plugin_still_gets_its_guards_letters_and_guidance() {
    let version = hide_agent_hooks::hermes_plugin::OLDEST_ANSWERED;
    let script = kept("hermes-plugin", version, "py", |line| {
        format!("{} = 60.0", line.split(" = ").next().unwrap())
    });
    run(
        &["python3", "-c", "import sys; print(sys.executable)"],
        "hermes-plugin/kept_open.py",
        &script,
        "__init__.py",
        &[],
    );
}
