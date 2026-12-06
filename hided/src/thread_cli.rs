//! `hide thread list|read|ask` (PRD hide-bot-threads D-05, B40-B42; PRD
//! Hide Bot 2 B18): Hide Bot's threads as the core answers them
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
     hide thread read <n> [--before <item>] [--device <device id>] [--json]\n\
     hide thread ask <question> [--option <answer>]... [--pane <pane>] [--json]";

#[derive(Debug, Eq, PartialEq)]
pub struct Cli {
    pub command: DeskThreadCommand,
    pub json: bool,
}

pub fn parse<'a>(mut args: impl Iterator<Item = &'a String>) -> Result<Cli, String> {
    let verb = args.next().map(String::as_str).ok_or(USAGE)?;
    let mut json = false;
    let mut words = Vec::new();
    let mut options: Vec<(&str, &str)> = Vec::new();
    let mut offered = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" if !json => json = true,
            "--option" if offered.len() < hide_core::DESK_ASK_OPTIONS_MAX => {
                let value = args.next().filter(|value| text(value)).ok_or(USAGE)?;
                offered.push(value.clone());
            }
            name @ ("--limit" | "--before" | "--pane" | "--device") => {
                if options.iter().any(|(seen, _)| *seen == name) {
                    return Err(USAGE.to_owned());
                }
                let value = args.next().ok_or(USAGE)?;
                if matches!(name, "--pane" | "--device") && !text(value) {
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
        ("ask", [question]) if allowed(&["--option", "--pane"]) && !question.trim().is_empty() => {
            DeskThreadCommand::Ask {
                question: (*question).to_owned(),
                options: offered.clone(),
                pane: option("--pane").map(str::to_owned),
            }
        }
        ("list", []) if allowed(&["--limit"]) => DeskThreadCommand::List {
            limit: option("--limit")
                .map(|value| value.parse::<u32>().map_err(|_| USAGE.to_owned()))
                .transpose()?,
            bot: None,
        },
        ("read", [number]) if allowed(&["--before", "--device"]) => DeskThreadCommand::Read {
            thread: thread_number(number).ok_or(USAGE)?,
            before: option("--before")
                .map(|value| value.parse::<u64>().map_err(|_| USAGE.to_owned()))
                .transpose()?,
            device: option("--device").map(str::to_owned),
            after: None,
            wait: false,
        },
        _ => return Err(USAGE.to_owned()),
    };
    Ok(Cli { command, json })
}

/// A text option's value: one line of words that is no option.
fn text(value: &str) -> bool {
    !value.is_empty() && !value.starts_with("--") && !value.chars().any(char::is_control)
}

/// A thread's number above 0, written bare or as `#12`.
fn thread_number(word: &str) -> Option<u64> {
    let digits = word.strip_prefix('#').unwrap_or(word);
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u64>().ok().filter(|number| *number > 0)
}

pub fn run(env: &Env, cli: &Cli) -> Result<(), String> {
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
    let answer = match crate::workspace_cli::request_thread(&mut credential, &cli.command) {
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
    if cli.json {
        crate::cli_answer::print(&json!({"ok": true, "value": value}));
    } else {
        let now = hide_core::links::now_ms();
        print!(
            "{}",
            match &cli.command {
                DeskThreadCommand::List { .. } => draw_list(&one_line(value), now),
                DeskThreadCommand::Read { thread, .. } => draw_read(value, *thread, now),
                DeskThreadCommand::Ask { .. } => format!(
                    "asked the operator in thread #{}; end your turn, their answer comes as your next message\n",
                    value["thread"]
                ),
                // An outside connection's commands, which `hide bot`
                // parses; this parser makes none of them.
                DeskThreadCommand::Bots {}
                | DeskThreadCommand::Send { .. }
                | DeskThreadCommand::Reply { .. } => format!("{value}\n"),
            }
        );
    }
    Ok(())
}

/// What to do after the core refused a `hide thread` command.
pub fn next_action(code: &str) -> &'static str {
    match code {
        "invalid_request" => {
            "Check hide thread arguments: --limit 1-100, a thread number above 0, a question of at most 2 KiB with at most 6 options of 200 bytes"
        }
        "desk_ask_not_bot" => {
            "Only a Hide Bot thread's agent asks with hide thread ask; a session asks its parent with hide letter send"
        }
        "desk_not_running" => "Your Hide Bot seat closed; the thread's next turn can ask",
        "desk_ask_unsaved" => {
            "Hide could not keep your question on disk; ask it again with hide thread ask, and the new one takes its place"
        }
        "desk_pane_not_own" => "Name a pane of a session your thread started, or leave out --pane",
        "thread_not_found" => "Run hide thread list for the threads there are",
        "item_not_found" => {
            "The thread no longer holds that item; read its newest page with hide thread read <n> and go on from an item it shows"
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
    DeskThreadOpener::deserialize(&row["opener"])
        .ok()
        .map(|opener| opener.name())
}

/// The newest threads first, one line each.
fn draw_list(value: &Value, now: u64) -> String {
    let threads = value["threads"].as_array().cloned().unwrap_or_default();
    let mut text = String::new();
    if threads.is_empty() {
        text.push_str("no Hide Bot threads\n");
        return text;
    }
    for row in &threads {
        let _ = writeln!(
            text,
            "#{} {} · {} · {} · {} replies · {} sessions · {}  {}",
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
            "older threads left out; hide thread list --limit {} shows more",
            hide_core::DESK_THREAD_LIST_MAX
        );
    }
    text
}

/// A thread's first post, then its replies oldest first, with a line for
/// each session card, letter and question; the words the operator and Hide
/// Bot wrote keep their lines.
fn draw_read(page: &Value, thread: u64, now: u64) -> String {
    let row = one_line(&page["row"]);
    let mut text = String::new();
    let _ = writeln!(
        text,
        "#{thread} {} · {} · {}",
        row["title"].as_str().unwrap_or_default(),
        row["agent"].as_str().unwrap_or("no agent yet"),
        row["state"].as_str().unwrap_or("-"),
    );
    let head = &page["head"];
    let _ = writeln!(
        text,
        "\n{} · {}",
        opener(&row).unwrap_or("operator"),
        age(now, &head["at_unix_ms"])
    );
    words(
        &mut text,
        head["text"].as_str().unwrap_or_default(),
        &head["mentions"],
        &head["attachments"],
    );
    if page["more"] == true
        && let Some(first) = page["items"].get(0).and_then(|item| item["id"].as_u64())
    {
        let _ = writeln!(
            text,
            "\nearlier replies left out; hide thread read {thread} --before {first} reads them"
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
    for message in page["queued"].as_array().into_iter().flatten() {
        let _ = writeln!(text, "\noperator · waiting to be sent");
        words(
            &mut text,
            message["text"].as_str().unwrap_or_default(),
            &message["mentions"],
            &message["attachments"],
        );
    }
    text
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
            let _ = writeln!(text, "\noperator · {}", age(now, &item["at_ms"]));
            words(
                text,
                item["text"].as_str().unwrap_or_default(),
                &item["mentions"],
                &item["attachments"],
            );
        }
        Some("reply") => {
            let _ = writeln!(text, "\nHide Bot · {}", age(now, &item["at_ms"]));
            let _ = writeln!(text, "{}", item["text"].as_str().unwrap_or_default());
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
        Some("ask") => {
            let about = item["session"]["name"]
                .as_str()
                .map_or_else(String::new, |_| {
                    format!(" about {}", line(&item["session"]["name"]))
                });
            let _ = writeln!(
                text,
                "\nHide Bot asks the operator{about}: {}",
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
                "\nasked to run: {} · {}",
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
        serde_json::to_value(DeskThreadOpener::Operator).unwrap()
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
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
            }
        );
        for wrong in [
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
            "head": {"text": "@session(w1:p2 fix login) 정리해 줘", "at_unix_ms": 0,
                "mentions": [{"kind": "session", "id": "w1:p2", "name": "fix login"}],
                "attachments": [{"name": "a.png", "bytes": 1, "path": "/desk/a.png"}]},
            "more": true,
            "items": [
                {"kind": "reply", "id": 7, "text": "정리했어요\n둘째 줄", "at_ms": 0},
                {"kind": "job", "id": 8, "job_id": "j1"},
            ],
            "spawned": [{"job_id": "j1", "pane_id": "w1:p3",
                "card": {"id": "j1", "title": "login cleanup", "state": "open", "activity": "working"}}],
            "cards": [],
            "queued": [{"text": "하나 더", "mentions": [], "attachments": []}],
        });
        assert_eq!(
            draw_read(&page, 12, 0),
            "#12 로그인 폴더 정리 · claude · done\n\
             \noperator · just now\n@fix login 정리해 줘\nfiles: a.png\n\
             \nearlier replies left out; hide thread read 12 --before 7 reads them\n\
             \nHide Bot · just now\n정리했어요\n둘째 줄\n\
             \nsession login cleanup · working\n\
             \noperator · waiting to be sent\n하나 더\n"
        );
    }

    #[test]
    fn a_list_is_one_line_a_thread_and_says_when_older_ones_were_left_out() {
        let value = one_line(&json!({
            "threads": [{"number": 3, "state": "asking", "opener": operator(), "agent": "codex",
                "replies": 2, "sessions": 1, "last_at_unix_ms": 0, "title": "a\nforged line"}],
            "more": true,
        }));
        assert_eq!(
            draw_list(&value, 120_000),
            "#3 asking · operator · codex · 2 replies · 1 sessions · 2m ago  a forged line\n\
             older threads left out; hide thread list --limit 100 shows more\n"
        );
        assert_eq!(
            draw_list(&json!({"threads": [], "more": false}), 0),
            "no Hide Bot threads\n"
        );
    }
}
