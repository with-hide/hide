//! A `hide` command a session ran, read from its shell call, so a thread can
//! draw it as the Hide part it made (PRD session-docs-and-assistant B26,
//! D-72): a plan's steps, a new session, a letter, an opened View, a
//! mission. Only the command's words are read; what the part shows now is
//! Hide's own state, which the screen looks up by the names read here.

use hide_shell::{Syntax, is_assignment, is_prefix, simple_commands};
use schemars::JsonSchema;
use serde_json::Value;

/// What a `hide` command made.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
#[schemars(rename = "ThreadPart")]
pub enum HideCall {
    /// `hide task set|node|approve|drop`: the session's own plan moved.
    Plan,
    /// `hide agent spawn`: a new session, by the name and intent it was
    /// given, and the agent id its answer named when the call printed one.
    Spawn {
        name: Option<String>,
        intent: Option<String>,
        agent_id: Option<String>,
    },
    /// `hide letter send <to>`: a letter, with its body, the one written on
    /// the command line or else the one its answer printed (`letter_body`),
    /// its `--kind` as typed (`request`, `report`, `progress`, `block`;
    /// `letter_kind`, since `kind` names the part), and the letter it
    /// answers (`--reply-to`). `hide letter reply <id>` is
    /// a letter of kind `reply` to `<id>`: it names no addressee (`to` is none).
    /// The reply's intent identifies its retained envelope in the ledger
    /// (`address_replies` in hide-core) until the addressee is known. The intent
    /// stays in the core and never reaches a screen. The answer either call printed names the
    /// agent the letter went to (`letter_addressee`), which takes the place
    /// of the word the command was given, a pane id or a name alike.
    Letter {
        to: Option<String>,
        body: Option<String>,
        #[serde(default)]
        letter_kind: Option<String>,
        #[serde(default)]
        reply_to: Option<String>,
        #[serde(default, skip_serializing)]
        intent: Option<String>,
    },
    /// `hide browser|file|diff open <target>`: a View the session opened,
    /// by the target as typed, and the View id its answer named when the
    /// call printed one (`opened_view`), which is how the View is found;
    /// the typed target only names it on screen.
    View {
        view: ViewKind,
        target: String,
        #[serde(default)]
        view_id: Option<String>,
    },
    /// `hide mission ...`: a command of a mission, named when it said which.
    Mission { mission: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "ThreadViewKind")]
pub enum ViewKind {
    Browser,
    File,
    Diff,
}

/// The `hide` command a shell call's command line ran, the first one when
/// it ran several, read in `syntax`, the syntax of the shell that ran it
/// (`crate::call_shell`); `None` when it ran none a thread draws as a part
/// (a read such as `hide task show` or `hide inbox` stays a shell call).
pub fn hide_call(command: &str, syntax: Syntax) -> Option<HideCall> {
    simple_commands(command, syntax)
        .iter()
        .find_map(|words| read(program_words(words, syntax)?))
}

/// The syntax a thread's command call was run in, as the reader on the
/// session's machine marked it (`_meta.hide.shell`, `crate::call_shell`).
/// A call with no mark came from a reader before the mark, which read every
/// call as a POSIX shell's; a mark this build does not know is `None`.
pub fn recorded_syntax(update: &Value) -> Option<Syntax> {
    match update.pointer("/_meta/hide/shell") {
        None => Some(Syntax::Posix),
        Some(name) => name.as_str().and_then(crate::call_shell::from_name),
    }
}

/// A line a `hide` call printed, as JSON.
fn printed(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line.trim()).ok()
}

/// What a printed success answered: its `value`, the one shape every
/// command prints since contract format 2, or its `result`, which letters,
/// files, Views and missions printed before it (1.2.13), so a session file
/// written by either reads alike.
fn answered(answer: &Value) -> &Value {
    answer.get("value").unwrap_or(&answer["result"])
}

/// A refusal's own field `key`: under `error` since contract format 2, at
/// the top of the line before it.
fn refused<'a>(answer: &'a Value, key: &str) -> &'a Value {
    answer
        .pointer(&format!("/error/{key}"))
        .unwrap_or(&answer[key])
}

/// The agent a `hide agent spawn` call's output names: the id of the
/// answer it printed.
pub fn spawned_agent(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let answer = printed(line)?;
        let made = answered(&answer);
        [&made["agent_id"], &made["id"]]
            .into_iter()
            .find_map(Value::as_str)
            .filter(|id| id.starts_with("agent-"))
            .map(str::to_owned)
    })
}

/// The addressee a `hide letter send` or `hide letter reply` call's output
/// names: the `to` of the letter its answer printed, the agent the letter
/// went to; a refused letter names none.
pub fn letter_addressee(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let answer = printed(line)?;
        if answer["ok"] != true {
            return None;
        }
        let letter = answered(&answer);
        letter["sent_to"]
            .as_str()
            .or_else(|| letter["to"].as_str())
            .filter(|to| !to.is_empty())
            .map(str::to_owned)
    })
}

/// The words a `hide letter send` or `hide letter reply` call's output says
/// went, as their writer gave them (`written` counts those of a report Hide
/// added its Views to): what a command that named a file with `--body-file`
/// does not show itself.
pub fn letter_body(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let answer = printed(line)?;
        if answer["ok"] != true {
            return None;
        }
        let letter = answered(&answer);
        let body = letter["body"].as_str()?;
        let written = letter["written"]
            .as_u64()
            .and_then(|written| body.get(..usize::try_from(written).ok()?));
        Some(written.unwrap_or(body).to_owned())
    })
}

/// Whether a `hide letter send` or `hide letter reply` call's output printed
/// its refusal: the letter was not sent. A refusal the shell cut short
/// (`| head -c 20`) still starts as one: the answer's first field is `ok`.
pub fn letter_refused(output: &str) -> bool {
    let starts_refusal = |text: &str| {
        text.trim_start()
            .strip_prefix('{')
            .and_then(|rest| rest.trim_start().strip_prefix(r#""ok""#))
            .and_then(|rest| rest.trim_start().strip_prefix(':'))
            .and_then(|rest| rest.trim_start().strip_prefix("false"))
            .is_some_and(|rest| {
                let rest = rest.trim_start();
                rest.is_empty() || rest.starts_with([',', '}'])
            })
    };
    starts_refusal(output)
        || output.lines().any(|line| match printed(line) {
            Some(answer) => answer["ok"] == false,
            None => starts_refusal(line),
        })
}

/// The part of a letter's result the thread needs to place its recipient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LetterAnswer {
    Addressed(String),
    Refused,
    Completed(Option<u64>),
}

impl LetterAnswer {
    pub fn of(update: &Value) -> Option<Self> {
        if update["sessionUpdate"] != "tool_call_update" {
            return None;
        }
        let texts = || {
            update["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|content| content["content"]["text"].as_str())
        };
        if let Some(to) = texts().find_map(letter_addressee) {
            return Some(Self::Addressed(to));
        }
        match update["status"].as_str() {
            Some("failed") => Some(Self::Refused),
            _ if texts().any(letter_refused) => Some(Self::Refused),
            Some("completed") => Some(Self::Completed(update["_meta"]["hide"]["at_ms"].as_u64())),
            _ => None,
        }
    }

    /// Merge the result with the command that made it. A cut result leaves
    /// a reply's intent available so the core can find its own envelope.
    pub fn apply(&self, part: &mut HideCall) -> bool {
        let HideCall::Letter {
            to,
            reply_to,
            intent,
            ..
        } = part
        else {
            return false;
        };
        match self {
            Self::Addressed(name) if to.as_ref() != Some(name) => {
                *to = Some(name.clone());
                *intent = None;
                true
            }
            Self::Refused => {
                *intent = None;
                true
            }
            Self::Completed(_) => to.is_none() && reply_to.is_some(),
            _ => false,
        }
    }

    /// Rejoin a later result to a reply the thread first reads on an older
    /// page. Only a clipped completion asks the ledger to recover an address.
    pub fn recover_reply(&self, id: &str, part: &mut HideCall) -> Option<Value> {
        if !matches!(
            part,
            HideCall::Letter {
                to: None,
                reply_to: Some(_),
                intent: Some(_),
                ..
            }
        ) {
            return None;
        }
        self.apply(part);
        let Self::Completed(at_ms) = self else {
            return None;
        };
        Some(serde_json::json!({
            "sessionUpdate": "tool_call_update",
            "status": "completed",
            "toolCallId": id,
            "_meta": {"hide": {"at_ms": at_ms}}
        }))
    }
}

/// The View a `hide browser|file|diff open` call's output names: the
/// `view_id` of the answer it printed, or of a `--wait` refusal that came
/// after the View was placed (`applied`), whose View stands; a refused
/// open names none.
pub fn opened_view(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let answer = printed(line)?;
        if answer["ok"] == true {
            return answered(&answer)["view_id"]
                .as_str()
                .filter(|id| !id.is_empty())
                .map(str::to_owned);
        }
        (refused(&answer, "applied") == "applied")
            .then(|| refused(&answer, "view_id").as_str())
            .flatten()
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
    })
}

/// A command's words after the environment and prefix words, when its
/// program is `hide`.
fn program_words(words: &[String], syntax: Syntax) -> Option<&[String]> {
    let start = words
        .iter()
        .position(|word| !is_assignment(word) && !is_prefix(word, true))?;
    let words = &words[start..];
    (syntax.program(words.first()?) == "hide").then(|| &words[1..])
}

fn read(args: &[String]) -> Option<HideCall> {
    // A session file keeps the spelling the command had when it ran.
    let args = hide_shell::retired::current(args);
    let (verb, rest) = args.split_first()?;
    let sub = rest.first().map(String::as_str);
    let tail = rest.get(1..).unwrap_or_default();
    match (verb.as_str(), sub) {
        ("task", Some("set" | "node" | "approve" | "drop")) => Some(HideCall::Plan),
        ("agent", Some("spawn")) => Some(HideCall::Spawn {
            name: option(tail, "--name"),
            intent: option(tail, "--intent"),
            agent_id: None,
        }),
        ("letter", Some("send")) => Some(HideCall::Letter {
            to: Some(
                positional(
                    tail,
                    &["--intent", "--body", "--body-file", "--kind", "--reply-to"],
                )?
                .to_owned(),
            ),
            body: option(tail, "--body"),
            letter_kind: option(tail, "--kind"),
            reply_to: option(tail, "--reply-to"),
            intent: None,
        }),
        ("letter", Some("reply")) => Some(HideCall::Letter {
            to: None,
            body: option(tail, "--body"),
            letter_kind: Some("reply".to_owned()),
            reply_to: Some(positional(tail, &["--intent", "--body", "--body-file"])?.to_owned()),
            intent: option(tail, "--intent"),
        }),
        ("browser" | "file" | "diff", Some("open")) => Some(HideCall::View {
            view: match verb.as_str() {
                "browser" => ViewKind::Browser,
                "file" => ViewKind::File,
                _ => ViewKind::Diff,
            },
            target: positional(tail, &[])?.to_owned(),
            view_id: None,
        }),
        ("mission", Some(_)) => Some(HideCall::Mission {
            mission: option(tail, "--mission"),
        }),
        _ => None,
    }
}

/// The value of `--flag value` or `--flag=value`.
fn option(args: &[String], flag: &str) -> Option<String> {
    args.iter().enumerate().find_map(|(at, word)| {
        if word == flag {
            args.get(at + 1).cloned()
        } else {
            word.strip_prefix(flag)?
                .strip_prefix('=')
                .map(str::to_owned)
        }
    })
}

/// The first word that is neither a flag nor the value of one of the
/// `valued` flags.
fn positional<'a>(args: &'a [String], valued: &[&str]) -> Option<&'a str> {
    let mut skip = false;
    for word in args {
        if std::mem::take(&mut skip) {
            continue;
        }
        if word.starts_with("--") {
            skip = valued.contains(&word.as_str());
            continue;
        }
        return Some(word);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(to: &str, body: Option<&str>, kind: Option<&str>) -> HideCall {
        HideCall::Letter {
            to: Some(to.to_owned()),
            body: body.map(str::to_owned),
            letter_kind: kind.map(str::to_owned),
            reply_to: None,
            intent: None,
        }
    }

    #[test]
    fn each_hide_command_a_thread_draws_is_read_as_its_part() {
        let cases = [
            (
                "hide task set --json '{\"nodes\":[]}'",
                Some(HideCall::Plan),
            ),
            ("hide task node core --status done", Some(HideCall::Plan)),
            ("hide task show", None),
            ("hide plan set --json '{}'", Some(HideCall::Plan)),
            ("hide plan show", None),
            (
                "hide agent spawn --name review --intent m:review --kind claude --repo . --branch main",
                Some(HideCall::Spawn {
                    name: Some("review".to_owned()),
                    intent: Some("m:review".to_owned()),
                    agent_id: None,
                }),
            ),
            (
                "hide letter send agent-7 --kind report --intent m:a --body \"끝났어요\"",
                Some(letter("agent-7", Some("끝났어요"), Some("report"))),
            ),
            // The spelling letters had before `hide letter`, which session
            // files keep for good.
            (
                "hide request send agent-7 --kind report --intent m:a --body \"끝났어요\"",
                Some(letter("agent-7", Some("끝났어요"), Some("report"))),
            ),
            ("hide letter show letter-3", None),
            (
                "hide letter send agent-7 --kind=request --reply-to letter-5 --intent m:a --body ok",
                Some(HideCall::Letter {
                    to: Some("agent-7".to_owned()),
                    body: Some("ok".to_owned()),
                    letter_kind: Some("request".to_owned()),
                    reply_to: Some("letter-5".to_owned()),
                    intent: None,
                }),
            ),
            // A body in a file is not on the line; its name is no addressee.
            (
                "hide letter send --kind report --intent m:a --body-file notes.md agent-7",
                Some(letter("agent-7", None, Some("report"))),
            ),
            // A reply names the letter it answers, not its addressee.
            (
                "hide letter reply letter-9 --intent m:a --body \"고쳤어요\"",
                Some(HideCall::Letter {
                    to: None,
                    body: Some("고쳤어요".to_owned()),
                    letter_kind: Some("reply".to_owned()),
                    reply_to: Some("letter-9".to_owned()),
                    intent: Some("m:a".to_owned()),
                }),
            ),
            (
                "hide browser open --wait http://localhost:5173",
                Some(HideCall::View {
                    view: ViewKind::Browser,
                    target: "http://localhost:5173".to_owned(),
                    view_id: None,
                }),
            ),
            (
                "hide file open docs/mock.png",
                Some(HideCall::View {
                    view: ViewKind::File,
                    target: "docs/mock.png".to_owned(),
                    view_id: None,
                }),
            ),
            (
                "hide mission record threads c1 --pass --evidence ok",
                Some(HideCall::Mission { mission: None }),
            ),
            (
                "hide mission show --mission mission-20",
                Some(HideCall::Mission {
                    mission: Some("mission-20".to_owned()),
                }),
            ),
            ("hide inbox", None),
            ("hidden plan set", None),
            ("echo hide task set", None),
        ];
        for (command, expected) in cases {
            assert_eq!(hide_call(command, Syntax::Posix), expected, "{command}");
        }
    }

    /// Every retired spelling of the one table (`hide_shell::retired`) is
    /// read as the command it is now: a session file keeps the spelling a
    /// call ran with for good.
    #[test]
    fn a_retired_spelling_is_read_as_the_command_it_is_now() {
        let tails = [
            "set --json '{}'",
            "node core --status done",
            "approve",
            "show",
            "send agent-7 --intent m:a --body hi",
            "spawn --name review --intent m:review",
            "open docs/mock.png",
        ];
        let mut read = 0;
        for row in hide_shell::retired::TABLE.commands {
            for tail in tails {
                let now = format!("hide {} {tail}", row.now.join(" "));
                let old = format!("hide {} {tail}", row.old.join(" "));
                let expected = hide_call(&now, Syntax::Posix);
                read += usize::from(expected.is_some());
                assert_eq!(hide_call(&old, Syntax::Posix), expected, "{old}");
            }
        }
        assert!(read > 0, "no retired spelling names a call a thread draws");
        // A renamed option reads as the option it is now.
        let old = "hide agent spawn --machine m1 --name review --intent m:review";
        let now = "hide agent spawn --device m1 --name review --intent m:review";
        let expected = hide_call(now, Syntax::Posix);
        assert!(expected.is_some(), "{now}");
        assert_eq!(hide_call(old, Syntax::Posix), expected, "{old}");
    }

    /// Hide's guidance tells an agent to run the bundled `hide` by its path
    /// with its capability before it; a compound line's first `hide` counts.
    #[test]
    fn a_hide_command_is_found_behind_its_capability_path_and_in_a_list() {
        assert_eq!(
            hide_call(
                "HIDE_CAP_REF='/Users/me/.hide/state/pane-capabilities/a.json' '/Applications/hide.app/Contents/Resources/hide' letter send agent-18238 --kind progress --intent m:t --body \"계획\"",
                Syntax::Posix
            ),
            Some(letter("agent-18238", Some("계획"), Some("progress")))
        );
        assert_eq!(
            hide_call(
                "cd app && 'C:\\Hide\\hide.exe' plan approve; ls",
                Syntax::Posix
            ),
            Some(HideCall::Plan)
        );
        assert_eq!(
            hide_call(
                "hide request send --body=hi --intent k agent-3",
                Syntax::Posix
            ),
            Some(letter("agent-3", Some("hi"), None))
        );
        // PowerShell runs the bundled `hide` with `&`, and `\` is no escape.
        assert_eq!(
            hide_call(
                r"$env:HIDE_CAP_REF='C:\a.json'; & 'C:\Hide\HIDE.EXE' file open .\out.png",
                Syntax::PowerShell
            ),
            Some(HideCall::View {
                view: ViewKind::File,
                target: r".\out.png".to_owned(),
                view_id: None,
            })
        );
    }

    /// What a hide of the 1.2.13 line printed, which a session file written
    /// then keeps: the capture of hide 1.2.13 (`b9e47bb8`, ids written as
    /// placeholders: `letter-send`, `file-open`, `file-open-missing`,
    /// `agent-spawn-refused`); the same build's `file open` from a folder no
    /// project holds (`file-open-not-applied`); a spawn the installed
    /// `1.2.13-main.226ae657` answered in a saved session, its paths replaced
    /// (`agent-spawn`); and, marked `from-source`, the line 1.2.13's source
    /// builds where no run reached it.
    fn printed_by_1_2_13(name: &str) -> String {
        let path = format!(
            "{}/tests/fixtures/answers-1.2.13/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    #[test]
    fn a_letter_call_reads_as_refused_only_when_its_output_says_so_even_cut() {
        assert!(letter_refused(
            r#"{"ok":false,"error":{"code":"letter_not_found"}}"#
        ));
        assert!(letter_refused(r#"{"ok":false,"error":{"#));
        assert!(letter_refused("{\n  \"ok\": false,"));
        assert!(!letter_refused(r#"{"ok":true,"value":{"#));
        assert!(!letter_refused("Exit code 1"));
    }

    #[test]
    fn a_repeated_reply_receipt_names_the_original_recipient_after_a_handoff() {
        let receipt = r#"{"ok":true,"value":{"id":"letter-7","to":"agent-8","sent_to":"agent-5"}}"#;
        assert_eq!(letter_addressee(receipt).as_deref(), Some("agent-5"));
    }

    #[test]
    fn a_session_file_of_1_2_13_reads_as_it_did() {
        assert_eq!(
            letter_addressee(&printed_by_1_2_13("letter-send.txt")).as_deref(),
            Some("<agent-cap-b>")
        );
        assert_eq!(
            opened_view(&printed_by_1_2_13("file-open.txt")).as_deref(),
            Some("d4")
        );
        assert_eq!(
            opened_view(&printed_by_1_2_13("file-open-missing.txt")),
            None
        );
        assert_eq!(
            spawned_agent(&printed_by_1_2_13("agent-spawn-refused.txt")),
            None
        );
        assert_eq!(
            spawned_agent(&printed_by_1_2_13("agent-spawn.txt")).as_deref(),
            Some("agent-50265")
        );
        // Refused with `applied` and its retry key, and nothing was opened.
        assert_eq!(
            opened_view(&printed_by_1_2_13("file-open-not-applied.txt")),
            None
        );
        // No run reaches an open refused after its View stood: that needs a
        // desktop window showing the page. This is the line 1.2.13's
        // `browser open --wait` builds for a page that failed
        // (`hided/src/cli.rs:2068` at b9e47bb8), not a captured one.
        assert_eq!(
            opened_view(&printed_by_1_2_13(
                "browser-open-wait-failed.from-source.txt"
            ))
            .as_deref(),
            Some("d5")
        );
    }

    /// The same answers in the one shape a format-2 `hide` prints.
    #[test]
    fn the_one_shape_reads_as_the_result_side_did() {
        let letter = "{\"ok\":true,\"value\":{\"id\":\"letter-2\",\"to\":\"agent-7\"}}";
        assert_eq!(letter_addressee(letter).as_deref(), Some("agent-7"));
        let opened = "{\"ok\":true,\"value\":{\"view_id\":\"d4\",\"page\":{\"state\":\"loaded\"}}}";
        assert_eq!(opened_view(opened).as_deref(), Some("d4"));
        let failed = "{\"ok\":false,\"error\":{\"code\":\"page_failed\",\"message\":\"m\",\"applied\":\"applied\",\"view_id\":\"d5\",\"request_id\":\"r1\"}}";
        assert_eq!(opened_view(failed).as_deref(), Some("d5"));
        let refused = "{\"ok\":false,\"error\":{\"code\":\"file_missing\",\"message\":\"m\",\"view_id\":\"d6\"}}";
        assert_eq!(opened_view(refused), None);
        let spawned = "{\"ok\":true,\"value\":{\"id\":\"agent-42\",\"name\":\"review\"}}";
        assert_eq!(spawned_agent(spawned).as_deref(), Some("agent-42"));
    }

    #[test]
    fn an_opens_answer_names_the_view_it_placed_and_a_refusal_names_none() {
        let placed = "{\"type\":\"workspace_result\",\"ok\":true,\"result\":{\"view_id\":\"v3\",\"load\":7}}\n";
        assert_eq!(opened_view(placed).as_deref(), Some("v3"));
        // `--wait` gave up on the page after the View stood: it is still the session's.
        let waited =
            "{\"ok\":false,\"applied\":\"applied\",\"reason\":\"page_failed\",\"view_id\":\"v4\"}";
        assert_eq!(opened_view(waited).as_deref(), Some("v4"));
        let refused = "{\"ok\":false,\"reason\":\"browser_unsupported\",\"next_action\":\"Open the Hide desktop app and retry\"}";
        assert_eq!(opened_view(refused), None);
        assert_eq!(
            opened_view("{\"ok\":false,\"reason\":\"x\",\"view_id\":\"v5\"}"),
            None
        );
        assert_eq!(opened_view("no such file: a.html"), None);
    }

    #[test]
    fn a_spawns_answer_names_the_agent_it_made() {
        // `agent spawn` printed the value side (`agent-spawn.txt`); a
        // result-side line is read as well.
        let output = "{\"type\":\"workspace_result\",\"ok\":true,\"result\":{\"id\":\"agent-42\",\"name\":\"review\"}}\n";
        assert_eq!(spawned_agent(output).as_deref(), Some("agent-42"));
        assert_eq!(
            spawned_agent("{\"ok\":true,\"result\":{\"id\":\"letter-1\"}}"),
            None
        );
        assert_eq!(spawned_agent("spawn refused: mission_brief_missing"), None);
    }
}
