//! `hide todo …` (`docs/ui-behavior/task-board.md`, The command line): the
//! operator's to-dos, for an agent in any pane, a bot and the operator's own
//! terminal. It reads the words and prints the core's answer as one JSON
//! line; which to-do is meant, who may do what and what comes of it are the
//! core's (`hide_core::todos`), as for a press on the board.

#![allow(clippy::disallowed_macros)] // the terminal is this command's output: it prints to the operator's own terminal and holds no lock

use std::collections::BTreeMap;

use hide_core::todos::{TodoCommand, TodoParts, TodoPlace, next_action};
use serde_json::json;

use crate::env::Env;

pub const USAGE: &str = "hide todo list [--repo <path> | --no-repo] [--json]\nhide todo show [<id>] [--json]\nhide todo add <title> [--repo <path> | --no-repo] [--work <text> | --work-file <path>] [--memo <text> | --memo-file <path>] [--criterion <when>] [--json]\nhide todo edit <id> [--title <text>] [--repo <path> | --no-repo] [--work <text> | --work-file <path>] [--memo <text> | --memo-file <path>] [--criterion <when>] [--json]\nhide todo start <id> [--kind <kind>] [--profile <name>] [--model <model>] [--effort <effort>] [--brief <text> | --brief-file <path>] [--no-worktree] [--json]\nhide todo stop <id> [--json]\nhide todo tell <id> [--json]\nhide todo criterion <line> [--json]\nhide todo done [<id>] [--because <text> | --because-file <path>] [--json]\nhide todo reopen <id> [--json]";

/// What the usage alone does not say, under the topic's commands.
pub const NOTE: &str =
    "An <id> is what hide todo list prints, such as shop:L-3, or own:L-3 for one of no project.
Without one, show, criterion and done mean the to-do this agent was handed.
stop takes a to-do from its agent, which goes on as an agent of its own.
A text with quotes or line breaks goes whole through every shell as a UTF-8 file, by its -file form.
<when> is confirm (the operator looks at it), merge (its pull request merges) or a sentence.
Add, edit, start, end or reopen a to-do when the operator asks you to; never change what
they wrote in the one you were handed.";

/// The options that take a value, and the switches.
const VALUED: &[&str] = &[
    "--repo",
    "--title",
    "--work",
    "--memo",
    "--criterion",
    "--kind",
    "--profile",
    "--model",
    "--effort",
    "--brief",
    "--because",
];

/// The options that carry the operator's or an agent's own words, whatever
/// they begin with, and the files that carry them.
const TEXTS: &[(&str, &str)] = &[
    ("--work", "--work-file"),
    ("--memo", "--memo-file"),
    ("--brief", "--brief-file"),
    ("--because", "--because-file"),
];

fn text_of_file(option: &str) -> Option<&'static str> {
    let named = TEXTS.iter().find(|(_, file)| *file == option);
    named.map(|(text, _)| *text)
}

/// A parsed command, and the files the texts it leaves out are read from.
#[derive(Debug, Eq, PartialEq)]
pub struct Parsed {
    pub command: TodoCommand,
    files: Vec<(&'static str, String)>,
}

impl Parsed {
    /// The command with its files' words in it, read in the caller's own
    /// account.
    fn read(mut self) -> Result<TodoCommand, String> {
        for (option, path) in self.files {
            let text = crate::text_file::read(&path)
                .map_err(|reason| format!("{option}-file: {reason}"))?;
            let text = text.trim_end().to_owned();
            if text.is_empty() && matches!(option, "--brief" | "--because") {
                return Err(format!("{option}-file: {path} says nothing"));
            }
            match (&mut self.command, option) {
                (TodoCommand::Add { parts, .. } | TodoCommand::Edit { parts, .. }, "--work") => {
                    parts.work = Some(text)
                }
                (TodoCommand::Add { parts, .. } | TodoCommand::Edit { parts, .. }, "--memo") => {
                    parts.memo = Some(text)
                }
                (TodoCommand::Start { brief, .. }, _) => *brief = Some(text),
                (TodoCommand::Done { because, .. }, _) => *because = Some(text),
                _ => return Err(format!("{option}-file is not for this command")),
            }
        }
        Ok(self.command)
    }
}

struct Words {
    positional: Vec<String>,
    values: BTreeMap<String, String>,
    switches: Vec<String>,
}

fn words(args: &[String]) -> Result<Words, String> {
    let mut read = Words {
        positional: Vec::new(),
        values: BTreeMap::new(),
        switches: Vec::new(),
    };
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if VALUED.contains(&arg.as_str()) || text_of_file(arg).is_some() {
            let words = TEXTS.iter().any(|(text, _)| text == arg);
            let value = args
                .next()
                .filter(|value| words || !value.starts_with("--"))
                .ok_or_else(|| format!("{arg} needs a value"))?;
            if read.values.insert(arg.clone(), value.clone()).is_some() {
                return Err(format!("{arg} is given twice"));
            }
        } else if matches!(arg.as_str(), "--no-repo" | "--no-worktree" | "--json") {
            if read.switches.contains(arg) {
                return Err(format!("{arg} is given twice"));
            }
            read.switches.push(arg.clone());
        } else if arg.starts_with("--") {
            return Err(format!("unknown flag for hide todo: {arg}"));
        } else {
            read.positional.push(arg.clone());
        }
    }
    Ok(read)
}

impl Words {
    fn taken(&mut self, name: &str) -> Option<String> {
        self.values.remove(name)
    }

    /// A value of one line that says something.
    fn line(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.taken(name) {
            Some(value) if !says(&value) => Err(format!("{name} needs a value")),
            value => Ok(value),
        }
    }

    /// A value of any lines that says something.
    fn text(&mut self, name: &str) -> Result<Option<String>, String> {
        match self.taken(name) {
            Some(value) if value.trim().is_empty() => Err(format!("{name} needs a value")),
            value => Ok(value),
        }
    }

    fn place(&mut self) -> Result<Option<TodoPlace>, String> {
        let none = self.switches.iter().any(|switch| switch == "--no-repo");
        match (self.line("--repo")?, none) {
            (Some(_), true) => Err("give --repo or --no-repo, not both".into()),
            (Some(path), false) => {
                let path = std::path::absolute(&path)
                    .map_err(|_| "--repo needs the folder of a project".to_owned())?;
                Ok(Some(TodoPlace::Repo(hide_platform::path::to_wire_lossy(
                    &path,
                ))))
            }
            (None, true) => Ok(Some(TodoPlace::Own)),
            (None, false) => Ok(None),
        }
    }

    /// The files named for the texts of the command, each given one way.
    fn files(&mut self) -> Result<Vec<(&'static str, String)>, String> {
        let mut files = Vec::new();
        for &(text, file) in TEXTS {
            if let Some(path) = self.line(file)? {
                if self.values.contains_key(text) {
                    return Err(format!("give {text} or {file}, not both"));
                }
                files.push((text, path));
            }
        }
        Ok(files)
    }

    fn parts(&mut self) -> TodoParts {
        TodoParts {
            work: self.taken("--work"),
            memo: self.taken("--memo"),
            criterion: self.taken("--criterion"),
        }
    }

    /// The one argument `what` names.
    fn one(&mut self, what: &str) -> Result<String, String> {
        match std::mem::take(&mut self.positional).as_slice() {
            [one] if says(one) => Ok(one.clone()),
            [] => Err(format!("hide todo needs {what}")),
            [_] => Err(format!("{what} is empty or has a line break")),
            _ => Err(format!("give {what} once; quote one of several words")),
        }
    }

    fn maybe_one(&mut self, what: &str) -> Result<Option<String>, String> {
        if self.positional.is_empty() {
            return Ok(None);
        }
        self.one(what).map(Some)
    }
}

/// One line that is not blank.
fn says(value: &str) -> bool {
    !value.trim().is_empty() && !value.chars().any(char::is_control)
}

/// Parses the words after `hide todo`.
pub fn parse(args: &[String]) -> Result<Parsed, String> {
    let (verb, rest) = args.split_first().ok_or(USAGE)?;
    let mut words = words(rest)?;
    let files = words.files()?;
    let takes: &[&str] = match verb.as_str() {
        "add" | "edit" => &["--work", "--memo"],
        "start" => &["--brief"],
        "done" => &["--because"],
        _ => &[],
    };
    if let Some((text, _)) = files.iter().find(|(text, _)| !takes.contains(text)) {
        return Err(format!("hide todo {verb} does not take {text}-file"));
    }
    let command = match verb.as_str() {
        "list" => TodoCommand::List {
            place: words.place()?,
        },
        "show" => TodoCommand::Show {
            id: words.maybe_one("the to-do")?,
        },
        "add" => TodoCommand::Add {
            title: words.one("a title")?,
            place: words.place()?,
            parts: words.parts(),
        },
        "edit" => {
            let id = words.one("the to-do")?;
            let title = words.line("--title")?;
            let place = words.place()?;
            let parts = words.parts();
            if title.is_none()
                && place.is_none()
                && parts == TodoParts::default()
                && files.is_empty()
            {
                return Err("say what to change".into());
            }
            TodoCommand::Edit {
                id,
                title,
                place,
                parts,
            }
        }
        "criterion" => TodoCommand::Criterion {
            line: words.one("when it is done")?,
        },
        "done" => {
            let id = words.maybe_one("the to-do")?;
            let because = words.text("--because")?;
            TodoCommand::Done { id, because }
        }
        "reopen" => TodoCommand::Reopen {
            id: words.one("the to-do")?,
        },
        "stop" => TodoCommand::Stop {
            id: words.one("the to-do")?,
        },
        "start" => TodoCommand::Start {
            id: words.one("the to-do")?,
            kind: words.line("--kind")?,
            profile: words.line("--profile")?,
            model: words.line("--model")?,
            effort: words.line("--effort")?,
            brief: words.text("--brief")?,
            worktree: !words
                .switches
                .iter()
                .any(|switch| switch == "--no-worktree"),
        },
        "tell" => TodoCommand::Tell {
            id: words.one("the to-do")?,
        },
        _ => return Err(USAGE.to_owned()),
    };
    // What the command does not take; the contract table refuses it first.
    if let Some(left) = words.values.keys().next().or(words.positional.first()) {
        return Err(format!("hide todo {verb} does not take {left}"));
    }
    if !command.valid() {
        return Err("the to-do's id is invalid".into());
    }
    Ok(Parsed { command, files })
}

/// Runs a parsed `hide todo` command and prints its answer as one JSON line.
pub fn run(env: &Env, parsed: Parsed) -> Result<(), String> {
    let command = &parsed.read()?;
    let refuse = |reason: &str, next: &str| {
        crate::cli_answer::print(&json!({"ok":false,"reason":reason,"next_action":next}));
        Err(reason.to_owned())
    };
    let answer = crate::workspace_cli::Credential::acquire(env)
        .and_then(|mut credential| crate::workspace_cli::request_todo(&mut credential, command));
    match answer {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&json!({"ok":true,"result":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let reason = answer["reason"].as_str().unwrap_or("todo_unavailable");
            let next = answer["next_action"]
                .as_str()
                .unwrap_or_else(|| next_action(reason));
            refuse(reason, next)
        }
        Err(reason) if reason == "request_timeout" => refuse(
            &reason,
            "The command may have been applied; run hide todo list before running it again",
        ),
        Err(reason) if crate::cli::bootstrap_refused(&reason) => {
            refuse(&reason, crate::cli::request_next_action(&reason))
        }
        Err(reason) => refuse(&reason, next_action(&reason)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &[&str]) -> Result<TodoCommand, String> {
        let line: Vec<String> = line.iter().map(|&word| word.to_owned()).collect();
        parse(&line).and_then(Parsed::read)
    }

    /// Windows PowerShell 5.1 starts a program without the double quotes of
    /// its arguments, so every text goes in a file too.
    #[test]
    fn a_text_is_given_on_the_line_or_in_a_file_and_kept_as_written() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("memo.txt");
        std::fs::write(&path, "\"밝은\" 것\n--어두운 것은 빼기\n").unwrap();
        let path = path.to_str().unwrap();
        let memo = |line: &[&str]| match read(line) {
            Ok(TodoCommand::Edit { parts, .. }) => parts.memo,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            memo(&["edit", "own:L-3", "--memo-file", path]).as_deref(),
            Some("\"밝은\" 것\n--어두운 것은 빼기")
        );
        assert_eq!(
            memo(&["edit", "own:L-3", "--memo", "--어두운 것"]).as_deref(),
            Some("--어두운 것")
        );
        assert!(matches!(
            read(&["done", "--because-file", path]),
            Ok(TodoCommand::Done { because: Some(text), .. }) if text.contains("밝은")
        ));
        for refused in [
            &["edit", "own:L-3", "--memo", "x", "--memo-file", path][..],
            &["edit", "own:L-3", "--memo-file", "/nowhere/memo.txt"],
            &["show", "--memo-file", path],
        ] {
            assert!(read(refused).is_err(), "{refused:?}");
        }
    }

    #[test]
    fn a_command_without_an_id_means_the_to_do_this_agent_was_handed() {
        assert_eq!(read(&["show"]), Ok(TodoCommand::Show { id: None }));
        assert_eq!(
            read(&["done", "--because", "세 장이 다 들어가요\n안 잘려요"]),
            Ok(TodoCommand::Done {
                id: None,
                because: Some("세 장이 다 들어가요\n안 잘려요".into()),
            })
        );
        for refused in [
            &["edit"][..],
            &["edit", "shop:L-3"],
            &["reopen"],
            &["stop"],
            &["start"],
            &["tell"],
            &["criterion"],
            &["done", "--because", " "],
            &["start", "own:L-3", "--brief", " "],
            &["add", "첫 화면", "바꾸기"],
            &["show", "--memo", "x"],
            &["list", "--repo", "/p", "--no-repo"],
            &["add", "x", "--memo", "--work", "y"],
        ] {
            assert!(read(refused).is_err(), "{refused:?}");
        }
    }

    /// A part named with nothing in it is emptied, and one left out stays.
    #[test]
    fn an_edit_names_the_parts_it_changes_and_an_empty_one_clears() {
        assert_eq!(
            read(&["edit", "own:L-3", "--memo", "", "--no-repo"]),
            Ok(TodoCommand::Edit {
                id: "own:L-3".into(),
                title: None,
                place: Some(TodoPlace::Own),
                parts: TodoParts {
                    memo: Some(String::new()),
                    ..TodoParts::default()
                },
            })
        );
    }

    #[test]
    fn a_start_makes_a_new_folder_unless_told_not_to() {
        let worktree = |line: &[&str]| match read(line) {
            Ok(TodoCommand::Start { worktree, .. }) => worktree,
            other => panic!("{other:?}"),
        };
        assert!(worktree(&["start", "shop:L-3", "--kind", "claude"]));
        assert!(!worktree(&["start", "shop:L-3", "--no-worktree"]));
    }
}
