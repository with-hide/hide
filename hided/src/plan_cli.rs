//! `hide task …` (PRD hide-plan D-27): an agent's commands over its own
//! session's plan, answered by the core without a shell through the pane
//! capability a delivery command uses, on this machine or a connected
//! device's (D-21).
//!
//! Six verbs and their flags. Each answer the core gives for the caller's own
//! plan carries the summary the agent's hook keeps, and the CLI writes it
//! into the pane's record at once, so a plan put up for review stops the
//! next write in the same turn and an approval lets it through (D-30).

#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use crate::env::Env;
use hide_agent_hooks::pane;
use hide_core::plans::{PlanCommand, PlanInput, StepStatus, next_action};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The guide `hide task help` prints, which the `hide-task` skill points at.
pub const HELP: &str = include_str!("../assets/task/help.md");

pub const USAGE: &str = "hide task help\nhide task set (--file <plan.json> | --inline <plan>) [--ask [why]] [--reason <text>] [--json]\nhide task node <key> [--status planned|working|done|dropped] [--line <text>] [--pr <number> | --file <path>]\nhide task approve [<agent>]\nhide task drop [<agent>]\nhide task show [<agent>]";

/// The largest plan file read from disk.
const FILE_LIMIT: u64 = 96 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlanCli {
    Help,
    Command(PlanCommand),
    /// A plan still to be read, at run time, so a plan that is not one
    /// answers `plan_invalid` on the command's JSON line however it came.
    Set {
        source: PlanSource,
        ask: bool,
        why: Option<String>,
        reason: Option<String>,
    },
}

fn value<'a>(args: &'a [String], at: usize, flag: &str) -> Result<&'a str, String> {
    let value = args
        .get(at + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("{flag} needs a value"))?;
    if value.starts_with("--") || value.is_empty() || value.chars().any(|c| c.is_control()) {
        return Err(format!("{flag} needs a value"));
    }
    Ok(value)
}

/// A command line's positionals and valued options; `ask` is `Some` when
/// `--ask` was given, with its reason when one followed.
struct Flags {
    positional: Vec<String>,
    values: BTreeMap<String, String>,
    ask: Option<Option<String>>,
}

/// `--ask` takes its reason only when one follows that is not another flag.
fn flags(args: &[String], valued: &[&str]) -> Result<Flags, String> {
    let mut positional = Vec::new();
    let mut values = BTreeMap::new();
    let mut ask = None;
    let mut json = false;
    let mut at = 0;
    while at < args.len() {
        let arg = args[at].as_str();
        if arg == "--ask" && valued.contains(&"--ask") {
            if ask.is_some() {
                return Err("--ask is given twice".into());
            }
            match args.get(at + 1) {
                Some(why) if !why.starts_with("--") => {
                    ask = Some(Some(value(args, at, arg)?.to_owned()));
                    at += 2;
                }
                _ => {
                    ask = Some(None);
                    at += 1;
                }
            }
            continue;
        }
        // Every answer is the one JSON line, so the switch, which `set`
        // alone takes, asks for what it gets (`design.md` D8).
        if arg == "--json" && valued.contains(&"--json") {
            if json {
                return Err("--json is given twice".into());
            }
            json = true;
            at += 1;
            continue;
        }
        if valued.contains(&arg) {
            let text = value(args, at, arg)?;
            if values.insert(arg.to_owned(), text.to_owned()).is_some() {
                return Err(format!("{arg} is given twice"));
            }
            at += 2;
        } else if arg.starts_with('-') {
            return Err(format!("unknown flag for hide task: {arg}"));
        } else {
            positional.push(arg.to_owned());
            at += 1;
        }
    }
    Ok(Flags {
        positional,
        values,
        ask,
    })
}

fn agent(positional: Vec<String>) -> Result<Option<String>, String> {
    match positional.as_slice() {
        [] => Ok(None),
        [agent] => Ok(Some(agent.clone())),
        _ => Err(USAGE.to_owned()),
    }
}

fn plan_input(text: &str) -> Result<PlanInput, String> {
    serde_json::from_str(text).map_err(|error| format!("the plan is not valid plan JSON: {error}"))
}

/// Where `set` takes the plan from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlanSource {
    File(String),
    Json(String),
}

/// Parses the words after `hide task`.
pub fn parse<'a>(args: impl Iterator<Item = &'a String>) -> Result<PlanCli, String> {
    let args: Vec<String> = args.cloned().collect();
    let (verb, rest) = args.split_first().ok_or(USAGE)?;
    let command = match verb.as_str() {
        "help" | "--help" => {
            return if rest.is_empty() {
                Ok(PlanCli::Help)
            } else {
                Err(USAGE.to_owned())
            };
        }
        "set" => {
            let Flags {
                positional,
                values,
                ask,
            } = flags(rest, &["--file", "--inline", "--ask", "--reason", "--json"])?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let why = ask.clone().flatten();
            let reason = values.get("--reason").cloned();
            let source = match (values.get("--file"), values.get("--inline")) {
                (Some(path), None) => PlanSource::File(path.clone()),
                // Text that is not JSON is a usage error, as every JSON
                // option's is; JSON that is not a plan says where at run time.
                (None, Some(text)) => {
                    serde_json::from_str::<Value>(text)
                        .map_err(|error| format!("--inline is not JSON: {error}"))?;
                    PlanSource::Json(text.clone())
                }
                _ => return Err("give the plan once, with --file or --inline".into()),
            };
            return Ok(PlanCli::Set {
                source,
                ask: ask.is_some(),
                why,
                reason,
            });
        }
        "node" => {
            let Flags {
                positional, values, ..
            } = flags(rest, &["--status", "--line", "--pr", "--file"])?;
            let [key] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            let status = values
                .get("--status")
                .map(|status| {
                    serde_json::from_value::<StepStatus>(json!(status)).map_err(|_| {
                        format!("--status takes planned, working, done or dropped, not {status}")
                    })
                })
                .transpose()?;
            let line = values.get("--line").cloned();
            if status.is_none() && line.is_none() {
                return Err("give --status, --line or both".into());
            }
            // Bare, with its host's label (`#12`, `!12`) or as its address,
            // whose place the core holds to the session's project. The
            // refusal does not repeat what was written, which may carry a
            // credential.
            let written = values
                .get("--pr")
                .map(|number| {
                    hide_core::written_change_request(number)
                        .and_then(|written| Some((u32::try_from(written.number).ok()?, written.place())))
                        .ok_or_else(|| {
                            "--pr takes a change request's number, bare, with its host's label or as its address".to_owned()
                        })
                })
                .transpose()?;
            let pr = written.as_ref().map(|(number, _)| *number);
            let pr_place = written
                .map(|(_, place)| place)
                .filter(|place| !place.is_bare());
            // A path is sent as every machine spells it, `/` between names,
            // and read from the session's checkout by the core (B12).
            let file = values
                .get("--file")
                .map(|path| hide_platform::path::to_wire_lossy(std::path::Path::new(path)));
            if pr.is_some() && file.is_some() {
                return Err("give --pr or --file, not both".into());
            }
            if (pr.is_some() || file.is_some()) && status != Some(StepStatus::Done) {
                return Err("--pr and --file go with --status done".into());
            }
            PlanCommand::Node {
                key: key.clone(),
                status,
                line,
                pr,
                pr_place,
                file,
            }
        }
        "approve" | "drop" | "show" => {
            let positional = flags(rest, &[])?.positional;
            let agent = agent(positional)?;
            match verb.as_str() {
                "approve" => PlanCommand::Approve { agent },
                "drop" => PlanCommand::Drop { agent },
                _ => PlanCommand::Show { agent },
            }
        }
        _ => return Err(USAGE.to_owned()),
    };
    if !command.valid() {
        return Err("a key or text is invalid, or a value is too long".to_owned());
    }
    Ok(PlanCli::Command(command))
}

fn read_file(path: &str) -> Result<String, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
    let mut text = String::new();
    file.take(FILE_LIMIT + 1)
        .read_to_string(&mut text)
        .map_err(|error| format!("{path}: {error}"))?;
    if text.len() as u64 > FILE_LIMIT {
        return Err(format!("{path} is larger than {FILE_LIMIT} bytes"));
    }
    Ok(text)
}

fn refuse(reason: &str, next: &str) -> Result<(), String> {
    crate::cli_answer::print(&json!({"ok":false,"reason":reason,"next_action":next}));
    Err(reason.to_owned())
}

/// The pane whose record the summary goes in: the one the caller's environment
/// names or, for a caller that names a conversation of an agent's shared
/// process (ADR 0009), the one the core found to show it, never the name such
/// a caller carries, by the id it has on the machine it runs on, which is the
/// one the hook there knows. A core that does not say names none.
fn record_pane(get: impl Fn(&str) -> Option<String>, result: &Value) -> Option<String> {
    match get(pane::HIDE_SESSION).filter(|session| !session.is_empty()) {
        Some(_) => hide_node_link::address::PaneAddress::parse(result["pane_id"].as_str()?)
            .ok()
            .map(|pane| pane.device_pane_id().to_owned()),
        None => pane::named_by(get),
    }
}

/// Writes the answer's summary into this pane's record, so the hook's next
/// refusal and hint read it (D-30). A failed write is said on stderr and
/// the command still answers: the next prompt writes the record again.
fn keep_context(result: &Value) {
    let (Some(context), Some(session)) = (
        result.get("context").filter(|context| !context.is_null()),
        result["session"]["session_id"].as_str(),
    ) else {
        return;
    };
    let Ok(context) =
        serde_json::from_value::<hide_agent_hooks::plan_record::PlanContext>(context.clone())
    else {
        return;
    };
    let Some(pane) = record_pane(|key| std::env::var(key).ok(), result) else {
        return;
    };
    let written = hide_platform::host::home_dir()
        .and_then(|home| hide_agent_hooks::plan_record::write(&home, &pane, session, &context));
    if let Err(error) = written {
        eprintln!("hide task: the pane's plan record was not written: {error}");
    }
}

/// Runs a parsed `hide task` command and prints its answer as one JSON
/// line: `{"ok":true,"result":…}`, or the refusal's reason and next action.
pub fn run(env: &Env, command: PlanCli) -> Result<(), String> {
    let command = match command {
        PlanCli::Help => {
            print!("{HELP}");
            return Ok(());
        }
        PlanCli::Command(command) => command,
        PlanCli::Set {
            source,
            ask,
            why,
            reason,
        } => match match source {
            PlanSource::File(path) => read_file(&path).and_then(|text| plan_input(&text)),
            PlanSource::Json(text) => plan_input(&text),
        } {
            Ok(plan) => PlanCommand::Set {
                plan,
                ask,
                why,
                reason,
            },
            Err(message) => return refuse("plan_invalid", &message),
        },
    };
    if !command.valid() {
        return refuse("plan_invalid", next_action("plan_invalid"));
    }
    let answer = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        crate::workspace_cli::request_plan(&mut credential, &command)
    })();
    match answer {
        Ok(answer) if answer["ok"] == true => {
            keep_context(&answer["result"]);
            crate::cli_answer::print(&json!({"ok":true,"result":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let reason = answer["reason"]
                .as_str()
                .unwrap_or("plan_unavailable")
                .to_owned();
            let next = answer["next_action"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| next_action(&reason).to_owned());
            crate::cli_answer::print(&json!({"ok":false,"reason":reason,"next_action":next}));
            Err(reason)
        }
        Err(reason) => {
            let next = if reason == "request_timeout" {
                "The command may have been applied; run hide task show before running it again"
            } else if crate::cli::bootstrap_refused(&reason) {
                crate::cli::request_next_action(&reason)
            } else {
                next_action(&reason)
            };
            crate::cli_answer::print(&json!({"ok":false,"reason":reason,"next_action":next}));
            Err(reason)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    /// A Hermes pane's `hide task` took itself for no pane's and wrote no
    /// record, so a plan put up or approved in the middle of a turn counted
    /// only from the next prompt (real Hermes 1.1.1, 2026-12-27).
    #[test]
    fn a_conversations_plan_is_kept_for_the_pane_the_core_found_and_not_the_one_it_names() {
        let caller = |session: &'static str| {
            move |key: &str| match key {
                pane::HIDE_PANE_ID => Some("w9:p9".to_owned()),
                pane::HIDE_SESSION => Some(session.to_owned()),
                _ => None,
            }
        };
        let found = json!({"pane_id": "h3:p1"});
        assert_eq!(record_pane(caller("one"), &found).as_deref(), Some("h3:p1"));
        // A device's pane, whose core names it with the device.
        let away = json!({"pane_id": "remote:mini:pane:h3:p1"});
        assert_eq!(record_pane(caller("one"), &away).as_deref(), Some("h3:p1"));
        // A core before the answer named the pane.
        assert_eq!(record_pane(caller("one"), &json!({})), None);
        // An agent that runs in its pane, whatever the answer says.
        assert_eq!(record_pane(caller(""), &found).as_deref(), Some("w9:p9"));
    }

    #[test]
    fn ask_takes_its_reason_only_when_one_follows() {
        let bare = words(&["set", "--file", "p.json", "--ask"]);
        assert_eq!(
            parse(bare.iter()).unwrap(),
            PlanCli::Set {
                source: PlanSource::File("p.json".into()),
                ask: true,
                why: None,
                reason: None
            }
        );
        let why = words(&["set", "--ask", "scope moved", "--file", "p.json"]);
        assert_eq!(
            parse(why.iter()).unwrap(),
            PlanCli::Set {
                source: PlanSource::File("p.json".into()),
                ask: true,
                why: Some("scope moved".into()),
                reason: None
            }
        );
        let plain = words(&[
            "set",
            "--inline",
            r#"{"nodes":[{"key":"a","title":"A","depends_on":[],"status":"planned"}]}"#,
        ]);
        assert!(matches!(
            parse(plain.iter()).unwrap(),
            PlanCli::Set {
                source: PlanSource::Json(_),
                ask: false,
                ..
            }
        ));
        assert!(parse(words(&["set"]).iter()).is_err());
    }

    /// A bare `--json` is `set`'s switch, given once (`design.md` D8); no
    /// other verb takes it.
    #[test]
    fn set_alone_takes_a_bare_json_once() {
        let set = |args: &[&str]| parse(words(args).iter());
        assert_eq!(
            set(&["set", "--json", "--file", "p.json"]).unwrap(),
            set(&["set", "--file", "p.json"]).unwrap()
        );
        assert!(set(&["set", "--json", "--json", "--file", "p.json"]).is_err());
        assert!(set(&["node", "a", "--status", "done", "--json"]).is_err());
        assert!(set(&["show", "--json"]).is_err());
    }

    #[test]
    fn a_node_change_names_a_status_or_a_line() {
        assert!(matches!(
            parse(words(&["node", "core", "--status", "done"]).iter()).unwrap(),
            PlanCli::Command(PlanCommand::Node {
                status: Some(StepStatus::Done),
                line: None,
                ..
            })
        ));
        assert!(parse(words(&["node", "core"]).iter()).is_err());
        assert!(parse(words(&["node", "core", "--status", "finished"]).iter()).is_err());
        assert!(matches!(
            parse(words(&["node", "pr", "--status", "done", "--pr", "#1890"]).iter()).unwrap(),
            PlanCli::Command(PlanCommand::Node {
                pr: Some(1890),
                file: None,
                ..
            })
        ));
        // The label or address goes to the core with the number, which holds
        // it to the session's project; a bare number carries no place.
        for (written, host, repository) in [
            ("1890", None, None),
            ("#1890", Some("github"), None),
            ("!1890", Some("gitlab"), None),
            (
                "https://gitlab.com/acme/sub/app/-/merge_requests/1890",
                Some("gitlab"),
                Some("gitlab.com/acme/sub/app"),
            ),
            (
                "https://ghe.example/acme/app/pull/1890",
                Some("github"),
                Some("ghe.example/acme/app"),
            ),
        ] {
            let Ok(PlanCli::Command(PlanCommand::Node { pr, pr_place, .. })) =
                parse(words(&["node", "pr", "--status", "done", "--pr", written]).iter())
            else {
                panic!("{written}");
            };
            assert_eq!(pr, Some(1890), "{written}");
            assert_eq!(
                pr_place,
                (host.is_some() || repository.is_some()).then(|| hide_core::ChangeRequestPlace {
                    host: host.map(str::to_owned),
                    repository: repository.map(str::to_owned),
                    repo: None,
                }),
                "{written}"
            );
        }
        let refused = parse(
            words(&[
                "node",
                "pr",
                "--status",
                "done",
                "--pr",
                "https://u:secret@github.com/a/b/pull/3",
            ])
            .iter(),
        )
        .err()
        .unwrap();
        assert!(!refused.contains("secret"), "{refused}");
        assert!(matches!(
            parse(words(&["node", "spec", "--status", "done", "--file", "docs/spec.md"]).iter())
                .unwrap(),
            PlanCli::Command(PlanCommand::Node {
                pr: None,
                file: Some(path),
                ..
            }) if path == "docs/spec.md"
        ));
        // Evidence is what a done leaves, one at a time.
        assert!(parse(words(&["node", "pr", "--status", "working", "--pr", "3"]).iter()).is_err());
        assert!(
            parse(words(&["node", "pr", "--status", "done", "--pr", "3", "--file", "a"]).iter())
                .is_err()
        );
        assert!(parse(words(&["node", "pr", "--status", "done", "--pr", "zero"]).iter()).is_err());
        assert!(parse(words(&["node", "bad key", "--line", "x"]).iter()).is_err());
    }

    #[test]
    fn approve_drop_and_show_take_at_most_one_agent() {
        assert_eq!(
            parse(words(&["approve"]).iter()).unwrap(),
            PlanCli::Command(PlanCommand::Approve { agent: None })
        );
        assert_eq!(
            parse(words(&["show", "agent-7"]).iter()).unwrap(),
            PlanCli::Command(PlanCommand::Show {
                agent: Some("agent-7".into())
            })
        );
        assert!(parse(words(&["drop", "a", "b"]).iter()).is_err());
    }
}
