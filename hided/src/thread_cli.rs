//! `hide thread list|search|read|open|stop|ask|answer|call` (PRD hide-bot-threads D-05, B40-B42; PRD
//! Hide Bot 2 B18; PRD bot-to-bot-talk): Hide Bot's threads as the core answers them
//! (`hide_core::DeskThreadCommand`), drawn as text for an agent to read or
//! printed with `--json`. Both forms carry the same threads and items; a
//! read that left earlier replies out says so and names the command that
//! reads them. Who may read, and the refusal everyone else gets, are
//! `hide session`'s; only a Hide Bot thread's agent asks, in its own thread.

use std::fmt::Write as _;

use hide_core::{DeskThreadCommand, DeskThreadOpener};
use serde::Deserialize as _;
use serde_json::{Value, json};

use crate::env::Env;
use crate::session_cli::{age, one_line};

pub const USAGE: &str = "hide thread list [--limit <n>] [--json]\n\
     hide thread search <words> [--bot <id|name>] [--device <device id>] [--cursor <cursor>] [--json]\n\
     hide thread read <n> [--before <item> | --after <item>] [--device <device id>] [--json]\n\
     hide thread open --brief <text> --intent <key> [--json]\n\
     hide thread stop <n> [--json]\n\
     hide thread ask <question> [--option <answer>]... [--pane <pane>] [--thread <n>] [--no-result] [--json]\n\
     hide thread ask <#thread:item> --thread <n> [--json]\n\
     hide thread answer <#thread:item> [--json]\n\
     hide thread call <bot> [--device <device id>] --body <text> --intent <key> [--thread <n>] [--expect <line>] [--json]";

#[derive(Debug, Eq, PartialEq)]
pub struct Cli {
    pub command: DeskThreadCommand,
    pub json: bool,
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<Cli, String> {
    let verb = args.next().map(String::as_str).ok_or(USAGE)?;
    let mut json = false;
    let mut no_result = false;
    let mut words = Vec::new();
    let mut options: Vec<(&str, &str)> = Vec::new();
    let mut offered = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" if !json => json = true,
            "--no-result" if verb == "ask" && !no_result => no_result = true,
            "--option" if offered.len() < hide_core::DESK_ASK_OPTIONS_MAX => {
                let value = args.next().filter(|value| text(value)).ok_or(USAGE)?;
                offered.push(value.clone());
            }
            name @ ("--limit" | "--before" | "--after" | "--pane" | "--device" | "--brief"
            | "--intent" | "--bot" | "--cursor" | "--body" | "--thread" | "--expect") => {
                if options.iter().any(|(seen, _)| *seen == name) {
                    return Err(USAGE.to_owned());
                }
                let value = args.next().ok_or(USAGE)?;
                if matches!(
                    name,
                    "--pane" | "--device" | "--intent" | "--bot" | "--cursor" | "--expect"
                ) && !text(value)
                {
                    return Err(USAGE.to_owned());
                }
                options.push((name, value.as_str()));
            }
            other if other.starts_with('-') => return Err(USAGE.to_owned()),
            other => words.push(other),
        }
    }
    let option = |name: &str| {
        options
            .iter()
            .find(|(seen, _)| *seen == name)
            .map(|(_, value)| *value)
    };
    let allowed = |names: &[&str]| {
        options.iter().all(|(name, _)| names.contains(name))
            && (offered.is_empty() || names.contains(&"--option"))
    };
    let command = match (verb, words.as_slice()) {
        ("open", []) if allowed(&["--brief", "--intent"]) => {
            let command = DeskThreadCommand::Open {
                brief: option("--brief").ok_or(USAGE)?.to_owned(),
                intent: option("--intent").ok_or(USAGE)?.to_owned(),
            };
            if !command.valid() {
                return Err(USAGE.to_owned());
            }
            command
        }
        ("call", [bot]) if allowed(&["--device", "--body", "--intent", "--thread", "--expect"]) => {
            let command = DeskThreadCommand::Call {
                device: option("--device").map(str::to_owned),
                bot: (*bot).to_owned(),
                body: option("--body").ok_or(USAGE)?.to_owned(),
                intent: option("--intent").ok_or(USAGE)?.to_owned(),
                thread: option("--thread")
                    .map(|value| thread_number(value).ok_or(USAGE))
                    .transpose()?,
                expect: option("--expect").map(str::to_owned),
            };
            if !command.valid() {
                return Err(USAGE.to_owned());
            }
            command
        }
        ("stop", [number]) if allowed(&[]) => DeskThreadCommand::Stop {
            thread: thread_number(number).ok_or(USAGE)?,
        },
        ("ask", [question])
            if allowed(&["--option", "--pane", "--thread"]) && !question.trim().is_empty() =>
        {
            DeskThreadCommand::Ask {
                question: (*question).to_owned(),
                options: offered.clone(),
                pane: option("--pane").map(str::to_owned),
                thread: option("--thread")
                    .map(|value| thread_number(value).ok_or(USAGE))
                    .transpose()?,
                no_result,
            }
        }
        ("answer", [question]) if allowed(&[]) => {
            let (thread, rest) = question.split_once(':').ok_or(USAGE)?;
            let (item, said) = match rest.split_once(':') {
                Some((item, said)) => (item, Some(said)),
                None => (rest, None),
            };
            let number = |word: &str| word.parse::<u64>().map_err(|_| USAGE.to_owned());
            DeskThreadCommand::Answer {
                thread: thread_number(thread).ok_or(USAGE)?,
                item: number(item)?,
                said: said.map(number).transpose()?,
            }
        }
        ("list", []) if allowed(&["--limit"]) => DeskThreadCommand::List {
            limit: option("--limit")
                .map(|value| value.parse::<u32>().map_err(|_| USAGE.to_owned()))
                .transpose()?,
            bot: None,
        },
        ("search", [words]) if allowed(&["--bot", "--device", "--cursor"]) => {
            let command = DeskThreadCommand::Search {
                words: (*words).to_owned(),
                bot: option("--bot").map(str::to_owned),
                device: option("--device").map(str::to_owned),
                cursor: option("--cursor").map(str::to_owned),
            };
            if !command.valid() {
                return Err(USAGE.to_owned());
            }
            command
        }
        ("read", [number])
            if allowed(&["--before", "--after", "--device"])
                && (option("--before").is_none() || option("--after").is_none()) =>
        {
            DeskThreadCommand::Read {
                thread: thread_number(number).ok_or(USAGE)?,
                before: option("--before")
                    .map(|value| value.parse::<u64>().map_err(|_| USAGE.to_owned()))
                    .transpose()?,
                device: option("--device").map(str::to_owned),
                after: option("--after")
                    .map(|value| value.parse::<u64>().map_err(|_| USAGE.to_owned()))
                    .transpose()?,
                wait: false,
            }
        }
        _ => return Err(USAGE.to_owned()),
    };
    Ok(Cli { command, json })
}

/// A text option's value: one line of words that is no option.
pub(crate) fn text(value: &str) -> bool {
    !value.is_empty() && !value.starts_with("--") && !value.chars().any(char::is_control)
}

/// A thread's number above 0, written bare or as `#12`.
pub(crate) fn thread_number(word: &str) -> Option<u64> {
    let digits = word.strip_prefix('#').unwrap_or(word);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok().filter(|number| *number > 0)
}

pub fn run(env: &Env, cli: &Cli) -> Result<(), String> {
    run_command(env, &cli.command, cli.json, Spelling::Thread)
}

/// The topic a read of Hide Bot's threads was typed under, which the hints
/// it prints name again: an agent in a pane reads with `hide thread`, an
/// outside connection with `hide bot` (PRD external-connections B32).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Spelling {
    Thread,
    Bot,
}

impl Spelling {
    fn topic(self) -> &'static str {
        match self {
            Self::Thread => "thread",
            Self::Bot => "bot",
        }
    }
}

/// Runs `command` as `hide thread` and `hide bot` both do: the same core
/// command, the same answer, printed with `--json` or drawn as text whose
/// hints name the command again in the caller's `spelling`.
pub fn run_command(
    env: &Env,
    command: &DeskThreadCommand,
    json: bool,
    spelling: Spelling,
) -> Result<(), String> {
    let refusal = |reason: &str, next_action: &str| {
        crate::cli_answer::print(
            &json!({"ok": false, "reason": reason, "next_action": next_action}),
        );
        Err(reason.to_owned())
    };
    let mut credential = match crate::workspace_cli::Credential::acquire(env) {
        Ok(credential) => credential,
        Err(reason) => return refusal(&reason, crate::cli::bootstrap_next_action(&reason)),
    };
    let answer = match crate::workspace_cli::request_thread(&mut credential, command) {
        Ok(answer) => answer,
        Err(reason) => return refusal(&reason, crate::cli::request_next_action(&reason)),
    };
    if answer["ok"] != true {
        let reason = answer["reason"]
            .as_str()
            .unwrap_or("desk_thread_unavailable");
        let next = answer["next_action"].as_str().unwrap_or(reason);
        return refusal(reason, next);
    }
    let value = &answer["result"];
    if json {
        crate::cli_answer::print(&json!({"ok": true, "value": value}));
    } else {
        print!(
            "{}",
            draw(
                command,
                value,
                spelling,
                hide_core::links::now_ms(),
                &jiff::tz::TimeZone::system()
            )
        );
    }
    Ok(())
}

/// The answer to `command` as text, a search's times in `zone`.
pub(crate) fn draw(
    command: &DeskThreadCommand,
    value: &Value,
    spelling: Spelling,
    now: u64,
    zone: &jiff::tz::TimeZone,
) -> String {
    match command {
        DeskThreadCommand::List { bot, .. } => {
            let more = match (spelling, bot) {
                (Spelling::Bot, Some(bot)) => format!("hide bot list {bot}"),
                _ => "hide thread list".to_owned(),
            };
            draw_list(&one_line(value), now, &more)
        }
        DeskThreadCommand::Search { .. } => draw_search(&one_line(value), zone),
        DeskThreadCommand::Read { thread, .. } => draw_read(value, *thread, now, spelling),
        DeskThreadCommand::Open { .. } => format!("opened thread #{}\n", value["thread"]),
        DeskThreadCommand::Stop { .. } => format!("stopped thread #{}\n", value["thread"]),
        DeskThreadCommand::Call { bot, device, .. } => format!(
            "called {bot}{} in thread #{} (talk {} of {}); {}\n",
            device
                .as_ref()
                .map_or_else(String::new, |device| format!(" on {device}")),
            value["thread"],
            value["call"],
            value["total"],
            match value["waiting"].as_u64() {
                Some(out @ 2..) => format!(
                    "{out} calls are out: end your turn once every bot you need is called, and you are woken once, with what each said"
                ),
                Some(1) => "call any other bot you need in this turn too, then end it: you are woken once, with what each said".to_owned(),
                _ => "end your turn, its answer comes back to you".to_owned(),
            }
        ),
        DeskThreadCommand::Ask { no_result, .. } => format!(
            "asked the operator in thread #{0} (its name: #{0}:{1}); {2}end your turn, their answer comes as your next message\n",
            value["thread"],
            value["item"],
            match no_result {
                true =>
                    "with --no-result nothing you write in this turn is told to anyone, so if you did or do any other work in it, ask again without --no-result; else ",
                false => "",
            }
        ),
        DeskThreadCommand::Answer { .. } => {
            let asked_for: Vec<String> = value["asked_for"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|thread| format!("#{thread}"))
                .collect();
            let whom = match asked_for.is_empty() {
                true => String::new(),
                false => format!(
                    "; you asked it for the result of thread {}: when work there goes on with this answer, send it there with hide letter send hide:thread:<n> --kind request",
                    asked_for.join(", ")
                ),
            };
            format!(
                "passed the operator's own words to #{}:{}{whom}\n",
                value["thread"], value["item"]
            )
        }
        DeskThreadCommand::Bots {} => draw_bots(&one_line(value)),
        DeskThreadCommand::Send { .. } | DeskThreadCommand::Reply { .. } => {
            let item = value["item"]
                .as_u64()
                .map_or_else(String::new, |item| format!(", item {item}"));
            let after = value["item"]
                .as_u64()
                .map_or_else(String::new, |item| format!(" --after {item}"));
            format!(
                "sent in thread #{}{item}; wait for its answer with hide bot read {}{after} --wait\n",
                value["thread"], value["thread"]
            )
        }
    }
}

/// The bots a connection may talk with, the default first.
fn draw_bots(value: &Value) -> String {
    let list = |field: &str| value[field].as_array().cloned().unwrap_or_default();
    let (bots, on_devices) = (list("bots"), list("device_bots"));
    if bots.is_empty() && on_devices.is_empty() {
        return "no Hide Bot bots\n".to_owned();
    }
    let mut text = String::new();
    for bot in &bots {
        let _ = writeln!(
            text,
            "{} · {} · {}",
            bot["id"].as_str().unwrap_or("-"),
            bot["name"].as_str().unwrap_or("-"),
            bot["agent"].as_str().unwrap_or("no agent"),
        );
    }
    // A bot of another device is called with that device beside its id.
    for bot in &on_devices {
        let _ = writeln!(
            text,
            "{} --device {} · {} on {}{}",
            bot["id"].as_str().unwrap_or("-"),
            bot["device_id"].as_str().unwrap_or("-"),
            bot["name"].as_str().unwrap_or("-"),
            bot["device"].as_str().unwrap_or("-"),
            match bot["unreachable"].as_str() {
                Some(why) => format!(" · {why}"),
                None => String::new(),
            },
        );
    }
    text
}

/// What to do after the core refused a `hide thread` command.
pub fn next_action(code: &str) -> &'static str {
    match code {
        "invalid_request" => {
            "Check hide thread arguments: --limit 1-100, a thread number above 0, a question of at most 2 KiB with at most 6 options of 200 bytes; a waiting question named in place of a new one is on a card of your own conversation, put up with no --thread, and takes --thread <n> of a thread whose result you were told, and no other option; --no-result is a work thread's"
        }
        "desk_search_bot" => {
            "Name one bot with --bot from hide bot list. In a bot seat, omit --bot to search your own bot"
        }
        "desk_search_cursor" => {
            "The search position is no longer valid. Repeat the search without --cursor"
        }
        "desk_conversation_only" => {
            "Open work when the operator next writes in this bot's conversation, or stop work from there"
        }
        "intent_conflict" => "Choose a new --intent for a different task or turn",
        "desk_talk_off" => {
            "This room turned bots calling bots off: tell the operator in your own words instead"
        }
        "desk_talk_used_up" => {
            "The talk used its count: sum up both views and ask the operator with hide thread ask"
        }
        "desk_talk_none" => {
            "Call a bot while answering the operator's message, or while answering a call of the talk"
        }
        "desk_call_not_lead" => {
            "Only the bot that leads this thread calls others: say in your reply which bot is needed and for what, and end your turn"
        }
        "desk_thread_bots_full" => {
            "As many bots take part there as a thread takes, the lead among them: go on with those, or ask one that takes part"
        }
        // From the older Hide of a device this bot works for.
        "desk_thread_two_bots" => {
            "Two bots already take part there: say in your reply which other bot is needed and for what"
        }
        "desk_call_self" => "Call another bot's id from hide bot list, not your own",
        "desk_call_third_device" => {
            "This work came from another device: call a bot of that device or of this one, and say in your reply that a third device's bot is needed"
        }
        "machine_unavailable" => {
            "That bot's device is not connected now, and nothing was counted: tell the operator, or go on without that bot"
        }
        "machine_not_permitted" => {
            "This device may not open that one now: tell the operator, who connects devices in Settings"
        }
        "update_needed" => {
            "The Hide on that device is too old to talk with bots of another: tell the operator to update it there"
        }
        "desk_queued_full" => {
            "That bot has as many messages waiting as it may: go on without it, or call it again after its next reply"
        }
        "desk_ask_not_lead" => {
            "Only the bot that leads this thread asks the operator: put your question in your reply and end your turn, and that bot hears it with your answer; when the operator wrote to you themselves, they read it there"
        }
        "desk_ask_other_device" => {
            "You work for a conversation on another device, and this question cannot stand there: its Hide is too old to show one, or it is about using this computer's screen. Write it in your reply"
        }
        "desk_bot_unknown" => "Pick a live bot's id from hide bot list",
        "desk_bot_posts_full" => {
            "Tell the operator four bot threads are waiting and try again after one starts"
        }
        "desk_posts_full" => {
            "Tell the operator eight threads are waiting and try again when a seat opens"
        }
        "desk_thread_taken" => "Read the thread with hide thread read <n> to see its current work",
        "desk_thread_unsaved" => "Check storage and retry the same intent",
        "desk_ask_not_bot" => {
            "Only a Hide Bot thread's agent asks with hide thread ask; a session asks its parent with hide letter send"
        }
        "desk_not_running" => "Your Hide Bot seat closed; the thread's next turn can ask",
        "desk_ask_unsaved" => {
            "Hide could not keep your question on disk; ask it again with hide thread ask"
        }
        "desk_ask_full" => {
            "The operator already has as many of your questions as the conversation holds: wait for an answer, or add this one to your reply"
        }
        "desk_ask_stands" => {
            "That thread's own question is on the operator's list already, and their answer goes back to the bot that asked it. Do not ask it again: tell the operator the result alone"
        }
        "desk_ask_put_away" => {
            "The operator put that thread's own question away without answering it, so it is not on their list. Do not ask it again or send them to it: tell the operator the result alone"
        }
        "desk_answer_not_bot" => {
            "Only a Hide Bot's main conversation passes the operator's words on with hide thread answer"
        }
        "desk_answer_no_words" => {
            "There are no words to pass on: this turn answers no message of the operator's that could answer a question. Wait until they answer"
        }
        "desk_answer_on_card" => {
            "That one takes no words: tell the operator to press it over their message box"
        }
        "desk_ask_not_waiting" => {
            "That question no longer waits, so nothing went there: read its thread, and unless it was answered already, tell the operator so and which question stands there now"
        }
        "desk_pane_not_own" => "Name a pane of a session your thread started, or leave out --pane",
        "thread_not_found" => "Check the thread number or report that the source is unavailable",
        "item_not_found" => {
            "The thread no longer holds that item; read its newest page with hide thread read <n> and go on from an item it shows"
        }
        "desk_bots_unreadable" => {
            "Hide cannot read the bot list. Check storage and the installed Hide version before retrying"
        }
        "desk_threads_unreadable" => "A newer Hide wrote Hide Bot's threads; update Hide",
        "thread_on_another_device" => {
            "The thread is kept on another machine than this one; tell the operator, who can open it in Hide Bot there"
        }
        _ => "Retry; the reason is in Hide's diagnostic log",
    }
}

/// Who opened a thread, read through the core's own type so the printed
/// name follows its wire (review O4).
fn opener(row: &Value) -> Option<&'static str> {
    if row["opener"].is_null() {
        return Some(sent_author(row).map_or("operator", |(kind, _)| kind));
    }
    DeskThreadOpener::deserialize(&row["opener"])
        .ok()
        .map(|opener| opener.name())
}

/// The writer a page sent over the relay names (`PhoneThreadPage`, whose
/// rows and posts keep an author as one name of its kind): an automation or
/// a connection; none is the operator.
fn sent_author(value: &Value) -> Option<(&'static str, &str)> {
    ["automation", "connection"]
        .into_iter()
        .find_map(|kind| value[kind].as_str().map(|name| (kind, name)))
}

/// The newest threads first, one line each.
fn draw_list(value: &Value, now: u64, more: &str) -> String {
    let threads = value["threads"].as_array().cloned().unwrap_or_default();
    let mut text = String::new();
    if threads.is_empty() {
        text.push_str("no Hide Bot threads\n");
        return text;
    }
    for row in &threads {
        let _ = writeln!(
            text,
            "{}{} {} · {} · {} · {} replies · {} sessions · {}  {}",
            if row["source"] == "conversation" {
                "conversation "
            } else {
                "#"
            },
            row["number"],
            row["state"].as_str().unwrap_or("-"),
            opener(row).unwrap_or("-"),
            row["agent"].as_str().unwrap_or("no agent yet"),
            row["replies"],
            row["sessions"],
            age(now, &row["last_at_unix_ms"]),
            row["title"].as_str().unwrap_or_default(),
        );
    }
    if value["more"] == true {
        let _ = writeln!(
            text,
            "older threads left out; {more} --limit {} shows more",
            hide_core::DESK_THREAD_LIST_MAX
        );
    }
    text
}

/// A search's page: each match with the wall time it was said, in `zone`,
/// as an automation's times are written, so the agent can tell which
/// decision is the newest and name its date (mission-163 fix ③).
fn draw_search(page: &Value, zone: &jiff::tz::TimeZone) -> String {
    let mut text = format!(
        "bot {} · device {} · conversation and work threads\n",
        page["bot"].as_str().unwrap_or_default(),
        page["device_id"].as_str().unwrap_or_default()
    );
    if let Some(hits) = page["hits"].as_array() {
        if hits.is_empty() {
            text.push_str("No matches on this page.\n");
        }
        for hit in hits {
            let _ = writeln!(
                text,
                "#{}:{} · {} · {}",
                hit["thread"],
                hit["item"],
                hit["at_unix_ms"].as_u64().map_or_else(
                    || "-".to_owned(),
                    |at| hide_core::automations::local_minute(at, zone)
                ),
                hit["text"].as_str().unwrap_or_default()
            );
        }
        if let Some((first, rest)) = hits.split_first()
            && rest.iter().any(|hit| hit["thread"] != first["thread"])
        {
            text.push_str(
                "Matches come from more than one thread: if their decisions differ, the newest confirmed one is the answer. Give it with its date and source, then the earlier one briefly with its date.\n",
            );
        }
    }
    if let Some(gaps) = page["unreadable"].as_array() {
        for thread in gaps {
            let _ = writeln!(text, "Partial search: unreadable history in #{thread}");
        }
    }
    text.push_str(
        "For what was decided or said before, read only earlier matches. Do not list threads or sessions. Report missing evidence and gaps. For any other question no match is no answer: read the project's files.\n",
    );
    if let Some(next) = page["next"].as_str() {
        let _ = writeln!(text, "Continue the same search with --cursor {next}");
    }
    text
}

/// A thread's first post, then its replies oldest first, with a line for
/// each session card, letter and question; the words the operator and Hide
/// Bot wrote keep their lines.
fn draw_read(page: &Value, thread: u64, now: u64, spelling: Spelling) -> String {
    let mut text = String::new();
    // A wait the connection or Hide Bot ended has no page to draw (B27,
    // B29, B30).
    if page["row"].is_null() {
        if let Some(ended) = page["ended"].as_str() {
            let _ = writeln!(text, "wait ended: {ended}");
        }
        return text;
    }
    let row = one_line(&page["row"]);
    let _ = writeln!(
        text,
        "{}{thread} {} · {} · {}",
        if row["source"] == "conversation" {
            "conversation "
        } else {
            "#"
        },
        row["title"].as_str().unwrap_or_default(),
        row["agent"].as_str().unwrap_or("no agent yet"),
        row["state"].as_str().unwrap_or("-"),
    );
    if row["source"] != "conversation" {
        let head = &page["head"];
        let _ = writeln!(
            text,
            "\n[{}] {} · {}",
            head["item"],
            author(&row, "opener"),
            age(now, &head["at_unix_ms"])
        );
        words(
            &mut text,
            head["text"].as_str().unwrap_or_default(),
            &head["mentions"],
            post_files(head),
        );
    }
    if page["more"] == true
        && let Some(first) = page["items"].get(0).and_then(|item| item["id"].as_u64())
    {
        let _ = writeln!(
            text,
            "\nearlier replies left out; hide {} read {thread} --before {first} reads them",
            spelling.topic()
        );
    }
    // A session the thread started has its card on its tab (`spawned`),
    // keyed by its job; a session a chip names has its own in `cards`
    // (review round 2, S6).
    let cards: Vec<Value> = page["spawned"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|tab| !tab["card"].is_null())
        .map(|tab| {
            let mut card = tab["card"].clone();
            card["id"] = tab["job_id"].clone();
            card
        })
        .chain(page["cards"].as_array().into_iter().flatten().cloned())
        .collect();
    for item in page["items"].as_array().into_iter().flatten() {
        item_text(&mut text, item, &cards, now);
    }
    if page["newer"] == true
        && let Some(last) = page["items"]
            .as_array()
            .and_then(|items| items.last())
            .and_then(|item| item["id"].as_u64())
    {
        let _ = writeln!(
            text,
            "\nRead later replies with hide {} read {thread} --after {last}",
            spelling.topic()
        );
    }
    for message in page["queued"].as_array().into_iter().flatten() {
        let _ = writeln!(text, "\n{} · waiting to be sent", author(message, "author"));
        words(
            &mut text,
            message["text"].as_str().unwrap_or_default(),
            &message["mentions"],
            post_files(message),
        );
    }
    if let Some(ended) = page["ended"].as_str() {
        let _ = writeln!(text, "\nwait ended: {ended}");
    }
    text
}

/// Who wrote `value`, by the name `field` keeps: the operator when unsaid,
/// an automation or a connection by its name then (PRD external-connections
/// B11).
fn author(value: &Value, field: &str) -> String {
    let author = &value[field];
    if author.is_null()
        && let Some((kind, name)) = sent_author(value)
    {
        return format!("{kind} {}", one_line(&json!(name)).as_str().unwrap_or("-"));
    }
    match author["kind"].as_str() {
        Some("automation" | "connection") => format!(
            "{} {}",
            author["kind"].as_str().unwrap_or_default(),
            one_line(&author["name"]).as_str().unwrap_or("-")
        ),
        _ => "operator".to_owned(),
    }
}

/// The names of the files a post carried: its `attachments`, or the names a
/// page sent over the relay keeps in `files`.
fn post_files(post: &Value) -> &Value {
    if post["attachments"].is_null() {
        &post["files"]
    } else {
        &post["attachments"]
    }
}

/// The operator's words with each chip read as its name, then the names of
/// the files they carried.
fn words(text: &mut String, words: &str, mentions: &Value, files: &Value) {
    let mentions: Vec<hide_core::DeskMention> =
        serde_json::from_value(mentions.clone()).unwrap_or_default();
    let _ = writeln!(text, "{}", hide_core::desk::named_text(words, &mentions));
    let names: Vec<&str> = files
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| file["name"].as_str())
        .collect();
    if !names.is_empty() {
        let _ = writeln!(
            text,
            "files: {}",
            one_line(&json!(names.join(", ")))
                .as_str()
                .unwrap_or_default()
        );
    }
}

/// One item of the conversation.
fn item_text(text: &mut String, item: &Value, cards: &[Value], now: u64) {
    let line = |value: &Value| one_line(value).as_str().unwrap_or_default().to_owned();
    match item["kind"].as_str() {
        Some("user") => {
            let _ = writeln!(
                text,
                "\n[{}] {} · {}",
                item["id"],
                author(item, "author"),
                age(now, &item["at_ms"])
            );
            words(
                text,
                item["text"].as_str().unwrap_or_default(),
                &item["mentions"],
                post_files(item),
            );
        }
        Some("reply") => {
            let _ = writeln!(
                text,
                "\n[{}] Hide Bot · {}",
                item["id"],
                age(now, &item["at_ms"])
            );
            let _ = writeln!(text, "{}", item["text"].as_str().unwrap_or_default());
            // A connection's read gives each file as a path of this machine,
            // or why it could not come (B15).
            for file in item["files"].as_array().into_iter().flatten() {
                let _ = match file["path"].as_str() {
                    Some(_) => writeln!(text, "file: {}", line(&file["path"])),
                    None => writeln!(
                        text,
                        "file {}: {}",
                        line(&file["name"]),
                        line(&file["error"])
                    ),
                };
            }
        }
        Some("handed") => {
            let _ = writeln!(
                text,
                "\nletter ({}) from {}: {}",
                line(&item["letter_kind"]),
                line(&item["name"]),
                line(&item["line"])
            );
        }
        Some("letter") => {
            let _ = writeln!(
                text,
                "\nletter ({}) from {} to Hide Bot: {}",
                line(&item["letter_kind"]),
                line(&item["name"]),
                line(&item["line"])
            );
        }
        Some("answered") => {
            let _ = writeln!(
                text,
                "\nHide Bot answered {}: {}",
                line(&item["name"]),
                line(&item["sent"])
            );
        }
        Some("mission_answer") => {
            let _ = writeln!(
                text,
                "\n[{}] operator answered {} · {}",
                item["id"],
                line(&item["mission"]),
                age(now, &item["at_ms"])
            );
            let _ = writeln!(text, "question: {}", line(&item["question"]));
            let option = item["option"]
                .as_u64()
                .map_or_else(String::new, |option| format!(" (option {option})"));
            let _ = writeln!(text, "answer: {}{option}", line(&item["answer"]));
        }
        Some("ask") => {
            let about = item["session"]["name"]
                .as_str()
                .map_or_else(String::new, |_| {
                    format!(" about {}", line(&item["session"]["name"]))
                });
            let _ = writeln!(
                text,
                "\n[{}] Hide Bot asks the operator{about}: {}",
                item["id"],
                line(&item["question"])
            );
            let options: Vec<String> = item["choices"]
                .as_array()
                .into_iter()
                .flatten()
                .map(line)
                .collect();
            if !options.is_empty() {
                let _ = writeln!(text, "options: {}", options.join(" | "));
            }
            match item["answer"]["text"].as_str() {
                Some(_) => {
                    let _ = writeln!(text, "answered: {}", line(&item["answer"]["text"]));
                }
                None => {
                    let _ = writeln!(text, "waiting for the operator");
                }
            }
        }
        Some("job") => {
            let card = cards.iter().find(|card| card["id"] == item["job_id"]);
            // An open session says what its agent does; any other its state.
            let state = |card: &Value| match card["activity"].as_str() {
                Some(_) if card["state"] == "open" => line(&card["activity"]),
                _ => line(&card["state"]),
            };
            let _ = writeln!(
                text,
                "\nsession {} · {}",
                card.map_or_else(|| line(&item["job_id"]), |card| line(&card["title"])),
                card.map_or_else(|| "gone".to_owned(), state)
            );
        }
        Some("approval") => {
            let _ = writeln!(
                text,
                "\n[{}] asked to run: {} · {}",
                item["id"],
                line(&item["command"]),
                line(&item["state"])
            );
        }
        Some("model") => {
            let _ = writeln!(
                text,
                "\nmodel {} {}",
                line(&item["model"]),
                line(&item["effort"])
            );
        }
        Some("notice") => {
            let _ = writeln!(text, "\nnotice: {}", line(&item["notice"]));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The opener as the core writes it on a row.
    fn operator() -> Value {
        serde_json::to_value(DeskThreadOpener::default()).unwrap()
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_search_without_earlier_evidence_does_not_suggest_a_wider_list() {
        let current = json!({"thread":1, "item":6, "at_unix_ms":4, "text":"보관 기간은?"});
        for page in [
            json!({"hits":[]}),
            json!({"hits":[current]}),
            json!({"hits":[], "unreadable":[7], "next":"7:9:1:2"}),
        ] {
            let text = draw_search(&page, &jiff::tz::TimeZone::UTC);
            assert!(text.contains("Do not list threads or sessions"), "{text}");
            assert!(text.contains("earlier matches"), "{text}");
            // mission-181: a question about anything else is not over here.
            assert!(
                text.contains(
                    "For any other question no match is no answer: read the project's files."
                ),
                "{text}"
            );
        }
        let missing = next_action("thread_not_found");
        assert!(!missing.contains("list"), "{missing}");
        assert!(missing.contains("thread number"), "{missing}");
    }

    /// Mission-163 fix ③ (operator decision 2026-12-17): matches from
    /// different threads that disagree are settled by the newest, which
    /// the answer gives with its date, the earlier one following briefly.
    #[test]
    fn a_search_across_threads_answers_with_the_newest_and_dates_the_earlier() {
        let hit = |n, i| json!({"thread":n, "item":i, "at_unix_ms":i, "text":"day"});
        let mut page = json!({"bot":"hide", "device_id":"here", "hits":[hit(7, 2), hit(7, 3)]});
        let utc = jiff::tz::TimeZone::UTC;
        let advice = "the newest confirmed one is the answer";
        assert!(!draw_search(&page, &utc).contains(advice));
        page["hits"].as_array_mut().unwrap().push(hit(8, 1));
        let text = draw_search(&page, &utc);
        assert!(text.contains(advice), "{text}");
        assert!(
            text.contains("the earlier one briefly with its date"),
            "{text}"
        );
        assert!(!text.contains("ask which applies"), "{text}");
    }

    #[test]
    fn a_search_points_to_the_source_and_says_what_it_skipped_and_where_to_resume() {
        assert!(next_action("desk_bots_unreadable").contains("bot list"));
        let cli = parse(args(&["search", "결제", "--bot", "hide", "--cursor", "1:2:3:4"]).iter())
            .unwrap();
        // 2026-12-16 00:30 UTC is 09:30 that day in Seoul.
        let page = json!({"bot":"hide", "device_id":"here",
            "hits":[{"thread":7, "item":5, "at_unix_ms":1_797_381_000_000_u64, "text":"결제 변경"}],
            "unreadable":[8], "next":"7:9:1:2"});
        let seoul = jiff::tz::TimeZone::get("Asia/Seoul").unwrap();
        let text = draw(&cli.command, &page, Spelling::Thread, 2000, &seoul);
        assert!(!text.contains("since epoch"), "{text}");
        for word in [
            "#7:5 · 2026-12-16 09:30 · 결제 변경",
            "결제 변경",
            "unreadable",
            "#8",
            "read only earlier matches",
            "--cursor 7:9:1:2",
        ] {
            assert!(text.contains(word), "{text}");
        }
        for bad in [
            vec!["search", " "],
            vec!["search", "a", "--after", "1"],
            vec!["search", "a", "--bot", "a", "--bot", "b"],
        ] {
            assert!(parse(args(&bad).iter()).is_err());
        }
    }

    #[test]
    fn opening_and_stopping_work_name_the_thread_and_refusals_name_the_next_step() {
        let open =
            parse(args(&["open", "--intent", "edit-4", "--brief", "change the file"]).iter())
                .unwrap();
        assert_eq!(
            open.command,
            DeskThreadCommand::Open {
                brief: "change the file".into(),
                intent: "edit-4".into()
            }
        );
        let stop = parse(args(&["stop", "#7", "--json"]).iter()).unwrap();
        assert!(stop.json);
        assert_eq!(stop.command, DeskThreadCommand::Stop { thread: 7 });
        for (question, said) in [("#7:12", None), ("7:12", None), ("#7:12:40", Some(40))] {
            assert_eq!(
                parse(args(&["answer", question]).iter()).unwrap().command,
                DeskThreadCommand::Answer {
                    thread: 7,
                    item: 12,
                    said,
                }
            );
        }
        for refused in [
            &["answer"][..],
            &["answer", "#7"],
            &["answer", "#7:12:"],
            &["answer", "#7:12", "yes"],
        ] {
            assert!(parse(args(refused).iter()).is_err(), "{refused:?}");
        }
        for (command, expected) in [
            (open.command, "opened thread #7"),
            (stop.command, "stopped thread #7"),
        ] {
            assert_eq!(
                draw(
                    &command,
                    &json!({"thread":7}),
                    Spelling::Thread,
                    0,
                    &jiff::tz::TimeZone::UTC
                )
                .trim(),
                expected
            );
        }
        for invalid in [
            &["open", "--brief", "a", "--intent", "-x"][..],
            &["stop", "0"],
            &["stop", "3", "--device", "other"],
        ] {
            assert!(parse(args(invalid).iter()).is_err());
        }
        for hint in [
            crate::server::delivery_next_action("desk_open_thread"),
            hide_core::missions::next_action("desk_open_thread"),
        ] {
            assert!(hint.contains("hide thread open --brief"));
        }
        assert!(
            crate::server::delivery_next_action("desk_conversation_only").contains("--kind report")
        );
        assert!(next_action("desk_bot_posts_full").contains("four bot threads"));
        assert!(next_action("desk_ask_put_away").contains("put that thread's own question away"));
        assert!(next_action("intent_conflict").contains("new --intent"));
        assert!(next_action("desk_conversation_only").contains("operator next writes"));
        assert!(crate::desk_talk::next_action("desk_posts_full").contains("eight threads"));
    }

    #[test]
    fn a_call_names_its_bot_count_and_end_and_an_ask_may_name_its_thread() {
        let call = parse(
            args(&[
                "call",
                "b2",
                "--body",
                "A안 B안 중 골라 줘",
                "--intent",
                "pick-1",
                "--thread",
                "#4",
                "--expect",
                "고른 문구",
            ])
            .iter(),
        )
        .unwrap();
        assert_eq!(
            call.command,
            DeskThreadCommand::Call {
                device: None,
                bot: "b2".into(),
                body: "A안 B안 중 골라 줘".into(),
                intent: "pick-1".into(),
                thread: Some(4),
                expect: Some("고른 문구".into()),
            }
        );
        assert_eq!(
            draw(
                &call.command,
                &json!({"thread": 4, "call": 2, "total": 6, "left": 4}),
                Spelling::Thread,
                0,
                &jiff::tz::TimeZone::UTC
            ),
            "called b2 in thread #4 (talk 2 of 6); end your turn, its answer comes back to you\n"
        );
        // A thread's lead hears of all its calls at once.
        let out = |waiting: u64| {
            let value = json!({"thread": 4, "call": 3, "total": 6, "left": 3, "waiting": waiting});
            let zone = &jiff::tz::TimeZone::UTC;
            draw(&call.command, &value, Spelling::Thread, 0, zone)
        };
        assert!(out(1).contains("call any other bot you need in this turn too"));
        assert!(out(3).contains("3 calls are out") && out(3).contains("woken once"));
        assert!(matches!(
            parse(args(&["call", "b2", "--body", "hi", "--intent", "k"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Call {
                thread: None,
                expect: None,
                ..
            }
        ));
        assert!(matches!(
            parse(args(&["ask", "어느 쪽이에요?", "--thread", "7"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Ask {
                thread: Some(7),
                no_result: false,
                ..
            }
        ));
        assert!(matches!(
            parse(args(&["ask", "어느 쪽이에요?", "--no-result"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Ask {
                no_result: true,
                ..
            }
        ));
        assert!(parse(args(&["list", "--no-result"]).iter()).is_err());
        // A bot of another device, by the device's id (PRD bot-other-device).
        let there = parse(
            args(&[
                "call", "b3", "--device", "mini", "--body", "hi", "--intent", "k",
            ])
            .iter(),
        )
        .unwrap()
        .command;
        assert!(matches!(
            &there,
            DeskThreadCommand::Call { device: Some(device), bot, .. } if device == "mini" && bot == "b3"
        ));
        assert!(
            draw(
                &there,
                &json!({"thread": 4, "call": 1, "total": 6, "left": 5}),
                Spelling::Thread,
                0,
                &jiff::tz::TimeZone::UTC
            )
            .starts_with("called b3 on mini in thread #4")
        );
        for wrong in [
            &["call", "b2", "--intent", "k"][..],
            &["call", "b2", "--body", "hi"],
            &["call", "--body", "hi", "--intent", "k"],
            &["call", "b2", "b3", "--body", "hi", "--intent", "k"],
            &[
                "call", "b2", "--body", "hi", "--intent", "k", "--thread", "0",
            ],
            &[
                "call", "b2", "--body", "hi", "--intent", "k", "--until", "x",
            ],
            &[
                "call", "b2", "--body", "hi", "--intent", "k", "--pane", "w1:p1",
            ],
            &["ask", "a", "--thread", "x"],
        ] {
            assert_eq!(
                parse(args(wrong).iter()),
                Err(USAGE.to_owned()),
                "{wrong:?}"
            );
        }
        assert!(next_action("desk_talk_used_up").contains("hide thread ask"));
        assert!(next_action("desk_talk_off").contains("own words"));
        assert!(next_action("desk_thread_bots_full").contains("go on with those"));
        assert!(next_action("desk_thread_two_bots").contains("in your reply"));
        assert!(next_action("desk_call_not_lead").contains("in your reply"));
        assert!(next_action("desk_ask_not_lead").contains("in your reply"));
        assert!(next_action("desk_call_self").contains("hide bot list"));
        assert!(next_action("machine_unavailable").contains("nothing was counted"));
        assert!(next_action("desk_call_third_device").contains("third device"));
    }

    #[test]
    fn a_thread_is_named_bare_or_with_its_mark_and_a_wrong_form_is_the_usage() {
        for number in ["12", "#12"] {
            let cli = parse(args(&["read", number, "--before", "40", "--json"]).iter()).unwrap();
            assert_eq!(
                cli,
                Cli {
                    command: DeskThreadCommand::Read {
                        thread: 12,
                        before: Some(40),
                        device: None,
                        after: None,
                        wait: false,
                    },
                    json: true
                }
            );
        }
        assert!(matches!(
            parse(args(&["read", "12", "--after", "40"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Read {
                after: Some(40),
                before: None,
                ..
            }
        ));
        assert!(parse(args(&["read", "12", "--after", "40", "--before", "50"]).iter()).is_err());
        // A thread's copied reference names the machine whose core keeps it.
        assert_eq!(
            parse(args(&["read", "11", "--device", "14ad0319"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Read {
                thread: 11,
                before: None,
                device: Some("14ad0319".into()),
                after: None,
                wait: false,
            }
        );
        assert_eq!(
            parse(args(&["list"]).iter()).unwrap().command,
            DeskThreadCommand::List {
                limit: None,
                bot: None,
            }
        );
        assert_eq!(
            parse(
                args(&[
                    "ask",
                    "머지할까요?",
                    "--option",
                    "네",
                    "--option",
                    "아니요",
                    "--pane",
                    "w1:p4"
                ])
                .iter()
            )
            .unwrap()
            .command,
            DeskThreadCommand::Ask {
                question: "머지할까요?".into(),
                options: vec!["네".into(), "아니요".into()],
                pane: Some("w1:p4".into()),
                thread: None,
                no_result: false,
            }
        );
        assert_eq!(
            parse(args(&["open", "--intent", "job", "--brief", "fix it"]).iter())
                .unwrap()
                .command,
            DeskThreadCommand::Open {
                brief: "fix it".into(),
                intent: "job".into()
            }
        );
        assert_eq!(
            parse(args(&["stop", "#3"]).iter()).unwrap().command,
            DeskThreadCommand::Stop { thread: 3 }
        );
        for wrong in [
            &["open", "--brief", "hi"][..],
            &["open", "--brief", " ", "--intent", "a"],
            &["stop", "0"],
            &["stop", "1", "--intent", "k"],
            &["ask"][..],
            &["ask", "a", "b"],
            &["ask", "a", "--pane", "w1:p1", "--pane", "w1:p2"],
            &["ask", " "],
            &["ask", "a", "--option", "--x"],
            &["read", "12", "--option", "x"],
            &["read", "0"],
            &["read", "#"],
            &["read", "x12"],
            &["read", "12", "--limit", "3"],
            &["read", "12", "--device"],
            &["read", "12", "--device", "--json"],
            &["list", "--device", "mac"],
            &["list", "--before", "3"],
            &["list", "--limit", "-1"],
            &["start"],
        ] {
            assert_eq!(
                parse(args(wrong).iter()),
                Err(USAGE.to_owned()),
                "{wrong:?}"
            );
        }
    }

    #[test]
    fn a_read_shows_the_first_post_then_the_replies_and_says_what_it_left_out() {
        let page = json!({
            "row": {"title": "로그인 폴더\n정리", "agent": "claude", "state": "done", "opener": operator()},
            "head": {"item": 1, "text": "@session(w1:p2 fix login) 정리해 줘", "at_unix_ms": 0,
                "mentions": [{"kind": "session", "id": "w1:p2", "name": "fix login"}],
                "attachments": [{"name": "a.png", "bytes": 1, "path": "/desk/a.png"}]},
            "more": true, "newer": true,
            "items": [
                {"kind": "reply", "id": 7, "text": "정리했어요\n둘째 줄", "at_ms": 0},
                {"kind": "job", "id": 8, "job_id": "j1"},
                {"kind": "mission_answer", "id": 9, "mission": "mission-148", "question": "목록 열을\n어떻게 할까요?",
                    "answer": "실시간으로 따라오게", "option": 1, "key": 3, "at_ms": 0},
            ],
            "spawned": [{"job_id": "j1", "pane_id": "w1:p3",
                "card": {"id": "j1", "title": "login cleanup", "state": "open", "activity": "working"}}],
            "cards": [],
            "queued": [{"text": "하나 더", "mentions": [], "attachments": []}],
        });
        assert_eq!(
            draw_read(&page, 12, 0, Spelling::Thread),
            "#12 로그인 폴더 정리 · claude · done\n\
             \n[1] operator · just now\n@fix login 정리해 줘\nfiles: a.png\n\
             \nearlier replies left out; hide thread read 12 --before 7 reads them\n\
             \n[7] Hide Bot · just now\n정리했어요\n둘째 줄\n\
             \nsession login cleanup · working\n\
             \n[9] operator answered mission-148 · just now\nquestion: 목록 열을 어떻게 할까요?\nanswer: 실시간으로 따라오게 (option 1)\n\
             \nRead later replies with hide thread read 12 --after 9\n\
             \noperator · waiting to be sent\n하나 더\n"
        );
    }

    #[test]
    fn a_conversation_uses_its_read_address_without_a_post_number() {
        let row =
            json!({"number": 123, "title": "Inbox", "source":"conversation", "opener":operator()});
        let list = draw_list(&json!({"threads":[row]}), 0, "hide bot list");
        assert!(list.starts_with("conversation 123 "));
        assert!(!list.contains("#123"));
    }

    #[test]
    fn a_list_is_one_line_a_thread_and_says_when_older_ones_were_left_out() {
        let value = one_line(&json!({
            "threads": [{"number": 3, "state": "asking", "opener": operator(), "agent": "codex",
                "replies": 2, "sessions": 1, "last_at_unix_ms": 0, "title": "a\nforged line"}],
            "more": true,
        }));
        assert_eq!(
            draw_list(&value, 120_000, "hide thread list"),
            "#3 asking · operator · codex · 2 replies · 1 sessions · 2m ago  a forged line\n\
             older threads left out; hide thread list --limit 100 shows more\n"
        );
        assert_eq!(
            draw_list(
                &json!({"threads": [], "more": false}),
                0,
                "hide thread list"
            ),
            "no Hide Bot threads\n"
        );
    }

    /// PRD external-connections B8, B11, B15: a connection's read names
    /// each message's id and author, each reply file by its path here or
    /// why it could not come, the hint in `hide bot`'s words, and why its
    /// wait ended; a wait the connection's end cut short has no page.
    #[test]
    fn a_connections_read_names_ids_authors_files_and_why_its_wait_ended() {
        let page = json!({
            "row": {"title": "notes", "agent": "claude", "state": "asking", "opener":
                {"kind": "connection", "id": "c1", "name": "hermes"}},
            "head": {"item": 1, "text": "정리해 줘", "at_unix_ms": 0, "mentions": [], "attachments": []},
            "more": true,
            "items": [
                {"kind": "reply", "id": 4, "text": "여기요", "at_ms": 0, "files": [
                    {"name": "notes.md", "path": "/desk/notes.md"},
                    {"name": "big.bin", "device": "mini", "error": "too_large"},
                ]},
                {"kind": "user", "id": 5, "text": "고마워", "at_ms": 0, "mentions": [],
                    "author": {"kind": "connection", "id": "c1", "name": "hermes"}},
            ],
            "spawned": [],
            "cards": [],
            "queued": [],
            "ended": "approval",
        });
        assert_eq!(
            draw_read(&page, 3, 0, Spelling::Bot),
            "#3 notes · claude · asking\n\
             \n[1] connection hermes · just now\n정리해 줘\n\
             \nearlier replies left out; hide bot read 3 --before 4 reads them\n\
             \n[4] Hide Bot · just now\n여기요\nfile: /desk/notes.md\nfile big.bin: too_large\n\
             \n[5] connection hermes · just now\n고마워\n\
             \nwait ended: approval\n"
        );
        assert_eq!(
            draw_read(&json!({"ended": "disconnected"}), 3, 0, Spelling::Bot),
            "wait ended: disconnected\n"
        );
        let card = json!({"kind": "approval", "id": 6, "command": "date", "state": "waiting"});
        let mut drawn = String::new();
        item_text(&mut drawn, &card, &[], 0);
        assert_eq!(drawn, "\n[6] asked to run: date · waiting\n");
        let reply = DeskThreadCommand::Reply {
            from: None,
            thread: 3,
            text: "응".into(),
            files: vec![],
            intent: Some("k".into()),
        };
        assert_eq!(
            draw(
                &reply,
                &json!({"thread": 3, "item": 5}),
                Spelling::Bot,
                0,
                &jiff::tz::TimeZone::UTC
            ),
            "sent in thread #3, item 5; wait for its answer with hide bot read 3 --after 5 --wait\n"
        );
    }

    /// B9: the bots a connection talks with, one line each, and a list of a
    /// bot's threads hints at more in `hide bot`'s words.
    #[test]
    fn the_bots_are_one_line_each_and_a_bots_threads_hint_in_bot_words() {
        assert_eq!(
            draw_bots(&json!({"bots": [{"id": "hide", "name": "Hide", "agent": "claude"}]})),
            "hide · Hide · claude\n"
        );
        assert_eq!(draw_bots(&json!({"bots": []})), "no Hide Bot bots\n");
        assert_eq!(
            draw_bots(&json!({"bots": [], "device_bots": [
                {"id": "b3", "device_id": "mini", "device": "맥미니", "name": "빌드"},
                {"id": "b1", "device_id": "pc", "device": "PC", "name": "시험", "unreachable": "not_connected"},
            ]})),
            "b3 --device mini · 빌드 on 맥미니\nb1 --device pc · 시험 on PC · not_connected\n"
        );
        let list = DeskThreadCommand::List {
            limit: None,
            bot: Some("hide".into()),
        };
        let value = json!({"threads": [{"number": 3, "state": "done", "opener": operator(),
            "agent": "claude", "replies": 1, "sessions": 0, "last_at_unix_ms": 0, "title": "a"}],
            "more": true});
        assert!(
            draw(&list, &value, Spelling::Bot, 0, &jiff::tz::TimeZone::UTC).ends_with(&format!(
                "older threads left out; hide bot list hide --limit {} shows more\n",
                hide_core::DESK_THREAD_LIST_MAX
            ))
        );
    }

    /// The bot learns its card's name where it asks, and whom it asked for
    /// where it passes the operator's words on.
    #[test]
    fn an_ask_prints_its_name_and_an_answer_the_threads_it_was_asked_for() {
        let print = |command: &DeskThreadCommand, value: Value| {
            let zone = jiff::tz::TimeZone::UTC;
            draw(command, &value, Spelling::Thread, 0, &zone)
        };
        let ask = parse(["ask", "Which day?"].map(str::to_owned).iter()).unwrap();
        let asked = print(&ask.command, json!({"thread": 9, "item": 4}));
        assert!(asked.contains("#9:4"), "{asked}");
        assert!(!asked.contains("--no-result"), "{asked}");
        let ask = ["ask", "Which day?", "--no-result"].map(str::to_owned);
        let asked = print(
            &parse(ask.iter()).unwrap().command,
            json!({"thread": 9, "item": 4}),
        );
        assert!(asked.contains("ask again without --no-result"), "{asked}");
        let answer = parse(["answer", "#9:4"].map(str::to_owned).iter()).unwrap();
        let passed = print(&answer.command, json!({"thread": 9, "item": 4}));
        assert_eq!(passed, "passed the operator's own words to #9:4\n");
        let whom = json!({"thread": 9, "item": 4, "asked_for": [2, 3]});
        let passed = print(&answer.command, whom);
        assert!(passed.contains("thread #2, #3"), "{passed}");
    }
}
