//! Participant registration and child creation use the daemon's same durable
//! store and pane capability as the mailbox.
use crate::env::Env;
use hide_core::{coordination::Command, delivery::Command as Delivery};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

pub const USAGE: &str = "hide agent register [--check] [--device <device id>] --host-scope <scope> --session <session> --instance <terminal> --name <name> --pane <pane> [--parent <id>] [--project <path>]\nhide agent list [--live | --all] [--device <device id>]\nhide agent show <id|name|pane|here>\nhide agent read <agent> [--lines <n>] [--json]\nhide agent ask-human <auth|permission> <where>\nhide agent ask-human --clear\nhide agent adopt <id>\nhide agent end <id> [--actor <id>] [--keep-pane]\nhide agent sleep <id> [--actor <id>]\nhide agent switch <id> --profile <name> [--actor <id>]\nhide agent archive <id> [--actor <id>]\nhide agent catalog [--device <device id>]\nhide agent profile list|add|edit|default|remove|reinstall … (hide agent profile --help)\nhide agent spawn [--parent <here|id>] [--device <device id>] [--beside | --group <name>] --name <name> (--intent <key> | --plan-node <key>) --kind <kind> [--repo <path> [--branch <branch> [--path <path>]]] [--profile <name>] [--model <model>] [--effort <effort>] [--brief <text> | --brief-file <path>] [-- <native args>]";

pub const SPAWN_HELP: &str = "hide agent spawn [--parent <here|id>] [--device <device id>] [--beside | --group <name>] --name <name> (--intent <key> | --plan-node <key>) --kind <kind> [--repo <path> [--branch <branch> [--path <path>]]] [--profile <name>] [--model <model>] [--effort <effort>] [--brief <text> | --brief-file <path>] [-- <native args>]

Choose whom to start from the operator's list:
  hide agent catalog answers it as candidates: each row's agent, profile, model, effort and what it is for.
  Take the row whose purpose fits the work, unless the operator named the agent or model. It is a reference,
  not a limit: choose outside it when no row fits.

Choose the model and effort with --model and --effort, not after --:
  Hide starts the agent with them and starts it with them again whenever it wakes, forks or reopens the agent.
  Native arguments after -- reach this start only; a restart resumes the conversation without them.

Choose the agent's profile with --profile <name>, a profile of that agent on the machine it starts on:
  Without it the agent runs with your own profile when you are the same agent on the same machine,
  else with the agent's default profile there. Every wake, fork and reopen runs it with the same profile.
  A profile the machine does not list, or that was removed, is refused with profile_gone; --profile default
  names the agent's built-in default.

Give the agent its brief with --brief <text> or --brief-file <path> (at most 16 KiB):
  Hide starts the agent and submits the brief as its first prompt once the agent takes input,
  and records the same text as a delivered letter under the spawn's intent, so the agent starts on it
  without anyone typing and a later wake finds it. A mission node's worker (an intent of the form
  <mission-id>:<node-key>) needs one; without it the spawn is refused with mission_brief_missing.
  Running the same command again never submits the brief twice.

Hand a step of your own plan to the agent with --parent here --plan-node <key> instead of --intent:
  Hide makes the intent from your plan, the step and its attempt, and the step shows the agent on your plan's map.
  The step's earlier steps must be done or dropped, the plan must not wait for the operator's review, and
  your plans' children that have not ended or gone to sleep number at most 3. Running the same command again
  returns the same agent while it works; after it sent block or its pane closed, the same command hands the
  step to a new agent. An agent a plan or a mission started cannot start agents. See hide task help.

Choose where the agent works with --repo and --branch:
  In a Git project the agent works in its own worktree: --repo names the repository and --branch the branch
  it has out there (a new branch makes a new worktree, at --path when given). They are required there, but a
  mission node's worker may leave out --repo: it works in the repository its node names.
  In a plain folder leave out both for your own folder, or give --repo alone for an existing folder on the
  target computer (including --device). Hide opens an unlisted folder inside home as a temporary project
  while it is in use. It never creates a missing folder. A person must add a folder outside home first.
  In Add a project select this computer or the target SSH device. For a paired computer add it there.
  For a paired computer update Hide there if asked. A Git project without a branch is spawn_repo_required.

Choose responsibility when spawning:
  With --parent here (or your own id): delegate work you will supervise.
    The child belongs to you, appears below you, and starts an automatic watch.
  Without --parent: hand work off to the operator as an independent root.
    The operator handles its questions and completion; no automatic watch starts.
    One exception: a handed-off mission Conductor whose raises stand unsettled is reported to you
    first, with one letter, and reaches the operator 20 minutes later (hide mission help).

Choose where the agent opens:
  Without --beside it opens in a tab of its own.
  With --beside it opens in your tab, in the right half of your pane, and stays there.
    It is the operator's to watch, so it takes no --parent: one that asks for both is refused.
    Only for your own checkout: --repo and --branch (and --path) must name the checkout you work in,
    or, in a plain folder, both are left out.
    A spawn that would work in another worktree or branch, or on another device, is refused before
    anything is created; run it again without --beside to open it in a new tab.
  With --group <name> its tab goes in the sidebar group of that name in the checkout it works in,
    made when missing, so an agent respawned every day lands in the group made for it.
    Not with --beside, which opens it in your tab, nor with --parent, whose child is drawn under you.
    Later moves of the tab are the operator's.
Neither changes the current screen or keyboard focus.
The origin field records who spawned the agent in both modes; it grants no authority.
Use delegation for work you will collect and report, and handoff for independent work the operator will handle.
Responsibility cannot be transferred while the parent is alive (if a parent ends with no successor, another agent of the same project can adopt its child with hide agent adopt <id>); reusing an intent with another mode is refused.

Start the agent on a connected device with --device <device id>, from the machine that runs Hide:
  The id is the device_id `hide checkout show` and `hide agent list` print for agents there.
  --repo and --path are then paths on that device. Your own id, or no --device, starts the agent here.
  An agent running on a device cannot use --device: it is refused with device_not_permitted.
  A device id that is unknown or not connected, a repository missing on the device or an agent not installed there is refused before anything is created.
  Reusing an intent with another machine is refused; running the same command again returns the same agent.";

/// A parsed `hide agent` command, and the file its brief is read from when
/// it runs: the file is the caller's and is read in its account, after the
/// arguments were admitted and before the daemon is asked.
#[derive(Debug, Eq, PartialEq)]
pub struct Parsed {
    pub command: Delivery,
    pub brief_file: Option<String>,
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<Parsed, String> {
    let verb = args.next().ok_or(USAGE)?.as_str();
    let mut flags = BTreeMap::new();
    let mut check = false;
    let mut beside = false;
    let mut keep_pane = false;
    let mut clear = false;
    let mut live = false;
    let mut all = false;
    let mut words: Vec<String> = Vec::new();
    let mut id = None;
    let mut native = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => {}
            "--check" if verb == "register" && !check => check = true,
            "--beside" if verb == "spawn" => {
                if beside {
                    return Err("--beside is given twice".into());
                }
                beside = true;
            }
            "--keep-pane" if verb == "end" => {
                if keep_pane {
                    return Err("--keep-pane is given twice".into());
                }
                keep_pane = true;
            }
            "--live" if verb == "list" => {
                if live {
                    return Err("--live is given twice".into());
                }
                live = true;
            }
            "--all" if verb == "list" => {
                if all {
                    return Err("--all is given twice".into());
                }
                all = true;
            }
            "--clear" if verb == "ask-human" => {
                if clear {
                    return Err("--clear is given twice".into());
                }
                clear = true;
            }
            "--" if verb == "spawn" => {
                native.extend(args.cloned());
                break;
            }
            flag if flag.starts_with("--") => {
                let allowed = match verb {
                    "register" => [
                        "--device",
                        "--host-scope",
                        "--session",
                        "--instance",
                        "--name",
                        "--pane",
                        "--parent",
                        "--project",
                    ]
                    .as_slice(),
                    "spawn" => [
                        "--parent",
                        "--device",
                        "--name",
                        "--intent",
                        "--plan-node",
                        "--kind",
                        "--repo",
                        "--branch",
                        "--path",
                        "--profile",
                        "--model",
                        "--effort",
                        "--brief",
                        "--brief-file",
                        "--group",
                    ]
                    .as_slice(),
                    "end" => ["--actor"].as_slice(),
                    "list" => ["--device"].as_slice(),
                    _ => &[],
                };
                if flags.contains_key(flag) {
                    return Err(format!("{flag} is given twice"));
                }
                if !allowed.contains(&flag) {
                    return Err(format!("unknown flag for hide agent {verb}: {flag}"));
                }
                let value = args
                    .next()
                    .filter(|value| {
                        !value.is_empty()
                            && !value.starts_with("--")
                            // A brief is prose with line breaks; every other
                            // value is one line.
                            && (flag == "--brief" || !value.chars().any(char::is_control))
                    })
                    .ok_or(USAGE)?
                    .clone();
                flags.insert(flag.to_owned(), value);
            }
            _ if matches!(verb, "show" | "end" | "adopt") && id.is_none() => id = Some(arg.clone()),
            // The kind, then the place, which may be several words.
            _ if verb == "ask-human" => words.push(arg.clone()),
            _ => return Err(USAGE.into()),
        }
    }
    let mut take = |name: &str| {
        flags
            .remove(name)
            .ok_or_else(|| format!("{name} is required"))
    };
    let command = match verb {
        "register" => {
            let host_scope = take("--host-scope")?;
            let session = take("--session")?;
            if !hide_core::delivery::valid_session(&session) {
                return Err(format!(
                    "--session takes a native session id or session file path of at most {} bytes that does not start with -",
                    hide_core::delivery::SESSION_LIMIT
                ));
            }
            let instance = take("--instance")?;
            let name = take("--name")?;
            let pane = take("--pane")?;
            Command::Register {
                check,
                machine: flags.remove("--device"),
                host_scope,
                session,
                instance,
                name,
                pane,
                parent: flags.remove("--parent"),
                project: flags.remove("--project"),
            }
        }
        "spawn" => {
            let name = take("--name")?;
            // A plan step's intent is the core's to make from the plan, the
            // step and its attempt (PRD hide-plan-delegate B1).
            let plan_node = take("--plan-node").ok();
            if plan_node
                .as_deref()
                .is_some_and(|key| key.starts_with('-') || !hide_core::dag::valid_key(key))
            {
                return Err("--plan-node takes a step key of your plan".into());
            }
            let intent = match (&plan_node, take("--intent").ok()) {
                (Some(_), Some(_)) => return Err("Give --intent or --plan-node, not both".into()),
                (Some(_), None) => "plan".to_owned(),
                (None, Some(intent)) => intent,
                (None, None) => return Err("--intent is required".into()),
            };
            let kind = take("--kind")?;
            // A plain folder's agent works in the folder, on no branch: both
            // left out name the caller's own (with-hide/hide#2479).
            // A mission node's worker may leave out --repo: its node names
            // its repository (PRD mission-multi-repo B-6); any other spawn on
            // a branch without one is refused by the core
            // (spawn_repo_required).
            let repo = take("--repo").ok();
            let branch = take("--branch").ok();
            if branch.is_none() && flags.contains_key("--path") {
                return Err("--path names the folder of a new worktree on --branch; give --repo and --branch too".into());
            }
            let brief = flags.remove("--brief");
            let brief_file = flags.remove("--brief-file");
            if brief.is_some() && brief_file.is_some() {
                return Err("Give --brief or --brief-file, not both".into());
            }
            let brief = brief.map(checked_brief).transpose()?;
            let group = flags.remove("--group");
            if group.is_some() && beside {
                return Err("Give --group or --beside, not both: --beside opens the agent in your own tab".into());
            }
            if group.is_some() && flags.contains_key("--parent") {
                return Err("Give --group or --parent, not both: a child with --parent is drawn under its parent".into());
            }
            return Ok(Parsed {
                brief_file,
                command: Delivery::Agents {
                    command: Command::Spawn {
                        mission: None,
                        plan_node,
                        plan: None,
                        pick: None,
                        brief,
                        parent: flags.remove("--parent"),
                        machine: flags.remove("--device"),
                        name,
                        intent,
                        kind,
                        repo,
                        branch,
                        path: flags.remove("--path"),
                        args: native,
                        launch: hide_agent_adapter::LaunchChoice {
                            model: flags.remove("--model"),
                            effort: flags.remove("--effort"),
                        },
                        // Only Hide's own identity gives a task; no flag names one.
                        task: None,
                        beside,
                        group,
                        profile: flags.remove("--profile"),
                    },
                },
            });
        }
        // The live agents by default; `--live` names the default, and
        // `--all` adds the ended ones. The wire keeps `live`, which every
        // core of 1.2.13 reads, so an older core still answers the default.
        "list" if live && all => {
            return Err("hide agent list takes --live or --all, not both".into());
        }
        "list" => Command::List {
            live: !all,
            machine: flags.remove("--device"),
        },
        // The core judges the kind and the place, so its refusals say what
        // to do (`human_kind_unknown`, `human_place_required`).
        "ask-human" if clear => {
            if !words.is_empty() {
                return Err("hide agent ask-human --clear takes nothing else".into());
            }
            Command::AskHumanClear
        }
        "ask-human" => match <[String; 2]>::try_from(words) {
            Ok([kind, place]) => Command::AskHuman { kind, place },
            Err(words) if words.len() > 2 => {
                return Err("hide agent ask-human takes the kind and one place; quote a place of several words".into());
            }
            Err(_) => return Err("hide agent ask-human needs the kind (auth or permission) and where the person acts, or --clear".into()),
        },
        "show" => Command::Show {
            id: id.ok_or(USAGE)?,
        },
        "end" => Command::End {
            id: id.ok_or(USAGE)?,
            actor: flags.remove("--actor"),
            keep_pane,
        },
        "adopt" => Command::Adopt {
            id: id.ok_or(USAGE)?,
        },
        _ => return Err(USAGE.into()),
    };
    Ok(Parsed {
        command: Delivery::Agents { command },
        brief_file: None,
    })
}

/// `hide agent sleep|archive <id> [--actor <id>]`: the registration to act
/// on and the caller's own registration when it names one.
pub fn parse_id_and_actor(args: &[String]) -> Result<(String, Option<String>), String> {
    let value = |value: &String| {
        (!value.is_empty() && !value.starts_with("--") && !value.chars().any(char::is_control))
            .then(|| value.clone())
    };
    match args {
        [id] => value(id).map(|id| (id, None)),
        [id, flag, actor] | [flag, actor, id] if flag == "--actor" => value(id)
            .zip(value(actor))
            .map(|(id, actor)| (id, Some(actor))),
        _ => None,
    }
    .ok_or_else(|| USAGE.to_owned())
}

/// Runs `hide agent sleep`, printed in the same envelope as every `hide
/// agent` answer.
pub fn run_sleep(env: &Env, id: String, actor: Option<String>) -> Result<(), String> {
    run_action(env, "agent_sleep", &id, actor.as_deref())
}

/// `hide agent switch <id> --profile <name> [--actor <id>]`: the registration
/// to move, the profile of its agent it goes on in (with-hide/hide#3359), and
/// the caller's own registration when it names one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwitchCli {
    pub id: String,
    pub profile: String,
    pub actor: Option<String>,
}

/// Reads `hide agent switch`'s words after `switch`, in any order.
pub fn parse_switch(args: &[String]) -> Result<SwitchCli, String> {
    let value = |value: &String| {
        (!value.is_empty()
            && value.len() <= 256
            && !value.starts_with("--")
            && !value.chars().any(char::is_control))
        .then(|| value.clone())
    };
    let (mut id, mut profile, mut actor) = (None, None, None);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        let slot = match word.as_str() {
            "--profile" => &mut profile,
            "--actor" => &mut actor,
            _ => {
                if id.is_some() {
                    return Err(USAGE.to_owned());
                }
                id = Some(value(word).ok_or_else(|| USAGE.to_owned())?);
                continue;
            }
        };
        if slot.is_some() {
            return Err(USAGE.to_owned());
        }
        *slot = Some(
            words
                .next()
                .and_then(value)
                .ok_or_else(|| USAGE.to_owned())?,
        );
    }
    Ok(SwitchCli {
        id: id.ok_or_else(|| USAGE.to_owned())?,
        profile: profile.ok_or_else(|| USAGE.to_owned())?,
        actor,
    })
}

/// How long `hide agent switch` waits for the conversation to open: the
/// agent's own quit, the copy and a start's own wait, each bounded in the
/// core. Past it the answer says the move still runs.
const SWITCH_WAIT: Duration = Duration::from_secs(300);
/// How often it asks.
const SWITCH_POLL: Duration = Duration::from_millis(500);

/// Runs `hide agent switch`, printed in the same envelope as every `hide
/// agent` answer once the conversation is open on the profile or the move
/// failed.
#[allow(clippy::disallowed_methods)] // a bounded production wait: the daemon answers each question at once
pub fn run_switch(env: &Env, cli: SwitchCli) -> Result<(), String> {
    let result = (|| {
        let deadline = Instant::now() + SWITCH_WAIT;
        let mut check = false;
        loop {
            // A pane's credential ends with the request it was made for.
            let mut credential = crate::workspace_cli::Credential::acquire(env)?;
            let answer = crate::workspace_cli::request_agent_switch(
                &mut credential,
                &cli.id,
                cli.actor.as_deref(),
                &cli.profile,
                check,
            )?;
            if answer["result"]["state"] != "switching" || Instant::now() >= deadline {
                return Ok(answer);
            }
            check = true;
            std::thread::sleep(SWITCH_POLL);
        }
    })();
    print_answer(result)
}

/// Runs `hide agent archive`, printed in the same envelope as every `hide
/// agent` answer.
pub fn run_archive(env: &Env, id: String, actor: Option<String>) -> Result<(), String> {
    run_action(env, "agent_archive", &id, actor.as_deref())
}

fn run_action(env: &Env, action: &str, id: &str, actor: Option<&str>) -> Result<(), String> {
    let result = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        crate::workspace_cli::request_agent_action(&mut credential, action, id, actor)
    })();
    print_answer(result)
}

/// Reads the brief `--brief-file` names, in the caller's own account, and
/// refuses it before the daemon is asked when it cannot be read, is blank or
/// is past a letter's body limit.
pub fn read_brief_file(path: &str) -> Result<String, String> {
    let brief = std::fs::read_to_string(path)
        .map_err(|error| format!("--brief-file {path} could not be read: {error}"))?;
    checked_brief(brief)
}

/// A brief that is not blank and fits a letter's body.
fn checked_brief(brief: String) -> Result<String, String> {
    if brief.trim().is_empty() {
        return Err("The brief is blank".into());
    }
    if brief.len() > hide_core::delivery::BODY_LIMIT {
        return Err(format!(
            "The brief is {} bytes; a brief holds at most {} bytes",
            brief.len(),
            hide_core::delivery::BODY_LIMIT
        ));
    }
    Ok(brief)
}

/// Puts the brief read from its file into the spawn it was parsed for.
pub fn with_brief(mut command: Delivery, brief: String) -> Delivery {
    if let Delivery::Agents {
        command: Command::Spawn { brief: slot, .. },
    } = &mut command
    {
        *slot = Some(brief);
    }
    command
}

pub fn run(env: &Env, command: Delivery) -> Result<(), String> {
    let command = with_wire_paths(command)?;
    let result = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        crate::workspace_cli::request_delivery(&mut credential, command, env.caller_pane())
    })();
    print_answer(result)
}

/// A spawn's `--repo` and `--path` as this machine spells the folders they
/// name, as `hide diff open` sends its path. Whether a mission's spawn is in
/// the mission's project is read from Git on the machine whatever the
/// spelling (with-hide/hide#2634), but the rest of a spawn reads the text:
/// the project row a plain folder is found by (`Runtime::spawn_place`), the
/// caller's own registration's project, a `--beside` spawn's match with the
/// caller's checkout, and the reserved intent, which is the same spawn only
/// with the same `--repo`. So `C:\repo`, `c:/repo` and `repo/.` go out as the
/// one spelling the core lists the folder by. A path on the device
/// `--device` names is that device's to spell and goes as given, the
/// caller's own device id included, since only a call to the core says
/// which id is this machine's.
fn with_wire_paths(mut command: Delivery) -> Result<Delivery, String> {
    if let Delivery::Agents {
        command:
            Command::Spawn {
                machine: None,
                repo,
                path,
                branch,
                ..
            },
    } = &mut command
    {
        for (flag, slot) in [("--repo", repo), ("--path", path)] {
            if let Some(given) = slot.as_mut() {
                let spelled = if branch.is_none() && flag == "--repo" {
                    folder_to_open(given)
                } else {
                    crate::cli::absolute_caller_path(given)
                }
                .map_err(|_| format!("{flag} {given} names no folder this machine can read"))?;
                *given = spelled;
            }
        }
    }
    Ok(command)
}

fn folder_to_open(given: &str) -> Result<String, String> {
    use hide_platform::fs::identity::below;
    let (written, real) = crate::cli::caller_paths(given)?;
    // Leave a link out of home for the same node judgment as on a device.
    // Keep the canonical spelling for matching a checkout and its intent.
    let path = if written != real
        && let Ok(home) = hide_platform::host::home_dir()
        && below(&written, &home).is_some()
        && below(&real, &home).is_none()
    {
        written
    } else {
        real
    };
    hide_platform::path::to_wire(&path).map_err(|_| "path_unavailable".to_owned())
}

pub(crate) fn print_answer(result: Result<serde_json::Value, String>) -> Result<(), String> {
    match result {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&serde_json::json!({"ok":true,"value":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let line = refused(&answer);
            crate::cli_answer::print(&line);
            Err(line["error"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned())
        }
        Err(code) => {
            // A command that outlasts the wait may still be running; its
            // intent makes the same command return the same result.
            let message = if code == "request_timeout" {
                "The request may still be running; run the same command again to get its result"
            } else {
                crate::cli::request_next_action(&code)
            };
            crate::cli_answer::print(
                &serde_json::json!({"ok":false,"error":{"code":code,"message":message}}),
            );
            Err(code)
        }
    }
}
/// The refusal line of an answer the daemon refused, with the daemon's next
/// step, the one the caller can act on.
fn refused(answer: &serde_json::Value) -> serde_json::Value {
    let code = answer["reason"].as_str().unwrap_or("agent_unavailable");
    let message = answer["next_action"].as_str().unwrap_or(code);
    crate::cli::refusal_line(code, message, answer)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A spawn refused partway prints its spawn id and pane beside the
    /// code; any other refusal prints the code and next step only.
    #[test]
    fn a_spawn_refused_partway_prints_its_spawn_and_pane() {
        let spawn = serde_json::json!({"id":"spawn-7","pane":"w3:p2"});
        assert_eq!(
            refused(
                &serde_json::json!({"ok":false,"reason":"brief_not_submitted","next_action":"Run hide agent show spawn-7","spawn":spawn})
            ),
            serde_json::json!({"ok":false,"error":{"code":"brief_not_submitted","message":"Run hide agent show spawn-7","spawn":spawn}})
        );
        assert_eq!(
            refused(&serde_json::json!({"ok":false,"reason":"agent_unavailable"})),
            serde_json::json!({"ok":false,"error":{"code":"agent_unavailable","message":"agent_unavailable"}})
        );
    }
    fn line(args: &[&str]) -> Result<Delivery, String> {
        parsed(args).map(|parsed| parsed.command)
    }
    /// with-hide/hide#2634: a mission's worker started with the project's
    /// folder spelled another way (`C:\repo` for `C:/repo` on Windows, a
    /// trailing `.`, macOS's `/var` for `/private/var`) is sent in the one
    /// spelling the core lists the project by, so its admission carries the
    /// mission's destination; a device's paths go as typed.
    #[test]
    fn a_spawn_sends_its_repo_and_path_as_this_machine_spells_the_folders() {
        use std::path::MAIN_SEPARATOR as SEP;
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let wire = |path: &std::path::Path| {
            hide_platform::path::to_wire(&hide_platform::fs::identity::canonical(path).unwrap())
                .unwrap()
        };
        let typed_repo = format!("{}{SEP}.", repo.display());
        let typed_path = format!("{}{SEP}..{SEP}repo.worktrees{SEP}topic", repo.display());
        let spawn = |machine: Option<&str>| {
            let mut args = vec![
                "spawn",
                "--name",
                "worker",
                "--intent",
                "one",
                "--kind",
                "codex",
                "--repo",
                &typed_repo,
                "--branch",
                "topic",
                "--path",
                &typed_path,
            ];
            if let Some(machine) = machine {
                args.extend(["--device", machine]);
            }
            let Delivery::Agents {
                command: Command::Spawn { repo, path, .. },
            } = with_wire_paths(line(&args).unwrap()).unwrap()
            else {
                panic!("spawn")
            };
            (repo, path)
        };
        assert_eq!(
            spawn(None),
            (
                Some(wire(&repo)),
                Some(format!("{}/repo.worktrees/topic", wire(folder.path())))
            )
        );
        assert_eq!(
            spawn(Some("device-1")),
            (Some(typed_repo.clone()), Some(typed_path.clone()))
        );
    }
    fn parsed(args: &[&str]) -> Result<Parsed, String> {
        let args = args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        parse(args.iter())
    }
    /// `hide agent sleep` and `hide agent archive` take the id and, before
    /// or after it, the caller's own registration as `--actor`, and nothing
    /// else.
    #[test]
    fn sleep_and_archive_take_an_id_and_an_optional_actor() {
        let args = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse_id_and_actor(&args(&["agent-2"])),
            Ok(("agent-2".into(), None))
        );
        for order in [
            ["agent-2", "--actor", "agent-1"],
            ["--actor", "agent-1", "agent-2"],
        ] {
            assert_eq!(
                parse_id_and_actor(&args(&order)),
                Ok(("agent-2".into(), Some("agent-1".into())))
            );
        }
        for refused in [
            &[][..],
            &["--actor", "agent-1"],
            &["agent-2", "agent-3"],
            &["--now"],
        ] {
            assert!(parse_id_and_actor(&args(refused)).is_err(), "{refused:?}");
        }

        // Each word reaches its own action.
        let kind = |word: &str| crate::cli::parse_args(&args(&["hide", "agent", word, "agent-2"]));
        assert_eq!(
            kind("archive"),
            Ok(crate::cli::CommandKind::AgentArchive {
                id: "agent-2".into(),
                actor: None
            })
        );
        assert_eq!(
            kind("sleep"),
            Ok(crate::cli::CommandKind::AgentSleep {
                id: "agent-2".into(),
                actor: None
            })
        );
    }

    /// `hide agent switch` takes the id, the profile it goes on in, which it
    /// cannot leave out, and the caller's own registration, in any order,
    /// each once.
    #[test]
    fn switch_takes_an_id_a_profile_and_an_optional_actor() {
        let args = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
        for order in [
            &["agent-2", "--profile", "work", "--actor", "agent-1"][..],
            &["--actor", "agent-1", "--profile", "work", "agent-2"],
            &["--profile", "work", "agent-2", "--actor", "agent-1"],
        ] {
            assert_eq!(
                parse_switch(&args(order)),
                Ok(SwitchCli {
                    id: "agent-2".into(),
                    profile: "work".into(),
                    actor: Some("agent-1".into())
                }),
                "{order:?}"
            );
        }
        for refused in [
            &[][..],
            &["agent-2"],
            &["--profile", "work"],
            &["agent-2", "agent-3", "--profile", "work"],
            &["agent-2", "--profile"],
            &["agent-2", "--profile", "--actor"],
            &["agent-2", "--profile", "a", "--profile", "b"],
            &["--now"],
        ] {
            assert!(parse_switch(&args(refused)).is_err(), "{refused:?}");
        }
        assert_eq!(
            crate::cli::parse_args(&args(&[
                "hide",
                "agent",
                "switch",
                "agent-2",
                "--profile",
                "work"
            ])),
            Ok(crate::cli::CommandKind::AgentSwitch(SwitchCli {
                id: "agent-2".into(),
                profile: "work".into(),
                actor: None
            }))
        );
    }

    #[test]
    fn spawn_preserves_native_arguments_and_refuses_retired_flags() {
        let args = [
            "spawn",
            "--parent",
            "here",
            "--name",
            "worker",
            "--intent",
            "one",
            "--kind",
            "codex",
            "--repo",
            "/fixture",
            "--branch",
            "topic",
            "--",
            "--model",
            "fixture model",
        ];
        let Delivery::Agents {
            command: Command::Spawn { args, parent, .. },
        } = line(&args).unwrap()
        else {
            panic!("spawn")
        };
        assert_eq!(parent.as_deref(), Some("here"));
        assert_eq!(args, ["--model", "fixture model"]);
        for flag in [
            "--no-watch",
            "--reconcile-pane",
            "--resume-start",
            "--session",
            "--interval",
        ] {
            assert!(line(&["spawn", flag, "value"]).is_err());
        }
    }
    /// with-hide/hide#2479: a plain folder's agent works in the folder, so
    /// `--repo` and `--branch` may be left out together, or `--branch` alone;
    /// a branch needs its repository and a worktree folder its branch.
    #[test]
    fn a_spawn_may_leave_out_repo_and_branch_for_a_plain_folder() {
        let place = |extra: &[&str]| {
            let mut args = vec![
                "spawn", "--name", "worker", "--intent", "one", "--kind", "codex",
            ];
            args.extend_from_slice(extra);
            match line(&args)? {
                Delivery::Agents {
                    command: Command::Spawn { repo, branch, .. },
                } => Ok::<_, String>((repo, branch)),
                _ => panic!("spawn"),
            }
        };
        assert_eq!(place(&[]), Ok((None, None)));
        assert_eq!(
            place(&["--repo", "/films"]),
            Ok((Some("/films".to_owned()), None))
        );
        assert_eq!(
            place(&["--repo", "/repo", "--branch", "topic"]),
            Ok((Some("/repo".to_owned()), Some("topic".to_owned())))
        );
        // A mission node's worker may leave out --repo; the core refuses any
        // other spawn on a branch without one (spawn_repo_required).
        assert_eq!(
            place(&["--branch", "topic"]),
            Ok((None, Some("topic".to_owned())))
        );
        assert!(
            place(&["--repo", "/repo", "--path", "/repo.worktrees/topic"])
                .unwrap_err()
                .contains("give --repo and --branch too")
        );
        assert!(SPAWN_HELP.contains("spawn_repo_required"));
        assert!(SPAWN_HELP.contains("temporary project"));
    }

    #[test]
    fn beside_is_a_switch_and_its_help_names_the_folder_and_parent_rules() {
        let beside_of = |extra: &[&str]| {
            let mut args = vec![
                "spawn", "--name", "worker", "--intent", "one", "--kind", "codex", "--repo",
                "/fixture", "--branch", "topic",
            ];
            args.extend_from_slice(extra);
            match line(&args)? {
                Delivery::Agents {
                    command: Command::Spawn { beside, .. },
                } => Ok::<bool, String>(beside),
                _ => panic!("spawn"),
            }
        };
        assert_eq!(beside_of(&[]), Ok(false));
        assert_eq!(beside_of(&["--beside"]), Ok(true));
        assert_eq!(
            beside_of(&["--beside", "--beside"]),
            Err("--beside is given twice".into())
        );
        assert!(USAGE.contains("[--beside | --group <name>]"));
        assert!(SPAWN_HELP.contains("Without --beside it opens in a tab of its own."));
        assert!(SPAWN_HELP.contains("Only for your own checkout"));
        assert!(SPAWN_HELP.contains("it takes no --parent"));
        assert!(SPAWN_HELP.contains("run it again without --beside to open it in a new tab"));
    }

    /// `--group` names the sidebar group the spawn's own tab goes in
    /// (with-hide/hide#4265); it is refused beside `--beside`, which opens
    /// the agent in the caller's tab.
    #[test]
    fn group_names_the_sidebar_group_and_is_refused_beside_beside() {
        let group_of = |extra: &[&str]| {
            let mut args = vec![
                "spawn", "--name", "worker", "--intent", "one", "--kind", "codex", "--repo",
                "/fixture", "--branch", "topic",
            ];
            args.extend_from_slice(extra);
            match line(&args)? {
                Delivery::Agents {
                    command: Command::Spawn { group, .. },
                } => Ok::<Option<String>, String>(group),
                _ => panic!("spawn"),
            }
        };
        assert_eq!(group_of(&[]), Ok(None));
        assert_eq!(
            group_of(&["--group", "commander"]),
            Ok(Some("commander".into()))
        );
        assert_eq!(
            group_of(&["--group", "a", "--group", "b"]),
            Err("--group is given twice".into())
        );
        for other in [&["--beside"][..], &["--parent", "here"][..]] {
            let mut args = vec!["--group", "commander"];
            args.extend_from_slice(other);
            assert!(
                group_of(&args).unwrap_err().contains("not both"),
                "{other:?}"
            );
        }
        assert!(SPAWN_HELP.contains("With --group <name> its tab goes in the sidebar group"));
    }

    #[test]
    fn machine_names_the_device_for_either_mode_and_is_in_every_help() {
        let spawn = |extra: &[&str]| {
            let mut args = vec![
                "spawn", "--name", "worker", "--intent", "one", "--kind", "codex", "--repo",
                "/fixture", "--branch", "topic",
            ];
            args.extend_from_slice(extra);
            line(&args)
        };
        for (extra, parent) in [
            (&["--device", "mini"][..], None),
            (&["--parent", "here", "--device", "mini"][..], Some("here")),
        ] {
            let Delivery::Agents {
                command:
                    Command::Spawn {
                        machine,
                        parent: named,
                        ..
                    },
            } = spawn(extra).unwrap()
            else {
                panic!("spawn")
            };
            assert_eq!(machine.as_deref(), Some("mini"));
            assert_eq!(named.as_deref(), parent);
        }
        let Delivery::Agents {
            command: Command::Spawn { machine, .. },
        } = spawn(&[]).unwrap()
        else {
            panic!("spawn")
        };
        assert_eq!(machine, None);
        assert!(spawn(&["--device", "mini", "--device", "studio"]).is_err());
        assert!(spawn(&["--device"]).is_err());
        // The operator learns the flag from `hide --help` and from the spawn
        // help, which says where its value comes from.
        assert!(USAGE.contains("[--device <device id>]"));
        assert!(
            SPAWN_HELP.starts_with("hide agent spawn [--parent <here|id>] [--device <device id>]")
        );
        assert!(SPAWN_HELP.contains("`hide checkout show`"));
        assert!(SPAWN_HELP.contains("`hide agent list`"));
    }

    #[test]
    fn spawn_takes_the_model_and_effort_as_its_launch_choice_apart_from_native_arguments() {
        let spawn = |extra: &[&str]| {
            let mut args = vec![
                "spawn", "--name", "worker", "--intent", "one", "--kind", "claude", "--repo",
                "/fixture", "--branch", "topic",
            ];
            args.extend_from_slice(extra);
            line(&args)
        };
        let Delivery::Agents {
            command: Command::Spawn { launch, args, .. },
        } = spawn(&["--model", "sonnet", "--effort", "high", "--", "--verbose"]).unwrap()
        else {
            panic!("spawn")
        };
        assert_eq!(
            (launch.model.as_deref(), launch.effort.as_deref()),
            (Some("sonnet"), Some("high"))
        );
        assert_eq!(args, ["--verbose"]);
        let Delivery::Agents {
            command: Command::Spawn { launch, .. },
        } = spawn(&[]).unwrap()
        else {
            panic!("spawn")
        };
        assert!(launch.is_default());
        assert!(spawn(&["--effort", "high", "--effort", "low"]).is_err());
        assert!(SPAWN_HELP.contains("[--model <model>] [--effort <effort>]"));
    }

    /// The brief rides the spawn: from the flag, or from a file read when
    /// the command runs, never both, with line breaks kept, and refused
    /// before the daemon is asked when it is blank or past a letter's body
    /// (PRD mission fixes (a)).
    #[test]
    fn a_plan_step_spawn_names_its_step_and_leaves_the_intent_to_the_core() {
        fn args(intent: Option<&'static str>, step: Option<&'static str>) -> Vec<&'static str> {
            let mut args = vec![
                "spawn", "--parent", "here", "--name", "web", "--kind", "codex", "--repo",
                "/fixture", "--branch", "web",
            ];
            if let Some(intent) = intent {
                args.extend(["--intent", intent]);
            }
            if let Some(step) = step {
                args.extend(["--plan-node", step]);
            }
            args
        }
        let Delivery::Agents {
            command: Command::Spawn {
                plan_node, plan, ..
            },
        } = parsed(&args(None, Some("web"))).unwrap().command
        else {
            panic!("spawn")
        };
        assert_eq!(plan_node.as_deref(), Some("web"));
        assert_eq!(plan, None);
        assert!(parsed(&args(Some("one"), Some("web"))).is_err());
        assert_eq!(
            parsed(&args(None, None)).unwrap_err(),
            "--intent is required"
        );
        assert!(SPAWN_HELP.contains("--plan-node <key>"));
    }

    #[test]
    fn spawn_takes_its_brief_from_text_or_a_file_and_explains_it_in_its_help() {
        let spawn = |extra: &[&str]| {
            let mut args = vec![
                "spawn",
                "--name",
                "worker",
                "--intent",
                "mission-1:api",
                "--kind",
                "claude",
                "--repo",
                "/fixture",
                "--branch",
                "topic",
            ];
            args.extend_from_slice(extra);
            parsed(&args)
        };
        let brief_of = |command: Delivery| {
            let Delivery::Agents {
                command: Command::Spawn { brief, .. },
            } = command
            else {
                panic!("spawn")
            };
            brief
        };
        let plain = spawn(&[]).unwrap();
        assert_eq!(brief_of(plain.command), None);
        assert_eq!(plain.brief_file, None);
        let text = spawn(&["--brief", "Node api: add the call.\nReport by letter."]).unwrap();
        assert_eq!(
            brief_of(text.command),
            Some("Node api: add the call.\nReport by letter.".into())
        );
        // The file is named at parse time and read when the command runs.
        let named = spawn(&["--brief-file", "briefs/api.md"]).unwrap();
        assert_eq!(named.brief_file.as_deref(), Some("briefs/api.md"));
        assert_eq!(brief_of(named.command.clone()), None);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("brief-api.md");
        std::fs::write(&file, "# api\n\nAdd the call.\n").unwrap();
        let read = read_brief_file(file.to_str().unwrap()).unwrap();
        assert_eq!(
            brief_of(with_brief(named.command, read)),
            Some("# api\n\nAdd the call.\n".into())
        );
        assert!(read_brief_file(dir.path().join("missing.md").to_str().unwrap()).is_err());
        std::fs::write(&file, " \n").unwrap();
        assert!(read_brief_file(file.to_str().unwrap()).is_err());
        assert!(spawn(&["--brief", "x", "--brief-file", "briefs/api.md"]).is_err());
        assert!(spawn(&["--brief", " \n "]).is_err());
        let long = "x".repeat(hide_core::delivery::BODY_LIMIT + 1);
        assert!(spawn(&["--brief", &long]).is_err());
        assert!(USAGE.contains("[--brief <text> | --brief-file <path>]"));
        assert!(SPAWN_HELP.contains("--brief-file <path>"));
        assert!(SPAWN_HELP.contains("mission_brief_missing"));
    }

    #[test]
    fn omitted_parent_selects_handoff() {
        let Delivery::Agents {
            command: Command::Spawn { parent, args, .. },
        } = line(&[
            "spawn",
            "--name",
            "worker",
            "--intent",
            "one",
            "--kind",
            "codex",
            "--repo",
            "/fixture",
            "--branch",
            "topic",
            "--",
            "--model",
            "fixture model",
        ])
        .unwrap()
        else {
            panic!("spawn")
        };
        assert!(parent.is_none());
        assert_eq!(args, ["--model", "fixture model"]);
    }

    #[test]
    fn register_surface_matches_external_caller() {
        let register = |machine: &[&str]| {
            let mut args = vec!["register", "--check"];
            args.extend_from_slice(machine);
            args.extend_from_slice(&[
                "--host-scope",
                "fixture",
                "--session",
                "session",
                "--instance",
                "terminal",
                "--name",
                "worker",
                "--pane",
                "w1:p1",
                "--json",
            ]);
            match line(&args) {
                Ok(Delivery::Agents {
                    command: Command::Register { machine, .. },
                }) => machine,
                other => panic!("register: {other:?}"),
            }
        };
        assert_eq!(register(&[]), None);
        assert_eq!(register(&["--device", "mini"]).as_deref(), Some("mini"));
        assert!(line(&["list", "unexpected"]).is_err());
        // A plain list asks for the agents not ended, as `--live` does
        // (`design.md` D7); `--all` asks for every one.
        let lists = |args: &[&str]| match line(args) {
            Ok(Delivery::Agents {
                command:
                    Command::List {
                        live,
                        machine: None,
                    },
            }) => Ok(live),
            other => Err(format!("{other:?}")),
        };
        // `--device` asks another machine's core for its own agents.
        assert!(matches!(
            line(&["list", "--live", "--device", "mac-mini"]),
            Ok(Delivery::Agents {
                command: Command::List {
                    live: true,
                    machine: Some(machine),
                },
            }) if machine == "mac-mini"
        ));
        assert_eq!(lists(&["list"]), Ok(true));
        assert_eq!(lists(&["list", "--live", "--json"]), Ok(true));
        assert_eq!(lists(&["list", "--all"]), Ok(false));
        assert_eq!(lists(&["list", "--all", "--json"]), Ok(false));
        assert!(lists(&["list", "--live", "--live"]).is_err());
        assert!(lists(&["list", "--all", "--all"]).is_err());
        assert!(lists(&["list", "--live", "--all"]).is_err());
        assert!(lists(&["list", "--all", "--live"]).is_err());
        assert!(lists(&["show", "agent-1", "--live"]).is_err());
        assert!(lists(&["show", "agent-1", "--all"]).is_err());
        // The wire is what a core of 1.2.13 reads: `live` when the default
        // asks for it, nothing for `--all`.
        assert_eq!(
            serde_json::to_value(Command::List {
                live: false,
                machine: None,
            })
            .unwrap(),
            serde_json::json!({"action": "list"}),
            "every agent reads as an older daemon expects"
        );
        assert_eq!(
            serde_json::to_value(Command::List {
                live: true,
                machine: None,
            })
            .unwrap(),
            serde_json::json!({"action": "list", "live": true}),
        );
        assert!(line(&["end", "agent-1", "--actor", "agent-2"]).is_ok());
        let ends = |args: &[&str]| match line(args) {
            Ok(Delivery::Agents {
                command: Command::End { keep_pane, .. },
            }) => Ok(keep_pane),
            other => Err(format!("{other:?}")),
        };
        assert_eq!(ends(&["end", "agent-1"]), Ok(false));
        assert_eq!(ends(&["end", "agent-1", "--keep-pane"]), Ok(true));
        assert_eq!(ends(&["end", "--keep-pane", "agent-1", "--json"]), Ok(true));
        assert!(line(&["end", "agent-1", "--keep-pane", "--keep-pane"]).is_err());
        assert_eq!(
            line(&["adopt", "agent-7"]),
            Ok(Delivery::Agents {
                command: Command::Adopt {
                    id: "agent-7".into(),
                },
            })
        );
        assert_eq!(
            line(&["adopt", "agent-7", "--json"]),
            Ok(Delivery::Agents {
                command: Command::Adopt {
                    id: "agent-7".into(),
                },
            })
        );
        assert!(line(&["adopt"]).is_err());
        assert!(line(&["adopt", "agent-7", "extra"]).is_err());
        assert!(line(&["adopt", "agent-7", "--actor", "agent-1"]).is_err());
    }
}
