//! Small typed command surface for the core-owned durable mailbox.

use hide_core::delivery::{BODY_LIMIT, Command};

use crate::env::Env;

/// What each of the three topics' help says past its lines.
macro_rules! needs_hide {
    () => {
        "These commands need a running Hide and a current agent pane, or a connected bot (hide bot); Hide's window does not have to be open."
    };
}

pub const LETTER_USAGE: &str = concat!(
    "hide letter send <target> --intent <key> (--body <text> | --body-file <path>) [--kind request|block|report|progress] [--now | --force]\nhide letter reply <id> --intent <key> (--body <text> | --body-file <path>)\nhide letter ack|cancel|show <id>\nA body with quotes or line breaks goes whole through every shell as a UTF-8 file: --body-file <path>. Windows PowerShell 5.1 drops the double quotes of a --body.\nA send repeated with the same intent, kind and body answers the first letter; with --force, one still waiting is read for and forced, or refused.\n",
    needs_hide!()
);

pub const INBOX_USAGE: &str = concat!("hide inbox\nhide inbox ack <bundle>\n", needs_hide!());

pub const WATCH_USAGE: &str = concat!(
    "hide watch start <target> [--observer <id>] [--actor <id>]\nhide watch assign <watch-or-target-id> --observer <id> [--actor <id>] [--expected-generation <n>] [--approval <text>]\nhide watch stop <id>\nhide watch list\n",
    needs_hide!()
);

/// The lines of `letter`, `inbox` or `watch`: what a refusal of that topic
/// and its `--help` print.
pub fn usage(topic: &str) -> &'static str {
    match topic {
        "inbox" => INBOX_USAGE,
        "watch" => WATCH_USAGE,
        _ => LETTER_USAGE,
    }
}

/// A parsed command, and the file a letter's body is read from when it runs
/// (`--body-file`): the file is the caller's and is read in its account,
/// after the arguments were admitted and before the daemon is asked.
#[derive(Debug, Eq, PartialEq)]
pub struct Parsed {
    pub command: Command,
    pub body_file: Option<String>,
}

impl From<Command> for Parsed {
    fn from(command: Command) -> Self {
        Self {
            command,
            body_file: None,
        }
    }
}

pub fn parse<'a>(topic: &str, args: impl Iterator<Item = &'a String>) -> Result<Parsed, String> {
    let mut args = args.peekable();
    match args.peek().map(|verb| verb.as_str()) {
        Some(verb @ ("send" | "reply")) if !matches!(topic, "inbox" | "watch") => {
            args.next();
            letter(verb == "send", args)
        }
        _ => command(topic, args).map(Parsed::from),
    }
}

/// `hide letter send` (`sends`) or `hide letter reply`, after its verb.
fn letter<'a>(sends: bool, mut args: impl Iterator<Item = &'a String>) -> Result<Parsed, String> {
    let usage = LETTER_USAGE;
    let subject = args.next().filter(|value| key(value)).ok_or(usage)?.clone();
    let mut intent = None;
    let mut body = None;
    let mut body_file = None;
    let mut kind = None;
    let mut now = false;
    let mut force = false;
    while let Some(flag) = args.next() {
        if flag == "--now" && sends && !now && !force {
            now = true;
            continue;
        }
        if flag == "--force" && sends && !force && !now {
            force = true;
            continue;
        }
        let value = args.next().ok_or(usage)?.clone();
        match flag.as_str() {
            "--intent" if intent.is_none() && key(&value) => intent = Some(value),
            "--body" if body.is_none() && body_file.is_none() => body = Some(value),
            "--body-file"
                if body.is_none() && body_file.is_none() && crate::thread_cli::text(&value) =>
            {
                body_file = Some(value);
            }
            "--kind"
                if kind.is_none()
                    && sends
                    && matches!(value.as_str(), "request" | "block" | "report" | "progress") =>
            {
                kind = Some(value)
            }
            _ => return Err(usage.into()),
        }
    }
    let intent = intent.ok_or("--intent is required")?;
    let body = match (body, &body_file) {
        // Put in once the file is read.
        (None, Some(_)) => String::new(),
        (body, _) => checked_body(body.ok_or("--body or --body-file is required")?)?,
    };
    Ok(Parsed {
        command: if sends {
            Command::Send {
                target: subject,
                intent,
                body,
                kind: kind.unwrap_or_else(|| "request".into()),
                now,
                force,
            }
        } else {
            Command::Reply {
                id: subject,
                intent,
                body,
                now: false,
            }
        },
        body_file,
    })
}

/// A letter's body: not blank, and within the size a letter holds.
fn checked_body(body: String) -> Result<String, String> {
    if body.trim().is_empty() {
        return Err("the letter body cannot be blank".into());
    }
    if body.len() > BODY_LIMIT {
        return Err(format!("the letter body is over {} KiB", BODY_LIMIT / 1024));
    }
    Ok(body)
}

/// The letter with the body its `--body-file` names, without the line end a
/// file closes with, as a shell's own `$(cat <file>)` gives it.
pub fn with_body_from(mut command: Command, path: &str) -> Result<Command, String> {
    let text = crate::text_file::read(path).map_err(|reason| format!("--body-file: {reason}"))?;
    let read = checked_body(text.trim_end_matches('\n').to_owned())?;
    if let Command::Send { body, .. } | Command::Reply { body, .. } = &mut command {
        *body = read;
    }
    Ok(command)
}

fn command<'a>(topic: &str, mut args: impl Iterator<Item = &'a String>) -> Result<Command, String> {
    let usage = usage(topic);
    let verb = args.next().map(String::as_str);
    if topic == "inbox" {
        return match verb {
            None => Ok(Command::Inbox { bundle: true }),
            Some("ack") => match (args.next(), args.next()) {
                (Some(bundle), None) if key(bundle) => Ok(Command::AckBundle {
                    bundle: bundle.clone(),
                }),
                _ => Err(usage.into()),
            },
            _ => Err(usage.into()),
        };
    }
    if topic == "watch" && verb == Some("list") && args.next().is_none() {
        return Ok(Command::WatchList);
    }
    let subject = args.next().filter(|value| key(value)).ok_or(usage)?.clone();
    if topic == "watch" {
        let mut observer = None;
        let mut actor = None;
        let mut expected_generation = None;
        let mut approval = None;
        while let Some(flag) = args.next() {
            let value = args.next().ok_or(usage)?;
            match flag.as_str() {
                "--observer" if observer.is_none() && key(value) => observer = Some(value.clone()),
                "--actor" if actor.is_none() && key(value) => actor = Some(value.clone()),
                "--approval"
                    if approval.is_none()
                        && verb == Some("assign")
                        && hide_core::delivery::watch::valid_approval(value) =>
                {
                    approval = Some(value.clone());
                }
                "--expected-generation"
                    if expected_generation.is_none() && verb == Some("assign") =>
                {
                    expected_generation = Some(value.parse::<u64>().map_err(|_| usage)?);
                }
                _ => return Err(usage.into()),
            }
        }
        return match verb {
            Some("start") => Ok(Command::WatchStart {
                target: subject,
                observer,
                actor,
            }),
            Some("assign") if approval.is_none() || expected_generation.is_some() => {
                Ok(Command::WatchAssign {
                    id: subject,
                    observer: observer.ok_or(usage)?,
                    actor,
                    expected_generation,
                    approval,
                })
            }
            Some("stop") if observer.is_none() && actor.is_none() => {
                Ok(Command::WatchStop { id: subject })
            }
            _ => Err(usage.into()),
        };
    }
    match verb {
        Some("ack" | "cancel" | "show") if args.next().is_none() => match verb {
            Some("ack") => Ok(Command::Ack { id: subject }),
            Some("cancel") => Ok(Command::Cancel { id: subject }),
            _ => Ok(Command::Show { id: subject }),
        },
        _ => Err(usage.into()),
    }
}

fn key(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.starts_with('-')
        && !value.chars().any(char::is_control)
}

pub fn run(env: &Env, command: Command) -> Result<(), String> {
    // A letter sent from a pane of another Hide's work here, while that
    // Hide is away, is kept by the pane's node and answered `queued` (PRD
    // device-connect-iroh B12).
    let letter = matches!(command, Command::Send { .. })
        .then(|| serde_json::to_value(&command).ok())
        .flatten();
    let result = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        let hint = env.caller_pane().map(str::to_owned);
        crate::workspace_cli::request_delivery(&mut credential, command, hint.as_deref())
    })();
    let result = match (result, letter) {
        (Err(code), Some(letter)) if code == crate::guest_node::away::OWNER_OFFLINE => {
            crate::guest_node::away::ask(&env.state_dir, env.pane_id.as_deref(), Some(&letter))
                .map(|mut answer| {
                    if let Some(reason) = answer["reason"].as_str() {
                        answer["next_action"] =
                            crate::guest_node::away::letter_next_action(reason).into();
                    }
                    answer
                })
                .ok_or(code)
        }
        (result, _) => result,
    };
    match result {
        Ok(answer) => {
            crate::cli_answer::print(&answer);
            if answer["ok"] == true {
                Ok(())
            } else {
                Err(answer["reason"]
                    .as_str()
                    .unwrap_or("delivery_unavailable")
                    .to_owned())
            }
        }
        Err(code) => {
            crate::cli_answer::print(
                &serde_json::json!({"ok":false,"reason":code,"next_action":crate::cli::request_next_action(&code)}),
            );
            Err(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parsed(line: &[&str]) -> Result<Parsed, String> {
        let args: Vec<_> = line.iter().map(|value| (*value).to_owned()).collect();
        parse(&args[0], args.iter().skip(1))
    }
    fn parse_line(line: &[&str]) -> Result<Command, String> {
        parsed(line).map(|parsed| parsed.command)
    }

    /// The file is named at parse time and read when the command runs; its
    /// text is held to a `--body`'s rules, and one of the two is given.
    #[test]
    fn a_letters_body_comes_from_its_file_whole_and_under_the_same_rules() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("letter.md");
        let path = file.to_str().unwrap();
        for verb in ["send", "reply"] {
            let line = ["letter", verb, "letter-1", "--intent", "k"];
            let named = parsed(&[&line[..], &["--body-file", path]].concat()).unwrap();
            assert_eq!(named.body_file.as_deref(), Some(path));
            std::fs::write(&file, "첫 줄 \"a b\"\n\n--body 'x' $y `z`\n").unwrap();
            let words = "첫 줄 \"a b\"\n\n--body 'x' $y `z`";
            assert_eq!(
                with_body_from(named.command.clone(), path),
                parse_line(&[&line[..], &["--body", words]].concat())
            );
            std::fs::write(&file, " \n").unwrap();
            assert!(with_body_from(named.command.clone(), path).is_err());
            std::fs::write(&file, "x".repeat(BODY_LIMIT + 1)).unwrap();
            assert!(with_body_from(named.command, path).is_err());
            for wrong in [
                &["--body", "x", "--body-file", path][..],
                &["--body-file", path, "--body", "x"],
                &[],
            ] {
                assert!(parsed(&[&line[..], wrong].concat()).is_err(), "{wrong:?}");
            }
        }
    }

    #[test]
    fn typed_cli_requires_intent_and_has_no_wait_or_dispatch_surface() {
        assert_eq!(
            parse_line(&["inbox"]).unwrap(),
            Command::Inbox { bundle: true }
        );
        assert!(parse_line(&["inbox", "wait"]).is_err());
        // The hook's own forms are gone (`design.md` D11): a hook asks the
        // daemon over its socket.
        for gone in [
            &["inbox", "--hook"][..],
            &["inbox", "--hook", "--session", "abc", "--tool"],
            &["inbox", "--confirm", "letter-1"],
        ] {
            assert!(parse_line(gone).is_err(), "{gone:?}");
        }
        let digest = hide_core::delivery::prompt_digest("prompt");
        assert!(parse_line(&["inbox", "--prompt-digest", &digest]).is_err());
        assert!(parse_line(&["request", "send", "target", "--body", "body"]).is_err());
        assert_eq!(
            parse_line(&[
                "request", "send", "target", "--intent", "key", "--body", "body"
            ])
            .unwrap(),
            Command::Send {
                target: "target".into(),
                intent: "key".into(),
                body: "body".into(),
                kind: "request".into(),
                now: false,
                force: false,
            }
        );
        assert!(parse_line(&["watch", "start", "target", "--force"]).is_err());
        assert_eq!(
            parse_line(&["inbox", "ack", "letter-2~0123456789ab"]).unwrap(),
            Command::AckBundle {
                bundle: "letter-2~0123456789ab".into()
            }
        );
        assert!(parse_line(&["inbox", "ack", "letter-1", "letter-2"]).is_err());
        assert!(parse_line(&["inbox", "ack"]).is_err());
        assert!(parse_line(&["inbox", "ack", "--hook"]).is_err());
    }

    #[test]
    fn reports_blocks_and_reassignment_have_typed_bounded_flags() {
        for kind in ["report", "block", "progress"] {
            assert!(
                matches!(parse_line(&["request","send","parent","--intent","done","--body","body","--kind",kind]).unwrap(), Command::Send {kind: parsed, now: false, ..} if parsed == kind)
            );
        }
        assert!(matches!(
            parse_line(&[
                "request", "send", "parent", "--now", "--intent", "done", "--body", "body"
            ])
            .unwrap(),
            Command::Send { now: true, .. }
        ));
        assert!(
            parse_line(&[
                "request", "send", "parent", "--intent", "done", "--body", "body", "--now", "--now"
            ])
            .is_err()
        );
        assert!(
            parse_line(&[
                "request", "reply", "letter-1", "--intent", "done", "--body", "body", "--now"
            ])
            .is_err()
        );
        assert!(matches!(
            parse_line(&[
                "watch",
                "assign",
                "watch-1",
                "--observer",
                "next",
                "--actor",
                "parent",
                "--expected-generation",
                "2"
            ])
            .unwrap(),
            Command::WatchAssign {
                expected_generation: Some(2),
                ..
            }
        ));
        assert!(parse_line(&["watch", "start", "target", "--interval", "60"]).is_err());
        assert!(
            parse_line(&[
                "watch",
                "assign",
                "target",
                "--observer",
                "next",
                "--expected-generation",
                "-1"
            ])
            .is_err()
        );
        assert!(
            parse_line(&[
                "request", "reply", "letter-1", "--intent", "done", "--body", "body", "--kind",
                "report"
            ])
            .is_err()
        );
    }

    #[test]
    fn handover_approval_is_explicit_bounded_and_requires_a_generation() {
        assert!(matches!(
            parse_line(&["watch", "assign", "watch-1", "--observer", "next", "--approval", "approved", "--expected-generation", "1"]).unwrap(),
            Command::WatchAssign { approval: Some(text), expected_generation: Some(1), .. } if text == "approved"
        ));
        for approval in ["", " ", "line\nbreak"] {
            assert!(
                parse_line(&[
                    "watch",
                    "assign",
                    "watch-1",
                    "--observer",
                    "next",
                    "--approval",
                    approval,
                    "--expected-generation",
                    "1"
                ])
                .is_err()
            );
        }
        assert!(
            parse_line(&[
                "watch",
                "assign",
                "watch-1",
                "--observer",
                "next",
                "--approval",
                "approved"
            ])
            .is_err()
        );
        assert!(!hide_core::delivery::watch::valid_approval(
            &"x".repeat(257)
        ));
    }
}
