//! `hide dashboard …`: a page put on the Overview's 모아보기, the list of what
//! is there, and one taken off (`hide_core::dashboard_command`). This file
//! reads the words and prints the answer.

use std::path::Path;

use hide_core::dashboard_command::{AddedPage, DashboardCommand};
use serde_json::json;

use crate::env::Env;

pub const USAGE: &str = "hide dashboard add <path-or-url> [--name <name>]\nhide dashboard list\nhide dashboard remove <id>";

/// What `hide dashboard --help` says past its lines.
pub const NOTE: &str = "The dashboard is the operator's page of pages: the Screens tab of the Overview. add pins an HTML file or an http or https address there, and the same page added again stays one; remove takes a page off the list and leaves its file and its server alone.\nA page that needs fresh data or working buttons is a small web server of your own; add its address.";

/// The command `args`, the words after `hide dashboard`, name. A path is read
/// against the folder the command ran in.
pub fn parse(args: &[String]) -> Result<DashboardCommand, String> {
    let mut words = Vec::new();
    let mut name = None;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--json" => {}
            "--name" => {
                let given = rest
                    .next()
                    .filter(|value| !value.starts_with("--"))
                    .ok_or("--name needs a value")?;
                if name.replace(given.clone()).is_some() {
                    return Err("--name is given twice".to_owned());
                }
            }
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            word => words.push(word),
        }
    }
    match (words.as_slice(), name) {
        (["add", target], name) => Ok(DashboardCommand::Add {
            what: AddedPage::Url {
                url: (*target).to_owned(),
            },
            name,
        }),
        (["list"], None) => Ok(DashboardCommand::List),
        (["remove", id], None) => Ok(DashboardCommand::Remove {
            id: (*id).to_owned(),
        }),
        _ => Err(USAGE.to_owned()),
    }
}

pub fn run(env: &Env, command: DashboardCommand) -> Result<(), String> {
    let command = match std::env::current_dir()
        .map_err(|_| "cwd_unavailable".to_owned())
        .and_then(|cwd| spelled(command, &cwd))
    {
        Ok(command) => command,
        Err(code) => return refused(&code, "Use an http or https address, or an HTML file"),
    };
    let answer = (|| {
        let mut credential = crate::workspace_cli::Credential::acquire(env)?;
        crate::workspace_cli::request_dashboard(&mut credential, &command)
    })();
    match answer {
        Ok(answer) if answer["ok"] == true => {
            crate::cli_answer::print(&json!({"ok":true,"value":answer["result"]}));
            Ok(())
        }
        Ok(answer) => {
            let code = answer["reason"].as_str().unwrap_or("dashboard_unavailable");
            refused(code, answer["next_action"].as_str().unwrap_or(code))
        }
        Err(code) => refused(&code, crate::cli::request_next_action(&code)),
    }
}

/// `command` with the page it adds spelled as an address: a file by its
/// `file:` URL, as `hide browser open` reads it.
fn spelled(command: DashboardCommand, cwd: &Path) -> Result<DashboardCommand, String> {
    Ok(match command {
        DashboardCommand::Add {
            what: AddedPage::Url { url },
            name,
        } => DashboardCommand::Add {
            what: AddedPage::Url {
                url: crate::browser_cli::address(&url, cwd)
                    .map_err(|_| "invalid_address".to_owned())?,
            },
            name,
        },
        other => other,
    })
}

fn refused(code: &str, message: &str) -> Result<(), String> {
    crate::cli_answer::print(&json!({"ok":false,"error":{"code":code,"message":message}}));
    Err(code.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    #[test]
    fn a_page_is_added_by_its_path_from_the_callers_folder_or_its_address() {
        let folder = tempfile::tempdir().unwrap();
        let folder = hide_platform::fs::identity::canonical(folder.path()).unwrap();
        std::fs::write(folder.join("board.html"), "<p>").unwrap();
        let add = |line: &str| spelled(parse(&words(line)).unwrap(), &folder);
        let file = hide_platform::path::to_file_url(
            &hide_platform::path::to_wire_lossy(&folder.join("board.html")),
            "",
        );
        for (line, url) in [
            ("add board.html --name 투자", file.as_str()),
            ("add localhost:3000", "http://localhost:3000"),
            ("add https://example.com/a", "https://example.com/a"),
        ] {
            let Ok(DashboardCommand::Add {
                what: AddedPage::Url { url: spelled },
                name,
            }) = add(line)
            else {
                panic!("{line}");
            };
            assert_eq!(spelled.trim_end_matches('/'), url, "{line}");
            assert_eq!(name.is_some(), line.contains("--name"));
        }
        for wrong in ["", "add", "add a b", "list all", "remove", "list --name x"] {
            assert!(parse(&words(wrong)).is_err(), "{wrong}");
        }
    }
}
