//! `hide mission …` and `hide agent catalog` (PRD software-factory-conductor
//! D-23, D-35): a Conductor's commands over its mission record, and the
//! catalog of what a machine's agents take. Both are answered by the core
//! without a shell, through the pane capability a delivery command uses.

#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use crate::env::Env;
use hide_core::missions::{
    Checks, HoldInput, MissionCommand, MissionEnd, MissionScope, NodePatch, NodeStatus, PlanInput,
    Verdict, next_action,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The guide `hide mission help` prints, which the `hide` skill's guide points
/// at: how a Conductor works with the operator and what Hide holds it to.
pub const HELP: &str = include_str!("../assets/mission/help.md");

pub const USAGE: &str = "hide mission help\nhide mission create --title <title> [--scope pr|merge] [--cap <n>] [--github <account>]\nhide mission plan [--mission <id>] (--file <plan.json> | --inline <plan>) [--json]\nhide mission node <key> [--mission <id>] [--status <status>] [--agent-id <id> | --no-agent-id] [--pr <n> | --no-pr] [--base-pr <n> | --no-base-pr] [--branch <name> | --no-branch] [--attempts <n>] [--line <text> | --no-line] [--change <text> | --no-change] [--review <text> | --no-review] [--commit <sha> | --no-commit] [--verdict pass|fail | --no-verdict] [--checks <passed>/<total> | --no-checks]\nhide mission node <key> [--mission <id>] [--reviewer <agent-id>] [--verifier <agent-id>]\nhide mission node <key> [--mission <id>] (--hold <why> --for <30m|2h> | --no-hold)\nhide mission record <node> <line> [--mission <id>] (--pass | --fail) --evidence <text> [--summary <text>] [--commit <sha>] [--rerun]\nhide mission skip <node> <line> [--mission <id>] --reason <text> [--decision <key>] [--follow-up <node>]\nhide mission defect <node> [--mission <id>] --found-by <node> --line <text>\nhide mission gate <node> [--mission <id>] ((--pass | --fix) --said <the operator's words> | --show <view-id|path>...)\nhide mission start [--mission <id>]\nhide mission decide [--mission <id>] (--line <text> [--why <text>] [--option <text>]... [--recommend <n>] [--node <key>]... [--show <view-id|path>]... | --clear)\nhide mission delay [--mission <id>] (--line <text> --for <30m|2h> | --clear)\nhide mission close [--mission <id>] --as done|merge_wait|cancelled [--report <text> | --report-file <path>]\nhide mission reopen [--mission <id>]\nhide mission rename (<title> | --clear) [--node <key>] [--mission <id>]\nhide mission take <id> [--handover <token>]\nhide mission show [<node-or-mission-id>] [--mission <id>] [--json]\nhide mission list\nhide mission settings";

/// The largest plan or report file read from disk; the daemon refuses a
/// frame past its own limit anyway.
const FILE_LIMIT: u64 = 96 * 1024;

/// The statuses a Conductor sets (PRD mission-node-simple D-16); a plan
/// sets `planned`.
pub const STATUSES: &[&str] = &["working", "done", "dropped"];

// Parsed once per command line and never stored, so its size is not worth
// a box.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MissionCli {
    Help,
    Command(MissionCommand),
    /// A plan or report still to be read from a file, at run time.
    PlanFile {
        mission: Option<String>,
        path: String,
    },
    CloseFile {
        mission: Option<String>,
        end: MissionEnd,
        path: String,
    },
    /// `show`, drawn as text unless `json` asks for the value
    /// (with-hide/hide-private#552).
    Show {
        command: MissionCommand,
        json: bool,
    },
}

/// Each verb's flags, those that take a value and then the switches: the
/// only ones its parser reads, and the ones the CLI contract names for it,
/// which `cli_contract`'s tests hold to this table (`--option`, read first,
/// is the one given more than once).
pub const FLAGS: &[(&str, &[&str], &[&str])] = &[
    ("create", &["--title", "--scope", "--cap", "--github"], &[]),
    ("plan", &["--mission", "--file", "--inline"], &["--json"]),
    (
        "node",
        &[
            "--mission",
            "--status",
            "--agent-id",
            "--pr",
            "--base-pr",
            "--branch",
            "--attempts",
            "--line",
            "--change",
            "--review",
            "--commit",
            "--verdict",
            "--checks",
            "--reviewer",
            "--verifier",
            "--hold",
            "--for",
        ],
        &[
            "--no-hold",
            "--no-agent-id",
            "--no-pr",
            "--no-base-pr",
            "--no-branch",
            "--no-line",
            "--no-change",
            "--no-review",
            "--no-commit",
            "--no-verdict",
            "--no-checks",
        ],
    ),
    (
        "record",
        &["--mission", "--evidence", "--summary", "--commit"],
        &["--pass", "--fail", "--rerun"],
    ),
    (
        "skip",
        &["--mission", "--reason", "--decision", "--follow-up"],
        &[],
    ),
    ("defect", &["--mission", "--found-by", "--line"], &[]),
    (
        "gate",
        &["--mission", "--said", "--show"],
        &["--pass", "--fix"],
    ),
    (
        "decide",
        &[
            "--mission",
            "--line",
            "--why",
            "--option",
            "--recommend",
            "--node",
            "--show",
        ],
        &["--clear"],
    ),
    ("delay", &["--mission", "--line", "--for"], &["--clear"]),
    (
        "close",
        &["--mission", "--as", "--report", "--report-file"],
        &[],
    ),
    ("start", &["--mission"], &[]),
    ("reopen", &["--mission"], &[]),
    ("rename", &["--mission", "--node"], &["--clear"]),
    ("show", &["--mission"], &["--json"]),
    ("take", &["--handover"], &[]),
    ("list", &[], &[]),
    ("settings", &[], &[]),
];

/// A command line's positionals, its valued options and its switches set.
type Flags = (Vec<String>, BTreeMap<String, String>, Vec<String>);

/// `verb`'s command line read by its row of `FLAGS`.
fn flags<'a>(args: impl Iterator<Item = &'a String>, verb: &str) -> Result<Flags, String> {
    let (_, valued, switches) = FLAGS
        .iter()
        .find(|(name, ..)| *name == verb)
        .ok_or_else(|| USAGE.to_owned())?;
    read_flags(args, valued, switches)
}

fn read_flags<'a>(
    args: impl Iterator<Item = &'a String>,
    valued: &[&str],
    switches: &[&str],
) -> Result<Flags, String> {
    let mut positional = Vec::new();
    let mut values = BTreeMap::new();
    let mut set = Vec::new();
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        let arg = arg.as_str();
        if arg == "--json" && !valued.contains(&"--json") && !switches.contains(&"--json") {
            continue;
        }
        if valued.contains(&arg) {
            let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
            if value.starts_with("--")
                || value.is_empty()
                || value.chars().any(|c| c.is_control() && c != '\n')
            {
                return Err(format!("{arg} needs a value"));
            }
            if values.insert(arg.to_owned(), value.clone()).is_some() {
                return Err(format!("{arg} is given twice"));
            }
        } else if switches.contains(&arg) {
            if set.contains(&arg.to_owned()) {
                return Err(format!("{arg} is given twice"));
            }
            set.push(arg.to_owned());
        } else if arg.starts_with('-') {
            return Err(format!("unknown flag for hide mission: {arg}"));
        } else {
            positional.push(arg.to_owned());
        }
    }
    Ok((positional, values, set))
}

fn key(value: &str) -> Result<String, String> {
    if !value.starts_with('-') && hide_core::missions::valid_key(value) {
        Ok(value.to_owned())
    } else {
        Err(format!("{value} is not a mission or node key"))
    }
}

/// A span of whole minutes or hours (`30m`, `2h`), within the core's
/// `missions::DELAY_LIMIT_MINUTES`.
fn minutes(flag: &str, value: &str) -> Result<u32, String> {
    let limit = hide_core::missions::DELAY_LIMIT_MINUTES;
    let refused = || {
        format!(
            "{flag} takes minutes or hours, such as 30m or 2h, up to {}h",
            limit / 60
        )
    };
    let count = |digits: &str| digits.parse::<u32>().ok();
    let minutes = match (value.strip_suffix('m'), value.strip_suffix('h')) {
        (Some(digits), _) => count(digits),
        (_, Some(digits)) => count(digits).and_then(|hours| hours.checked_mul(60)),
        _ => None,
    };
    minutes
        .filter(|minutes| (1..=limit).contains(minutes))
        .ok_or_else(refused)
}

/// A pull request's number, written bare, with its host's label (`#12`,
/// `!12`) or as its address; the node's project is the one it is read in.
fn number(flag: &str, value: &str) -> Result<(u32, hide_core::ChangeRequestPlace), String> {
    // `<key>#12` names the mission's repository it is in (PRD
    // mission-multi-repo D-7), which the core holds to the node's.
    if let Some((repo, number)) = hide_core::mission_repos::written_repo_pr(value) {
        return Ok((
            number,
            hide_core::ChangeRequestPlace {
                repo: Some(repo.to_owned()),
                ..hide_core::ChangeRequestPlace::default()
            },
        ));
    }
    hide_core::written_change_request(value)
        .and_then(|written| Some((u32::try_from(written.number).ok()?, written.place())))
        .ok_or_else(|| format!("{flag} takes a pull request number"))
}

fn one<'a>(
    values: &'a BTreeMap<String, String>,
    set: &[String],
    value: &str,
    clear: &str,
) -> Result<Option<Option<&'a str>>, String> {
    match (values.get(value), set.iter().any(|flag| flag == clear)) {
        (Some(_), true) => Err(format!("{value} and {clear} cannot be combined")),
        (Some(text), false) => Ok(Some(Some(text.as_str()))),
        (None, true) => Ok(Some(None)),
        (None, false) => Ok(None),
    }
}

/// `<passed>/<total>`, as a verify node's checks are recorded (B33).
fn checks(value: &str) -> Result<Checks, String> {
    value
        .split_once('/')
        .and_then(|(passed, total)| {
            Some(Checks {
                passed: passed.trim().parse().ok()?,
                total: total.trim().parse().ok()?,
            })
        })
        .ok_or_else(|| "--checks takes <passed>/<total>, such as 6/6".to_owned())
}

fn commit(flag: &str, value: &str) -> Result<String, String> {
    // `<key>@<commit>` names the repository it is in (PRD
    // mission-multi-repo D-16), which the core holds to the node's.
    if hide_core::mission_repos::written_commit(value).is_some() {
        Ok(value.to_owned())
    } else {
        Err(format!(
            "{flag} takes a commit: 7 to 64 hexadecimal digits, or <repo>@<commit>"
        ))
    }
}

/// What each repeated flag gave, in order, and the words left for `flags`.
type Repeated<'a> = (BTreeMap<String, Vec<String>>, Vec<&'a String>);

/// Takes out of `args` the flags of `names`, each given once per value and
/// kept in order: what each gave, and the other words, which `flags` reads.
fn repeated<'a>(
    mut args: impl Iterator<Item = &'a String>,
    names: &[&str],
) -> Result<Repeated<'a>, String> {
    let mut given: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        if !names.contains(&arg.as_str()) {
            rest.push(arg);
            continue;
        }
        let value = args.next().ok_or_else(|| format!("{arg} needs a value"))?;
        if value.starts_with("--") || value.trim().is_empty() {
            return Err(format!("{arg} needs a value"));
        }
        given.entry(arg.clone()).or_default().push(value.clone());
    }
    Ok((given, rest))
}

fn mission_of(values: &BTreeMap<String, String>) -> Result<Option<String>, String> {
    values.get("--mission").map(|id| key(id)).transpose()
}

/// Parses the words after `hide mission`.
pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<MissionCli, String> {
    let verb = args.next().ok_or(USAGE)?.as_str();
    let command = match verb {
        "help" | "--help" => {
            if args.next().is_some() {
                return Err(USAGE.to_owned());
            }
            return Ok(MissionCli::Help);
        }
        "create" => {
            let (positional, values, _) = flags(args, "create")?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let title = values.get("--title").ok_or("--title is required")?.clone();
            let scope = values
                .get("--scope")
                .map(|scope| match scope.as_str() {
                    "pr" => Ok(MissionScope::Pr),
                    "merge" => Ok(MissionScope::Merge),
                    _ => Err("--scope is pr or merge".to_owned()),
                })
                .transpose()?;
            let cap = values
                .get("--cap")
                .map(|cap| {
                    cap.parse::<u8>()
                        .map_err(|_| "--cap takes a number from 1 to 16".to_owned())
                })
                .transpose()?;
            MissionCommand::Create {
                title,
                scope,
                cap,
                github: values.get("--github").cloned(),
            }
        }
        "plan" => {
            let (positional, values, _) = flags(args, "plan")?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let mission = mission_of(&values)?;
            match (values.get("--file"), values.get("--inline")) {
                (Some(path), None) => {
                    return Ok(MissionCli::PlanFile {
                        mission,
                        path: path.clone(),
                    });
                }
                (None, Some(text)) => MissionCommand::Plan {
                    mission,
                    plan: plan_input(text)?,
                },
                _ => return Err("give the plan with --file or --inline".to_owned()),
            }
        }
        "node" => {
            let (positional, values, set) = flags(args, "node")?;
            let [node] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            let status = values
                .get("--status")
                .map(|status| {
                    STATUSES
                        .contains(&status.as_str())
                        .then(|| serde_json::from_value::<NodeStatus>(json!(status)).ok())
                        .flatten()
                        .ok_or_else(|| format!("--status is one of {}", STATUSES.join(", ")))
                })
                .transpose()?;
            let text = |value: &str, clear: &str| -> Result<Option<Option<String>>, String> {
                Ok(one(&values, &set, value, clear)?.map(|value| value.map(str::to_owned)))
            };
            // The number, and where its label or address said it is, which
            // the core holds to the mission's project.
            type Written = (Option<Option<u32>>, Option<hide_core::ChangeRequestPlace>);
            let pr = |flag: &str, clear: &str| -> Result<Written, String> {
                let written = one(&values, &set, flag, clear)?
                    .map(|value| value.map(|value| number(flag, value)).transpose())
                    .transpose()?;
                let place = written
                    .as_ref()
                    .and_then(|written| written.as_ref())
                    .map(|(_, place)| place.clone())
                    .filter(|place| !place.is_bare());
                Ok((
                    written.map(|written| written.map(|(number, _)| number)),
                    place,
                ))
            };
            let (pr_number, pr_place) = pr("--pr", "--no-pr")?;
            let (base_pr, base_pr_place) = pr("--base-pr", "--no-base-pr")?;
            let agent_id = text("--agent-id", "--no-agent-id")?;
            if agent_id
                .as_ref()
                .and_then(|id| id.as_deref())
                .is_some_and(|id| id.starts_with('-'))
            {
                return Err("--agent-id takes a registration id".to_owned());
            }
            let patch = NodePatch {
                status,
                agent_id,
                pr: pr_number,
                base_pr,
                pr_place,
                base_pr_place,
                branch: text("--branch", "--no-branch")?,
                attempts: values
                    .get("--attempts")
                    .map(|value| {
                        value
                            .parse::<u8>()
                            .map_err(|_| "--attempts takes a number".to_owned())
                    })
                    .transpose()?,
                line: text("--line", "--no-line")?,
                change: text("--change", "--no-change")?,
                review: text("--review", "--no-review")?,
                worker: None,
                commit: one(&values, &set, "--commit", "--no-commit")?
                    .map(|value| value.map(|value| commit("--commit", value)).transpose())
                    .transpose()?,
                verdict: one(&values, &set, "--verdict", "--no-verdict")?
                    .map(|value| {
                        value
                            .map(|value| match value {
                                "pass" => Ok(Verdict::Pass),
                                "fail" => Ok(Verdict::Fail),
                                _ => Err("--verdict is pass or fail".to_owned()),
                            })
                            .transpose()
                    })
                    .transpose()?,
                checks: one(&values, &set, "--checks", "--no-checks")?
                    .map(|value| value.map(checks).transpose())
                    .transpose()?,
                hold: match (
                    one(&values, &set, "--hold", "--no-hold")?,
                    values.get("--for"),
                ) {
                    (Some(Some(why)), Some(span)) => Some(Some(HoldInput {
                        why: why.to_owned(),
                        for_minutes: minutes("--for", span)?,
                    })),
                    (Some(Some(_)), None) => {
                        return Err("--hold needs --for <30m|2h>: a hold always ends".to_owned());
                    }
                    (_, Some(_)) => return Err("--for goes with --hold".to_owned()),
                    (Some(None), None) => Some(None),
                    (None, None) => None,
                },
                reviewer: values.get("--reviewer").map(|id| key(id)).transpose()?,
                verifier: values.get("--verifier").map(|id| key(id)).transpose()?,
            };
            MissionCommand::Node {
                mission: mission_of(&values)?,
                node: key(node)?,
                patch: Box::new(patch),
            }
        }
        "record" => {
            let (positional, values, set) = flags(args, "record")?;
            let [node, line] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            let pass = match (
                set.iter().any(|flag| flag == "--pass"),
                set.iter().any(|flag| flag == "--fail"),
            ) {
                (true, false) => true,
                (false, true) => false,
                _ => return Err("give --pass or --fail".to_owned()),
            };
            MissionCommand::Record {
                mission: mission_of(&values)?,
                node: key(node)?,
                line: key(line)?,
                pass,
                evidence: values
                    .get("--evidence")
                    .filter(|evidence| !evidence.trim().is_empty())
                    .cloned()
                    .ok_or_else(|| "give --evidence with what the result rests on".to_owned())?,
                summary: values.get("--summary").cloned(),
                commit: values
                    .get("--commit")
                    .map(|value| commit("--commit", value))
                    .transpose()?,
                rerun: set.iter().any(|flag| flag == "--rerun"),
            }
        }
        "skip" => {
            let (positional, values, _) = flags(args, "skip")?;
            let [node, line] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            MissionCommand::Skip {
                mission: mission_of(&values)?,
                node: key(node)?,
                line: key(line)?,
                reason: values
                    .get("--reason")
                    .ok_or("--reason is required")?
                    .clone(),
                decision: values
                    .get("--decision")
                    .map(|value| {
                        value
                            .parse::<u64>()
                            .ok()
                            .filter(|value| *value > 0)
                            .ok_or_else(|| "--decision takes the question's key".to_owned())
                    })
                    .transpose()?,
                follow_up: values
                    .get("--follow-up")
                    .map(|value| key(value))
                    .transpose()?,
            }
        }
        "defect" => {
            let (positional, values, _) = flags(args, "defect")?;
            let [node] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            MissionCommand::Defect {
                mission: mission_of(&values)?,
                node: key(node)?,
                found_by: key(values.get("--found-by").ok_or("--found-by is required")?)?,
                line: values.get("--line").ok_or("--line is required")?.clone(),
            }
        }
        "gate" => {
            let (mut given, rest) = repeated(args, &["--show"])?;
            let show = given.remove("--show").unwrap_or_default();
            if show.len() > hide_core::missions::VIEW_LINK_LIMIT {
                return Err(format!(
                    "--show names at most {} Views",
                    hide_core::missions::VIEW_LINK_LIMIT
                ));
            }
            let (positional, values, set) = flags(rest.into_iter(), "gate")?;
            let [node] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            if !show.is_empty() {
                if !set.is_empty() || values.contains_key("--said") {
                    return Err(
                        "--show shows the gate's screens; relay the operator's answer apart with --pass or --fix and --said"
                            .to_owned(),
                    );
                }
                return Ok(MissionCli::Command(MissionCommand::GateShow {
                    mission: mission_of(&values)?,
                    node: key(node)?,
                    show,
                }));
            }
            let pass = match (
                set.iter().any(|flag| flag == "--pass"),
                set.iter().any(|flag| flag == "--fix"),
            ) {
                (true, false) => true,
                (false, true) => false,
                _ => return Err("give --pass or --fix".to_owned()),
            };
            MissionCommand::Gate {
                mission: mission_of(&values)?,
                node: key(node)?,
                pass,
                // Blank words are the core's own refusal, with its way on.
                said: values
                    .get("--said")
                    .ok_or("--said is required: quote the operator's own words")?
                    .clone(),
            }
        }
        "decide" => {
            let (mut given, rest) = repeated(args, &["--option", "--show", "--node"])?;
            let options = given.remove("--option").unwrap_or_default();
            let show = given.remove("--show").unwrap_or_default();
            let mut nodes = given
                .remove("--node")
                .unwrap_or_default()
                .iter()
                .map(|value| key(value))
                .collect::<Result<Vec<_>, _>>()?;
            let (positional, values, set) = flags(rest.into_iter(), "decide")?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let line = one(&values, &set, "--line", "--clear")?
                .ok_or("give --line <text> or --clear")?
                .map(str::to_owned);
            if line.is_none() && !show.is_empty() {
                return Err("--show goes with --line".to_owned());
            }
            let recommend = values
                .get("--recommend")
                .map(|value| {
                    value
                        .parse::<u8>()
                        .ok()
                        .filter(|value| *value > 0)
                        .ok_or_else(|| "--recommend takes an option's number, from 1".to_owned())
                })
                .transpose()?;
            MissionCommand::Decide {
                mission: mission_of(&values)?,
                line,
                why: values.get("--why").cloned(),
                options,
                recommend,
                // The first names the node the decision stopped; the rest
                // the other nodes it is about.
                node: (!nodes.is_empty()).then(|| nodes.remove(0)),
                nodes,
                show,
            }
        }
        "delay" => {
            let (positional, values, set) = flags(args, "delay")?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let line = one(&values, &set, "--line", "--clear")?
                .ok_or("give --line <text> --for <30m|2h> or --clear")?
                .map(str::to_owned);
            let for_minutes = match (&line, values.get("--for")) {
                (Some(_), Some(value)) => Some(minutes("--for", value)?),
                (Some(_), None) => {
                    return Err("--line needs --for <30m|2h>: a delay always ends".to_owned());
                }
                (None, Some(_)) => return Err("--for goes with --line, not --clear".to_owned()),
                (None, None) => None,
            };
            MissionCommand::Delay {
                mission: mission_of(&values)?,
                line,
                for_minutes,
            }
        }
        "close" => {
            let (positional, values, _) = flags(args, "close")?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let end = match values.get("--as").map(String::as_str) {
                Some("done") => MissionEnd::Done,
                Some("merge_wait") => MissionEnd::MergeWait,
                Some("cancelled") => MissionEnd::Cancelled,
                _ => return Err("--as is done, merge_wait or cancelled".to_owned()),
            };
            let mission = mission_of(&values)?;
            match (values.get("--report"), values.get("--report-file")) {
                (Some(_), Some(_)) => {
                    return Err("--report and --report-file cannot be combined".to_owned());
                }
                (None, Some(path)) => {
                    return Ok(MissionCli::CloseFile {
                        mission,
                        end,
                        path: path.clone(),
                    });
                }
                (report, None) => MissionCommand::Close {
                    mission,
                    end,
                    report: report.cloned(),
                },
            }
        }
        verb @ ("start" | "reopen") => {
            let (positional, values, _) = flags(args, verb)?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let mission = mission_of(&values)?;
            match verb {
                "start" => MissionCommand::Start { mission },
                _ => MissionCommand::Reopen { mission },
            }
        }
        "rename" => {
            let (positional, values, set) = flags(args, "rename")?;
            let clear = set.iter().any(|flag| flag == "--clear");
            let title = match (positional.as_slice(), clear) {
                ([title], false) => Some(title.clone()),
                ([], true) => None,
                ([_], true) => return Err("a title and --clear cannot be combined".to_owned()),
                ([], false) => return Err("give the new title or --clear".to_owned()),
                _ => return Err("quote the title as one argument".to_owned()),
            };
            MissionCommand::Rename {
                mission: mission_of(&values)?,
                node: values.get("--node").map(|node| key(node)).transpose()?,
                title,
            }
        }
        "show" => {
            let (positional, values, set) = flags(args, "show")?;
            let node = match positional.as_slice() {
                [] => None,
                [node] => Some(key(node)?),
                _ => return Err(USAGE.to_owned()),
            };
            let command = MissionCommand::Show {
                mission: mission_of(&values)?,
                node,
            };
            if !command.valid() {
                return Err("a value is too long or holds control characters".to_owned());
            }
            return Ok(MissionCli::Show {
                command,
                json: set.iter().any(|flag| flag == "--json"),
            });
        }
        "take" => {
            let (positional, mut values, _) = flags(args, "take")?;
            let [mission] = positional.as_slice() else {
                return Err(USAGE.to_owned());
            };
            MissionCommand::Take {
                mission: key(mission)?,
                handover: values.remove("--handover"),
            }
        }
        verb @ ("list" | "settings") => {
            let (positional, _, _) = flags(args, verb)?;
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            if verb == "list" {
                MissionCommand::List
            } else {
                MissionCommand::Settings
            }
        }
        _ => return Err(USAGE.to_owned()),
    };
    if !command.valid() {
        return Err("a value is too long or holds control characters".to_owned());
    }
    Ok(MissionCli::Command(command))
}

fn plan_input(text: &str) -> Result<PlanInput, String> {
    serde_json::from_str(text)
        .map_err(|error| format!("the plan is not valid mission plan JSON: {error}"))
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

/// Runs a parsed `hide mission` command and prints its answer as one JSON
/// line, the core's `{"ok":true,"result":…}` or its refusal, which the
/// command line's edge prints in the one shape (`cli_answer`).
/// `show` prints its answer as text unless `--json` asks for that line.
pub fn run(env: &Env, command: MissionCli) -> Result<(), String> {
    let command = match command {
        MissionCli::Help => {
            print!("{HELP}");
            return Ok(());
        }
        MissionCli::Show { command, json } => {
            let answer = request(env, &command);
            if !json
                && let Ok(answer) = &answer
                && answer["ok"] == true
            {
                // A value this build cannot draw is printed as the JSON line
                // it came in, with the reason on stderr, never drawn short.
                match crate::mission_show::draw(&answer["result"], crate::cli::unix_ms()) {
                    Ok(text) => {
                        print!("{text}");
                        return Ok(());
                    }
                    Err(reason) => eprintln!("hide mission show: cannot draw as text: {reason}"),
                }
            }
            return print_answer(answer);
        }
        MissionCli::Command(command) => shown_as_views(env, command)?,
        MissionCli::PlanFile { mission, path } => {
            let plan = match read_file(&path).and_then(|text| plan_input(&text)) {
                Ok(plan) => plan,
                Err(message) => return refuse("mission_plan_invalid", &message),
            };
            MissionCommand::Plan { mission, plan }
        }
        MissionCli::CloseFile { mission, end, path } => match read_file(&path) {
            Ok(report) => MissionCommand::Close {
                mission,
                end,
                report: Some(report),
            },
            Err(message) => return refuse("mission_text_invalid", &message),
        },
    };
    if !command.valid() {
        return refuse("mission_text_invalid", next_action("mission_text_invalid"));
    }
    print_answer(request(env, &command))
}

/// `decide --show`'s and `gate --show`'s paths opened as Views and named
/// by their ids: a value that names an existing path is opened, any other is
/// a View id already.
fn shown_as_views(env: &Env, command: MissionCommand) -> Result<MissionCommand, String> {
    let opened = |show: Vec<String>| -> Result<Vec<String>, String> {
        let mut views = Vec::with_capacity(show.len());
        for target in show {
            if std::path::Path::new(&target).exists() {
                views.push(crate::cli::open_view_for_decision(env, &target)?);
            } else {
                views.push(target);
            }
        }
        Ok(views)
    };
    Ok(match command {
        MissionCommand::Decide {
            mission,
            line,
            why,
            options,
            recommend,
            node,
            nodes,
            show,
        } => MissionCommand::Decide {
            mission,
            line,
            why,
            options,
            recommend,
            node,
            nodes,
            show: opened(show)?,
        },
        MissionCommand::GateShow {
            mission,
            node,
            show,
        } => MissionCommand::GateShow {
            mission,
            node,
            show: opened(show)?,
        },
        command => command,
    })
}

fn request(env: &Env, command: &MissionCommand) -> Result<Value, String> {
    let mut credential = crate::workspace_cli::Credential::acquire(env)?;
    crate::workspace_cli::request_mission(&mut credential, command)
}

/// `hide agent catalog [--device <id>]`, printed in the agent topic's
/// envelope.
pub fn run_catalog(env: &Env, machine: Option<String>) -> Result<(), String> {
    let answer = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        crate::workspace_cli::request_agent_catalog(&mut credential, machine.as_deref())
    })();
    match answer {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&json!({"ok":true,"value":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let code = answer["reason"]
                .as_str()
                .unwrap_or("catalog_unavailable")
                .to_owned();
            let message = answer["next_action"].as_str().unwrap_or(&code);
            crate::cli_answer::print(&json!({"ok":false,"error":{"code":code,"message":message}}));
            Err(code)
        }
        Err(code) => {
            crate::cli_answer::print(
                &json!({"ok":false,"error":{"code":code,"message":crate::cli::request_next_action(&code)}}),
            );
            Err(code)
        }
    }
}

fn print_answer(answer: Result<Value, String>) -> Result<(), String> {
    match answer {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&json!({"ok":true,"result":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let reason = answer["reason"]
                .as_str()
                .unwrap_or("mission_unavailable")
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
                "The command may have been applied; run hide mission show before running it again"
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

    /// with-hide/hide-private#552: `show` takes one node and prints its
    /// value only with `--json`.
    #[test]
    fn show_takes_one_node_and_asks_for_json_only_with_its_switch() {
        let show = |line: &[&str]| parse(words(line).iter());
        assert_eq!(
            show(&["show"]),
            Ok(MissionCli::Show {
                command: MissionCommand::Show {
                    mission: None,
                    node: None
                },
                json: false
            })
        );
        assert_eq!(
            show(&["show", "fix", "--mission", "mission-2", "--json"]),
            Ok(MissionCli::Show {
                command: MissionCommand::Show {
                    mission: Some("mission-2".into()),
                    node: Some("fix".into())
                },
                json: true
            })
        );
        assert_eq!(
            show(&["show", "mission-129", "--json"]),
            Ok(MissionCli::Show {
                command: MissionCommand::Show {
                    mission: None,
                    node: Some("mission-129".into())
                },
                json: true,
            })
        );
        assert!(show(&["show", "fix", "docs"]).is_err());
        assert!(show(&["show", "--json", "--json"]).is_err());
        // Another verb still lets a stray --json pass, as before.
        assert!(show(&["start", "--json"]).is_ok());
    }

    #[test]
    fn a_node_change_keeps_what_it_does_not_name_and_clears_what_it_negates() {
        let args = words(&[
            "node",
            "a",
            "--status",
            "working",
            "--pr",
            "12",
            "--no-line",
        ]);
        let MissionCli::Command(MissionCommand::Node { node, patch, .. }) =
            parse(args.iter()).unwrap()
        else {
            panic!("a node command");
        };
        assert_eq!(node, "a");
        assert_eq!(patch.status, Some(NodeStatus::Working));
        assert_eq!(patch.pr, Some(Some(12)));
        assert_eq!(patch.line, Some(None));
        assert_eq!(patch.branch, None);
        let both = words(&["node", "a", "--line", "x", "--no-line"]);
        assert!(parse(both.iter()).is_err());
        let zero = words(&["node", "a", "--pr", "0"]);
        assert!(parse(zero.iter()).is_err());
        // The label or address goes to the core beside the number, which
        // holds it to the mission's project; a bare number carries none.
        let place = |host: &str, repository: Option<&str>| hide_core::ChangeRequestPlace {
            host: Some(host.to_owned()),
            repository: repository.map(str::to_owned),
            repo: None,
        };
        for (written, expected) in [
            ("12", None),
            ("!12", Some(place("gitlab", None))),
            ("#12", Some(place("github", None))),
            (
                "https://gitlab.com/acme/sub/app/-/merge_requests/12",
                Some(place("gitlab", Some("gitlab.com/acme/sub/app"))),
            ),
            // The server is kept, so the core tells it from github.com's.
            (
                "https://ghe.example/acme/app/pull/12",
                Some(place("github", Some("ghe.example/acme/app"))),
            ),
            (
                "https://github.com/acme/app/pull/12",
                Some(place("github", Some("github.com/acme/app"))),
            ),
        ] {
            let merge_request = words(&["node", "a", "--pr", written, "--base-pr", "!3"]);
            let Ok(MissionCli::Command(MissionCommand::Node { patch, .. })) =
                parse(merge_request.iter())
            else {
                panic!("{written}");
            };
            assert_eq!(
                (patch.pr, patch.base_pr),
                (Some(Some(12)), Some(Some(3))),
                "{written}"
            );
            assert_eq!(patch.pr_place, expected, "{written}");
            assert_eq!(patch.base_pr_place, Some(place("gitlab", None)));
        }
        assert!(parse(words(&["node", "a", "--pr", "!x"]).iter()).is_err());
        // The Conductor sets working, done or dropped; Hide keeps the rest.
        for status in ["planned", "review", "held", "failed", "waiting"] {
            let refused = words(&["node", "a", "--status", status]);
            assert_eq!(
                parse(refused.iter()).err().as_deref(),
                Some("--status is one of working, done, dropped"),
                "{status}"
            );
        }
    }

    #[test]
    fn a_plan_is_given_once_and_read_as_a_mission_plan() {
        let neither = words(&["plan"]);
        assert!(parse(neither.iter()).is_err());
        let bad = words(&["plan", "--inline", "{\"nodes\": 3}"]);
        assert!(parse(bad.iter()).is_err());
        let good = words(&[
            "plan",
            "--inline",
            "{\"nodes\": [{\"key\":\"a\",\"title\":\"A\",\"kind\":\"research\"}]}",
        ]);
        assert!(matches!(
            parse(good.iter()),
            Ok(MissionCli::Command(MissionCommand::Plan { .. }))
        ));
        let file = words(&["plan", "--mission", "mission-2", "--file", "plan.json"]);
        assert_eq!(
            parse(file.iter()).unwrap(),
            MissionCli::PlanFile {
                mission: Some("mission-2".into()),
                path: "plan.json".into()
            }
        );
    }

    /// The plan the mission guide shows is one the core reads, its
    /// verification strength included, so the guide cannot teach a field
    /// the plan refuses.
    #[test]
    fn the_guides_example_plan_is_read_as_a_mission_plan() {
        let example = HELP
            .split("```json\n")
            .nth(1)
            .and_then(|rest| rest.split("```").next())
            .expect("the guide shows a plan");
        let plan = plan_input(example).unwrap();
        assert_eq!(plan.strength, Some(hide_core::missions::Strength::Thorough));
        assert!(plan.strength_why.is_some());
        // The nodes show the steps the guide asks for, within the limits the core holds them to.
        let steps: Vec<_> = plan
            .nodes
            .iter()
            .filter_map(|node| node.steps.as_ref())
            .collect();
        assert!(steps.len() >= 2, "the guide shows steps on its nodes");
        for step in steps.into_iter().flatten() {
            assert!(step.chars().count() <= hide_core::missions::STEP_CHARS);
        }
    }

    #[test]
    fn decide_needs_a_line_or_clear_and_close_needs_its_end() {
        assert!(parse(words(&["decide"]).iter()).is_err());
        assert!(matches!(
            parse(words(&["decide", "--clear"]).iter()),
            Ok(MissionCli::Command(MissionCommand::Decide {
                line: None,
                ..
            }))
        ));
        // A decision's choices keep their order; the recommendation names one by number.
        assert_eq!(
            parse(
                words(&[
                    "decide",
                    "--line",
                    "Which base?",
                    "--why",
                    "Two PRs touch it",
                    "--option",
                    "main",
                    "--option",
                    "#1503",
                    "--recommend",
                    "2",
                    "--node",
                    "ui",
                    "--node",
                    "api",
                    "--node",
                    "docs",
                ])
                .iter()
            )
            .unwrap(),
            MissionCli::Command(MissionCommand::Decide {
                mission: None,
                line: Some("Which base?".into()),
                why: Some("Two PRs touch it".into()),
                options: vec!["main".into(), "#1503".into()],
                recommend: Some(2),
                // The first `--node` is the node it stopped; the rest are the
                // other nodes it is about, in order.
                node: Some("ui".into()),
                nodes: vec!["api".into(), "docs".into()],
                show: Vec::new(),
            })
        );
        // A gate's screens are shown once per View, in order, and never with
        // the operator's answer.
        assert_eq!(
            parse(words(&["gate", "fix", "--show", "a.png", "--show", "v12"]).iter()).unwrap(),
            MissionCli::Command(MissionCommand::GateShow {
                mission: None,
                node: "fix".into(),
                show: vec!["a.png".into(), "v12".into()],
            })
        );
        assert!(
            parse(words(&["gate", "fix", "--show", "a.png", "--pass", "--said", "OK"]).iter())
                .is_err()
        );
        assert!(parse(words(&["gate", "fix", "--show"]).iter()).is_err());
        assert!(parse(words(&["decide", "--line", "Q", "--recommend", "0"]).iter()).is_err());
        assert!(parse(words(&["decide", "--line", "Q", "--option"]).iter()).is_err());
        assert!(parse(words(&["close"]).iter()).is_err());
        assert!(matches!(
            parse(words(&["close", "--as", "cancelled"]).iter()),
            Ok(MissionCli::Command(MissionCommand::Close {
                end: MissionEnd::Cancelled,
                ..
            }))
        ));
    }

    /// with-hide/hide#3465: a person's title for the mission, or with
    /// `--node` one of its nodes, as one argument, or `--clear`.
    #[test]
    fn rename_takes_one_title_or_clear_and_names_a_node_by_its_key() {
        assert_eq!(
            parse(words(&["rename", "Billing fixes", "--node", "api"]).iter()),
            Ok(MissionCli::Command(MissionCommand::Rename {
                mission: None,
                node: Some("api".into()),
                title: Some("Billing fixes".into()),
            }))
        );
        assert_eq!(
            parse(words(&["rename", "--clear", "--mission", "mission-3"]).iter()),
            Ok(MissionCli::Command(MissionCommand::Rename {
                mission: Some("mission-3".into()),
                node: None,
                title: None,
            }))
        );
        assert!(parse(words(&["rename"]).iter()).is_err());
        assert!(parse(words(&["rename", "A", "--clear"]).iter()).is_err());
        assert!(parse(words(&["rename", "Two", "words"]).iter()).is_err());
        assert!(parse(words(&["rename", "A", "--node", "--clear"]).iter()).is_err());
    }

    #[test]
    fn record_takes_one_result_and_skip_needs_its_reason() {
        let Ok(MissionCli::Command(MissionCommand::Record {
            node,
            line,
            pass,
            summary,
            commit,
            rerun,
            ..
        })) = parse(
            words(&[
                "record",
                "core",
                "check",
                "--pass",
                "--evidence",
                "cargo test: 12 passed",
                "--summary",
                "테스트 12개 통과",
                "--commit",
                "abc1234",
                "--rerun",
            ])
            .iter(),
        )
        else {
            panic!("record did not parse");
        };
        assert_eq!(
            (node.as_str(), line.as_str(), pass, commit.as_deref(), rerun),
            ("core", "check", true, Some("abc1234"), true)
        );
        assert_eq!(summary.as_deref(), Some("테스트 12개 통과"));
        assert!(parse(words(&["record", "core", "c1"]).iter()).is_err());
        // A worker's line and a checker's alike carry the line they rest on.
        for line in ["c1", "review"] {
            let refused = |evidence: &[&str]| {
                let mut argv = vec!["record", "core", line, "--fail"];
                argv.extend_from_slice(evidence);
                parse(words(&argv).iter()).unwrap_err()
            };
            assert!(refused(&[]).contains("--evidence"));
            assert!(refused(&["--evidence", "   "]).contains("--evidence"));
            assert!(refused(&["--evidence"]).contains("--evidence"));
        }
        assert!(
            parse(
                words(&[
                    "record",
                    "core",
                    "c1",
                    "--pass",
                    "--fail",
                    "--evidence",
                    "e"
                ])
                .iter()
            )
            .is_err()
        );
        assert!(
            parse(
                words(&[
                    "record",
                    "core",
                    "c1",
                    "--pass",
                    "--evidence",
                    "e",
                    "--commit",
                    "xyz"
                ])
                .iter()
            )
            .unwrap_err()
            .contains("--commit takes a commit")
        );
        assert!(parse(words(&["skip", "core", "c1"]).iter()).is_err());
        assert!(matches!(
            parse(
                words(&[
                    "skip",
                    "core",
                    "ci",
                    "--reason",
                    "flaky on main",
                    "--decision",
                    "3"
                ])
                .iter()
            ),
            Ok(MissionCli::Command(MissionCommand::Skip {
                decision: Some(3),
                follow_up: None,
                ..
            }))
        ));
        assert!(matches!(
            parse(
                words(&[
                    "skip",
                    "core",
                    "review",
                    "--reason",
                    "minor findings left",
                    "--follow-up",
                    "core-rest"
                ])
                .iter()
            ),
            Ok(MissionCli::Command(MissionCommand::Skip {
                follow_up: Some(ref node),
                ..
            })) if node == "core-rest"
        ));
        assert!(matches!(
            parse(
                words(&[
                    "defect",
                    "core",
                    "--found-by",
                    "screen",
                    "--line",
                    "drops v1 nodes"
                ])
                .iter()
            ),
            Ok(MissionCli::Command(MissionCommand::Defect { .. }))
        ));
        let Ok(MissionCli::Command(MissionCommand::Node { patch, .. })) =
            parse(words(&["node", "core", "--reviewer", "agent-7"]).iter())
        else {
            panic!("node did not parse");
        };
        assert_eq!(patch.reviewer.as_deref(), Some("agent-7"));
    }

    #[test]
    fn node_records_a_commit_a_verdict_and_checks() {
        let Ok(MissionCli::Command(MissionCommand::Node { patch, .. })) = parse(
            words(&[
                "node",
                "check",
                "--verdict",
                "fail",
                "--checks",
                "4/6",
                "--no-commit",
            ])
            .iter(),
        ) else {
            panic!("node did not parse");
        };
        assert_eq!(patch.verdict, Some(Some(Verdict::Fail)));
        assert_eq!(
            patch.checks,
            Some(Some(Checks {
                passed: 4,
                total: 6
            }))
        );
        assert_eq!(patch.commit, Some(None));
        assert!(parse(words(&["node", "check", "--checks", "six"]).iter()).is_err());
        assert!(parse(words(&["node", "check", "--verdict", "maybe"]).iter()).is_err());
    }

    /// A delay always ends: `--line` takes `--for`, in minutes or hours up
    /// to a day, and a clear takes none.
    #[test]
    fn a_delay_names_how_long_it_holds() {
        let delay = |line: &[&str]| parse(words(line).iter());
        let Ok(MissionCli::Command(MissionCommand::Delay { for_minutes, .. })) =
            delay(&["delay", "--line", "disk", "--for", "2h"])
        else {
            panic!("a delay command");
        };
        assert_eq!(for_minutes, Some(120));
        let Ok(MissionCli::Command(MissionCommand::Delay { for_minutes, .. })) =
            delay(&["delay", "--line", "disk", "--for", "30m"])
        else {
            panic!("a delay command");
        };
        assert_eq!(for_minutes, Some(30));
        for refused in [
            &["delay", "--line", "disk"][..],
            &["delay", "--line", "disk", "--for", "25h"],
            &["delay", "--line", "disk", "--for", "0m"],
            &["delay", "--line", "disk", "--for", "2시"],
            &["delay", "--clear", "--for", "1h"],
        ] {
            assert!(delay(refused).is_err(), "{refused:?}");
        }
        let Ok(MissionCli::Command(MissionCommand::Delay {
            line, for_minutes, ..
        })) = delay(&["delay", "--clear"])
        else {
            panic!("a delay command");
        };
        assert_eq!((line, for_minutes), (None, None));
    }

    /// A node is held with why and for how long, and lifted with
    /// `--no-hold`; a hold with no end is refused.
    #[test]
    fn a_node_is_held_for_a_while() {
        let node = |line: &[&str]| parse(words(line).iter());
        let Ok(MissionCli::Command(MissionCommand::Node { patch, .. })) =
            node(&["node", "a", "--hold", "tonight", "--for", "9h"])
        else {
            panic!("a node command");
        };
        assert_eq!(
            patch.hold,
            Some(Some(HoldInput {
                why: "tonight".into(),
                for_minutes: 540,
            }))
        );
        let Ok(MissionCli::Command(MissionCommand::Node { patch, .. })) =
            node(&["node", "a", "--no-hold"])
        else {
            panic!("a node command");
        };
        assert_eq!(patch.hold, Some(None));
        assert!(node(&["node", "a", "--hold", "tonight"]).is_err());
        assert!(node(&["node", "a", "--for", "1h"]).is_err());
        assert!(node(&["node", "a", "--no-hold", "--for", "1h"]).is_err());
    }
}
