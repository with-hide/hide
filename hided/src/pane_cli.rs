//! `hide pane read|send|open`, `hide agent read` and `hide checkout
//! purpose`: an agent's reads of and input to the panes of its machine, and
//! its checkout's purpose, through Hide rather than Herdr (PRD
//! engine-bundle-1 D-5). The daemon runs them (`hide_core::pane_command`).

use hide_core::engine::keys::PaneKey;
use hide_core::pane_command::{DEFAULT_LINES, PaneCommand};
use serde_json::json;

use crate::env::Env;

pub const USAGE: &str = "hide pane read <pane> [--lines <n>] [--json]\nhide pane read <pane> --source visible --format ansi [--json]\nhide pane send <pane> [<text>] [--key <name>]... [--enter] [--paste]\nhide pane open --beside [--focus] -- <command>";

/// The line `hide checkout purpose` refuses its words with.
pub const PURPOSE_USAGE: &str = "hide checkout purpose <text>";

/// One parsed command, and whether its read is printed as the answer line.
#[derive(Debug, Eq, PartialEq)]
pub struct PaneCli {
    pub command: PaneCommand,
    pub json: bool,
}

/// `--lines <n>`: any decimal number, which the command's own limit then
/// judges, so a number past it is refused with its reason.
fn lines(value: Option<&String>) -> Result<u32, String> {
    let value = value.ok_or_else(|| USAGE.to_owned())?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(USAGE.to_owned());
    }
    Ok(value
        .parse::<u64>()
        .map_or(u32::MAX, |lines| u32::try_from(lines).unwrap_or(u32::MAX)))
}

fn word(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('-') && !value.chars().any(char::is_control)
}

/// A read of `pane read` or `agent read`: the subject, then flags in any
/// order. Only `pane read` offers the whole styled screen.
fn read(
    args: &[String],
    screen_allowed: bool,
    subject: impl Fn(String, u32) -> PaneCommand,
) -> Result<PaneCli, String> {
    let [target, rest @ ..] = args else {
        return Err(USAGE.to_owned());
    };
    if !word(target) {
        return Err(USAGE.to_owned());
    }
    let mut count = None;
    let mut json = false;
    let mut source = None;
    let mut format = None;
    let mut rest = rest.iter();
    while let Some(flag) = rest.next() {
        match flag.as_str() {
            "--lines" if count.is_none() => count = Some(lines(rest.next())?),
            "--json" if !json => json = true,
            "--source" if screen_allowed && source.is_none() => {
                source = Some(rest.next().ok_or_else(|| USAGE.to_owned())?.as_str());
            }
            "--format" if screen_allowed && format.is_none() => {
                format = Some(rest.next().ok_or_else(|| USAGE.to_owned())?.as_str());
            }
            _ => return Err(USAGE.to_owned()),
        }
    }
    let command = match (source, format, count) {
        (None, None, count) => subject(target.clone(), count.unwrap_or(DEFAULT_LINES)),
        (Some("visible"), Some("ansi"), None) => PaneCommand::ReadScreen {
            pane: target.clone(),
        },
        _ => return Err(USAGE.to_owned()),
    };
    Ok(PaneCli { command, json })
}

/// `hide pane <verb> …`, the words after `pane`.
pub fn parse(args: &[String]) -> Result<PaneCli, String> {
    let Some((verb, rest)) = args.split_first() else {
        return Err(USAGE.to_owned());
    };
    match verb.as_str() {
        "read" => read(rest, true, |pane, lines| PaneCommand::Read { pane, lines }),
        "send" => send(rest),
        "open" => {
            let split = rest
                .iter()
                .position(|word| word == "--")
                .ok_or_else(|| USAGE.to_owned())?;
            let (flags, command) = (&rest[..split], &rest[split + 1..]);
            let mut beside = false;
            let mut focus = false;
            for flag in flags {
                match flag.as_str() {
                    "--beside" if !beside => beside = true,
                    "--focus" if !focus => focus = true,
                    _ => return Err(USAGE.to_owned()),
                }
            }
            if !beside || command.is_empty() {
                return Err(USAGE.to_owned());
            }
            // One word is the command line as written, shell syntax and
            // all; several are one argument each, quoted for this machine's
            // shell, which the new pane beside the caller runs.
            let line = match command {
                [line] => line.clone(),
                words => hide_agent_hooks::install::command_line_for_shell(words),
            };
            Ok(PaneCli {
                command: PaneCommand::Open {
                    command: line,
                    focus,
                },
                json: false,
            })
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// `hide pane send <pane> [<text>] [--key <name>]... [--enter] [--paste]`,
/// the words after `send`: one text at most, each key by its name in order.
/// What may be sent is the command's own check, so a send of nothing or of
/// a control character is refused with its reason, not the usage.
fn send(args: &[String]) -> Result<PaneCli, String> {
    let [pane, rest @ ..] = args else {
        return Err(USAGE.to_owned());
    };
    if !word(pane) {
        return Err(USAGE.to_owned());
    }
    let mut text = None;
    let mut keys = Vec::new();
    let mut enter = false;
    let mut paste = false;
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--key" => {
                let name = rest.next().ok_or_else(|| USAGE.to_owned())?;
                keys.push(PaneKey::parse(name).ok_or_else(|| {
                    let known: Vec<&str> = PaneKey::ALL.into_iter().map(PaneKey::name).collect();
                    format!(
                        "unknown key for hide pane send: {name} (keys: {})\n{USAGE}",
                        known.join(" ")
                    )
                })?);
            }
            "--enter" if !enter => enter = true,
            "--paste" if !paste => paste = true,
            flag if flag.starts_with("--") => return Err(USAGE.to_owned()),
            _ if arg.trim().is_empty() => return Err(USAGE.to_owned()),
            _ if text.is_none() => text = Some(arg.clone()),
            _ => return Err(USAGE.to_owned()),
        }
    }
    Ok(PaneCli {
        command: PaneCommand::Send {
            pane: pane.clone(),
            text,
            keys,
            enter,
            paste,
        },
        json: false,
    })
}

/// `hide agent read …`, the words after `read`.
pub fn parse_agent_read(args: &[String]) -> Result<PaneCli, String> {
    read(args, false, |agent, lines| PaneCommand::AgentRead {
        agent,
        lines,
    })
}

/// `hide checkout purpose <text>`, the words after `purpose`; an empty text
/// clears the purpose. The checkout it names is the one the command runs in,
/// read when it runs.
pub fn parse_purpose(args: &[String]) -> Result<PaneCli, String> {
    match args {
        [text] if !text.starts_with("--") => Ok(PaneCli {
            command: PaneCommand::Purpose {
                text: text.clone(),
                checkout: None,
            },
            json: false,
        }),
        _ => Err(PURPOSE_USAGE.to_owned()),
    }
}

/// The root of the Git checkout this command runs in, spelled as the core
/// spells a checkout (its real path, `/` between names): the nearest folder
/// holding a `.git`, which a linked worktree holds as a file. None outside
/// one, which leaves the caller's own checkout to the core.
fn checkout_root() -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    let root = cwd
        .ancestors()
        .find(|folder| folder.join(".git").exists())?
        .to_path_buf();
    let root = hide_platform::fs::identity::canonical(&root).unwrap_or(root);
    hide_platform::path::to_wire(&root).ok()
}

/// Runs the command and prints its answer: a read's text, or one line,
/// `{"ok":true,"value":…}` or `{"ok":false,"error":{"code","message"}}` with
/// the step to take, and a non-zero exit for a refusal.
pub fn run(env: &Env, mut cli: PaneCli) -> Result<(), String> {
    let refused_with = |code: String, message: &str, answer: &serde_json::Value| {
        crate::cli_answer::print(&crate::cli::refusal_line(&code, message, answer));
        Err(code)
    };
    let refused = |code: String, message: &str| refused_with(code, message, &json!({}));
    if let PaneCommand::Purpose { checkout, .. } = &mut cli.command {
        *checkout = checkout_root();
    }
    if let Err(code) = cli.command.check() {
        let message = hide_core::pane_command::next_action(code).unwrap_or_default();
        return refused(code.to_owned(), message);
    }
    let raw = matches!(
        cli.command,
        PaneCommand::Read { .. } | PaneCommand::ReadScreen { .. } | PaneCommand::AgentRead { .. }
    ) && !cli.json;
    // The styled screen stays the screen as drawn, for a program to parse.
    let screen = matches!(cli.command, PaneCommand::ReadScreen { .. });
    let answer = crate::workspace_cli::Credential::acquire(env).and_then(|mut credential| {
        crate::workspace_cli::request_pane(&mut credential, &cli.command)
    });
    match answer {
        Ok(answer) if answer["ok"] == true => {
            let value = &answer["result"];
            if raw {
                let text = value["text"].as_str().unwrap_or_default();
                print!("{text}");
                if !text.ends_with('\n') {
                    println!();
                }
                if let Some(line) = input_line(&value["input"]).filter(|_| !screen) {
                    println!("{line}");
                }
            } else {
                crate::cli_answer::print(&json!({"ok":true,"value":value}));
            }
            Ok(())
        }
        Ok(answer) => {
            let code = answer["reason"]
                .as_str()
                .unwrap_or("pane_unavailable")
                .to_owned();
            let message = answer["next_action"]
                .as_str()
                .or_else(|| hide_core::pane_command::next_action(&code))
                .unwrap_or("Retry; the reason is in Hide's diagnostic log")
                .to_owned();
            refused_with(code, &message, &answer)
        }
        Err(code) => {
            let message = crate::cli::request_next_action(&code);
            refused(code, message)
        }
    }
}

/// The last line of a plain read: who put the text the agent's input box
/// shows there (`input`), so a reader of the pane's text never takes the
/// agent's suggestion for someone's unsent words; none for an empty box or
/// a pane with no agent.
fn input_line(input: &serde_json::Value) -> Option<String> {
    let text = input["text"]
        .as_str()
        .map(|text| text.lines().collect::<Vec<_>>().join(" / "));
    let said = match (input["author"].as_str()?, text) {
        ("suggestion", Some(text)) => {
            format!("the agent's own suggestion, which nobody typed: {text}")
        }
        ("typed", Some(text)) => format!("typed and not sent: {text}"),
        ("unknown", Some(text)) => format!("Hide cannot tell who wrote it: {text}"),
        ("unknown", None) => {
            "not read; text after the agent's prompt may be its own suggestion".to_owned()
        }
        _ => return None,
    };
    Some(format!("[hide: input box: {said}]"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain read ends by saying whose the input box's text is, in the
    /// words of its answer's `input` (thread 10: a Claude Code suggestion was
    /// told to the operator as their unsent words).
    #[test]
    fn a_plain_read_ends_with_whose_the_input_box_text_is() {
        let line = |input: serde_json::Value| input_line(&input);
        assert_eq!(
            line(json!({"author":"suggestion","text":"3-3은 A안으로 가고"})).as_deref(),
            Some(
                "[hide: input box: the agent's own suggestion, which nobody typed: 3-3은 A안으로 가고]"
            )
        );
        assert_eq!(
            line(json!({"author":"typed","text":"one\ntwo"})).as_deref(),
            Some("[hide: input box: typed and not sent: one / two]")
        );
        assert_eq!(
            line(json!({"author":"unknown","text":"next"})).as_deref(),
            Some("[hide: input box: Hide cannot tell who wrote it: next]")
        );
        assert!(line(json!({"author":"unknown","text":null})).is_some());
        assert_eq!(line(json!({"author":"empty","text":null})), None);
        assert_eq!(line(serde_json::Value::Null), None, "a pane with no agent");
    }

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn a_read_defaults_to_120_lines_and_takes_its_flags_in_any_order() {
        assert_eq!(
            parse(&words(&["read", "w1:p2"])).unwrap(),
            PaneCli {
                command: PaneCommand::Read {
                    pane: "w1:p2".into(),
                    lines: 120
                },
                json: false
            }
        );
        assert_eq!(
            parse_agent_read(&words(&["child", "--json", "--lines", "40"])).unwrap(),
            PaneCli {
                command: PaneCommand::AgentRead {
                    agent: "child".into(),
                    lines: 40
                },
                json: true
            }
        );
        // A number past the limit parses, and the command's check refuses it
        // with its reason rather than the usage.
        let past = parse(&words(&["read", "w1:p2", "--lines", "99999999999"])).unwrap();
        assert_eq!(past.command.check(), Err("lines_out_of_range"));
        assert!(parse(&words(&["read", "w1:p2", "--lines", "-1"])).is_err());
    }

    #[test]
    fn a_styled_screen_requires_both_options_and_never_takes_a_line_limit() {
        assert_eq!(
            parse(&words(&[
                "read", "w1:p2", "--json", "--format", "ansi", "--source", "visible"
            ]))
            .unwrap(),
            PaneCli {
                command: PaneCommand::ReadScreen {
                    pane: "w1:p2".into()
                },
                json: true,
            }
        );
        for flags in [
            vec!["--source", "visible"],
            vec!["--format", "ansi"],
            vec!["--source", "visible", "--format", "text"],
            vec!["--source", "recent", "--format", "ansi"],
            vec!["--source", "visible", "--format", "ansi", "--lines", "120"],
            vec![
                "--source", "visible", "--format", "ansi", "--source", "visible",
            ],
        ] {
            let mut args = vec!["read", "w1:p2"];
            args.extend(flags);
            assert!(parse(&words(&args)).is_err(), "{args:?}");
        }
        assert!(
            parse_agent_read(&words(&[
                "child", "--source", "visible", "--format", "ansi"
            ]))
            .is_err()
        );
    }

    #[test]
    fn send_presses_enter_only_when_asked() {
        let sent = |line: &[&str]| match parse(&words(line)).unwrap().command {
            PaneCommand::Send { enter, .. } => enter,
            other => panic!("{other:?}"),
        };
        assert!(!sent(&["send", "w1:p2", "ls -la"]));
        assert!(sent(&["send", "w1:p2", "ls -la", "--enter"]));
        assert!(parse(&words(&["send"])).is_err());
    }

    /// Keys are taken in the order given, after the text, with or without
    /// text; a send of nothing parses and the command's check names why it is
    /// refused, and an unknown key is refused before anything is asked.
    #[test]
    fn send_takes_keys_in_order_and_leaves_what_may_be_sent_to_the_check() {
        assert_eq!(
            parse(&words(&[
                "send", "w1:p2", "--key", "down", "--key", "down", "--enter"
            ]))
            .unwrap()
            .command,
            PaneCommand::Send {
                pane: "w1:p2".into(),
                text: None,
                keys: vec![PaneKey::Down, PaneKey::Down],
                enter: true,
                paste: false,
            }
        );
        assert_eq!(
            parse(&words(&[
                "send", "w1:p2", "--paste", "a\nb", "--key", "esc"
            ]))
            .unwrap()
            .command,
            PaneCommand::Send {
                pane: "w1:p2".into(),
                text: Some("a\nb".into()),
                keys: vec![PaneKey::Esc],
                enter: false,
                paste: true,
            }
        );
        let nothing = parse(&words(&["send", "w1:p2"])).unwrap();
        assert_eq!(nothing.command.check(), Err("nothing_to_send"));
        let newline = parse(&words(&["send", "w1:p2", "a\nb"])).unwrap();
        assert_eq!(newline.command.check(), Err("text_invalid"));
        assert!(
            parse(&words(&["send", "w1:p2", "--key", "escape"]))
                .unwrap_err()
                .starts_with("unknown key for hide pane send: escape")
        );
        assert!(parse(&words(&["send", "w1:p2", "--key"])).is_err());
        assert!(parse(&words(&["send", "w1:p2", "one", "two"])).is_err());
    }

    #[test]
    fn open_needs_beside_and_keeps_each_word_after_the_separator_one_argument() {
        assert_eq!(
            parse(&words(&["open", "--beside", "--", "npm", "run", "dev"]))
                .unwrap()
                .command,
            PaneCommand::Open {
                command: "npm run dev".into(),
                focus: false
            }
        );
        assert_eq!(
            parse(&words(&[
                "open",
                "--focus",
                "--beside",
                "--",
                "tail -f log"
            ]))
            .unwrap()
            .command,
            PaneCommand::Open {
                command: "tail -f log".into(),
                focus: true
            }
        );
        // Each word stays one argument; a lone word is the line as written.
        let opened = |line: &[&str]| match parse(&words(line)).unwrap().command {
            PaneCommand::Open { command, .. } => command,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            opened(&["open", "--beside", "--", "sh", "-c", "echo a b"]),
            // The same line in a POSIX shell and in PowerShell.
            "sh -c 'echo a b'"
        );
        assert_eq!(
            opened(&["open", "--beside", "--", "npm run dev | tee log"]),
            "npm run dev | tee log"
        );
        assert!(parse(&words(&["open", "--", "ls"])).is_err());
        assert!(parse(&words(&["open", "--beside"])).is_err());
    }
}
