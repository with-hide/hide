//! `hide automation …` (PRD automations B9, B10): an agent makes, reads and
//! changes the operator's automations when asked in words ("매일 아침 9시에
//! 이슈 정리해줘"), through the pane capability every agent command uses.
//!
//! The core owns the automations and answers each call
//! (`hide_core::automations::Call`); this file reads the words into a call,
//! and on the daemon's side (`answer`) words the core's answer for an agent:
//! what the schedule reads as, the next time as the core's machine's wall
//! clock, and, for a refusal or an automation stopped for a person, what to
//! tell the operator to do. The window's form opens the same calls by its own
//! events; nothing here is the form's.

use hide_core::automations::{Asked, Call, Clock, Day, FromNow, PauseReason, Schedule, Weekday};
use serde_json::{Value, json};

use crate::env::Env;

/// The guide `hide automation help` prints.
pub const HELP: &str = include_str!("../assets/automation/help.md");

pub const USAGE: &str = "hide automation help\nhide automation add --name <name> --brief <text> --schedule <when> --kind <kind> [--profile <name>] [--model <model>] [--effort <effort>] [--repo <path> [--worktree]] [--run-now]\nhide automation add --name <name> --brief <text> (--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]) --bot <id|name> [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path>] [--notify found|collect|call] [--until <YYYY-MM-DD> | --until-done <condition>] [--method <line> [--method-step <step>]... [--method-miss <rule>]] [--run-now]\nhide automation draft --name <name> --brief <text> --bot <id|name> [--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]] [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path>] [--notify found|collect|call] [--until <YYYY-MM-DD> | --until-done <condition>] [--method <line> [--method-step <step>]... [--method-miss <rule>]]\nhide automation list\nhide automation show <id|name>\nhide automation run <id|name>\nhide automation pause <id|name>\nhide automation resume <id|name>\nhide automation edit <id|name> [--name <name>] [--brief <text>] [--schedule <when>] [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path> | --no-repo] [--worktree | --no-worktree]\nhide automation edit <id|name> [--name <name>] [--brief <text>] [--schedule <when> | --wait-pr <number> [--ci] [--repeat] | --wait-branch <name> | --wait-mission <id> [--node <key>] | --wait-run <command> [--every <span>] [--timeout <span>] [--repeat]] (--bot <id|name> [--kind <kind> [--profile <name>] [--model <model>] [--effort <effort>]] [--repo <path>] | --no-bot --kind <kind> ...)\nhide automation edit <id|name> [--notify found|collect|call] [--until <YYYY-MM-DD> | --until-done <condition> | --no-until] [--method <line> [--method-step <step>]... [--method-miss <rule>] | --no-method]\nhide automation mark-read <id|name> [--json]\nhide automation remove <id|name>\nhide automation preview --schedule <when>\nhide automation report <outcome> [--note <text>]";

/// The forms `--schedule` takes, as a refusal and the guide name them.
const SCHEDULE_FORMS: &str = "Give --schedule as one of: \"daily 09:00\", \"weekdays 09:00\", \"weekly mon,thu 09:00\", \"every 15m\" (every 5, 10, 15 or 30 minutes from the hour), \"every 3h 09:00\" (every 1 to 12 hours from that time), \"cron <minute> <hour> <day> <month> <weekday>\", such as \"cron 0 9 * * 1-5\", or one time: \"once 2026-12-02 09:00\", \"once in 7d 09:00\" (7 days from today at 09:00), \"once in 3h\" or \"once in 30m\" (from now); times are HH:MM on a 24-hour clock in the zone of the machine that runs Hide";

/// The flags each verb reads, valued and switches: the contract's table
/// names the same (`cli_contract`, held by its test).
pub const FLAGS: &[(&str, &[&str], &[&str])] = &[
    (
        "add",
        &[
            "--name",
            "--brief",
            "--schedule",
            "--kind",
            "--profile",
            "--model",
            "--effort",
            "--repo",
            "--bot",
            "--notify",
            "--until",
            "--until-done",
            "--method",
            "--method-step",
            "--method-miss",
            "--wait-pr",
            "--wait-branch",
            "--wait-mission",
            "--node",
            "--wait-run",
            "--every",
            "--timeout",
        ],
        &["--worktree", "--run-now", "--ci", "--repeat"],
    ),
    ("list", &[], &[]),
    ("show", &[], &[]),
    ("run", &[], &[]),
    ("pause", &[], &[]),
    ("resume", &[], &[]),
    // Its answer is always JSON.
    ("mark-read", &[], &["--json"]),
    (
        "edit",
        &[
            "--name",
            "--brief",
            "--schedule",
            "--kind",
            "--profile",
            "--model",
            "--effort",
            "--repo",
            "--bot",
            "--notify",
            "--until",
            "--until-done",
            "--method",
            "--method-step",
            "--method-miss",
            "--wait-pr",
            "--wait-branch",
            "--wait-mission",
            "--node",
            "--wait-run",
            "--every",
            "--timeout",
        ],
        &[
            "--no-repo",
            "--worktree",
            "--no-worktree",
            "--no-bot",
            "--no-until",
            "--no-method",
            "--ci",
            "--repeat",
        ],
    ),
    ("remove", &[], &[]),
    ("preview", &["--schedule"], &[]),
    ("report", &["--note"], &[]),
    (
        "draft",
        &[
            "--name",
            "--brief",
            "--schedule",
            "--kind",
            "--profile",
            "--model",
            "--effort",
            "--repo",
            "--bot",
            "--notify",
            "--until",
            "--until-done",
            "--method",
            "--method-step",
            "--method-miss",
            "--wait-pr",
            "--wait-branch",
            "--wait-mission",
            "--node",
            "--wait-run",
            "--every",
            "--timeout",
        ],
        &["--ci", "--repeat"],
    ),
];

/// The options given more than once, each value kept in order.
const REPEATED: &[&str] = &["--method-step"];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AutomationCli {
    Help,
    Command(Box<Request>),
}

/// The agent, model and effort a run starts with, named as `hide agent
/// spawn` names them (D-07).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Agent {
    pub kind: String,
    pub profile: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
}

/// A bot automation's bot and picks (PRD bot-automation B7): the bot by id
/// or name, the agent, model and effort its posts take in place of the
/// bot's own (`--kind`, `--model`, `--effort`), and its project (`--repo`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bot {
    pub bot: String,
    pub agent: Option<Agent>,
    pub project: Option<String>,
}

/// A parsed command. The schedule and the folder are read when it runs, so
/// what is not one answers its reason on the command's JSON line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Request {
    Add {
        name: String,
        task: String,
        /// None only for a draft (`hide automation draft`), whose 언제 the
        /// operator fills, and beside a wait.
        schedule: Option<String>,
        /// Its 언제 as a wait in place of a schedule (`--wait-…`).
        wait: Option<Wait>,
        /// What it runs: an agent in a folder, or a post to a bot.
        runs: Runs,
        run_now: bool,
        keeps: Keeps,
        /// Put it on the reply under way as a draft card (`hide automation
        /// draft`).
        draft: bool,
    },
    Edit {
        id: String,
        name: Option<String>,
        task: Option<String>,
        schedule: Option<String>,
        wait: Option<Wait>,
        agent: Option<Agent>,
        /// `Some(None)`: back to its own folder (`--no-repo`).
        folder: Option<Option<String>>,
        worktree: Option<bool>,
        /// `Some(Some(_))` makes it write to a bot (`--bot`), `Some(None)`
        /// runs an agent again (`--no-bot`).
        bot: Option<Option<Bot>>,
        keeps: Keeps,
    },
    /// A bot run tells how it ended (round-3 decision 4).
    Report {
        outcome: String,
        note: Option<String>,
    },
    List,
    Show {
        id: String,
    },
    Run {
        id: String,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    MarkRead {
        id: String,
    },
    Remove {
        id: String,
    },
    Preview {
        schedule: String,
    },
}

/// A check method as given: its line, its steps (`--method-step`) and when
/// a run counts as not able to check (`--method-miss`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodWords {
    pub line: String,
    pub steps: Vec<String>,
    pub miss: Option<String>,
}

/// A bot automation's notify, end and check method (round-3), as
/// `--notify`, `--until`, `--until-done`, `--method`, `--method-step` and
/// `--method-miss` give them, and on an edit `--no-until` and `--no-method`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Keeps {
    pub notify: Option<String>,
    /// `Some(None)`: until it is turned off (`--no-until`).
    pub until: Option<Option<Until>>,
    /// `Some(None)`: no check method (`--no-method`).
    pub method: Option<Option<MethodWords>>,
}

impl Keeps {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A bot automation's 언제 as a wait (mission-169): the target as `hide
/// wait` takes it (`--wait-pr <n> [--ci]`, `--wait-branch <name>`,
/// `--wait-mission <id> [--node <key>]`, `--wait-run <command> [--every
/// <span>] [--timeout <span>]`), and whether it waits again after each wake
/// (`--repeat`, a pull request's CI or a command's).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wait {
    pub target: hide_core::waits::WaitInput,
    pub repeat: bool,
}

/// The wait `--wait-…`, `--ci`, `--node`, `--every`, `--timeout` and
/// `--repeat` name, none when they name none, or why they are not one.
fn wait_of(
    take: &mut impl FnMut(&str) -> Option<String>,
    on: &std::collections::BTreeSet<&str>,
) -> Result<Option<Wait>, String> {
    let (pr, branch, mission, run) = (
        take("--wait-pr"),
        take("--wait-branch"),
        take("--wait-mission"),
        take("--wait-run"),
    );
    let (node, every, timeout) = (take("--node"), take("--every"), take("--timeout"));
    let (ci, repeat) = (on.contains("--ci"), on.contains("--repeat"));
    let named = [
        pr.is_some(),
        branch.is_some(),
        mission.is_some(),
        run.is_some(),
    ]
    .into_iter()
    .filter(|named| *named)
    .count();
    if named > 1 {
        return Err(
            "give one of --wait-pr, --wait-branch, --wait-mission and --wait-run".to_owned(),
        );
    }
    if ci && pr.is_none() {
        return Err("--ci goes with --wait-pr".to_owned());
    }
    if node.is_some() && mission.is_none() {
        return Err("--node goes with --wait-mission".to_owned());
    }
    if (every.is_some() || timeout.is_some()) && run.is_none() {
        return Err("--every and --timeout go with --wait-run".to_owned());
    }
    if named == 0 {
        return if repeat {
            Err("--repeat goes with --wait-pr <n> --ci or --wait-run".to_owned())
        } else {
            Ok(None)
        };
    }
    let pr = pr
        .map(|number| {
            number
                .trim_start_matches(['#', '!'])
                .parse::<u32>()
                .ok()
                .filter(|number| *number > 0)
                .ok_or("--wait-pr is the pull request's number, such as 1232")
        })
        .transpose()?;
    let target = hide_core::waits::WaitInput {
        pr,
        ci,
        branch,
        mission,
        node,
        run,
        every,
        timeout,
        ..hide_core::waits::WaitInput::default()
    };
    // Read as `hide wait` reads it, so a branch, key or span it would refuse
    // is refused here, before anything is sent.
    target.target().map_err(|refusal| match refusal {
        hide_core::waits::InputRefusal::Run => {
            format!("--wait-run is {}", hide_core::waits::RUN_FORM)
        }
        _ => "name one wait: --wait-pr <n> [--ci], --wait-branch <name>, --wait-mission <id> [--node <key>] or --wait-run <command>".to_owned(),
    })?;
    Ok(Some(Wait { target, repeat }))
}

/// When a bot automation ends by itself: through a day, or once a run
/// reports `done`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Until {
    Date(String),
    Done(String),
}

/// What an added automation runs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Runs {
    Agent {
        agent: Agent,
        folder: Option<String>,
        worktree: bool,
    },
    Bot(Bot),
}

/// Text as the contract's `text` admits it.
fn text(value: &str) -> bool {
    !value.is_empty() && !value.starts_with("--") && !value.chars().any(char::is_control)
}

/// An id or name as the contract's `key` admits it.
fn key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
}

/// A task: not blank, and it may run over lines. One longer than the
/// contract's `body` admits is refused when the command runs, with the
/// core's own reason (`automation_task_too_long`).
fn body(value: &str) -> bool {
    !value.trim().is_empty()
}

/// Parses the words after `hide automation`.
pub fn parse(args: &[String]) -> Result<AutomationCli, String> {
    let (verb, rest) = args.split_first().ok_or(USAGE)?;
    if matches!(verb.as_str(), "help" | "--help") {
        return if rest.is_empty() {
            Ok(AutomationCli::Help)
        } else {
            Err(USAGE.to_owned())
        };
    }
    let (_, valued, switches) = FLAGS.iter().find(|(name, ..)| *name == verb).ok_or(USAGE)?;
    let mut values = std::collections::BTreeMap::<&str, String>::new();
    let mut repeated = Vec::<String>::new();
    let mut on = std::collections::BTreeSet::<&str>::new();
    let mut positional = Vec::new();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        let word = word.as_str();
        if let Some(flag) = valued.iter().find(|flag| **flag == word) {
            let value = words
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))?;
            let admitted = match *flag {
                "--brief" => body(value),
                "--wait-branch" | "--wait-mission" | "--node" => key(value),
                _ => text(value),
            };
            if !admitted {
                return Err(format!("{flag} needs a value"));
            }
            if REPEATED.contains(flag) {
                repeated.push(value.clone());
                continue;
            }
            if values.insert(flag, value.clone()).is_some() {
                return Err(format!("{flag} is given twice"));
            }
        } else if let Some(flag) = switches.iter().find(|flag| **flag == word) {
            if !on.insert(flag) {
                return Err(format!("{flag} is given twice"));
            }
        } else if word.starts_with('-') {
            return Err(format!("unknown flag for hide automation {verb}: {word}"));
        } else {
            positional.push(word.to_owned());
        }
    }
    let mut take = |flag: &str| values.remove(flag);
    let agent = |kind: Option<String>,
                 profile: Option<String>,
                 model: Option<String>,
                 effort: Option<String>|
     -> Result<Option<Agent>, String> {
        match kind {
            Some(kind) if key(&kind) => Ok(Some(Agent {
                kind,
                profile,
                model,
                effort,
            })),
            Some(_) => Err("--kind needs an agent kind, such as claude or codex".to_owned()),
            None if profile.is_some() || model.is_some() || effort.is_some() => {
                Err("--profile, --model and --effort go with --kind".to_owned())
            }
            None => Ok(None),
        }
    };
    let keeps = {
        let until = match (
            take("--until"),
            take("--until-done"),
            on.contains("--no-until"),
        ) {
            (None, None, false) => None,
            (Some(date), None, false) => Some(Some(Until::Date(date))),
            (None, Some(condition), false) => Some(Some(Until::Done(condition))),
            (None, None, true) => Some(None),
            _ => return Err("give one of --until, --until-done and --no-until".to_owned()),
        };
        let miss = take("--method-miss");
        let method = match (take("--method"), on.contains("--no-method")) {
            (Some(_), true) => return Err("give --method or --no-method, not both".to_owned()),
            (Some(_), false) if repeated.len() > hide_core::automations::METHOD_STEPS_CAP => {
                return Err(format!(
                    "--method-step is given at most {} times",
                    hide_core::automations::METHOD_STEPS_CAP
                ));
            }
            (Some(line), false) => Some(Some(MethodWords {
                line,
                steps: std::mem::take(&mut repeated),
                miss,
            })),
            (None, true) if repeated.is_empty() && miss.is_none() => Some(None),
            (None, false) if repeated.is_empty() && miss.is_none() => None,
            (None, _) => return Err("--method-step and --method-miss go with --method".to_owned()),
        };
        let notify = take("--notify");
        if notify
            .as_deref()
            .is_some_and(|notify| !matches!(notify, "found" | "collect" | "call"))
        {
            return Err("--notify takes found, collect or call".to_owned());
        }
        Keeps {
            notify,
            until,
            method,
        }
    };
    let id = |positional: &[String]| match positional {
        [id] if key(id) => Ok(id.clone()),
        _ => Err(format!(
            "hide automation {verb} takes one automation id or name"
        )),
    };
    let request = match verb.as_str() {
        // A draft is an add the operator finishes: a bot's, which may leave
        // its schedule out (round-3 카드).
        "add" | "draft" => {
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            let draft = verb == "draft";
            let (Some(name), Some(task), schedule) =
                (take("--name"), take("--brief"), take("--schedule"))
            else {
                return Err(format!("hide automation {verb} needs --name and --brief"));
            };
            let wait = wait_of(&mut take, &on)?;
            if schedule.is_some() && wait.is_some() {
                return Err("give --schedule or a --wait-… option, not both".to_owned());
            }
            let agent = agent(
                take("--kind"),
                take("--profile"),
                take("--model"),
                take("--effort"),
            )?;
            let folder = take("--repo");
            let worktree = on.contains("--worktree");
            let runs = match take("--bot") {
                Some(bot) => {
                    bot_picks(&bot, worktree)?;
                    Runs::Bot(Bot {
                        bot,
                        agent,
                        project: folder,
                    })
                }
                None if draft => {
                    return Err(
                        "hide automation draft needs --bot, the bot whose reply holds it"
                            .to_owned(),
                    );
                }
                None if !keeps.is_empty() => {
                    return Err(
                        "--notify, --until, --until-done and --method go with --bot".to_owned()
                    );
                }
                None => {
                    let Some(agent) = agent else {
                        return Err("hide automation add needs --kind, the agent each run starts, or --bot, the bot each time writes to".to_owned());
                    };
                    if worktree && folder.is_none() {
                        return Err("--worktree goes with --repo naming a Git project".to_owned());
                    }
                    Runs::Agent {
                        agent,
                        folder,
                        worktree,
                    }
                }
            };
            Request::Add {
                name,
                task,
                schedule,
                wait,
                runs,
                run_now: on.contains("--run-now"),
                keeps,
                draft,
            }
        }
        "edit" => {
            let id = id(&positional)?;
            let mut agent = agent(
                take("--kind"),
                take("--profile"),
                take("--model"),
                take("--effort"),
            )?;
            // `--repo` names one thing: a bot's project with `--bot`, else
            // the agent's folder.
            let mut repo = take("--repo");
            let bot = match (take("--bot"), on.contains("--no-bot")) {
                (Some(_), true) => return Err("give --bot or --no-bot, not both".to_owned()),
                (Some(bot), false) => {
                    if on.contains("--no-repo") {
                        return Err("--no-repo goes with an agent automation's folder; leave out --repo for the bot's own project".to_owned());
                    }
                    bot_picks(
                        &bot,
                        on.contains("--worktree") || on.contains("--no-worktree"),
                    )?;
                    Some(Some(Bot {
                        bot,
                        agent: agent.take(),
                        project: repo.take(),
                    }))
                }
                (None, true) if agent.is_none() => {
                    return Err(
                        "--no-bot needs --kind, the agent each run starts from now on".to_owned(),
                    );
                }
                (None, true) => Some(None),
                (None, false) => None,
            };
            let folder = match (repo, on.contains("--no-repo")) {
                (Some(_), true) => return Err("give --repo or --no-repo, not both".to_owned()),
                (Some(path), false) => Some(Some(path)),
                (None, true) => Some(None),
                (None, false) => None,
            };
            let worktree = match (on.contains("--worktree"), on.contains("--no-worktree")) {
                (true, true) => return Err("give --worktree or --no-worktree, not both".to_owned()),
                (true, false) => Some(true),
                (false, true) => Some(false),
                (false, false) => None,
            };
            let (name, task, schedule) = (take("--name"), take("--brief"), take("--schedule"));
            let wait = wait_of(&mut take, &on)?;
            if schedule.is_some() && wait.is_some() {
                return Err("give --schedule or a --wait-… option, not both".to_owned());
            }
            if name.is_none()
                && task.is_none()
                && schedule.is_none()
                && wait.is_none()
                && agent.is_none()
                && folder.is_none()
                && worktree.is_none()
                && bot.is_none()
                && keeps.is_empty()
            {
                return Err("hide automation edit needs at least one change".to_owned());
            }
            Request::Edit {
                id,
                name,
                task,
                schedule,
                wait,
                agent,
                folder,
                worktree,
                bot,
                keeps,
            }
        }
        "report" => match positional.as_slice() {
            [outcome] if matches!(outcome.as_str(), "found" | "nothing" | "unchecked" | "done") => {
                Request::Report {
                    outcome: outcome.clone(),
                    note: take("--note"),
                }
            }
            _ => {
                return Err(
                    "hide automation report takes one of found, nothing, unchecked or done"
                        .to_owned(),
                );
            }
        },
        "preview" => {
            if !positional.is_empty() {
                return Err(USAGE.to_owned());
            }
            Request::Preview {
                schedule: take("--schedule").ok_or("hide automation preview needs --schedule")?,
            }
        }
        "list" if positional.is_empty() => Request::List,
        "show" => Request::Show {
            id: id(&positional)?,
        },
        "run" => Request::Run {
            id: id(&positional)?,
        },
        "pause" => Request::Pause {
            id: id(&positional)?,
        },
        "resume" => Request::Resume {
            id: id(&positional)?,
        },
        "mark-read" => Request::MarkRead {
            id: id(&positional)?,
        },
        "remove" => Request::Remove {
            id: id(&positional)?,
        },
        _ => return Err(USAGE.to_owned()),
    };
    Ok(AutomationCli::Command(Box::new(request)))
}

/// What goes with `--bot` (PRD bot-automation B7): a bot named as `key`
/// admits it, never a worktree, which only an agent automation's run has.
/// The agent and profile its posts take are read when the command runs
/// (`bot_json`), a profile by its name as Hide Bot's agent menu lists it
/// (mission-132).
fn bot_picks(bot: &str, worktree: bool) -> Result<(), String> {
    if !key(bot) {
        return Err("--bot needs a bot's id or name, as hide thread list prints them".to_owned());
    }
    if worktree {
        return Err("--worktree goes with an agent automation; --repo with --bot names the project its post goes to".to_owned());
    }
    Ok(())
}

/// Reads a `--schedule` value into the core's schedule (B6). The words are
/// read here; whether the schedule may run (five minutes apart at least, a
/// cron line that names a real time, a period the form offers, one time not
/// past) is the core's check, the one the form makes too. One time named
/// from now goes to the core as that, which reads it against its own clock
/// and zone (mission-104 O-1).
pub fn read_schedule(text: &str) -> Result<Asked, &'static str> {
    let text = text.trim();
    let (form, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    if form.eq_ignore_ascii_case("once") {
        return read_once(rest.trim());
    }
    read_repeating(form, rest.trim()).map(Asked::Schedule)
}

/// `2026-12-02 09:00`, `in 7d 09:00`, `in 7d`, `in 3h` or `in 30m`.
fn read_once(rest: &str) -> Result<Asked, &'static str> {
    const UNREADABLE: &str = "schedule_unreadable";
    let words: Vec<&str> = rest.split_whitespace().collect();
    let from_now = words
        .first()
        .is_some_and(|word| word.eq_ignore_ascii_case("in"));
    match words.as_slice() {
        [date, time] if !from_now => Ok(Asked::Schedule(Schedule::Once {
            date: Day::parse(date)?,
            time: Clock::parse(time)?,
        })),
        [_, count] | [_, count, _] if from_now => {
            let lower = count.to_ascii_lowercase();
            let (digits, unit) = lower.split_at(lower.len().saturating_sub(1));
            if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return Err(UNREADABLE);
            }
            // A count too large to hold is past the horizon however it reads.
            let count: u32 = digits.parse().map_err(|_| "schedule_once_too_far")?;
            let minutes = |per: u32| {
                count
                    .checked_mul(per)
                    .map(|minutes| Asked::FromNow(FromNow::OnceInMinutes { minutes }))
                    .ok_or("schedule_once_too_far")
            };
            match (unit, words.get(2)) {
                ("d", Some(time)) => Ok(Asked::FromNow(FromNow::OnceInDays {
                    days: count,
                    time: Clock::parse(time)?,
                })),
                ("d", None) => minutes(24 * 60),
                ("h", None) => minutes(60),
                ("m", None) => minutes(1),
                _ => Err(UNREADABLE),
            }
        }
        _ => Err(UNREADABLE),
    }
}

fn read_repeating(form: &str, rest: &str) -> Result<Schedule, &'static str> {
    let time = |word: &str| Clock::parse(word);
    match form.to_ascii_lowercase().as_str() {
        "cron" if !rest.is_empty() => Ok(Schedule::Cron {
            expr: rest.to_owned(),
        }),
        "daily" => Ok(Schedule::Daily { time: time(rest)? }),
        "weekdays" => Ok(Schedule::Weekdays { time: time(rest)? }),
        "weekly" => {
            // "weekly 09:00" names no day: the core answers why.
            let (days, at) = match rest.rsplit_once(char::is_whitespace) {
                Some((days, at)) => (days.trim(), at),
                None => ("", rest),
            };
            let days = days
                .split(',')
                .map(str::trim)
                .filter(|day| !day.is_empty())
                .map(|day| {
                    serde_json::from_value::<Weekday>(json!(day.to_ascii_lowercase()))
                        .map_err(|_| "schedule_unreadable")
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Schedule::Weekly {
                days,
                time: time(at)?,
            })
        }
        "every" => {
            // "every 15m" counts from each hour's start and takes no time;
            // a count the form does not offer is the core's to refuse, and
            // one too large to hold is refused the same way here.
            if let Some(minutes) = rest
                .strip_suffix('m')
                .filter(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            {
                let minutes = minutes
                    .parse::<u8>()
                    .map_err(|_| "schedule_minutes_out_of_range")?;
                return Ok(Schedule::EveryMinutes { minutes });
            }
            let (hours, at) = rest
                .split_once(char::is_whitespace)
                .ok_or("schedule_unreadable")?;
            let hours = hours
                .strip_suffix('h')
                .and_then(|hours| hours.parse::<u8>().ok())
                .ok_or("schedule_unreadable")?;
            Ok(Schedule::EveryHours {
                hours,
                time: time(at.trim())?,
            })
        }
        _ => Err("schedule_unreadable"),
    }
}

/// What the agent tells the operator about a refusal or an automation that
/// stopped itself for a person (B10, B23): one sentence a person can act on.
pub fn next_action(code: &str) -> &'static str {
    match code {
        "schedule_unreadable" => SCHEDULE_FORMS,
        "schedule_too_often" => {
            "An automation runs at most every five minutes: give a cron line whose times are five minutes apart or more, such as \"cron */5 * * * *\", or \"every 5m\""
        }
        "schedule_minutes_out_of_range" => {
            "Every N minutes takes 5, 10, 15 or 30 minutes, such as \"every 15m\"; for longer use \"every 1h 00:00\", and for another period a cron line"
        }
        "schedule_cron_invalid" => {
            "Give five cron fields, minute hour day month weekday, with numbers, *, ranges, lists and steps, such as \"cron 0 9 * * 1-5\" for weekdays at 09:00"
        }
        "schedule_never" => {
            "That cron line names no time that comes within five years, such as February 30th; give a date that exists"
        }
        "schedule_time_invalid" => "Give the time as HH:MM on a 24-hour clock, such as 09:00",
        "schedule_days_missing" => {
            "Name at least one day for a weekly schedule, such as \"weekly mon,thu 09:00\""
        }
        "schedule_hours_out_of_range" => {
            "Every N hours takes 1 to 12 hours, such as \"every 3h 09:00\"; for once a day use \"daily 09:00\""
        }
        "schedule_date_invalid" => {
            "Give the date as YYYY-MM-DD and a day that exists, such as \"once 2026-12-02 09:00\""
        }
        "schedule_once_past" => {
            "That time has already passed on the machine that runs Hide; give a later one, such as \"once in 1h\" or \"once in 1d 09:00\""
        }
        "schedule_once_too_far" => {
            "One time can be at most 366 days ahead; give an earlier time, or a repeating schedule"
        }
        "automation_done" => {
            "It already ran its one time (or its run for it goes now), so there is nothing to pause; give it a new time with hide automation edit <id> --schedule \"once ...\", or remove it"
        }
        "automation_unknown" => {
            "No automation has that id or name; run hide automation list and name one by its id or exact name"
        }
        "automation_name_missing" => "Give the automation a name with --name",
        "automation_name_invalid" => {
            "Give a name of at most 80 characters with no line breaks or control characters"
        }
        "automation_name_taken" => {
            "Another automation has that name; choose another, or change that one with hide automation edit"
        }
        "automation_task_missing" => "Give the brief each run is handed with --brief",
        "automation_task_too_long" => {
            "The task is longer than 16 KiB; shorten it, or have it point at a file in the automation's folder"
        }
        "automation_agent_unknown" => {
            "Name an agent Hide starts with --kind (hide agent catalog lists them), and a model, effort and profile as hide agent spawn takes them"
        }
        "automation_folder_on_device" => {
            "An automation runs on the machine that runs Hide, not on this device, so it cannot work in this device's folder; leave out --repo to work in the automation's own folder there"
        }
        "automation_folder_unknown" => {
            "--repo must name a project's root folder as Hide has it open on the machine that runs Hide, not a folder inside one; open the folder in Hide first (hide <path>), or leave --repo out to work in the automation's own folder"
        }
        "automation_worktree_needs_git" => {
            "A new worktree per run needs a Git project; name one with --repo, or leave out --worktree"
        }
        "automation_cap" => {
            "Hide keeps 100 automations at most; remove one the operator no longer needs with hide automation remove, then add this one"
        }
        "automation_home_unknown" => {
            "Hide could not find this machine's home folder for the automation's own folder; give --repo with a project folder, and the reason is in Hide's diagnostic log"
        }
        "automation_running" => {
            "A run of this automation is going now; wait until it ends (hide automation show <id>) before running it again"
        }
        "automation_repeats" => {
            "It repeats, so no line of it waits in Unread; only a once automation's run is marked read"
        }
        "automation_not_succeeded" => {
            "Its last run failed, was stopped or never ran, and its line in Unread is the operator's only word of it. Leave it to them; hide automation show <id> shows it"
        }
        "automation_changed_unread" => {
            "The change was made, but Hide could not read the automation back; run hide automation list to see where it stands before changing it again"
        }
        "automations_unavailable" | "automations_store" => {
            "Hide could not open its automations; run the same command again, and if it lasts, the reason is in Hide's diagnostic log"
        }
        "automation_paused" => {
            "The operator paused it; it runs again from its next time after hide automation resume <id>"
        }
        "automation_login_expired" => {
            "The agent's sign-in on this machine ended: ask the operator to sign in to that agent's CLI again, then run hide automation resume <id>"
        }
        "automation_folder_missing" => {
            "The automation's folder is gone: make the folder again, or point it at another with hide automation edit <id> --repo <path>, then run hide automation resume <id>"
        }
        "automation_agent_missing" => {
            "The agent is not installed or not set up for Hide on this machine: ask the operator to install it or allow Hide's hooks for it, or choose another with hide automation edit <id> --kind <kind>, then run hide automation resume <id>"
        }
        "automation_folder_detached" => {
            "The project's folder has no branch out: check a branch out there, or give each run its own worktree with hide automation edit <id> --worktree, then run hide automation resume <id>"
        }
        "automation_machine_changed" => {
            "It was made on another machine: run hide automation resume <id> to run it on this one from its next time"
        }
        "automation_folder_in_repository" => {
            "Its own folder lies inside a Git repository: give it a project folder with hide automation edit <id> --repo <path>, then run hide automation resume <id>"
        }
        "automation_bot_unknown" => {
            "Name a bot of this machine with --bot, by its id or its name (hide thread list prints them); a deleted bot's automation runs again after hide automation edit <id> --bot <bot>"
        }
        "automation_bot_off" => {
            "Hide Bot is off in Settings > Bots; ask the operator to turn it on, or run an agent instead with --kind"
        }
        "automation_bot_deleted" => {
            "The bot it wrote to was deleted: give it another with hide automation edit <id> --bot <bot>, or run an agent with --no-bot --kind <kind>, then run hide automation resume <id>"
        }
        "automation_project_unknown" => {
            "--repo with --bot must name a project's root folder as Hide has it open on the machine that runs Hide; open the folder in Hide first (hide <path>), or leave --repo out for the bot's own project"
        }
        "automation_runs_bot" => {
            "It writes to a bot: change the bot's picks with --bot <bot> [--kind <kind> --model <model>] [--repo <path>], or run an agent with --no-bot --kind <kind>"
        }
        "automation_runs_agent" => {
            "--notify, --until, --until-done and --method go with a bot automation: add --bot <bot>, or leave them out for an agent automation"
        }
        "automation_until_past" => {
            "That day has already passed on the machine that runs Hide; give today or a later day as YYYY-MM-DD"
        }
        "automation_until_invalid" => {
            "Give --until a day as YYYY-MM-DD, such as 2026-12-31, or --until-done one line of at most 200 characters that says when it is done, such as \"#4139 is merged\""
        }
        "automation_method_invalid" => {
            "Give --method one line of at most 200 characters, at most 8 --method-step lines and one --method-miss line of the same length"
        }
        "automation_note_invalid" => "Give --note one line of at most 200 characters",
        "automation_schedule_missing" => {
            "Give --schedule, or for a bot automation a --wait-… option in its place; only a draft (hide automation draft) leaves it for the operator to choose"
        }
        "automation_draft_no_turn" => {
            "Only a bot puts a draft on the reply it is writing, from its thread while its turn goes; make the automation with --schedule instead"
        }
        "automation_draft_no_bot" => "A draft writes to a bot: give --bot <bot>",
        "automation_drafts_full" => {
            "One reply holds four drafts at most; put the next one on your next reply"
        }
        "automation_card_unknown" => {
            "That card is not on a thread of this bot any more; make the automation again from the bot's conversation"
        }
        "automation_report_no_run" => {
            "Only an automation's run reports, from the bot thread it woke while that run goes; nothing here is an automation's run"
        }
        "automation_report_not_until_done" => {
            "This automation has no --until-done condition, so done does not apply: report again with nothing when there is nothing for the operator to see, or found when there is"
        }
        "automation_thread_deleted" => {
            "The operator deleted the thread it wakes, which stopped it: run hide automation resume <id>, and its next run makes a new thread"
        }
        "automation_wait_bot_only" => {
            "A wait wakes a bot automation's thread: give --bot <bot>, or a --schedule for an agent automation"
        }
        "automation_wait_once" => {
            "Only --wait-pr <n> --ci and --wait-run wake again with --repeat: a merge, a branch reaching its default branch and a mission or node done happen once, so leave out --repeat"
        }
        "automation_wait_memory" => {
            "An automation waits on a pull request, its CI, a branch, a mission or node, or a command; free memory is no moment to wake a thread"
        }
        "wait_target_invalid" => {
            "Name one wait: --wait-pr <n> [--ci], --wait-branch <name>, --wait-mission <id> [--node <key>], or --wait-run <command> [--every <span>] [--timeout <span>]"
        }
        "wait_run_invalid" => {
            "Give --wait-run one line of at most 4 KiB, not blank, with --every from 10s to 1h (default 1m) and --timeout from 1s to 1h (default 5m), such as --wait-run \"test -f done\" --every 30m"
        }
        "wait_project_unknown" => {
            "A pull request, CI or branch is read in the bot automation's project: give --repo <path> with a project Hide has open on the machine that runs Hide, or set the bot's default project"
        }
        "wait_run_folder_unknown" => {
            "The command runs in the automation's project, or with none in the folder the bot's thread works in, and Hide reads neither now: give --repo <path> with a project Hide has open on the machine that runs Hide"
        }
        "wait_mission_unknown" => {
            "That mission or node is not on the machine that runs Hide, or the node's mission is already closed: run hide mission list, and wait on a closed mission itself"
        }
        "wait_unsupported" => {
            "The project's code host reads no change request by its number, so Hide cannot follow it; wait on a branch or a command instead"
        }
        "wait_full" => {
            "The machine that runs Hide holds 256 open waits; free some (hide wait list in each agent, or turn off an automation that waits) before adding this one"
        }
        "automation_unchecked" => {
            "Three runs in a row could not check what they look at: tell the operator the last run's reason, and after it is fixed run hide automation resume <id>"
        }
        other => crate::cli::request_next_action(other),
    }
}

/// The folder `raw` names, as the core spells a project's path.
fn wire_path(raw: &str) -> Result<String, &'static str> {
    crate::cli::wire_folder(raw).map_err(|_| "automation_folder_unknown")
}

/// A task the core would refuse for its length, refused before it is sent
/// with the core's own reason.
fn checked_task(task: &str) -> Result<&str, &'static str> {
    if task.trim().len() > hide_core::delivery::BODY_LIMIT {
        return Err("automation_task_too_long");
    }
    Ok(task)
}

fn agent_json(agent: &Agent) -> Value {
    json!({
        "kind": agent.kind,
        "profile": agent.profile,
        "model": agent.model,
        "effort": agent.effort,
    })
}

/// A bot automation's bot and picks as the core reads them
/// (`hide_core::automations::BotRun`); the project is the path Hide has
/// the project open at, which is a project mention's id.
fn bot_json(bot: &Bot) -> Result<Value, &'static str> {
    let mut value = json!({"id": bot.bot});
    if let Some(agent) = &bot.agent {
        // A bot's post goes to an agent Hide Bot talks with, by its name
        // there. Which kinds those are is the core's to say, since a
        // definition file adds one while Hide runs: text that is no kind
        // at all is refused here, before it is sent.
        hide_desk::AdapterId::named(&agent.kind).ok_or("automation_agent_unknown")?;
        value["agent"] = json!({"agent": agent.kind, "model": agent.model, "effort": agent.effort});
        if let Some(profile) = &agent.profile {
            value["agent"]["profile"] = json!(profile);
        }
    }
    if let Some(path) = &bot.project {
        value["project"] =
            json!(crate::cli::wire_folder(path).map_err(|_| "automation_project_unknown")?);
    }
    Ok(value)
}

/// A bot automation's notify, end and check method as the core reads them
/// (`hide_core::automations::{Notify, Until, Method}`), added to `call`.
/// A day that is no `YYYY-MM-DD` is refused here with the core's own
/// reason, since the core reads the call's shape before its lines.
fn keeps_json(keeps: &Keeps, call: &mut Value) -> Result<(), &'static str> {
    if let Some(notify) = &keeps.notify {
        call["notify"] = json!(notify);
    }
    match &keeps.until {
        Some(Some(Until::Date(date))) => {
            hide_core::automations::Day::parse(date).map_err(|_| "automation_until_invalid")?;
            call["until"] = json!({"date": date});
        }
        Some(Some(Until::Done(condition))) => call["until"] = json!({"done": condition}),
        Some(None) => call["until"] = Value::Null,
        None => {}
    }
    match &keeps.method {
        Some(Some(method)) => {
            call["method"] = json!({"line": method.line, "steps": method.steps});
            if let Some(miss) = &method.miss {
                call["method"]["miss"] = json!(miss);
            }
        }
        Some(None) => call["method"] = Value::Null,
        None => {}
    }
    Ok(())
}

/// A wait as the core's schedule (`Schedule::Wait`), or the reason its
/// target is not one, as `hide wait` refuses it.
fn wait_json(wait: &Wait) -> Result<Value, &'static str> {
    let target = wait.target.target().map_err(|refusal| match refusal {
        hide_core::waits::InputRefusal::Run => "wait_run_invalid",
        hide_core::waits::InputRefusal::Target | hide_core::waits::InputRefusal::Deadline => {
            "wait_target_invalid"
        }
    })?;
    Ok(json!(Schedule::Wait {
        target,
        repeat: wait.repeat,
    }))
}

/// The core's call for a parsed command, or the reason it is not one.
fn call_json(request: &Request) -> Result<Value, &'static str> {
    let schedule = |text: &str| read_schedule(text).map(|schedule| json!(schedule));
    let folder = |path: &Option<String>| path.as_deref().map(wire_path).transpose();
    Ok(match request {
        Request::Add {
            name,
            task,
            schedule: when,
            wait,
            runs,
            run_now,
            keeps,
            draft,
        } => {
            let mut call = json!({
                "call": "add",
                "name": name,
                "task": checked_task(task)?,
                "run_now": run_now,
            });
            if let Some(when) = when {
                call["schedule"] = schedule(when)?;
            }
            if let Some(wait) = wait {
                call["schedule"] = wait_json(wait)?;
            }
            if *draft {
                call["draft"] = json!(true);
            }
            match runs {
                Runs::Agent {
                    agent,
                    folder: path,
                    worktree,
                } => {
                    call["agent"] = agent_json(agent);
                    call["folder"] = json!(folder(path)?);
                    call["worktree"] = json!(worktree);
                }
                Runs::Bot(bot) => call["bot"] = bot_json(bot)?,
            }
            keeps_json(keeps, &mut call)?;
            call
        }
        Request::Edit {
            id,
            name,
            task,
            schedule: when,
            wait,
            agent,
            folder: path,
            worktree,
            bot,
            keeps,
        } => {
            let mut call = json!({"call": "edit", "id": id});
            keeps_json(keeps, &mut call)?;
            match bot {
                Some(Some(bot)) => call["bot"] = bot_json(bot)?,
                Some(None) => call["bot"] = Value::Null,
                None => {}
            }
            if let Some(name) = name {
                call["name"] = json!(name);
            }
            if let Some(task) = task {
                call["task"] = json!(checked_task(task)?);
            }
            if let Some(when) = when {
                call["schedule"] = schedule(when)?;
            }
            if let Some(wait) = wait {
                call["schedule"] = wait_json(wait)?;
            }
            if let Some(agent) = agent {
                call["agent"] = agent_json(agent);
            }
            // `null` moves it back to its own folder.
            if let Some(path) = path {
                call["folder"] = json!(folder(path)?);
            }
            if let Some(worktree) = worktree {
                call["worktree"] = json!(worktree);
            }
            call
        }
        Request::Report { outcome, note } => {
            json!({"call": "report", "outcome": outcome, "note": note})
        }
        Request::List => json!({"call": "list"}),
        Request::Show { id } => json!({"call": "show", "id": id}),
        Request::Run { id } => json!({"call": "run", "id": id}),
        Request::Pause { id } => json!({"call": "pause", "id": id}),
        Request::Resume { id } => json!({"call": "resume", "id": id}),
        Request::MarkRead { id } => json!({"call": "mark_read", "id": id}),
        Request::Remove { id } => json!({"call": "remove", "id": id}),
        Request::Preview { schedule: when } => {
            json!({"call": "preview", "schedule": schedule(when)?})
        }
    })
}

fn refused(code: &str, message: &str) -> Result<(), String> {
    crate::cli_answer::print(&crate::cli::refusal_line(code, message, &Value::Null));
    Err(code.to_owned())
}

/// Runs a parsed command and prints one line, `{"ok":true,"value":…}` or
/// `{"ok":false,"error":{"code","message"}}` with what to do, and a non-zero
/// exit for a refusal.
pub fn run(env: &Env, cli: AutomationCli) -> Result<(), String> {
    let request = match cli {
        AutomationCli::Help => {
            print!("{HELP}");
            return Ok(());
        }
        AutomationCli::Command(request) => *request,
    };
    let call = match call_json(&request) {
        Ok(call) => call,
        Err(code) => return refused(code, next_action(code)),
    };
    let reads = matches!(
        request,
        Request::List | Request::Show { .. } | Request::Preview { .. }
    );
    let answer = crate::workspace_cli::Credential::acquire(env).and_then(|mut credential| {
        crate::workspace_cli::request_automation(&mut credential, &call, !reads)
    });
    match answer {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&json!({"ok": true, "value": answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let code = answer["reason"]
                .as_str()
                .unwrap_or("automations_unavailable")
                .to_owned();
            let message = answer["next_action"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| next_action(&code).to_owned());
            refused(&code, &message)
        }
        Err(code) => {
            // An answer that did not arrive may still have been applied.
            let message = if code == "request_timeout" && !reads {
                "The change may have been applied; run hide automation list before running it again"
            } else {
                crate::cli::request_next_action(&code)
            };
            refused(&code, message)
        }
    }
}

/// The calls a pane may make: the commands above. A window's own events
/// (a run's stop, its conversation opened again, what the screen shows,
/// what the operator has seen) are not an agent's: `mark-read` takes a once
/// automation's line out of Unread by a call of its own, which records who
/// ran it.
pub fn from_wire(call: &Value) -> Option<Call> {
    let call = serde_json::from_value::<Call>(call.clone()).ok()?;
    matches!(
        call,
        Call::Add(_)
            | Call::Edit { .. }
            | Call::Pause { .. }
            | Call::Resume { .. }
            | Call::Run { .. }
            | Call::MarkRead { .. }
            | Call::Remove { .. }
            | Call::List
            | Call::Show { .. }
            | Call::Preview { .. }
            | Call::Report { .. }
    )
    .then_some(call)
}

/// Whether the call only reads, which an external tool's View allows.
pub fn reads(call: &Call) -> bool {
    matches!(call, Call::List | Call::Show { .. } | Call::Preview { .. })
}

/// The wall clock of the machine whose core reads the schedules: the
/// daemon runs there, and the core reads the same system zone.
struct Clockface {
    zone: jiff::tz::TimeZone,
}

impl Clockface {
    fn here() -> Self {
        Self {
            zone: jiff::tz::TimeZone::system(),
        }
    }

    fn name(&self) -> Option<&str> {
        self.zone.iana_name()
    }

    /// `2026-11-20 09:00` for a time in unix milliseconds, null for none.
    fn at(&self, unix_ms: &Value) -> Value {
        unix_ms
            .as_u64()
            .map(|ms| json!(hide_core::automations::local_minute(ms, &self.zone)))
            .unwrap_or(Value::Null)
    }
}

/// A schedule in plain words: `weekdays at 09:00`.
fn schedule_words(schedule: &Value) -> Option<String> {
    let schedule = serde_json::from_value::<Schedule>(schedule.clone()).ok()?;
    let clock = |time: &Clock| format!("{:02}:{:02}", time.hour, time.minute);
    Some(match &schedule {
        Schedule::Daily { time } => format!("every day at {}", clock(time)),
        Schedule::Weekdays { time } => format!("weekdays at {}", clock(time)),
        Schedule::Weekly { days, time } => {
            let days: Vec<String> = days
                .iter()
                .filter_map(|day| serde_json::to_value(day).ok())
                .filter_map(|day| day.as_str().map(str::to_owned))
                .collect();
            format!("every {} at {}", days.join(", "), clock(time))
        }
        Schedule::EveryMinutes { minutes } => format!("every {minutes} minutes"),
        Schedule::EveryHours { hours, time } => {
            format!("every {hours} hours from {}", clock(time))
        }
        Schedule::Cron { expr } => format!("cron {expr}"),
        Schedule::Once { date, time } => {
            format!(
                "once on {} at {}",
                date.date().strftime("%a %Y-%m-%d"),
                clock(time)
            )
        }
        // `when #4139 merged, once`, `when command `make test` exits 0, again
        // each time`: the target in the words `hide wait list` names it by.
        Schedule::Wait { target, repeat } => {
            let when = match target {
                hide_core::waits::WaitTarget::Pr(_) => format!("when {} merges", target.words()),
                hide_core::waits::WaitTarget::Ci(_) => format!("when {} ends", target.words()),
                hide_core::waits::WaitTarget::Branch(_) => {
                    format!("when {} reaches its default branch", target.words())
                }
                hide_core::waits::WaitTarget::Mission(_)
                | hide_core::waits::WaitTarget::Node { .. } => {
                    format!("when {} is done", target.words())
                }
                hide_core::waits::WaitTarget::Run(ask) => {
                    format!(
                        "when {} exits 0, checked every {}",
                        target.words(),
                        ask.every()
                    )
                }
                hide_core::waits::WaitTarget::Memory(_) => format!("when {} frees", target.words()),
            };
            if *repeat {
                format!("{when}, each time")
            } else {
                format!("{when}, once")
            }
        }
    })
}

/// The pause's code, as the core names the reason.
fn pause_code(paused: &Value) -> Option<&'static str> {
    serde_json::from_value::<PauseReason>(paused["reason"].clone())
        .ok()
        .map(PauseReason::code)
}

/// A record with its time on the wall clock beside its milliseconds.
fn record(clock: &Clockface, mut record: Value) -> Value {
    for (field, local) in [
        ("started_at_unix_ms", "started_at"),
        ("ended_at_unix_ms", "ended_at"),
        ("at_unix_ms", "at"),
        ("first_unix_ms", "first"),
        ("last_unix_ms", "last"),
    ] {
        if record.get(field).is_some() {
            record[local] = clock.at(&record[field]);
        }
    }
    record
}

/// An automation as the core's section has it, with what an agent tells the
/// operator: what its schedule reads as, its next time on the machine's wall
/// clock, and, stopped for a person, what to fix (B23).
fn automation(clock: &Clockface, mut item: Value, records: bool) -> Value {
    item["reads_as_text"] = json!(schedule_words(&item["reads_as"]));
    item["next_run_at"] = clock.at(&item["next_run_at_unix_ms"]);
    item["zone"] = json!(clock.name());
    if let Some(code) = item.get("paused").and_then(pause_code) {
        item["fix"] = json!(next_action(code));
    }
    let entries = item["records"].as_array().cloned().unwrap_or_default();
    if records {
        item["records"] = json!(
            entries
                .into_iter()
                .map(|entry| record(clock, entry))
                .collect::<Vec<_>>()
        );
    } else {
        // A list names each automation's newest record only; `show` gives
        // them all.
        item.as_object_mut().map(|item| item.remove("records"));
        item["last_record"] = entries
            .into_iter()
            .next()
            .map(|entry| record(clock, entry))
            .unwrap_or(Value::Null);
    }
    item
}

type Refusal = (String, &'static str);

fn refusal(code: String) -> Refusal {
    let next = next_action(&code);
    (code, next)
}

/// What an answer to a pane of a connected device adds: the automation
/// runs where Hide's core runs, not on the device (D-21).
pub const ON_CORE_MACHINE: &str = "This automation runs on the machine that runs Hide, not on this device: its folder and its runs are there.";

/// A device's pane names a folder of the device, which the core's machine
/// does not have: an automation runs on the core's machine (D-21), so a
/// device's folder is refused rather than read there.
fn device_folder(call: &Call) -> bool {
    let project = |bot: &Option<hide_core::automations::BotRun>| {
        bot.as_ref().is_some_and(|bot| bot.project.is_some())
    };
    match call {
        Call::Add(draft) => draft.folder.is_some() || project(&draft.bot),
        Call::Edit { changes, .. } => {
            matches!(changes.folder, Some(Some(_))) || changes.bot.as_ref().is_some_and(project)
        }
        _ => false,
    }
}

/// The daemon's answer to a pane's call: the core's own, then the
/// automation as it stands after a change, worded for an agent (B9, B10).
/// `from_device` is a pane of a connected device rather than of the core's
/// machine.
pub fn answer(
    core: &crate::core::CoreHandle,
    call: Call,
    from_device: bool,
    caller: &str,
) -> Result<Value, Refusal> {
    if from_device && device_folder(&call) {
        return Err(refusal("automation_folder_on_device".to_owned()));
    }
    let clock = Clockface::here();
    let show = |id: &str| {
        core.automation(Call::Show { id: id.to_owned() })
            .map(|item| automation(&clock, item, true))
            .map_err(refusal)
    };
    match call {
        Call::List => {
            let listed = core.automation(Call::List).map_err(refusal)?;
            let items: Vec<Value> = listed["items"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|item| automation(&clock, item, false))
                .collect();
            Ok(json!({"items": items, "zone": clock.name()}))
        }
        Call::Show { id } => Ok(json!({"automation": show(&id)?})),
        Call::Preview { schedule, name } => {
            let mut preview = core
                .automation(Call::Preview { schedule, name })
                .map_err(refusal)?;
            preview["reads_as_text"] = json!(schedule_words(&preview["reads_as"]));
            preview["next_run_at"] = clock.at(&preview["next_run_at_unix_ms"]);
            Ok(preview)
        }
        Call::Remove { id } => {
            // Named before it goes, so the answer says which one went.
            let name = show(&id)?["name"].clone();
            let removed = core.automation(Call::Remove { id }).map_err(refusal)?;
            Ok(json!({"removed": {
                "id": removed["id"],
                "name": name,
                "records": removed["records"],
            }}))
        }
        // A draft is on the bot's reply, not in the book.
        Call::Add(draft) if draft.draft => core
            .automation_by(Call::Add(draft), caller)
            .map_err(refusal),
        change => {
            let changed = core.automation_by(change, caller).map_err(refusal)?;
            let Some(id) = changed["id"].as_str() else {
                return Err(refusal("automations_unavailable".to_owned()));
            };
            // Read back as the section has it. The change is made either
            // way; a read back that fails says so rather than answer half.
            let read_back =
                show(id).map_err(|_| refusal("automation_changed_unread".to_owned()))?;
            Ok(changed_answer(read_back, &changed, from_device))
        }
    }
}

/// The answer to a change: the automation read back, and what the core's
/// change said beside it.
fn changed_answer(read_back: Value, changed: &Value, from_device: bool) -> Value {
    let mut answer = json!({"automation": read_back});
    if from_device {
        answer["note"] = json!(ON_CORE_MACHINE);
    }
    if let Some(run) = changed.get("run") {
        answer["run"] = run.clone();
    }
    // A run asked for that could not start for a person's reason: the
    // automation stopped, and what to fix is the answer's.
    if let Some(code) = changed["paused"].as_str() {
        answer["paused"] = json!({"code": code, "fix": next_action(code)});
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How a bot automation's run reports, what its brief and its method
    /// hold (round-3 decision 26), where a change the operator asked for
    /// shows, asking before a change the operator did not ask
    /// for, pointing a repeated request at the
    /// automation that does it, and asking about one that found nothing for
    /// long, are one text for every agent, in a bot's thread (Hide Bot's
    /// instructions) and in a pane (`hide automation help`) (round-3
    /// decisions 4, 10, `많아져도 복잡하지 않게`).
    #[test]
    fn a_bot_thread_and_a_pane_are_taught_the_same_report_and_ask_first_lines() {
        let shared: Vec<&str> = HELP
            .lines()
            .filter(|line| {
                line.starts_with("- Ask the operator in the conversation before")
                    || line.starts_with("- A bot automation's run ends with")
                    || line.starts_with("- Before `hide automation add` or `hide automation draft`")
                    || line.starts_with("- A result that starts with `[Automation")
                    || line.starts_with("- A bot automation's `--brief` is the task line")
                    || line.starts_with("- After you change an automation because")
            })
            .collect();
        assert_eq!(shared.len(), 6, "{shared:?}");
        for line in shared {
            assert!(
                hide_desk::INSTRUCTIONS.lines().any(|taught| taught == line),
                "{line}"
            );
        }
    }

    /// Round-3 카드 (S3): `--method-miss` gives the line under a check
    /// method's steps that says when a run counts as not able to check, which
    /// the card's 자세히 shows as its 못 봄 rule; it goes only with `--method`.
    #[test]
    fn a_method_carries_its_miss_rule_and_takes_it_only_beside_a_method() {
        let edit = request(&[
            "edit",
            "a1",
            "--method",
            "Reads the board",
            "--method-step",
            "Open the board",
            "--method-miss",
            "A sign-in page counts as not checked",
        ]);
        let Request::Edit { keeps, .. } = &edit else {
            panic!("{edit:?}")
        };
        assert_eq!(
            keeps.method,
            Some(Some(MethodWords {
                line: "Reads the board".into(),
                steps: vec!["Open the board".into()],
                miss: Some("A sign-in page counts as not checked".into()),
            }))
        );
        let mut call = json!({});
        keeps_json(keeps, &mut call).unwrap();
        assert_eq!(
            call["method"],
            json!({"line": "Reads the board", "steps": ["Open the board"], "miss": "A sign-in page counts as not checked"})
        );
        // Without a miss rule the call names none.
        let Request::Edit { keeps, .. } = request(&["edit", "a1", "--method", "Reads the board"])
        else {
            panic!()
        };
        let mut call = json!({});
        keeps_json(&keeps, &mut call).unwrap();
        assert_eq!(
            call["method"],
            json!({"line": "Reads the board", "steps": []})
        );
        assert_eq!(
            parse(&words(&["edit", "a1", "--method-miss", "A sign-in page"])).unwrap_err(),
            "--method-step and --method-miss go with --method"
        );
    }

    /// A manual run that could not start for a person's reason answers its
    /// code at `paused.code` (the core's `run_now`), which a run in a test
    /// cannot arrange without an agent missing from the account; the edge
    /// prints the moved core's code there in its new spelling.
    #[test]
    fn a_run_that_could_not_start_prints_its_code_where_the_edge_renames_it() {
        let moved = hide_core::automations::MACHINE_CHANGED;
        let changed = json!({"id": "a1", "run": 1, "paused": moved});
        let answer = changed_answer(json!({"id": "a1", "records": []}), &changed, false);
        let printed = crate::cli_answer::line_for(
            &["automation", "run"],
            json!({"ok": true, "value": answer}),
        );
        assert_eq!(
            printed["value"]["paused"]["code"],
            "automation_device_changed"
        );
        assert_eq!(printed["value"]["run"], 1);
    }

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    fn request(line: &[&str]) -> Request {
        match parse(&words(line)).unwrap() {
            AutomationCli::Command(request) => *request,
            AutomationCli::Help => panic!("help"),
        }
    }

    /// A repeating form, as the core keeps it.
    fn read(text: &str) -> Result<Schedule, &'static str> {
        match read_schedule(text)? {
            Asked::Schedule(schedule) => Ok(schedule),
            other => panic!("{text} read as {other:?}"),
        }
    }

    /// mission-104 O-1: the once forms, a date given as itself and one named
    /// from now as that, for the core to read against its own clock.
    #[test]
    fn each_once_form_reads_as_the_core_takes_it() {
        let nine = Clock { hour: 9, minute: 0 };
        assert_eq!(
            read_schedule("once 2026-12-02 09:00"),
            Ok(Asked::Schedule(Schedule::Once {
                date: Day::parse("2026-12-02").unwrap(),
                time: nine
            }))
        );
        assert_eq!(
            read_schedule("Once in 7d 09:00"),
            Ok(Asked::FromNow(FromNow::OnceInDays {
                days: 7,
                time: nine
            }))
        );
        for (text, minutes) in [
            ("once in 3h", 180),
            ("once IN 3H", 180),
            ("once in 30m", 30),
            ("once in 2d", 2880),
        ] {
            assert_eq!(
                read_schedule(text),
                Ok(Asked::FromNow(FromNow::OnceInMinutes { minutes })),
                "{text}"
            );
        }
        assert_eq!(
            read_schedule("once 2026-02-30 09:00"),
            Err("schedule_date_invalid")
        );
        assert_eq!(read_schedule("once 2026-12-02"), Err("schedule_unreadable"));
        assert_eq!(
            read_schedule("once in 3h 09:00"),
            Err("schedule_unreadable")
        );
        assert_eq!(read_schedule("once in 7w"), Err("schedule_unreadable"));
        assert_eq!(read_schedule("once in d"), Err("schedule_unreadable"));
        assert_eq!(
            read_schedule("once in 7d 9am"),
            Err("schedule_time_invalid")
        );
        assert_eq!(
            read_schedule("once in 99999999999m"),
            Err("schedule_once_too_far")
        );
        assert_eq!(
            read_schedule("once in 4000000d"),
            Err("schedule_once_too_far")
        );
        assert_eq!(
            hide_core::automations::ONCE_HORIZON_DAYS,
            366,
            "the guide and the refusal say 366 days"
        );
        assert!(HELP.contains("366 days"));
        assert_eq!(
            schedule_words(&json!({"kind": "once", "date": "2026-12-02", "time": "09:00"})),
            Some("once on Wed 2026-12-02 at 09:00".into())
        );
    }

    #[test]
    fn each_schedule_form_reads_as_the_core_choice() {
        let nine = Clock { hour: 9, minute: 0 };
        assert_eq!(read("daily 09:00"), Ok(Schedule::Daily { time: nine }));
        assert_eq!(
            read("Weekdays 09:00"),
            Ok(Schedule::Weekdays { time: nine })
        );
        assert_eq!(
            read("weekly mon, Thu 09:00"),
            Ok(Schedule::Weekly {
                days: vec![Weekday::Mon, Weekday::Thu],
                time: nine
            })
        );
        assert_eq!(
            read("every 3h 09:00"),
            Ok(Schedule::EveryHours {
                hours: 3,
                time: nine
            })
        );
        assert_eq!(
            read("every 15m"),
            Ok(Schedule::EveryMinutes { minutes: 15 })
        );
        assert_eq!(
            read("cron 0 9 * * 1-5"),
            Ok(Schedule::Cron {
                expr: "0 9 * * 1-5".into()
            })
        );
        // What the words cannot say is refused here; what may not run is
        // the core's to refuse, with its own reason.
        assert_eq!(read("daily 9am"), Err("schedule_time_invalid"));
        assert_eq!(read("hourly"), Err("schedule_unreadable"));
        assert_eq!(read("weekly someday 09:00"), Err("schedule_unreadable"));
        assert_eq!(read("every 3 09:00"), Err("schedule_unreadable"));
        // Every N minutes counts from the hour and takes no time.
        assert_eq!(read("every 15m 09:00"), Err("schedule_unreadable"));
        assert_eq!(read("every 1 5m"), Err("schedule_unreadable"));
        assert_eq!(read("every m"), Err("schedule_unreadable"));
        assert_eq!(read("every 900m"), Err("schedule_minutes_out_of_range"));
        assert_eq!(read("cron"), Err("schedule_unreadable"));
        assert_eq!(
            read("weekly 09:00"),
            Ok(Schedule::Weekly {
                days: vec![],
                time: nine
            })
        );
        assert_eq!(
            read("every 30h 09:00"),
            Ok(Schedule::EveryHours {
                hours: 30,
                time: nine
            })
        );
    }

    #[test]
    fn add_takes_the_agent_as_spawn_names_it() {
        assert_eq!(
            request(&[
                "add",
                "--name",
                "이슈 정리",
                "--brief",
                "새 이슈를 정리해\n라벨도 붙여",
                "--schedule",
                "daily 09:00",
                "--kind",
                "claude",
                "--model",
                "opus",
                "--effort",
                "high",
            ]),
            Request::Add {
                name: "이슈 정리".into(),
                task: "새 이슈를 정리해\n라벨도 붙여".into(),
                schedule: Some("daily 09:00".into()),
                wait: None,
                runs: Runs::Agent {
                    agent: Agent {
                        kind: "claude".into(),
                        profile: None,
                        model: Some("opus".into()),
                        effort: Some("high".into()),
                    },
                    folder: None,
                    worktree: false,
                },
                run_now: false,
                keeps: Keeps::default(),
                draft: false,
            }
        );
        let base = [
            "add",
            "--name",
            "n",
            "--brief",
            "t",
            "--schedule",
            "daily 09:00",
        ];
        assert!(parse(&words(&base)).is_err(), "no --kind");
        let mut worktree = base.to_vec();
        worktree.extend(["--kind", "codex", "--worktree"]);
        assert!(parse(&words(&worktree)).is_err(), "--worktree alone");
        let mut model_only = base.to_vec();
        model_only.extend(["--model", "opus"]);
        assert!(
            parse(&words(&model_only)).is_err(),
            "--model without --kind"
        );
    }

    /// A bot automation names its bot, the agent its posts take and its
    /// project, and the core's call carries them as the bot's picks, never
    /// as an agent run's agent and folder (PRD bot-automation B7).
    #[test]
    fn bot_names_the_bot_its_picks_and_its_project() {
        let base = [
            "add",
            "--name",
            "n",
            "--brief",
            "t",
            "--schedule",
            "daily 09:00",
            "--bot",
            "triage",
        ];
        let mut picked = base.to_vec();
        picked.extend(["--kind", "codex", "--model", "gpt-5"]);
        let call = call_json(&request(&picked)).unwrap();
        assert_eq!(
            call["bot"],
            json!({"id": "triage", "agent": {"agent": "codex", "model": "gpt-5", "effort": null}})
        );
        assert!(
            call.get("agent").is_none()
                && call.get("folder").is_none()
                && call.get("worktree").is_none()
        );
        assert_eq!(
            call_json(&request(&base)).unwrap()["bot"],
            json!({"id": "triage"})
        );
        // A day that is no day is refused with the core's reason, which
        // says how to write one.
        let mut dated = base.to_vec();
        dated.extend(["--until", "2026-13-40"]);
        assert_eq!(call_json(&request(&dated)), Err("automation_until_invalid"));
        assert!(next_action("automation_until_invalid").contains("YYYY-MM-DD"));
        // Which kinds Hide Bot talks with is the core's to say, since a
        // definition file adds one while Hide runs (mission-164): any kind
        // of the right shape is sent, one a file adds among them, and only
        // text that is no kind at all is refused before it is.
        for kind in ["hermes", "my-agent"] {
            let mut added = base.to_vec();
            added.extend(["--kind", kind]);
            assert_eq!(
                call_json(&request(&added)).unwrap()["bot"]["agent"]["agent"],
                kind
            );
        }
        let mut unknown = base.to_vec();
        unknown.extend(["--kind", "No Such Agent"]);
        assert_eq!(
            call_json(&request(&unknown)),
            Err("automation_agent_unknown"),
            "text that is no agent kind"
        );
        // A bot's pick names its profile by name too (mission-132).
        let mut profiled = base.to_vec();
        profiled.extend(["--kind", "claude", "--profile", "work"]);
        assert_eq!(
            call_json(&request(&profiled)).unwrap()["bot"]["agent"],
            json!({"agent": "claude", "profile": "work", "model": null, "effort": null})
        );
        let mut worktree = base.to_vec();
        worktree.extend(["--repo", "/p", "--worktree"]);
        assert!(
            parse(&words(&worktree)).is_err(),
            "--worktree is an agent run's"
        );
        assert_eq!(
            call_json(&request(&["edit", "a", "--no-bot", "--kind", "claude"])).unwrap()["bot"],
            Value::Null
        );
        assert!(
            parse(&words(&["edit", "a", "--no-bot"])).is_err(),
            "--no-bot names the agent"
        );
        assert!(
            parse(&words(&[
                "edit", "a", "--bot", "b", "--no-bot", "--kind", "claude"
            ]))
            .is_err()
        );
    }

    /// A bot automation's 언제 as a wait (mission-169): each `--wait-…`
    /// names the target `hide wait` would, sent as the core's
    /// `Schedule::Wait`; a wait beside a schedule, a second target, and
    /// `--ci`, `--node`, `--every`, `--timeout` or `--repeat` without what
    /// they go with are refused before anything is sent.
    #[test]
    fn a_wait_takes_the_schedules_place_with_the_target_hide_wait_names() {
        let base = ["add", "--name", "n", "--brief", "t", "--bot", "hobot"];
        let with = |more: &[&'static str]| -> Vec<&'static str> {
            let mut all = base.to_vec();
            all.extend_from_slice(more);
            all
        };
        let sent = |more: &[&'static str]| {
            call_json(&request(&with(more))).map(|call| call["schedule"].clone())
        };
        assert_eq!(
            sent(&["--wait-pr", "#4139"]),
            Ok(json!({"kind": "wait", "target": {"pr": 4139}}))
        );
        assert_eq!(
            sent(&["--wait-pr", "4139", "--ci", "--repeat"]),
            Ok(json!({"kind": "wait", "target": {"ci": 4139}, "repeat": true}))
        );
        assert_eq!(
            sent(&["--wait-branch", "feat/x"]),
            Ok(json!({"kind": "wait", "target": {"branch": "feat/x"}}))
        );
        assert_eq!(
            sent(&["--wait-mission", "mission-170", "--node", "core"]),
            Ok(
                json!({"kind": "wait", "target": {"node": {"mission": "mission-170", "node": "core"}}})
            )
        );
        assert_eq!(
            sent(&["--wait-run", "node check.js", "--every", "30m", "--repeat"]),
            Ok(json!({
                "kind": "wait",
                "target": {"run": {"command": "node check.js", "every_secs": 1800, "timeout_secs": 300}},
                "repeat": true,
            }))
        );
        let edit = call_json(&request(&["edit", "k3x9a2", "--wait-run", "true"])).unwrap();
        assert_eq!(edit["schedule"]["target"]["run"]["command"], "true");
        for refused in [
            &["--wait-pr", "1", "--schedule", "daily 09:00"][..],
            &["--wait-pr", "1", "--wait-branch", "b"],
            &["--wait-pr", "pr-1"],
            &["--ci"],
            &["--wait-branch", "b", "--ci"],
            &["--node", "core"],
            &["--every", "1m"],
            &["--wait-pr", "1", "--timeout", "1m"],
            &["--repeat"],
            &["--wait-run", "true", "--every", "5s"],
            &["--wait-branch", "-x"],
        ] {
            assert!(parse(&words(&with(refused))).is_err(), "{refused:?}");
        }
        // Neither a schedule nor a wait: the core refuses it
        // (`automation_schedule_missing`), naming both.
        let none = call_json(&request(&base)).unwrap();
        assert!(none.get("schedule").is_none(), "{none}");
    }

    #[test]
    fn edit_names_what_changes_and_nothing_else() {
        assert_eq!(
            request(&["edit", "k3x9a2", "--no-repo", "--no-worktree"]),
            Request::Edit {
                id: "k3x9a2".into(),
                name: None,
                task: None,
                schedule: None,
                wait: None,
                agent: None,
                folder: Some(None),
                worktree: Some(false),
                bot: None,
                keeps: Keeps::default(),
            }
        );
        assert!(parse(&words(&["edit", "k3x9a2"])).is_err());
        assert!(parse(&words(&["edit", "a", "--repo", "/p", "--no-repo"])).is_err());
        assert!(parse(&words(&["edit", "a", "--worktree", "--no-worktree"])).is_err());
        assert!(parse(&words(&["show"])).is_err());
        assert!(parse(&words(&["show", "a", "b"])).is_err());
        assert!(parse(&words(&["run", "-a"])).is_err());
        assert!(parse(&words(&["list", "a"])).is_err());
        assert!(parse(&words(&["pause", "a", "--now"])).is_err());
    }

    #[test]
    fn an_edit_sends_only_its_changes_and_null_for_its_own_folder() {
        let call = call_json(&request(&["edit", "a", "--no-repo"])).unwrap();
        assert_eq!(call, json!({"call": "edit", "id": "a", "folder": null}));
        let parsed = from_wire(&call).unwrap();
        let Call::Edit { changes, .. } = parsed else {
            panic!("an edit")
        };
        assert_eq!(changes.folder, Some(None));
        assert!(changes.name.is_none() && changes.schedule.is_none());
    }

    #[test]
    fn every_command_sends_a_call_the_core_reads() {
        for line in [
            &[
                "add",
                "--name",
                "n",
                "--brief",
                "t",
                "--schedule",
                "weekly mon 09:00",
                "--kind",
                "claude",
                "--run-now",
            ][..],
            &[
                "edit",
                "n",
                "--schedule",
                "cron 0 9 * * 1-5",
                "--kind",
                "codex",
                "--effort",
                "high",
            ],
            &["list"],
            &["show", "n"],
            &["run", "n"],
            &["pause", "n"],
            &["resume", "n"],
            &["mark-read", "n", "--json"],
            &["remove", "n"],
            &["preview", "--schedule", "every 2h 08:30"],
        ] {
            let call = call_json(&request(line)).unwrap();
            assert!(from_wire(&call).is_some(), "{line:?}: {call}");
        }
        // A window's own events are not a pane's.
        for event in [
            json!({"call": "seen", "id": "n"}),
            json!({"call": "look_seen", "id": "n", "run": 1}),
            json!({"call": "run_stop", "id": "n", "run": 1}),
            json!({"call": "run_open", "id": "n", "run": 1}),
            json!({"call": "run_viewing", "id": "n", "run": 1, "on": true}),
            json!({"call": "run_result_open", "id": "n", "run": 1, "key": "k"}),
        ] {
            assert!(from_wire(&event).is_none(), "{event}");
        }
    }

    #[test]
    fn a_schedule_that_cannot_be_read_says_how_to_write_one() {
        let refused = call_json(&request(&["preview", "--schedule", "every morning"]));
        assert_eq!(refused, Err("schedule_unreadable"));
        assert!(next_action("schedule_unreadable").contains("\"cron 0 9 * * 1-5\""));
        // Every reason the core gives for a schedule has its own sentence.
        for code in [
            "schedule_too_often",
            "schedule_minutes_out_of_range",
            "schedule_cron_invalid",
            "schedule_never",
            "schedule_time_invalid",
            "schedule_days_missing",
            "schedule_hours_out_of_range",
            "schedule_date_invalid",
            "schedule_once_past",
            "schedule_once_too_far",
            "automation_done",
        ] {
            assert_ne!(
                next_action(code),
                crate::cli::request_next_action(code),
                "{code}"
            );
        }
    }

    #[test]
    fn the_schedule_reads_in_plain_words() {
        assert_eq!(
            schedule_words(&json!({"kind": "weekly", "days": ["mon", "thu"], "time": "09:00"})),
            Some("every mon, thu at 09:00".into())
        );
        assert_eq!(
            schedule_words(&json!({"kind": "every_hours", "hours": 3, "time": "09:30"})),
            Some("every 3 hours from 09:30".into())
        );
        assert_eq!(
            pause_code(&json!({"reason": "login_expired"})),
            Some("automation_login_expired")
        );
        assert_eq!(pause_code(&json!({"reason": "someday"})), None);
    }

    /// Every reason an automation stops for, and every refusal of an
    /// automation as written, has its own sentence, not the fallback for a
    /// daemon that could not be reached.
    #[test]
    fn every_stop_and_refusal_has_its_own_sentence() {
        use PauseReason::*;
        let reasons = [
            Operator,
            LoginExpired,
            FolderMissing,
            AgentMissing,
            FolderDetached,
            MachineChanged,
            FolderInRepository,
            BotDeleted,
            ThreadDeleted,
            Unchecked,
        ];
        // A reason the core adds fails to compile here until it is listed.
        for reason in reasons {
            match reason {
                Operator | LoginExpired | FolderMissing | AgentMissing | FolderDetached
                | MachineChanged | FolderInRepository | BotDeleted | ThreadDeleted | Unchecked => {}
            }
        }
        let codes = reasons.iter().map(|reason| reason.code()).chain(
            crate::cli_contract::AUTOMATION_DRAFT_REFUSALS
                .iter()
                .copied(),
        );
        for code in codes {
            assert_ne!(
                next_action(code),
                crate::cli::request_next_action(code),
                "{code} has no sentence of its own"
            );
        }
    }

    /// From a device's pane, a folder is the device's, so it is refused;
    /// its own folder, or a move back to it, is not (D-21).
    #[test]
    fn a_device_pane_names_no_folder() {
        let call = |line: &[&str]| from_wire(&call_json(&request(line)).unwrap()).unwrap();
        let add = [
            "add",
            "--name",
            "n",
            "--brief",
            "t",
            "--schedule",
            "daily 09:00",
            "--kind",
            "claude",
        ];
        assert!(!device_folder(&call(&add)));
        let mut with_folder = add.to_vec();
        with_folder.extend(["--repo", "/"]);
        assert!(device_folder(&call(&with_folder)));
        assert!(device_folder(&call(&["edit", "n", "--repo", "/"])));
        assert!(!device_folder(&call(&["edit", "n", "--no-repo"])));
        assert!(!device_folder(&call(&["edit", "n", "--name", "m"])));
        // A bot's project is a folder of the core's machine too (letter-56062 3).
        let bot = [
            "add",
            "--name",
            "n",
            "--brief",
            "t",
            "--schedule",
            "daily 09:00",
            "--bot",
            "b1",
        ];
        assert!(!device_folder(&call(&bot)));
        let mut with_project = bot.to_vec();
        with_project.extend(["--repo", "/"]);
        assert!(device_folder(&call(&with_project)));
        assert!(device_folder(&call(&[
            "edit", "n", "--bot", "b1", "--repo", "/"
        ])));
        // `--repo` with `--bot` names the bot's project once, not the agent's folder too.
        let edit = call_json(&request(&["edit", "n", "--bot", "b1", "--repo", "/"])).unwrap();
        assert!(
            edit.get("folder").is_none() && edit["bot"]["project"].is_string(),
            "{edit}"
        );
    }

    #[test]
    fn a_task_past_the_cap_is_refused_with_the_core_reason() {
        let long = "x".repeat(hide_core::delivery::BODY_LIMIT + 1);
        let line = [
            "add",
            "--name",
            "n",
            "--brief",
            long.as_str(),
            "--schedule",
            "daily 09:00",
            "--kind",
            "claude",
        ];
        assert_eq!(call_json(&request(&line)), Err("automation_task_too_long"));
    }
}
