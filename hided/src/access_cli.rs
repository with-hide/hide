//! Programs outside Hide's panes work directly as the operator or join
//! one bot. Each joined bot keeps a private key in this home's key folder.
//! Retired requests only produce guidance. A file from a previous build
//! is settled against the core before the next key selection.
//!
//! `hide bot join <code>` keeps its key in `join.pending` before it asks,
//! so a join whose answer was lost finishes when run again with the same
//! code; a home keeps one unfinished join at a time.

#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use std::io::Read;
use std::path::{Path, PathBuf};

use hide_agent_hooks::hook_request::install::AccessAsk;
use hide_core::access::{BOT_TALK_ONLY, reservable_name, valid_invite_code, valid_key, valid_name};
use hide_relay_protocol::bot::{
    BotCall, BotClientMessage, BotInvite, MAX_BODY_BYTES, MAX_LIST_LIMIT, decode_noise_key,
    valid_room,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use hide_core::DeskThreadCommand;

use crate::env::Env;

pub const USAGE: &str = "hide bot list [<bot>] [--limit <n>] [--json]\n\
     hide bot send <bot> --body <text> [--from <name>] [--file <path>]... --intent <key> [--json]\n\
     hide bot reply <n> --body <text> [--from <name>] [--file <path>]... --intent <key> [--json]\n\
     hide bot read <n> [--after <item> | --before <item>] [--wait] [--json]\n\
     hide bot join <code> [--json]\n\
     hide bot request [--name <name>] (--bot <id|name> | --full) [--no-wait] [--json]\n\
     hide bot status [--all] [--json]\n\
     hide bot leave [--json]";

const KEY_SCHEMA_VERSION: u32 = 1;
/// A key file holds a name and a key: anything longer is not one.
const KEY_FILE_LIMIT: u64 = 4096;
const REQUEST_EXTENSION: &str = "request";
const KEY_EXTENSION: &str = "key";
/// The one join a home has not finished: its code and the key it sent.
const JOIN_FILE: &str = "join.pending";

#[derive(Debug, Eq, PartialEq)]
pub struct AccessCli {
    pub verb: Verb,
    pub json: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Verb {
    /// The code as it was written; [`join`] reads it.
    Join {
        code: String,
    },
    /// The old spelling answers with guidance without contacting Hide.
    Request {
        asks: Asks,
    },
    Status,
    Leave,
    /// The local operator lists bot connections.
    Connections,
    /// `list [<bot>]`, `read`, `send` and `reply`: the connection's talk
    /// with Hide Bot (B6-B9), the core's own thread command.
    Talk(DeskThreadCommand),
}

/// What a request asks for: one Hide Bot bot, by its id or name as Hide
/// Bot's rooms list it, or the full Hide.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asks {
    Bot(String),
    Full,
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<AccessCli, String> {
    let verb = args.next().map(String::as_str);
    if let Some(verb @ ("list" | "read" | "send" | "reply")) = verb {
        return parse_talk(verb, args);
    }
    let mut json = false;
    let mut all = false;
    let mut name = None;
    let mut code = None;
    let mut wait = true;
    let mut bot = None;
    let mut full = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" if !json => json = true,
            text if verb == Some("join") && code.is_none() && !text.starts_with('-') => {
                code = Some(text.to_owned());
            }
            "--no-wait" if verb == Some("request") && wait => wait = false,
            "--name" if verb == Some("request") && name.is_none() => match args.next() {
                Some(value) if reservable_name(value) => name = Some(value.clone()),
                _ => return Err(USAGE.to_owned()),
            },
            "--bot" if verb == Some("request") && bot.is_none() => match args.next() {
                Some(value)
                    if !value.trim().is_empty()
                        && !value.starts_with("--")
                        && !value.chars().any(char::is_control) =>
                {
                    bot = Some(value.clone());
                }
                _ => return Err(USAGE.to_owned()),
            },
            "--full" if verb == Some("request") && !full => full = true,
            "--all" if verb == Some("status") && !all => all = true,
            _ => return Err(USAGE.to_owned()),
        }
    }
    // A request names one bot or the full Hide, never both or neither
    // (B19).
    let asks = match (bot, full) {
        (Some(bot), false) => Some(Asks::Bot(bot)),
        (None, true) => Some(Asks::Full),
        _ => None,
    };
    let verb = match (verb, name, code) {
        (Some("join"), None, Some(code)) if asks.is_none() => Verb::Join { code },
        (Some("request"), _, None) => Verb::Request {
            asks: asks.ok_or(USAGE)?,
        },
        (Some("status"), None, None) if all => Verb::Connections,
        (Some("status"), None, None) => Verb::Status,
        (Some("leave"), None, None) if !all => Verb::Leave,
        _ => return Err(USAGE.to_owned()),
    };
    Ok(AccessCli { verb, json })
}

/// `hide bot list|read|send|reply` (D-20): the bots, a bot's threads, a
/// thread, a new post and a reply, as the core's thread command. A post or
/// reply carries its retry key (`--intent`, B10) and at most as many files
/// as a message (B14); a read reads on from an item or back before one,
/// never both (B8).
fn parse_talk<'a>(
    verb: &str,
    mut args: impl Iterator<Item = &'a String>,
) -> Result<AccessCli, String> {
    let usage = || USAGE.to_owned();
    let mut json = false;
    let mut wait = false;
    let mut words: Vec<&str> = Vec::new();
    let mut values: Vec<(&str, &str)> = Vec::new();
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" if !json => json = true,
            "--wait" if !wait => wait = true,
            "--file" if files.len() < crate::attachments::MAX_FILES => {
                let path = args.next().filter(|path| word(path)).ok_or_else(usage)?;
                files.push(path.clone());
            }
            name @ ("--limit" | "--before" | "--after" | "--body" | "--intent" | "--from") => {
                let value = args.next().ok_or_else(usage)?;
                let fits = match name {
                    // Words to the bot, which may hold several lines.
                    "--body" => !value.trim().is_empty(),
                    "--from" => reservable_name(value),
                    _ => word(value),
                };
                if !fits || values.iter().any(|(seen, _)| *seen == name) {
                    return Err(usage());
                }
                values.push((name, value.as_str()));
            }
            other if other.starts_with('-') => return Err(usage()),
            other => words.push(other),
        }
    }
    let value = |name: &str| {
        values
            .iter()
            .find(|(seen, _)| *seen == name)
            .map(|(_, value)| *value)
    };
    let number = |name: &str| {
        value(name)
            .map(|value| value.parse::<u64>().map_err(|_| usage()))
            .transpose()
    };
    let only = |names: &[&str]| {
        values.iter().all(|(name, _)| names.contains(name))
            && (files.is_empty() || names.contains(&"--file"))
            && (!wait || names.contains(&"--wait"))
    };
    let thread = |word: &str| crate::thread_cli::thread_number(word).ok_or_else(usage);
    let posted = || {
        Ok::<_, String>((
            value("--body").ok_or_else(usage)?.to_owned(),
            files.clone(),
            Some(value("--intent").ok_or_else(usage)?.to_owned()),
        ))
    };
    let command = match (verb, words.as_slice()) {
        ("list", []) if only(&[]) => DeskThreadCommand::Bots {},
        ("list", [bot]) if only(&["--limit"]) => DeskThreadCommand::List {
            limit: value("--limit")
                .map(|value| value.parse::<u32>().map_err(|_| usage()))
                .transpose()?,
            bot: Some((*bot).to_owned()),
        },
        ("read", [number_word]) if only(&["--after", "--before", "--wait"]) => {
            let (after, before) = (number("--after")?, number("--before")?);
            if after.is_some() && before.is_some() {
                return Err(usage());
            }
            DeskThreadCommand::Read {
                thread: thread(number_word)?,
                before,
                device: None,
                after,
                wait,
            }
        }
        ("send", [bot]) if only(&["--body", "--file", "--intent", "--from"]) => {
            let (text, files, intent) = posted()?;
            DeskThreadCommand::Send {
                bot: Some((*bot).to_owned()),
                text,
                files,
                intent,
                from: value("--from").map(str::to_owned),
            }
        }
        ("reply", [number_word]) if only(&["--body", "--file", "--intent", "--from"]) => {
            let (text, files, intent) = posted()?;
            DeskThreadCommand::Reply {
                thread: thread(number_word)?,
                text,
                files,
                intent,
                from: value("--from").map(str::to_owned),
            }
        }
        _ => return Err(usage()),
    };
    Ok(AccessCli {
        verb: Verb::Talk(command),
        json,
    })
}

/// An option's one-word value: not empty, not an option's dash, no control
/// character.
fn word(value: &str) -> bool {
    !value.trim().is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control)
}

/// Each `--file` as an absolute path, read against the folder the command
/// runs in: hided copies it from its own process, whose folder is not this
/// one (B14).
fn absolute_files(command: DeskThreadCommand) -> Result<DeskThreadCommand, Refusal> {
    let absolute = |files: Vec<String>| {
        files
            .into_iter()
            .map(|file| {
                std::path::absolute(&file)
                    .map(|path| path.to_string_lossy().into_owned())
                    .map_err(|_| {
                        Refusal::with(
                            "file_unreadable",
                            crate::desk_talk::next_action("file_unreadable").to_owned(),
                        )
                    })
            })
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(match command {
        DeskThreadCommand::Send {
            bot,
            text,
            files,
            intent,
            from,
        } => DeskThreadCommand::Send {
            bot,
            text,
            files: absolute(files)?,
            intent,
            from,
        },
        DeskThreadCommand::Reply {
            thread,
            text,
            files,
            intent,
            from,
        } => DeskThreadCommand::Reply {
            thread,
            text,
            files: absolute(files)?,
            intent,
            from,
        },
        command => command,
    })
}

/// Where a tool connection stands with the core.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kept {
    /// `<name>.request`: put up, not answered yet.
    Requested,
    /// `<name>.key`: approved.
    Connected,
}

impl Kept {
    fn extension(self) -> &'static str {
        match self {
            Self::Requested => REQUEST_EXTENSION,
            Self::Connected => KEY_EXTENSION,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RelayKey {
    room: String,
    noise_key: String,
}

impl RelayKey {
    fn target(&self) -> Option<crate::bot_relay_cli::RelayTarget> {
        if !valid_room(&self.room) {
            return None;
        }
        let noise_key = decode_noise_key(&self.noise_key).ok()?;
        Some(crate::bot_relay_cli::RelayTarget {
            room: self.room.clone(),
            noise_key,
        })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    schema_version: u32,
    name: String,
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relay: Option<RelayKey>,
}

/// `join.pending`: the code an unfinished join used and the key it sent.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct JoinFile {
    schema_version: u32,
    code: String,
    key: String,
    invite: String,
}

/// A refusal: its code and what the tool does about it.
struct Refusal {
    code: String,
    message: String,
}

impl Refusal {
    fn with(code: &str, message: String) -> Self {
        Self {
            code: code.to_owned(),
            message,
        }
    }

    fn new(code: &str) -> Self {
        let message = crate::access::next_action(code)
            .unwrap_or_else(|| crate::cli::request_next_action(code))
            .to_owned();
        Self {
            code: code.to_owned(),
            message,
        }
    }
}

pub fn run(env: &Env, cli: &AccessCli) -> Result<(), String> {
    let answer = match &cli.verb {
        Verb::Talk(command) => return talk(env, command, cli.json),
        Verb::Join { code } => join(env, code),
        Verb::Request { asks } => Ok(json!({"state":"guidance","next_action":match asks {
            Asks::Full=>"No connection is needed on this computer. Run hide directly.",
            Asks::Bot(_)=>"Make a connection in the bot overview and run hide bot join <code> with its code.",
        }})),
        Verb::Status => status(env),
        Verb::Leave => leave(env),
        Verb::Connections => connections(env),
    };
    match answer {
        Ok(value) => {
            if cli.json {
                crate::cli_answer::print(&json!({"ok": true, "value": value}));
            } else {
                print!("{}", draw(&cli.verb, &value));
            }
            Ok(())
        }
        Err(refusal) => {
            crate::cli_answer::print(
                &json!({"ok": false, "error": {"code": refusal.code, "message": refusal.message}}),
            );
            Err(refusal.code)
        }
    }
}

/// A connection's talk with Hide Bot: the same core command and answer as
/// `hide thread list|read` (B32). `hide bot` is the outside program's topic
/// (`hided/AGENTS.md`, One name per thing): an agent in a pane reads with
/// `hide thread` and is refused here before a file is read.
fn talk(env: &Env, command: &DeskThreadCommand, json: bool) -> Result<(), String> {
    let refused = |refusal: Refusal| {
        crate::cli_answer::print(
            &json!({"ok": false, "error": {"code": refusal.code, "message": refusal.message}}),
        );
        Err(refusal.code)
    };
    if let Err(refusal) = refuse_in_pane(env) {
        return refused(refusal);
    }
    let folder = hide_kit::layout::access_keys(&env.home);
    if let Err(refusal) = recover_requests(env, &folder) {
        return refused(refusal);
    }
    let selected = match chosen(env, &folder) {
        Ok(selected) => selected,
        Err(refusal) => return refused(refusal),
    };
    if let Some(key) = selected
        && let Some(relay) = &key.relay
    {
        return talk_relay(env, &key, relay, command, json).or_else(refused);
    }
    let command = match absolute_files(command.clone()) {
        Ok(command) => command,
        Err(refusal) => return refused(refusal),
    };
    crate::thread_cli::run_command(env, &command, json, crate::thread_cli::Spelling::Bot)
}

fn relay_call(command: &DeskThreadCommand) -> Result<BotCall, Refusal> {
    match command {
        DeskThreadCommand::Bots {} => Ok(BotCall::List {
            bot: None,
            limit: None,
        }),
        DeskThreadCommand::List { bot, limit } => {
            if limit.is_some_and(|n| !(1..=MAX_LIST_LIMIT).contains(&n)) {
                return Err(Refusal::with(
                    "invalid_request",
                    crate::thread_cli::next_action("invalid_request").to_owned(),
                ));
            }
            Ok(BotCall::List {
                bot: bot.clone(),
                limit: *limit,
            })
        }
        DeskThreadCommand::Send {
            bot,
            text,
            files,
            intent,
            from,
        } => {
            if from.is_some() {
                return Err(Refusal::new(BOT_TALK_ONLY));
            }
            if !files.is_empty() {
                return Err(Refusal::new(crate::desk_talk::FILES_UNSUPPORTED));
            }
            if text.len() > MAX_BODY_BYTES {
                return Err(Refusal::with(
                    "message_size",
                    crate::desk_talk::next_action("message_size").to_owned(),
                ));
            }
            Ok(BotCall::Send {
                bot: bot.clone().unwrap_or_default(),
                body: text.clone(),
                intent: intent.clone().unwrap_or_default(),
            })
        }
        DeskThreadCommand::Reply {
            thread,
            text,
            files,
            intent,
            from,
        } => {
            if from.is_some() {
                return Err(Refusal::new(BOT_TALK_ONLY));
            }
            if !files.is_empty() {
                return Err(Refusal::new(crate::desk_talk::FILES_UNSUPPORTED));
            }
            if text.len() > MAX_BODY_BYTES {
                return Err(Refusal::with(
                    "message_size",
                    crate::desk_talk::next_action("message_size").to_owned(),
                ));
            }
            Ok(BotCall::Reply {
                thread: *thread,
                body: text.clone(),
                intent: intent.clone().unwrap_or_default(),
            })
        }
        DeskThreadCommand::Read {
            thread,
            after,
            before,
            wait,
            ..
        } => Ok(BotCall::Read {
            thread: *thread,
            after: *after,
            before: *before,
            wait: *wait,
        }),
        _ => Err(Refusal::new(BOT_TALK_ONLY)),
    }
}

/// Words from another computer as this terminal prints them: text, never
/// the escape sequences they may hold.
fn printable(words: &str) -> String {
    words
        .chars()
        .filter(|letter| !letter.is_control() || matches!(letter, '\n' | '\t'))
        .collect()
}

fn talk_relay(
    env: &Env,
    key: &KeyFile,
    relay: &RelayKey,
    command: &DeskThreadCommand,
    json: bool,
) -> Result<(), Refusal> {
    let target = relay
        .target()
        .ok_or_else(|| Refusal::new("access_key_unreadable"))?;
    let call = relay_call(command)?;
    let request = BotClientMessage::Call {
        key: key.key.clone(),
        call,
    };
    let value = crate::bot_relay_cli::exchange(&env.relay_url, &target, &request)
        .map_err(|err| Refusal::with(&err.code, err.message))?;
    if json {
        crate::cli_answer::print(&json!({"ok": true, "value": value}));
    } else {
        let drawn = crate::thread_cli::draw(
            command,
            &value,
            crate::thread_cli::Spelling::Bot,
            hide_core::links::now_ms(),
        );
        print!("{}", printable(&drawn));
    }
    Ok(())
}

struct ParsedJoin {
    raw: String,
    code: String,
    relay: RelayKey,
    target: crate::bot_relay_cli::RelayTarget,
}

fn parse_join_input(raw: &str) -> Result<ParsedJoin, Refusal> {
    let invalid = || Refusal::new("access_code_invalid");
    let trimmed = raw.trim();
    let parsed = BotInvite::decode(trimmed).map_err(|_| invalid())?;
    let noise_key = decode_noise_key(&parsed.noise_key).map_err(|_| invalid())?;
    let relay = RelayKey {
        room: parsed.room.clone(),
        noise_key: parsed.noise_key,
    };
    let target = crate::bot_relay_cli::RelayTarget {
        room: parsed.room,
        noise_key,
    };
    Ok(ParsedJoin {
        raw: trimmed.to_owned(),
        code: parsed.code,
        relay,
        target,
    })
}

/// The road a bot invite's code goes by, decided once from its relay room:
/// this computer's own Hide when that Hide says the room is its own (a
/// program on the same Mac), else Hide's relay to the Mac that made it.
enum JoinRoad {
    Local,
    Relay,
}

/// Asks this computer's Hide whether `room` is its relay room. No Hide here,
/// one of an earlier build or one of another room sends the code over the
/// relay; only a pane's own refusal ends the command, since an agent in a
/// pane is never a tool (D-08).
fn join_road(env: &Env, room: &str) -> Result<JoinRoad, Refusal> {
    match ask(
        env,
        AccessAsk::RelayRoom {
            room: room.to_owned(),
        },
    ) {
        Ok(answer) if answer["ours"] == true => Ok(JoinRoad::Local),
        Err(refusal) if refusal.code == "access_from_pane" => Err(refusal),
        _ => Ok(JoinRoad::Relay),
    }
}

/// `hide bot join <code>`: takes a connection made in the bot overview
/// with this code. The key is kept in `join.pending` before it is sent, so
/// an answer lost on the way, or a Hide not running, loses nothing: the same
/// command run again sends the same key, which the core then answers as the
/// bot it already joined. A spent or wrong code takes the file away.
fn join(env: &Env, raw_code: &str) -> Result<Value, Refusal> {
    refuse_in_pane(env)?;
    let parsed = parse_join_input(raw_code)?;
    let code = parsed.code.clone();
    let folder = hide_kit::layout::access_keys(&env.home);
    recover_requests(env, &folder)?;
    // A restart invalidates unused codes. Do not let one block a new
    // invitation, or spend a still-live code the user did not ask to join.
    // A pending code is asked after by the road its own room goes by, so a
    // Hide on this computer never answers for another Mac's invite.
    if let Ok(Some(old)) = read_join(&folder.join(JOIN_FILE))
        && old.code != code
    {
        let old_parsed =
            parse_join_input(&old.invite).map_err(|_| Refusal::new("access_key_unreadable"))?;
        let over_relay = match join_road(env, &old_parsed.relay.room)? {
            JoinRoad::Relay => Some(old_parsed.target),
            JoinRoad::Local => None,
        };
        if let Some(target) = over_relay {
            // A Mac that refuses this key never took its code, so the old
            // join is over; one that keeps it took it and its answer was
            // lost, which the same code run again finishes.
            let probe = BotClientMessage::Call {
                key: old.key.clone(),
                call: BotCall::Status {},
            };
            if let Err(refusal) = crate::bot_relay_cli::exchange(&env.relay_url, &target, &probe)
                && refusal.reached_mac
                && ended(&refusal.code)
            {
                remove_join(&folder, &old.key);
            }
        } else {
            match ask(
                env,
                AccessAsk::JoinStatus {
                    code: old.code,
                    key: old.key.clone(),
                },
            ) {
                Ok(answer) if answer["state"] == "unknown" => remove_join(&folder, &old.key),
                Err(refusal) if ended(&refusal.code) => remove_join(&folder, &old.key),
                Err(refusal) => return Err(refusal),
                Ok(_) => {} // Still live or already accepted. Keep the original retry key.
            }
        }
    }
    let road = join_road(env, &parsed.relay.room)?;
    let key = pending_join(&folder, &code, &parsed.raw)?;
    let (value, saved_relay) = match road {
        JoinRoad::Relay => {
            let ParsedJoin { relay, target, .. } = parsed;
            let request = BotClientMessage::Join {
                code,
                key: key.clone(),
            };
            match crate::bot_relay_cli::exchange(&env.relay_url, &target, &request) {
                Ok(value) => (value, Some(relay)),
                Err(refusal) => {
                    if !refusal.reached_mac
                        || ended(&refusal.code)
                        || refusal.code == "access_code_invalid"
                    {
                        remove_join(&folder, &key);
                    }
                    return Err(Refusal::with(&refusal.code, refusal.message));
                }
            }
        }
        JoinRoad::Local => match ask(
            env,
            AccessAsk::Join {
                code,
                key: key.clone(),
            },
        ) {
            Ok(value) => (value, None),
            Err(refusal) => {
                if ended(&refusal.code)
                    || matches!(
                        refusal.code.as_str(),
                        "access_code_invalid" | "access_from_pane" | "invalid_request"
                    )
                {
                    remove_join(&folder, &key);
                }
                return Err(refusal);
            }
        },
    };
    let name = value["name"].as_str().filter(|name| valid_name(name));
    let (Some("connected"), Some(name)) = (value["state"].as_str(), name) else {
        // A key this command made is no request; the core cannot have
        // put it up, so the answer is not one to keep.
        remove_join(&folder, &key);
        return Err(Refusal::new("access_unavailable"));
    };
    keep_joined_key(&folder, name, &key, saved_relay)?;
    remove_join(&folder, &key);
    Ok(value)
}

fn operator_status(name: &str) -> Value {
    json!({
        "state": "operator", "name": name, "from": name,
        "next_action": format!("Run hide directly on this computer. The default --from is {name}. Run hide bot leave to clear it.")
    })
}

/// The key the join with `code` sends: the one `join.pending` keeps for it,
/// or a new one kept there first. Two joins of one code at once in one home
/// send the same key, since the file is put in place only where none is.
fn pending_join(folder: &Path, code: &str, invite: &str) -> Result<String, Refusal> {
    let path = folder.join(JOIN_FILE);
    for _ in 0..2 {
        match read_join(&path) {
            Ok(Some(kept)) if kept.code == code => return Ok(kept.key),
            Ok(Some(_)) => {
                // Never echo a code or invite into error output.
                return Err(Refusal::new("access_join_pending"));
            }
            // A damaged file proves nothing: it goes, as a damaged key does.
            Err(()) => {
                let _ = std::fs::remove_file(&path);
            }
            Ok(None) => {}
        }
        let key = fresh_key()?;
        let bytes = serde_json::to_vec(&JoinFile {
            schema_version: KEY_SCHEMA_VERSION,
            code: code.to_owned(),
            key: key.clone(),
            invite: invite.to_owned(),
        })
        .map_err(|_| Refusal::new("access_key_unreadable"))?;
        if put_new(folder, &path, &bytes)? {
            return Ok(key);
        }
        // Another join of this home put its file first: read that one.
    }
    Err(Refusal::new("access_key_unreadable"))
}

/// The joined key as `<name>.key`, never over another: a file that already
/// holds this key is this join done before, and one that holds another key,
/// or a request of the name, is another connection's, perhaps of another
/// Hide, so both stay and `join.pending` keeps this one for the next try.
fn keep_joined_key(
    folder: &Path,
    name: &str,
    key: &str,
    relay: Option<RelayKey>,
) -> Result<(), Refusal> {
    let taken = || Refusal::new("access_key_exists");
    for _ in 0..2 {
        match read_key(&key_path(folder, name, Kept::Connected)) {
            Ok(Some(kept)) if kept.key == key && kept.relay == relay => return Ok(()),
            Ok(Some(_)) | Err(()) => return Err(taken()),
            Ok(None) => {}
        }
        match read_key(&key_path(folder, name, Kept::Requested)) {
            Ok(None) => {}
            Ok(Some(old)) if old.key == key => {}
            _ => return Err(taken()),
        }
        let bytes = serde_json::to_vec(&KeyFile {
            schema_version: KEY_SCHEMA_VERSION,
            name: name.to_owned(),
            key: key.to_owned(),
            relay: relay.clone(),
        })
        .map_err(|_| Refusal::new("access_key_unreadable"))?;
        if put_new(folder, &key_path(folder, name, Kept::Connected), &bytes)? {
            return Ok(());
        }
    }
    Err(taken())
}

/// Puts `bytes` at `path` whole and private, only where no file is: false
/// when one appeared first.
fn put_new(folder: &Path, path: &Path, bytes: &[u8]) -> Result<bool, Refusal> {
    let unwritable = |_| Refusal::new("access_key_unreadable");
    hide_platform::fs::private::create_dir_all(folder).map_err(unwritable)?;
    let mut nonce = [0u8; 8];
    getrandom::getrandom(&mut nonce).map_err(|_| Refusal::new("access_unavailable"))?;
    let staged = folder.join(format!(".{}.tmp", hex::encode(nonce)));
    hide_platform::fs::atomic::write_file(&staged, bytes, hide_platform::fs::Access::Private)
        .map_err(unwritable)?;
    let placed = hide_platform::fs::atomic::rename_no_replace_path(&staged, path);
    match placed {
        Ok(()) => Ok(true),
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                Ok(false)
            } else {
                Err(Refusal::new("access_key_unreadable"))
            }
        }
    }
}

/// Reads `join.pending`: `None` when there is none, an error when it is not
/// the account's own private file or not a join file.
fn read_join(path: &Path) -> Result<Option<JoinFile>, ()> {
    let Some(bytes) = read_private(path)? else {
        return Ok(None);
    };
    let kept: JoinFile = serde_json::from_slice(&bytes).map_err(|_| ())?;
    let invite_ok = BotInvite::decode(&kept.invite).is_ok_and(|parsed| parsed.code == kept.code);
    (kept.schema_version == KEY_SCHEMA_VERSION
        && valid_invite_code(&kept.code)
        && valid_key(&kept.key)
        && invite_ok)
        .then_some(Some(kept))
        .ok_or(())
}

/// Takes `join.pending` away once its join is done or can never be, and
/// only while it still holds `key`.
fn remove_join(folder: &Path, key: &str) {
    let path = folder.join(JOIN_FILE);
    if matches!(read_join(&path), Ok(Some(kept)) if kept.key == key) {
        let _ = std::fs::remove_file(path);
    }
}

/// Only the daemon knows whether a request from an older build was
/// approved before it stopped. Do not reuse an unknown key or overwrite
/// a different key of that name. Leave files alone on a transport error.
fn recover_requests(env: &Env, folder: &Path) -> Result<(), Refusal> {
    for name in names(folder, Kept::Requested)? {
        if env
            .access
            .as_ref()
            .is_some_and(|selected| selected != &name)
        {
            continue;
        }
        let path = key_path(folder, &name, Kept::Requested);
        let Some(old) = read_key(&path).map_err(|_| Refusal::new("access_key_unreadable"))? else {
            continue;
        };
        if old.name != name {
            return Err(Refusal::new("access_key_unreadable"));
        }
        match ask(
            env,
            AccessAsk::Status {
                key: old.key.clone(),
            },
        ) {
            Ok(answer) if matches!(answer["state"].as_str(), Some("connected" | "operator")) => {
                // A complete key wins over a conflicting request of the same
                // name. Keep the latter recoverable after the former leaves.
                if kept(folder, &name)?.is_some_and(|current| current.key != old.key) {
                    continue;
                }
                keep_joined_key(folder, &name, &old.key, None)?;
            }
            Ok(answer) if answer["state"] == "unknown" => {}
            Err(refusal) if ended(&refusal.code) => {}
            Err(refusal) => return Err(refusal),
            _ => return Err(Refusal::new("access_unavailable")),
        }
        remove_key(&path, &old.key)?;
    }
    Ok(())
}

/// Device and phone commands historically run at a terminal without a
/// key. A converted key has exactly that standing.
pub(crate) fn bot_selected(env: &Env) -> Result<bool, String> {
    let Some(key) = tool_key(env)? else {
        return Ok(false);
    };
    let status = ask(env, AccessAsk::Status { key }).map_err(|e| e.code)?;
    Ok(status["state"] != "operator")
}

/// `hide bot status`: where this tool stands, asking for nothing (B6).
fn status(env: &Env) -> Result<Value, Refusal> {
    refuse_in_pane(env)?;
    let folder = hide_kit::layout::access_keys(&env.home);
    recover_requests(env, &folder)?;
    let Some(key) = chosen(env, &folder)? else {
        return Ok(json!({"state": "not_connected"}));
    };
    if let Some(relay) = &key.relay {
        let target = relay
            .target()
            .ok_or_else(|| Refusal::new("access_key_unreadable"))?;
        let request = BotClientMessage::Call {
            key: key.key.clone(),
            call: BotCall::Status {},
        };
        let answer = crate::bot_relay_cli::exchange(&env.relay_url, &target, &request)
            .map_err(|err| Refusal::with(&err.code, err.message))?;
        return match answer["state"].as_str() {
            Some("connected") => Ok(answer),
            _ => Err(Refusal::new("access_revoked")),
        };
    }
    let answer = ask(
        env,
        AccessAsk::Status {
            key: key.key.clone(),
        },
    )?;
    match answer["state"].as_str() {
        Some("connected") => Ok(answer),
        Some("operator") => Ok(operator_status(&key.name)),
        _ => Err(Refusal::new("access_revoked")),
    }
}

/// `hide bot leave`: the tool ends its own connection, as the operator's
/// disconnect would, and its key file goes (B14, D-32).
fn leave(env: &Env) -> Result<Value, Refusal> {
    refuse_in_pane(env)?;
    let folder = hide_kit::layout::access_keys(&env.home);
    recover_requests(env, &folder)?;
    let key = chosen(env, &folder)?.ok_or_else(|| Refusal::new("access_not_connected"))?;
    if let Some(relay) = &key.relay {
        let target = relay
            .target()
            .ok_or_else(|| Refusal::new("access_key_unreadable"))?;
        let request = BotClientMessage::Call {
            key: key.key.clone(),
            call: BotCall::Leave {},
        };
        match crate::bot_relay_cli::exchange(&env.relay_url, &target, &request) {
            Ok(_) => {}
            Err(err) if ended(&err.code) => {}
            Err(err) => return Err(Refusal::with(&err.code, err.message)),
        }
        remove_key(&key_path(&folder, &key.name, Kept::Connected), &key.key)?;
        return Ok(json!({"state": "left", "name": key.name}));
    }
    let answer = ask(
        env,
        AccessAsk::Leave {
            key: key.key.clone(),
        },
    );
    match answer {
        Ok(_) => {}
        // The core has let go of it already: the file is all that is left.
        Err(refusal) if ended(&refusal.code) => {}
        Err(refusal) => return Err(refusal),
    }
    remove_key(&key_path(&folder, &key.name, Kept::Connected), &key.key)?;
    Ok(json!({"state": "left", "name": key.name}))
}

/// Only the local operator may list the bot connections.
fn connections(env: &Env) -> Result<Value, Refusal> {
    let answer = crate::workspace_cli::Credential::acquire(env)
        .and_then(|mut credential| crate::workspace_cli::request_access_list(&mut credential))
        .map_err(|code| Refusal::new(&code))?;
    if answer["ok"] == true {
        return Ok(answer["result"].clone());
    }
    let code = answer["reason"].as_str().unwrap_or("access_unavailable");
    Err(Refusal {
        code: code.to_owned(),
        message: answer["next_action"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| Refusal::new(code).message),
    })
}

/// The connected tool a command outside Hide's panes runs as: none for a
/// pane's command, which runs as its pane however many keys its home keeps
/// (B19), and none when this home keeps no key. A relay bot key refuses any
/// non-bot command immediately with `access_bot_talk_only` without touching a
/// local daemon or the relay.
pub(crate) fn tool_key(env: &Env) -> Result<Option<String>, String> {
    if env.pane_id.is_some() {
        return Ok(None);
    }
    let folder = hide_kit::layout::access_keys(&env.home);
    recover_requests(env, &folder).map_err(|e| e.code)?;
    match chosen(env, &folder).map_err(|e| e.code)? {
        None => Ok(None),
        Some(key) if key.relay.is_some() => Err(BOT_TALK_ONLY.to_owned()),
        Some(key) => Ok(Some(key.key)),
    }
}

/// The state folder of the daemon a tool's command asks: `HIDE_STATE_DIR`
/// or `XDG_STATE_HOME` when set, else the account's own default, so a tool
/// that runs with a home of its own still finds the operator's Hide (D-03).
pub(crate) fn state_dir(env: &Env) -> PathBuf {
    if env.state_dir == hide_kit::layout::default_state_dir(&env.home)
        && let Ok(account) = hide_platform::user_agents::account_home()
    {
        return hide_kit::layout::default_state_dir(&account);
    }
    env.state_dir.clone()
}

/// The core's answer for a connection it has ended (`hide_core::access::Ended`).
fn ended(code: &str) -> bool {
    matches!(
        code,
        "access_refused"
            | "access_request_expired"
            | "access_revoked"
            | "access_reapprove"
            | "access_bot_deleted"
    )
}

fn refuse_in_pane(env: &Env) -> Result<(), Refusal> {
    if env.pane_id.is_some() || std::env::var_os(crate::env::HIDE_CAP_REF).is_some() {
        return Err(Refusal::new("access_from_pane"));
    }
    Ok(())
}

fn ask(env: &Env, ask: AccessAsk) -> Result<Value, Refusal> {
    crate::workspace_cli::access_bootstrap(&state_dir(env), ask).map_err(|(code, message)| {
        Refusal {
            message: message.unwrap_or_else(|| Refusal::new(&code).message),
            code,
        }
    })
}

/// The connection `HIDE_BOT` (or `HIDE_ACCESS`) names, or the only one this home keeps.
fn chosen(env: &Env, folder: &Path) -> Result<Option<KeyFile>, Refusal> {
    if let Some(name) = &env.access {
        return kept(folder, name)?
            .map(Some)
            .ok_or_else(|| Refusal::new("access_not_connected"));
    }
    let mut names = names(folder, Kept::Connected)?;
    match names.len() {
        0 => Ok(None),
        1 => kept(folder, &names.remove(0)),
        _ => Err(Refusal::new("access_ambiguous")),
    }
}

/// Names with files of the selected kind in this home.
fn names(folder: &Path, kind: Kept) -> Result<Vec<String>, Refusal> {
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(Refusal::new("access_key_unreadable")),
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let extension = path.extension()?.to_str()?;
            let counted = extension == kind.extension();
            let name = path.file_stem()?.to_str()?;
            (counted && valid_name(name)).then(|| name.to_owned())
        })
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// Only a completed key can be selected. Recovery handles old request files.
fn kept(folder: &Path, name: &str) -> Result<Option<KeyFile>, Refusal> {
    match read_key(&key_path(folder, name, Kept::Connected)) {
        Ok(Some(key)) if key.name == name => Ok(Some(key)),
        Ok(None) => Ok(None),
        _ => Err(Refusal::new("access_key_unreadable")),
    }
}

fn key_path(folder: &Path, name: &str, kept: Kept) -> PathBuf {
    folder.join(format!("{name}.{}", kept.extension()))
}

/// Reads a key file: `None` when there is none, an error when it is not
/// the account's own private file or not a key file.
fn read_key(path: &Path) -> Result<Option<KeyFile>, ()> {
    let Some(bytes) = read_private(path)? else {
        return Ok(None);
    };
    let key: KeyFile = serde_json::from_slice(&bytes).map_err(|_| ())?;
    let relay_ok = key
        .relay
        .as_ref()
        .is_none_or(|relay| relay.target().is_some());
    (key.schema_version == KEY_SCHEMA_VERSION
        && valid_name(&key.name)
        && valid_key(&key.key)
        && relay_ok)
        .then_some(Some(key))
        .ok_or(())
}

/// A key folder file's bytes: `None` when there is none, an error when it is
/// not the account's own private file or longer than a key file is.
fn read_private(path: &Path) -> Result<Option<Vec<u8>>, ()> {
    let file = match hide_platform::fs::private::open_own_file(path, false) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    if !hide_platform::fs::private::is_private(path).unwrap_or(false) {
        return Err(());
    }
    let mut bytes = Vec::new();
    file.take(KEY_FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    if bytes.len() as u64 > KEY_FILE_LIMIT {
        return Err(());
    }
    Ok(Some(bytes))
}

#[cfg(test)]
fn write_key(folder: &Path, name: &str, key: &str, kept: Kept) -> Result<(), Refusal> {
    let unwritable = |_| Refusal::new("access_key_unreadable");
    hide_platform::fs::private::create_dir_all(folder).map_err(unwritable)?;
    let bytes = serde_json::to_vec(&KeyFile {
        schema_version: KEY_SCHEMA_VERSION,
        name: name.to_owned(),
        key: key.to_owned(),
        relay: None,
    })
    .map_err(|_| Refusal::new("access_key_unreadable"))?;
    hide_platform::fs::atomic::write_file(
        &key_path(folder, name, kept),
        &bytes,
        hide_platform::fs::Access::Private,
    )
    .map(|_| ())
    .map_err(unwritable)
}

/// A second invocation may already have removed or replaced this file.
fn remove_key(path: &Path, expected: &str) -> Result<(), Refusal> {
    let unreadable = || Refusal::new("access_key_unreadable");
    if read_key(path)
        .map_err(|_| unreadable())?
        .is_some_and(|file| file.key == expected)
    {
        match std::fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(unreadable()),
        }
    }
    Ok(())
}

fn fresh_key() -> Result<String, Refusal> {
    let mut bytes = [0u8; 32];
    getrandom::getrandom(&mut bytes).map_err(|_| Refusal::new("access_unavailable"))?;
    Ok(hex::encode(bytes))
}

/// The kind of connection, in words: a bot connection with the bot it
/// talks with.
fn mode_words(value: &Value) -> String {
    match value["mode"]["kind"].as_str() {
        Some("bot") => format!(
            "bot connection to {}",
            value["mode"]["bot"].as_str().unwrap_or("its bot")
        ),
        _ => "bot connection".into(),
    }
}

/// The answer as lines for a person.
fn draw(verb: &Verb, value: &Value) -> String {
    let state = value["state"].as_str().unwrap_or_default();
    let name = value["name"].as_str().unwrap_or_default();
    match (verb, state) {
        (Verb::Connections, _) => draw_list(value),
        (Verb::Join { .. }, "connected") => format!(
            "Connected to Hide as {name} ({}).\nEvery hide command from this home now runs as {name}; a home that keeps several connections' keys picks one with HIDE_BOT=<name>.\nWhat the connection may do: hide guide bots.\n",
            mode_words(value)
        ),
        (_, "guidance" | "operator") => {
            format!("{}\n",value["next_action"].as_str().unwrap_or_default())
        }
        (_, "connected") => format!("Connected as {name} · {}\n", mode_words(value)),
        (_, "left") => format!("Removed the key for {name}.\n"),
        _ => "Run hide directly on this computer. To connect to one bot, use a code from its overview.\n".to_owned(),
    }
}

fn draw_list(value: &Value) -> String {
    let rows = |key: &str| value[key].as_array().cloned().unwrap_or_default();
    let connections = rows("connections");
    let mut text = format!(
        "{} of {} connections on {}\n",
        connections.len(),
        value["limit"],
        value["machine"].as_str().unwrap_or_default()
    );
    for connection in &connections {
        text.push_str(&format!(
            "  {}  {}  last used {}\n",
            connection["name"].as_str().unwrap_or_default(),
            mode_words(connection),
            ago(connection["last_used_ms"].as_u64().unwrap_or_default()),
        ));
    }
    text
}

/// How long ago `ms` (Unix milliseconds) was, in a person's words.
fn ago(ms: u64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64);
    match now.saturating_sub(ms) / 60_000 {
        0 => "just now".to_owned(),
        minutes @ 1..60 => format!("{minutes} min ago"),
        minutes @ 60..1440 => format!("{} h ago", minutes / 60),
        minutes => format!("{} d ago", minutes / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn parse_reads_each_verb_and_refuses_what_is_not_one() {
        let request = args(&["request", "--name", "nightly-bot", "--full", "--json"]);
        assert_eq!(
            parse(request.iter()),
            Ok(AccessCli {
                verb: Verb::Request { asks: Asks::Full },
                json: true
            })
        );
        let no_wait = args(&[
            "request",
            "--no-wait",
            "--bot",
            "강의준비",
            "--name",
            "nightly-bot",
        ]);
        assert_eq!(
            parse(no_wait.iter()),
            Ok(AccessCli {
                verb: Verb::Request {
                    asks: Asks::Bot("강의준비".into()),
                },
                json: false
            })
        );
        assert_eq!(
            parse(args(&["join", "hb1-example", "--json"]).iter()),
            Ok(AccessCli {
                verb: Verb::Join {
                    code: "hb1-example".to_owned()
                },
                json: true
            })
        );
        for verb in ["status", "leave"] {
            assert!(parse(args(&[verb]).iter()).is_ok(), "{verb}");
        }
        for wrong in [
            &["join"][..],
            &["join", "A", "B"],
            &["join", "A", "--name", "x"],
            &["request", "--name", "con", "--full"],
            &["request"],
            &["request", "--name", "-x", "--full"],
            &["request", "--name", "a b", "--full"],
            // B19: one bot or the full Hide, never both or neither.
            &["request", "--name", "x"],
            &["request", "--name", "x", "--bot", "b", "--full"],
            &["request", "--name", "x", "--bot", "--full"],
            &["request", "--name", "x", "--bot", "a", "--bot", "b"],
            &["join", "A", "--full"],
            &["status", "--full"],
            &["status", "--name", "x"],
            &["approve", "x"],
            &["list", "--json", "--json"],
            &["status", "--no-wait"],
            &["request", "--name", "x", "--full", "--no-wait", "--no-wait"],
            &["status", "--all", "--all"],
            &["leave", "--all"],
        ] {
            assert!(parse(args(wrong).iter()).is_err(), "{wrong:?}");
        }
    }

    /// PRD external-connections D-20, B6-B9, B33: the talk verbs read as the
    /// core's thread commands, `list` alone as the bots and `status --all` as
    /// every connection, and every other form is refused with the usage.
    #[test]
    fn the_talk_verbs_read_as_the_cores_thread_commands() {
        let talk = |words: &[&str]| match parse(args(words).iter()) {
            Ok(AccessCli {
                verb: Verb::Talk(command),
                ..
            }) => command,
            other => panic!("{words:?}: {other:?}"),
        };
        assert_eq!(talk(&["list"]), DeskThreadCommand::Bots {});
        assert_eq!(
            talk(&["list", "강의준비", "--limit", "5"]),
            DeskThreadCommand::List {
                limit: Some(5),
                bot: Some("강의준비".into()),
            }
        );
        assert_eq!(
            talk(&["read", "#3", "--after", "7", "--wait", "--json"]),
            DeskThreadCommand::Read {
                thread: 3,
                before: None,
                device: None,
                after: Some(7),
                wait: true,
            }
        );
        assert_eq!(
            talk(&[
                "send",
                "hide",
                "--body",
                "정리해 줘\n둘째 줄",
                "--file",
                "a.md",
                "--file",
                "/b.png",
                "--intent",
                "k1"
            ]),
            DeskThreadCommand::Send {
                from: None,
                bot: Some("hide".into()),
                text: "정리해 줘\n둘째 줄".into(),
                files: vec!["a.md".into(), "/b.png".into()],
                intent: Some("k1".into()),
            }
        );
        assert_eq!(
            talk(&[
                "reply", "12", "--intent", "k2", "--from", "notes", "--body", "응"
            ]),
            DeskThreadCommand::Reply {
                from: Some("notes".into()),
                thread: 12,
                text: "응".into(),
                files: vec![],
                intent: Some("k2".into()),
            }
        );
        assert_eq!(
            parse(args(&["status", "--all", "--json"]).iter()),
            Ok(AccessCli {
                verb: Verb::Connections,
                json: true
            })
        );
        let nine: Vec<&str> = std::iter::once(["send", "hide", "--body", "x", "--intent", "k"])
            .flatten()
            .chain((0..9).flat_map(|_| ["--file", "/a"]))
            .collect();
        for wrong in [
            &["list", "--limit", "5"][..],
            &["list", "a", "b"],
            &["list", "a", "--wait"],
            &["read"],
            &["read", "0"],
            &["read", "3", "--after", "1", "--before", "2"],
            &["read", "3", "--after", "x"],
            &["read", "3", "--body", "x"],
            &["send", "hide", "--body", "x"],
            &["send", "hide", "--intent", "k"],
            &["send", "--body", "x", "--intent", "k"],
            &["send", "hide", "--body", " ", "--intent", "k"],
            &["send", "hide", "--body", "x", "--intent", "-k"],
            &["send", "hide", "--body", "x", "--intent", "k", "--wait"],
            &["send", "hide", "--body", "x", "--intent", "k", "--file"],
            &["reply", "x12", "--body", "x", "--intent", "k"],
            &["reply", "3", "--body", "x", "--intent", "k", "--limit", "2"],
            &[
                "send", "hide", "--body", "x", "--intent", "k", "--from", "con",
            ],
            &[
                "reply", "1", "--body", "x", "--intent", "k", "--from", "bad name",
            ],
            &nine,
        ] {
            assert_eq!(
                parse(args(wrong).iter()),
                Err(USAGE.to_owned()),
                "{wrong:?}"
            );
        }
    }

    /// B14: a relative `--file` is read against the folder the command runs
    /// in, since hided copies it from its own.
    #[test]
    fn a_relative_file_is_sent_as_its_absolute_path() {
        let here = std::env::current_dir().unwrap();
        let sent = absolute_files(DeskThreadCommand::Reply {
            from: None,
            thread: 1,
            text: "x".into(),
            files: vec!["notes.md".into()],
            intent: Some("k".into()),
        })
        .ok()
        .unwrap();
        let DeskThreadCommand::Reply { files, .. } = sent else {
            panic!("a reply stays a reply");
        };
        assert_eq!(
            files,
            vec![here.join("notes.md").to_string_lossy().into_owned()]
        );
    }

    #[test]
    fn a_key_file_is_private_and_found_by_its_name() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let key = "a".repeat(64);
        assert!(write_key(&folder, "bot", &key, Kept::Requested).is_ok());
        assert!(
            hide_platform::fs::private::is_private(&key_path(&folder, "bot", Kept::Requested))
                .unwrap()
        );
        assert!(kept(&folder, "bot").ok().unwrap().is_none());
        assert!(write_key(&folder, "bot", &key, Kept::Connected).is_ok());
        assert_eq!(kept(&folder, "bot").ok().flatten().unwrap().key, key);
        assert!(kept(&folder, "other").ok().unwrap().is_none());
    }

    fn test_invite(code: [u8; 16]) -> String {
        let device = hide_relay_protocol::admission::DeviceKey::from_seed(&[0x11; 32]);
        let noise = hide_relay_protocol::noise::NoiseKeypair::from_secret(&[0x22; 32]).unwrap();
        BotInvite::new(&device.public_key(), &noise.public_key(), &code)
            .unwrap()
            .encode()
            .unwrap()
    }

    #[test]
    fn old_code_shapes_are_refused_and_ask_for_a_fresh_copy() {
        for old in [
            "K7Q4MZ2PX3RD",
            "K7Q4-MZ2P-X3RD",
            "K7Q4 MZ2P X3RD",
            "EREREREREREREREREREREQ",
        ] {
            let refusal = parse_join_input(old).err().expect("old shape refused");
            assert_eq!(refusal.code, "access_code_invalid", "{old}");
            assert_eq!(
                refusal.message,
                "The code is incomplete, unknown, expired or used. On this computer run hide directly. For a bot connection copy the whole code again, or get a new one, from the bot overview and run hide bot join <code>."
            );
        }
    }

    #[test]
    fn a_join_keeps_its_key_first_and_a_home_finishes_one_join_at_a_time() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let invite = test_invite([0x11; 16]);
        let other_invite = test_invite([0x22; 16]);
        let first = pending_join(&folder, "EREREREREREREREREREREQ", &invite)
            .ok()
            .unwrap();
        assert!(hide_platform::fs::private::is_private(&folder.join(JOIN_FILE)).unwrap());
        // Run again, the same code sends the same key.
        assert_eq!(
            pending_join(&folder, "EREREREREREREREREREREQ", &invite).ok(),
            Some(first.clone())
        );
        let other = pending_join(&folder, "IiIiIiIiIiIiIiIiIiIiIg", &other_invite)
            .err()
            .unwrap();
        assert_eq!(other.code, "access_join_pending");
        assert!(
            other
                .message
                .contains("run hide bot join with that invite again"),
            "{}",
            other.message
        );
        // An unfinished join is no key a command runs with.
        assert_eq!(
            names(&folder, Kept::Requested).ok().unwrap(),
            Vec::<String>::new()
        );
        remove_join(&folder, &"0".repeat(64));
        assert!(folder.join(JOIN_FILE).exists(), "another key's join stays");
        remove_join(&folder, &first);
        assert!(!folder.join(JOIN_FILE).exists());
    }

    #[test]
    fn a_pending_join_without_its_whole_invite_is_damaged_and_replaced() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let path = folder.join(JOIN_FILE);
        let old_key = "a".repeat(64);
        let old = json!({"schema_version": KEY_SCHEMA_VERSION, "code": "EREREREREREREREREREREQ", "key": old_key});
        assert!(
            put_new(&folder, &path, &serde_json::to_vec(&old).unwrap())
                .ok()
                .unwrap()
        );
        assert!(
            read_join(&path).is_err(),
            "an inner code alone proves no invite"
        );
        let invite = test_invite([0x11; 16]);
        let new_key = pending_join(&folder, "EREREREREREREREREREREQ", &invite)
            .ok()
            .unwrap();
        assert_ne!(new_key, old_key);
        let kept = read_join(&path).ok().flatten().unwrap();
        assert_eq!(kept.invite, invite);
        assert_eq!(kept.key, new_key);
    }

    #[test]
    fn a_joined_key_never_replaces_another_key_or_request_of_its_name() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let key = "a".repeat(64);
        assert!(keep_joined_key(&folder, "hermes", &key, None).is_ok());
        assert_eq!(kept(&folder, "hermes").ok().flatten().unwrap().key, key);
        assert!(
            keep_joined_key(&folder, "hermes", &key, None).is_ok(),
            "the same join done before"
        );
        assert_eq!(
            keep_joined_key(&folder, "hermes", &"b".repeat(64), None)
                .err()
                .map(|refusal| refusal.code),
            Some("access_key_exists".to_owned())
        );
        assert_eq!(kept(&folder, "hermes").ok().flatten().unwrap().key, key);
        assert!(write_key(&folder, "asking", &"c".repeat(64), Kept::Requested).is_ok());
        assert_eq!(
            keep_joined_key(&folder, "asking", &"d".repeat(64), None)
                .err()
                .map(|refusal| refusal.code),
            Some("access_key_exists".to_owned())
        );
    }

    #[test]
    fn words_from_another_computer_print_without_their_escape_sequences() {
        assert_eq!(
            printable("첫 줄\n\u{1b}]0;title\u{7}\tred \u{1b}[31m끝\u{9b}2J\r\n"),
            "첫 줄\n]0;title\tred [31m끝2J\n"
        );
    }

    #[test]
    fn relay_key_blocks_non_bot_commands_and_refuses_files_and_from() {
        use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let device = hide_relay_protocol::admission::DeviceKey::from_seed(&[0x11u8; 32]);
        let noise = hide_relay_protocol::noise::NoiseKeypair::from_secret(&[0x22u8; 32]).unwrap();
        let invite = BotInvite::new(&device.public_key(), &noise.public_key(), &[0x33u8; 16])
            .unwrap()
            .encode()
            .unwrap();
        let ParsedJoin {
            raw, code, relay, ..
        } = parse_join_input(&invite).ok().unwrap();
        let pending = pending_join(&folder, &code, &raw).ok().unwrap();
        let blocked = pending_join(&folder, "EREREREREREREREREREREQ", &test_invite([0x11; 16]))
            .err()
            .unwrap();
        assert_eq!(blocked.code, "access_join_pending");
        assert!(!blocked.message.contains(&invite));
        assert!(!blocked.message.contains(&code));
        remove_join(&folder, &pending);

        let key = "e".repeat(64);
        keep_joined_key(&folder, "remote", &key, Some(relay.clone()))
            .ok()
            .unwrap();
        let saved = kept(&folder, "remote").ok().flatten().unwrap();
        assert_eq!(saved.relay, Some(relay));

        let env = crate::env::load_from(|var| match var {
            crate::env::HOME => Some(home.path().to_string_lossy().into_owned()),
            _ => None,
        })
        .unwrap();
        assert_eq!(tool_key(&env), Err(BOT_TALK_ONLY.to_owned()));

        // A zero noise key in a tampered key file is refused as unreadable.
        hide_platform::fs::atomic::write_file(
            &key_path(&folder, "bad", Kept::Connected),
            json!({
                "schema_version": 1,
                "name": "bad",
                "key": key,
                "relay": {
                    "room": hide_relay_protocol::admission::room_id(&device.public_key()),
                    "noise_key": URL_SAFE_NO_PAD.encode([0u8; 32]),
                }
            })
            .to_string()
            .as_bytes(),
            hide_platform::fs::Access::Private,
        )
        .unwrap();
        assert_eq!(
            kept(&folder, "bad").err().map(|refusal| refusal.code),
            Some("access_key_unreadable".to_owned())
        );

        // --file and --from are refused before dialing the relay.
        let with_file = DeskThreadCommand::Send {
            bot: Some("hide".into()),
            text: "hi".into(),
            files: vec!["/tmp/a.txt".into()],
            intent: Some("i1".into()),
            from: None,
        };
        assert_eq!(
            relay_call(&with_file).err().map(|r| r.code),
            Some("bot_files_unsupported".to_owned())
        );
        let with_from = DeskThreadCommand::Reply {
            thread: 1,
            text: "hi".into(),
            files: vec![],
            intent: Some("i2".into()),
            from: Some("Other".into()),
        };
        assert_eq!(
            relay_call(&with_from).err().map(|r| r.code),
            Some(BOT_TALK_ONLY.to_owned())
        );
        let too_big = DeskThreadCommand::Send {
            bot: Some("hide".into()),
            text: "x".repeat(MAX_BODY_BYTES + 1),
            files: vec![],
            intent: Some("i3".into()),
            from: None,
        };
        assert_eq!(
            relay_call(&too_big).err().map(|r| r.code),
            Some("message_size".to_owned())
        );
    }

    #[test]
    fn a_damaged_key_file_is_refused_as_unreadable() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        assert!(write_key(&folder, "bot", &"b".repeat(64), Kept::Connected).is_ok());
        hide_platform::fs::atomic::write_file(
            &key_path(&folder, "bot", Kept::Connected),
            b"{not json",
            hide_platform::fs::Access::Private,
        )
        .unwrap();
        assert_eq!(
            kept(&folder, "bot").err().map(|refusal| refusal.code),
            Some("access_key_unreadable".to_owned())
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_key_file_others_can_read_is_refused() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        assert!(write_key(&folder, "bot", &"c".repeat(64), Kept::Connected).is_ok());
        let path = key_path(&folder, "bot", Kept::Connected);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            kept(&folder, "bot").err().map(|refusal| refusal.code),
            Some("access_key_unreadable".to_owned())
        );
    }

    #[test]
    fn several_keys_need_hide_access_and_requests_do_not_count_for_commands() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let mut env = crate::env::load_from(|key| match key {
            crate::env::HOME => Some(home.path().to_string_lossy().into_owned()),
            _ => None,
        })
        .unwrap();
        assert_eq!(tool_key(&env), Ok(None));
        assert!(write_key(&folder, "one", &"1".repeat(64), Kept::Connected).is_ok());
        assert_eq!(tool_key(&env), Ok(Some("1".repeat(64))));
        assert!(write_key(&folder, "two", &"2".repeat(64), Kept::Connected).is_ok());
        assert_eq!(tool_key(&env), Err("access_ambiguous".to_owned()));
        env.access = Some("two".to_owned());
        assert_eq!(tool_key(&env), Ok(Some("2".repeat(64))));
        env.access = Some("three".to_owned());
        assert_eq!(tool_key(&env), Err("access_not_connected".to_owned()));
        // A pane runs as its pane whatever keys its home keeps (B19).
        env.pane_id = Some("w1:p1".to_owned());
        assert_eq!(tool_key(&env), Ok(None));
    }

    /// A Claude Code session its own supervisor runs, a pane's conversation
    /// taken up from a spare process among them, carries the pane's name and
    /// `CLAUDE_JOB_DIR`: it is the pane's caller, never a bot, however many
    /// keys its home keeps (with-hide/hide#3902).
    #[test]
    fn a_claude_session_its_supervisor_runs_in_a_pane_never_takes_a_bots_key() {
        let home = tempfile::tempdir().unwrap();
        let folder = hide_kit::layout::access_keys(home.path());
        let load = |pairs: &[(&str, &str)]| {
            crate::env::load_from(|key| match key {
                crate::env::HOME => Some(home.path().to_string_lossy().into_owned()),
                _ => pairs
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| (*value).to_owned()),
            })
            .unwrap()
        };
        let in_pane = load(&[
            (crate::env::HIDE_PANE_ID, "w60:p6Y"),
            (
                hide_agent_hooks::pane::CLAUDE_JOB_DIR,
                "/Users/example/.claude/jobs/fb383ae6",
            ),
        ]);
        let outside = load(&[(
            hide_agent_hooks::pane::CLAUDE_JOB_DIR,
            "/Users/example/.claude/jobs/fb383ae6",
        )]);
        assert!(write_key(&folder, "one", &"1".repeat(64), Kept::Connected).is_ok());
        assert_eq!(tool_key(&in_pane), Ok(None));
        assert_eq!(tool_key(&outside), Ok(Some("1".repeat(64))));
        assert!(write_key(&folder, "two", &"2".repeat(64), Kept::Connected).is_ok());
        assert_eq!(tool_key(&in_pane), Ok(None));
        assert_eq!(tool_key(&outside), Err("access_ambiguous".to_owned()));
    }
}
