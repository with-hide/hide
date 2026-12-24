//! Every line Hide types to start, resume and fork an agent, and every value
//! it reads from the agent's definition to do so, written out for all of the
//! agents Hide starts and compared with a file. The file was first written
//! before those values moved into the definition files, so its history is the
//! record of what each agent ran; a change to an agent's definition shows
//! here as the lines it changes.

use std::fmt::Write as _;

use hide_agent_adapter::{ADAPTERS, LaunchChoice};

use super::agents::start_argv;
use super::shell_line;
use crate::agent_permission::AgentPermission;
use crate::codex_launch::CodexDaemon;
use hide_shell::Syntax;

const EXPECTED: &str = include_str!("../../../tests/fixtures/agent-lines.txt");
const SESSION: &str = "3f2b1c00-0000-4000-8000-000000000001";
/// A prompt an option parser would take for an option.
const PROMPT: &str = "-x @y";

/// `args` after the agent's program, as the line each shell is typed.
fn lines(out: &mut String, kind: &str, what: &str, args: Result<Vec<String>, String>) {
    let definition = hide_agent_adapter::definition::builtin(kind).unwrap();
    let argv = args.and_then(|args| start_argv(definition, None, CodexDaemon::Present, args));
    match argv {
        Ok(argv) => {
            for (system, shell) in [("macos", Syntax::Posix), ("windows", Syntax::PowerShell)] {
                let line = shell_line::command(&argv, shell).unwrap();
                writeln!(out, "{kind} {what} {system}: {line}").unwrap();
            }
        }
        Err(reason) => writeln!(out, "{kind} {what}: refused, {reason}").unwrap(),
    }
}

fn written() -> String {
    let mut out = String::new();
    for row in ADAPTERS {
        let kind = row.id;
        for (access, permission) in [
            ("asks", AgentPermission::Ask),
            ("full", AgentPermission::Full),
        ] {
            for (chosen, model, effort) in [
                ("default", None, None),
                ("model", Some("m-1"), None),
                ("effort", None, Some("high")),
                ("model+effort", Some("m-1"), Some("high")),
            ] {
                let choice = LaunchChoice {
                    model: model.map(str::to_owned),
                    effort: effort.map(str::to_owned),
                };
                let native =
                    crate::runtime::agent_choice::launch_arguments(kind, &choice, &permission);
                let mut write = |command: &str, first: Vec<String>, last: Vec<String>| {
                    let args = native
                        .clone()
                        .map(|native| [first, native, last].concat());
                    lines(&mut out, kind, &format!("{command} {access} {chosen}"), args);
                };
                write("start", vec![], vec![]);
                write(
                    "start-with-prompt",
                    vec![],
                    crate::start_prompt::carried(kind, &[], PROMPT)
                        .unwrap_or_else(|_| panic!("{kind} takes a prompt")),
                );
                write("resume", resume_arguments(kind), vec![]);
                write("fork", fork_arguments(kind), vec![]);
            }
        }
        values(&mut out, row);
    }
    // Retired Cursor starts nothing; its old sessions are still read.
    session_values(&mut out, hide_agent_adapter::AgentId::Cursor.adapter());
    for (kind, windows) in ADAPTERS
        .iter()
        .map(|row| row.id)
        .chain(["copilot"])
        .flat_map(|kind| [(kind, false), (kind, true)])
    {
        let body = hide_node_link::holders::PaneInput::Paste(b"brief".to_vec());
        let typed = hide_node_link::prompt::prompt_text(kind, windows, body);
        writeln!(out, "{kind} typed prompt, windows={windows}: {typed:?}").unwrap();
    }
    out
}

fn resume_arguments(kind: &str) -> Vec<String> {
    crate::recent_closed::resume_arguments(&crate::recent_closed::ClosedAgent {
        kind: kind.to_owned(),
        session_id: Some(SESSION.to_owned()),
        ..Default::default()
    })
    .unwrap()
}

fn fork_arguments(kind: &str) -> Vec<String> {
    crate::fork::ForkableAgent::parse(kind)
        .unwrap()
        .resume_arguments(SESSION)
}

fn values(out: &mut String, row: &hide_agent_adapter::AgentAdapter) {
    let kind = row.id;
    let start = row.start.unwrap();
    let sleep = row.sleep.unwrap();
    let mut value = |name: &str, value: String| writeln!(out, "{kind} {name}: {value}").unwrap();
    value("efforts", format!("{:?}", row.efforts()));
    value(
        "full access options",
        format!("{:?}", start.options().full_access),
    );
    for given in [&["--", "x"][..], &["-i", "x"], &["--prompt-interactive=x"]] {
        let words: Vec<String> = given.iter().map(|word| (*word).to_owned()).collect();
        value(
            &format!("{given:?} carries a prompt"),
            start.carries_prompt(&words).to_string(),
        );
    }
    value(
        "closes its pane when sleeping",
        sleep.closes_pane_when_sleeping().to_string(),
    );
    value("quit key", format!("{:?}", sleep.quit_key()));
    value("quit again", format!("{:?}", sleep.quit_again()));
    value(
        "sleeps without a session",
        sleep.sleeps_without_session().to_string(),
    );
    value(
        "resume reports the session",
        row.resume.unwrap().resume_reports_session().to_string(),
    );
    value(
        "brief after session",
        row.key.brief_after_session().to_string(),
    );
    value(
        "takes one paste, macos and windows",
        format!(
            "{} {}",
            row.key.takes_one_paste(false),
            row.key.takes_one_paste(true)
        ),
    );
    value("turn takes brief", row.key.turn_takes_brief().to_string());
    value(
        "prompt hook records",
        row.key.prompt_hook_records().to_string(),
    );
    let switch = &hide_agent_adapter::definition::builtin(kind).unwrap().switch;
    value("switch", format!("{switch:?}"));
    session_values(out, row);
}

fn session_values(out: &mut String, row: &hide_agent_adapter::AgentAdapter) {
    let kind = row.id;
    let format = row.session.unwrap();
    let agent = hide_session::Agent::from_format(format);
    let mut value = |name: &str, value: String| writeln!(out, "{kind} {name}: {value}").unwrap();
    value("wire name", serde_json::to_string(&agent).unwrap());
    value("engine kind", agent.as_str().to_owned());
    value("reads turns", agent.reports_turns().to_string());
    value(
        "waits while working",
        agent.waits_while_working().to_string(),
    );
    value(
        "reads tool failures",
        agent.reads_tool_failures().to_string(),
    );
    value("wake devices", agent.reports_wake_devices().to_string());
    value(
        "background ends",
        agent.reports_background_ends().to_string(),
    );
    value("knows background", agent.knows_background().to_string());
    value(
        "reports its session's path",
        format.reports_session_path().to_string(),
    );
    value("is jsonl", agent.is_jsonl().to_string());
    value(
        "needs a native proof",
        agent.requires_native_proof().to_string(),
    );
    value("proof reference", agent.proof_reference_kind().to_owned());
}

#[test]
fn every_agent_starts_resumes_and_forks_with_the_lines_and_values_on_file() {
    let written = written();
    let expected = EXPECTED.replace("\r\n", "\n");
    if written == expected {
        return;
    }
    let changed: Vec<String> = written
        .lines()
        .filter(|line| !expected.lines().any(|known| known == *line))
        .map(|line| format!("+ {line}"))
        .chain(
            expected
                .lines()
                .filter(|line| !written.lines().any(|new| new == *line))
                .map(|line| format!("- {line}")),
        )
        .collect();
    panic!(
        "tests/fixtures/agent-lines.txt and the agents' definitions differ:\n{}",
        changed.join("\n")
    );
}
