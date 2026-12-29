//! Gajae-Code's sessions (`gjc` 0.24.1, measured 2026-12-29), which keep Pi's
//! records: one JSONL file each, in a folder of the checkout's own under the
//! account's `sessions`, its first line the session's header.
//!
//! Three things are gjc's own. The folder is named by a digest of the
//! checkout's path (`packages/coding-agent/src/sdk/session-readonly/scope.ts`,
//! `scopeDigest`). A later title stands in a `header_patch` record, since the
//! header is never written over. And each record it adds puts a new file in
//! the old one's place, so the file is known by its header
//! (`FileIdentity::of_session`).

use std::path::Path;

use anyhow::{Result, anyhow};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::catalog::{
    Catalog, Files, collect, header_folder, is_jsonl, jsonl, read_whole, still_proven,
};
use crate::label_owner::prove_file;
use crate::links::Links;
use crate::native_file::Checkouts;
use crate::pi::{confirm_route, header, header_time};
use crate::source::facts::native_header;
use crate::store::{Records, SessionFiles, Store};
use crate::usage::Counted;
use crate::{
    Agent, ConversationEvent, EventKind, LineResult, SESSION_INCREMENT_READ_LIMIT_BYTES,
    session_account, session_activity,
};

pub(crate) static STORE: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
    locate: |accounts, identity, cwd, budget| FOLDERS.locate(accounts, identity, cwd, budget),
    proof: |accounts, path, reported_id, cwd| {
        prove_file(Agent::Gjc, path, reported_id, |file| {
            let mut remaining = SESSION_INCREMENT_READ_LIMIT_BYTES;
            let header = native_header(Agent::Gjc, file, &mut remaining)?;
            FOLDERS.owner(header, path, cwd, accounts)
        })
    },
    header: Some(|_, path| header(Agent::Gjc, path, &mut { u64::MAX })),
    route: Some(|accounts, path, id, cwd| confirm_route(accounts, Agent::Gjc, path, id, cwd)),
    activity: session_activity::of_file,
    account: session_account::of_file,
    records: Records::Lines,
    catalog: Catalog::Files(Files {
        // A session's subagents keep files of their own one folder further
        // down, which are no sessions of the person's.
        walk: |root, files, walk| collect(root, 1, false, jsonl, files, walk),
        folder: |_, path| header_folder(header(Agent::Gjc, path, &mut { u64::MAX })),
        row: |accounts, path, cwd, _| {
            read_whole(accounts, Agent::Gjc, path, cwd, |_, contents, _| {
                header_time(Agent::Gjc, contents)
            })
        },
        kept: Some(still_proven),
    }),
    links: Links::Files {
        depth: 1,
        files: SessionFiles::Named(is_jsonl),
    },
    usage: Some(Counted::RECORDS),
    title: |_, _, _, parsed| parsed.title.clone(),
    unread_forms: &[],
    replaces_file: true,
    standing: None,
    subagents: None,
};

pub(crate) static FOLDERS: Checkouts = Checkouts {
    agent: Agent::Gjc,
    folder: |root, _, cwd| Ok(root.place.join(folder_name(cwd)?)),
    folder_of: Path::parent,
    files: |folder, _, budget| crate::jsonl_files(folder, budget),
    header: |path, remaining| header(Agent::Gjc, path, remaining),
};

/// The name of the folder that holds the sessions of the checkout `cwd`.
fn folder_name(cwd: &Path) -> Result<String> {
    // gjc names a folder on Windows by its volume, not its drive letter.
    let path = hide_platform::fs::identity::volume_path(cwd)
        .map_err(|_| anyhow!("label_session_default_directory_unconfirmed"))?;
    let path = path
        .to_str()
        .ok_or_else(|| anyhow!("label_session_default_directory_unconfirmed"))?;
    let system = if cfg!(windows) { "win32" } else { "posix" };
    Ok(format!("v2-{}", digest(system, path)))
}

/// gjc's `scopeDigest`: SHA-256 in base32's lowercase letters, unpadded.
fn digest(system: &str, path: &str) -> String {
    const LETTERS: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut hash = Sha256::new();
    for part in [
        "gjc-managed-session-scope\0identity-v1\0",
        system,
        "\0",
        path,
    ] {
        hash.update(part.as_bytes());
    }
    let mut name = String::with_capacity(52);
    let (mut held, mut bits) = (0_u32, 0);
    for byte in hash.finalize() {
        held = (held << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            name.push(char::from(LETTERS[(held >> bits) as usize & 31]));
        }
    }
    if bits > 0 {
        name.push(char::from(LETTERS[(held << (5 - bits)) as usize & 31]));
    }
    name
}

/// The versions of a session header this reader knows: 5, which 0.24.1
/// writes, 6 for a session held to its folder (`--confine`), and the earlier
/// ones that hold the same records, which gjc opens and carries on.
pub(crate) fn header_version(header: &Value) -> bool {
    matches!(header["version"].as_u64(), Some(3..=6))
}

pub(crate) fn parse_line(item: &Value) -> LineResult {
    match item["type"].as_str() {
        Some("session") if header_version(item) => titled(item, false),
        Some("header_patch") if item["patch"]["title"].is_string() => titled(&item["patch"], true),
        // `/clear` keeps the session and starts its context over.
        Some("custom") if item["customType"] == "context_clear" => {
            match crate::timestamp_ms(item.get("timestamp")) {
                Ok(at) => LineResult::Event(
                    ConversationEvent::new("system", EventKind::Injected, at, "")
                        .with_context_reset(true),
                ),
                Err(reason) => LineResult::Skip(reason),
            }
        }
        _ => crate::pi::parse_line(Agent::Gjc, item),
    }
}

/// The title a header or a patch of it names, as the agent's own or, with
/// `titleSource` `user`, the operator's (`/rename`). Each stands for the
/// whole: the other of the two is no title any more.
fn titled(item: &Value, anywhere: bool) -> LineResult {
    let title = item["title"].as_str().unwrap_or_default().to_owned();
    let (title, custom_title) = if item["titleSource"] == "user" {
        (String::new(), title)
    } else {
        (title, String::new())
    };
    LineResult::TitleSnapshot {
        title,
        custom_title,
        anywhere,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folders gjc 0.24.1 made for these two checkouts on macOS, and the
    /// path each folder's `.gjc-managed-session-scope.v2.json` names.
    #[test]
    fn a_checkouts_folder_is_named_as_gjc_names_it() {
        const RUN: &str = "/private/tmp/claude-501/s/540569264882/scratchpad/runs";
        for (path, name) in [
            (
                "b/work",
                "vwcqa2s2w4marnrr6q6ujkd5tptjkuq3xjoan2xqw25r32ejmina",
            ),
            (
                "c/work",
                "5icienjbzv4iqojvx3iozsf3zreko2xxrgcippqzepz3h7p7t7yq",
            ),
        ] {
            assert_eq!(digest("posix", &format!("{RUN}/{path}")), name);
        }
    }

    /// A Windows checkout is named by its volume. No gjc was run there: the
    /// name was computed apart from this code (Python's hashlib and base64) by
    /// the rule of gjc 0.24.1's source.
    #[test]
    fn a_windows_checkouts_folder_is_named_by_its_volume() {
        assert_eq!(
            digest(
                "win32",
                r"\\?\Volume{0b1c2d3e-0000-4000-8000-00000000000a}\work\app"
            ),
            "jylembdvrhmnnnnrj4zeu5cipgm33ihbfam6pxucgyv32s74s4kq"
        );
    }
}
