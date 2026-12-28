//! Claude Code's sessions: one JSONL file each, in a folder named after the
//! checkout, `~/.claude/projects/<folder>/<session id>.jsonl`, with its
//! subagents' files in a folder beside it.

use std::path::PathBuf;

use anyhow::anyhow;

use crate::account::Accounts;
use crate::catalog::{Catalog, Files, HeaderError, collect, is_jsonl, list_transcript};
use crate::label_owner::prove_file;
use crate::links::Links;
use crate::source::facts::{self, Wanted};
use crate::store::{Records, SessionFiles, Store};
use crate::usage::{Calls, Counted};
use crate::{
    Agent, DiscoveryBudget, Result, SessionError, SessionIdentity, jsonl_files, read_directory,
    session_account, session_activity,
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
    locate,
    proof: |_, path, reported_id, _| {
        prove_file(Agent::Claude, path, reported_id, |file| {
            let head = facts::claude(file, Wanted::Id)
                .map_err(|_| anyhow!("label_session_metadata_read_failed"))?;
            // A session that has not written its conversation yet, which
            // reading again answers, as a file not there yet is; a
            // message whose owner is not found stays unconfirmed.
            if head.no_message {
                return Err(anyhow!("session_file_missing"));
            }
            Ok(head.id)
        })
    },
    header: None,
    route: None,
    activity: session_activity::of_file,
    account: |accounts, path| session_account::of_file(accounts, Agent::Claude, path),
    records: Records::Lines,
    catalog: Catalog::Files(Files {
        walk: |root, files, walk| collect(root, 2, true, is_jsonl, files, walk),
        folder: |_, path| {
            let file = crate::source::open(path).map_err(HeaderError::unreadable)?;
            facts::claude(file, Wanted::Cwd)
                .map(|head| head.cwd)
                .map_err(HeaderError::unreadable)
        },
        row: |_, path, cwd, kept| {
            Some(list_transcript(Agent::Claude, path, cwd, kept, |path| {
                let stem = path.file_stem().and_then(|value| value.to_str());
                stem.unwrap_or("unknown").to_owned()
            }))
        },
        kept: Some(|_, _, _| true),
    }),
    // Its subagents' files are a folder below their session's.
    links: Links::Files {
        depth: 3,
        files: SessionFiles::Named(is_jsonl),
    },
    usage: Some(Counted {
        folders: |accounts| crate::session_roots(accounts, Agent::Claude),
        files: SessionFiles::Named(is_jsonl),
        begin: |_, _, _| Ok(Calls::in_records(Agent::Claude)),
    }),
    title: |_, _, _, parsed| parsed.title.clone(),
    standing: None,
    subagents: Some(|session| {
        Some(
            session
                .parent()?
                .join(session.file_stem()?)
                .join("subagents"),
        )
    }),
};

fn locate(
    accounts: &Accounts,
    identity: Option<&SessionIdentity>,
    cwd: Option<&str>,
    budget: &mut DiscoveryBudget,
) -> Result<PathBuf> {
    let root =
        crate::session_root(accounts, Agent::Claude).expect("Claude keeps a file per session");
    let id = match identity {
        Some(SessionIdentity::Path(path)) => return crate::store::reported_file(path),
        Some(SessionIdentity::Id(id)) => id,
        None => {
            let cwd = cwd.ok_or(SessionError::CwdUnavailable)?;
            let files = jsonl_files(&root.join(project_directory(cwd)), budget)?;
            return crate::newest_by_modified(files).ok_or(SessionError::SessionFileMissing);
        }
    };
    let name = format!("{id}.jsonl");
    if let Some(cwd) = cwd {
        let direct = root.join(project_directory(cwd)).join(&name);
        if direct.is_file() {
            return Ok(direct);
        }
    }
    for entry in read_directory(&root, budget)? {
        let candidate = entry.join(&name);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(SessionError::SessionFileMissing)
}

/// The folder Claude Code keeps a cwd's sessions in, under
/// `~/.claude/projects`, by its own rule (Claude Code 2.1.319): every UTF-16
/// unit of the cwd that is not an ASCII letter or digit becomes `-`, so
/// `/Users/example/.hide/x_y` is `-Users-example--hide-x-y` and
/// `C:\Users\example` is `C--Users-example`; a name past 200 units keeps its
/// first 200 and adds `-` and the cwd's string hash in base 36. Replacing `/`
/// alone missed every cwd with a dot, an underscore or a space, as each
/// worktree under `~/.hide`.
fn project_directory(cwd: &str) -> String {
    const LIMIT: usize = 200;
    let name: String = cwd
        .encode_utf16()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) if byte.is_ascii_alphanumeric() => char::from(byte),
            _ => '-',
        })
        .collect();
    if name.len() <= LIMIT {
        return name;
    }
    // JavaScript's `(hash << 5) - hash + unit | 0` over the cwd's units.
    let hash = cwd.encode_utf16().fold(0_i32, |hash, unit| {
        hash.wrapping_shl(5)
            .wrapping_sub(hash)
            .wrapping_add(i32::from(unit))
    });
    format!(
        "{}-{}",
        &name[..LIMIT],
        base36(i64::from(hash).unsigned_abs())
    )
}

fn base36(mut value: u64) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit((value % 36) as u32, 36).unwrap_or('0'));
        value /= 36;
        if value == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Claude Code's own folder names, worked out with its rule in
    /// JavaScript: `-` for each unit that is not an ASCII letter or digit,
    /// and a long name cut at 200 with its hash.
    #[test]
    fn a_cwd_names_the_folder_claude_code_names_for_it() {
        let long = format!(
            "/Users/example/.hide-dev/vlp/home/work/{}end",
            "deeply_nested.folder/".repeat(9)
        );
        for (cwd, folder) in [
            (
                "/Users/example/.hide-dev/vlp/home/work",
                "-Users-example--hide-dev-vlp-home-work",
            ),
            (
                "/Users/example/.hide/worktrees/herdr_ide/fix device",
                "-Users-example--hide-worktrees-herdr-ide-fix-device",
            ),
            ("C:\\Users\\example\\proj.x", "C--Users-example-proj-x"),
            ("/tmp/caf\u{e9}/\u{1f600}", "-tmp-caf----"),
            (
                long.as_str(),
                "-Users-example--hide-dev-vlp-home-work-deeply-nested-folder-deeply-nested-folder-deeply-nested-folder-deeply-nested-folder-deeply-nested-folder-deeply-nested-folder-deeply-nested-folder-deeply-nested--33hm68",
            ),
        ] {
            assert_eq!(project_directory(cwd), folder, "{cwd}");
        }
    }
}
