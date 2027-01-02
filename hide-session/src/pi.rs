//! Pi's sessions and omp's, which keep Pi's shape: one JSONL file each, in a
//! folder named after the checkout, its first line the session's own header.
//! Pi 1.0.4 and omp 18.7.0 recorded JSONL histories, not active model context.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Result, anyhow};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::account::{Accounts, Root};
use crate::catalog::{
    Catalog, Files, collect, header_folder, is_jsonl, jsonl, read_whole, still_proven,
};
use crate::label_owner::prove_file;
use crate::links::Links;
use crate::native_file::{Checkouts, inside_root, root_holding};
use crate::source::facts::{Header, native_header, omp_title};
use crate::store::{Records, SessionFiles, Standing, Store};
use crate::usage::Counted;
use crate::{
    Agent, ConversationEvent, DiscoveryBudget, EventKind, LineResult,
    SESSION_INCREMENT_READ_LIMIT_BYTES, SessionError, session_account, session_activity,
};

pub(crate) static PI: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
    locate: |accounts, identity, cwd, budget| PI_FOLDERS.locate(accounts, identity, cwd, budget),
    proof: |accounts, path, reported_id, cwd| {
        prove_file(Agent::Pi, path, reported_id, |file| {
            if !session_file(path) {
                return Err(anyhow!("label_session_file_unavailable"));
            }
            let mut remaining = SESSION_INCREMENT_READ_LIMIT_BYTES;
            let header = native_header(Agent::Pi, file, &mut remaining)?;
            PI_FOLDERS.owner(header, path, cwd, accounts)
        })
    },
    header: Some(|_, path| header(Agent::Pi, path, &mut { u64::MAX })),
    route: Some(|accounts, path, id, cwd| confirm_route(accounts, Agent::Pi, path, id, cwd)),
    activity: session_activity::of_file,
    account: session_account::of_file,
    records: Records::Lines,
    catalog: Catalog::Files(Files {
        walk: |root, files, walk| {
            let listed = |path: PathBuf| session_file(&path).then_some(path);
            collect(root, 1, false, listed, files, walk)
        },
        folder: |_, path| header_folder(header(Agent::Pi, path, &mut { u64::MAX })),
        row: |accounts, path, cwd, _| {
            read_whole(accounts, Agent::Pi, path, cwd, |_, contents, _| {
                header_time(Agent::Pi, contents)
            })
        },
        kept: Some(still_proven),
    }),
    links: Links::Files {
        depth: 1,
        files: SessionFiles::Named(session_file),
    },
    usage: Some(Counted::RECORDS),
    title: |_, _, _, parsed| parsed.title.clone(),
    unread_forms: &[],
    standing: None,
    subagents: None,
};

pub(crate) static PI_FOLDERS: Checkouts = Checkouts {
    agent: Agent::Pi,
    folder: |root, _, cwd| Ok(root.place.join(absolute_directory_name(cwd))),
    scoped: Some(|root, cwd| Ok(root.place.join(scoped_directory_name(cwd)?))),
    folder_of: Path::parent,
    files: |folder, _, budget| {
        let mut files = crate::jsonl_files(folder, budget)?;
        files.retain(|path| session_file(path));
        Ok(files)
    },
    header: |path, remaining| header(Agent::Pi, path, remaining),
};

/// Whether `path` is a session's file by its name. A program of the family
/// keeps a copy it has not yet put in its session's place beside it, under a
/// name that begins with a dot (Gajae-Code's recovery copy, which it leaves
/// out of its own lists): that is no session, whatever id and folder it
/// says.
fn session_file(path: &Path) -> bool {
    is_jsonl(path)
        && path
            .file_name()
            .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
}

pub(crate) static OMP: Store = Store {
    below_home: None,
    checked_path: crate::native_file::checked_below,
    locate: |accounts, identity, cwd, budget| OMP_FOLDERS.locate(accounts, identity, cwd, budget),
    proof: |accounts, path, reported_id, cwd| {
        prove_file(Agent::Omp, path, reported_id, |file| {
            let mut remaining = SESSION_INCREMENT_READ_LIMIT_BYTES;
            let header = native_header(Agent::Omp, file, &mut remaining)?;
            OMP_FOLDERS.owner(header, path, cwd, accounts)
        })
    },
    header: Some(|_, path| header(Agent::Omp, path, &mut { u64::MAX })),
    route: Some(|accounts, path, id, cwd| confirm_route(accounts, Agent::Omp, path, id, cwd)),
    activity: session_activity::of_file,
    account: session_account::of_file,
    records: Records::Lines,
    catalog: Catalog::Files(Files {
        walk: |root, files, walk| collect(root, 1, false, jsonl, files, walk),
        folder: |_, path| header_folder(header(Agent::Omp, path, &mut { u64::MAX })),
        row: |accounts, path, cwd, _| {
            read_whole(accounts, Agent::Omp, path, cwd, |_, contents, _| {
                header_time(Agent::Omp, contents)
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
    // Its title is rewritten in place, in the slot on the first line.
    unread_forms: &[],
    standing: Some(|path, file, budget, read_bytes| {
        Ok(Standing {
            title: omp_title(path, file, budget, read_bytes)?,
            plan_hold: None,
        })
    }),
    subagents: None,
};

pub(crate) static OMP_FOLDERS: Checkouts = Checkouts {
    scoped: None,
    agent: Agent::Omp,
    folder: |root, home, cwd| Ok(root.place.join(omp_directory(home, cwd)?.name)),
    folder_of: Path::parent,
    files: |folder, _, budget| crate::jsonl_files(folder, budget),
    header: |path, remaining| header(Agent::Omp, path, remaining),
};

/// The header of a session file, charging the bytes it reads to `remaining`.
fn header(agent: Agent, path: &Path, remaining: &mut u64) -> Result<Header> {
    if *remaining == 0 {
        return Err(anyhow!("session_discovery_read_capacity"));
    }
    let file = crate::source::open(path).map_err(|_| anyhow!("label_session_file_unavailable"))?;
    native_header(agent, file, remaining)
}

/// The time a Pi or omp session's header says the session was made, read
/// as every other reader of that header reads it, past omp's title slot.
fn header_time(agent: Agent, contents: &str) -> Option<u64> {
    let mut remaining = contents.len() as u64;
    native_header(agent, contents.as_bytes(), &mut remaining)
        .ok()?
        .opened_at_unix_ms
}

fn encode_path(path: &Path) -> String {
    path.to_string_lossy()
        .chars()
        .map(|ch| {
            if matches!(ch, '/' | '\\' | ':') {
                '-'
            } else {
                ch
            }
        })
        .collect()
}

fn absolute_directory_name(cwd: &Path) -> String {
    let spelling = cwd.to_string_lossy();
    let spelling = spelling.strip_prefix(['/', '\\']).unwrap_or(&spelling);
    format!("--{}--", encode_path(Path::new(spelling)))
}

/// The name of the folder a program of Pi's family keeps a checkout's
/// sessions in when it names it by a digest of the checkout's path and not
/// by the path's own words: `v2-` and the digest (Gajae-Code 0.24.1, whose
/// folders on macOS the tests below name).
fn scoped_directory_name(cwd: &Path) -> Result<String> {
    // On Windows the program takes the path by its volume's name, not its
    // drive letter: read from its program text, and not measured there.
    let path = hide_platform::fs::identity::volume_path(cwd)
        .map_err(|_| anyhow!("label_session_default_directory_unconfirmed"))?;
    let path = path
        .to_str()
        .ok_or_else(|| anyhow!("label_session_default_directory_unconfirmed"))?;
    let system = if cfg!(windows) { "win32" } else { "posix" };
    Ok(format!("v2-{}", scope_digest(system, path)))
}

/// That program's digest of a checkout: SHA-256 of its salt, the system and
/// the path, in base32's lowercase letters, unpadded.
fn scope_digest(system: &str, path: &str) -> String {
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

fn relative_directory_name(prefix: &str, relative: &Path) -> String {
    let encoded = encode_path(relative);
    if encoded.is_empty() {
        prefix.to_owned()
    } else if prefix.ends_with('-') {
        format!("{prefix}{encoded}")
    } else {
        format!("{prefix}-{encoded}")
    }
}

struct OmpDirectory {
    name: String,
    scope: &'static str,
    shadowed_home: Option<String>,
    canonical_home: PathBuf,
}

fn omp_directory(home: &Path, cwd: &Path) -> Result<OmpDirectory> {
    let canonical_home = hide_platform::fs::identity::canonical(home)
        .map_err(|_| anyhow!("label_session_default_directory_unconfirmed"))?;
    let temp = hide_platform::fs::identity::canonical(std::env::temp_dir())
        .map_err(|_| anyhow!("label_session_default_directory_unconfirmed"))?;
    // This is upstream's isRelativeWithin, including its refusal of a child
    // whose first name starts with '..'. A broader containment test routes
    // such a checkout to a different native bucket.
    let within = |root: &Path| {
        cwd.strip_prefix(root)
            .ok()
            .filter(|relative| !relative.to_string_lossy().starts_with(".."))
            .map(Path::to_path_buf)
    };
    let home_relative = within(&canonical_home);
    // Native omp checks temp before home, including temp nested under home.
    let (name, scope, shadowed_home) = if let Some(relative) = within(&temp) {
        (
            relative_directory_name("-tmp", &relative),
            "tmp",
            home_relative.map(|relative| relative_directory_name("-", &relative)),
        )
    } else if let Some(relative) = home_relative {
        (relative_directory_name("-", &relative), "home", None)
    } else {
        (absolute_directory_name(cwd), "abs", None)
    };
    Ok(OmpDirectory {
        name,
        scope,
        shadowed_home,
        canonical_home,
    })
}

/// OMP startup migrates these fixed aliases before resolving a selector.
/// Refuse the pending native work; Hide neither migrates nor edits histories.
fn confirm_omp_migrations(root: &Root, home: &Path, cwd: &Path, directory: &Path) -> Result<()> {
    if !cwd.is_absolute() || cwd.components().any(|part| part == Component::ParentDir) {
        return Err(anyhow!("session_route_unconfirmed"));
    }
    let canonical_cwd = hide_platform::fs::identity::canonical(cwd)
        .map_err(|_| anyhow!("session_route_unconfirmed"))?;
    let policy = omp_directory(home, &canonical_cwd)?;
    let root = &root.place;
    for spelling in [home, policy.canonical_home.as_path()] {
        let legacy = absolute_directory_name(spelling);
        let prefix = format!("{}-", legacy.strip_suffix("--").unwrap());
        if policy.name == legacy
            || (policy.name.starts_with(&prefix) && policy.name.ends_with("--"))
        {
            // Root-wide home migration can also move the selected absolute
            // bucket itself when an unrelated path shares the encoded prefix.
            return Err(anyhow!("session_route_requires_native_migration"));
        }
    }
    let mut aliases = vec![
        absolute_directory_name(cwd),
        absolute_directory_name(&canonical_cwd),
    ];
    if let Some(shadowed) = &policy.shadowed_home {
        aliases.push(shadowed.clone());
    }
    // Reverse the root-wide first stage through every later migration input.
    // It can materialize an absent legacy absolute alias before that alias
    // is merged into the selected bucket, as well as populate it directly.
    let targets: Vec<_> = std::iter::once(&policy.name)
        .chain(aliases.iter())
        .cloned()
        .collect();
    for target in targets {
        if let Some(remainder) = target.strip_prefix('-') {
            for spelling in [home, policy.canonical_home.as_path()] {
                let encoded = absolute_directory_name(spelling);
                let home_name = encoded.strip_suffix("--").unwrap();
                aliases.push(if remainder.is_empty() {
                    encoded
                } else {
                    format!("{home_name}-{remainder}--")
                });
            }
        }
    }
    // Reconstruct the native 17.2.5-17.2.8 migration key, action-only.
    let mut readable = String::new();
    let mut invalid_run = false;
    for ch in canonical_cwd
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
    {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            readable.push(ch);
            invalid_run = false;
        } else {
            if !invalid_run {
                readable.push('-');
            }
            invalid_run = true;
        }
    }
    let readable = readable.trim_matches('-');
    let readable = &readable[readable.len().saturating_sub(80)..];
    let readable = if readable.is_empty() {
        "project"
    } else {
        readable
    };
    let normalized = canonical_cwd.to_string_lossy().replace('\\', "/");
    aliases.push(format!(
        "{}-{readable}-{:x}",
        policy.scope,
        Sha256::digest(normalized.as_bytes())
    ));
    // At most twelve fixed metadata probes, independent of session count.
    for name in aliases {
        let candidate = root.join(name);
        if candidate.file_name() == directory.file_name() {
            continue;
        }
        match fs::symlink_metadata(candidate) {
            Ok(_) => return Err(anyhow!("session_route_requires_native_migration")),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(anyhow!("session_route_unconfirmed")),
        }
    }
    Ok(())
}

/// Routing constraint of Pi's native --session <id>: its default cwd folder
/// is searched first. Global matches prompt to fork, so they cannot wake an
/// existing conversation without an operator decision.
///
/// Prove the exact ID's native CLI route before an effect. Pi picks the first
/// matching header, skips malformed prefixes and falls back to prefix/global
/// matches. Refuse uncertainty instead of depending on directory enumeration.
/// This directory scan is action-only, never a snapshot or per-file catalog read.
fn confirm_route(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
    id: &str,
    cwd: &Path,
) -> Result<()> {
    let expected =
        inside_root(accounts, agent, path).map_err(|_| anyhow!("session_route_unconfirmed"))?;
    let root =
        root_holding(accounts, agent, path).ok_or_else(|| anyhow!("session_route_unconfirmed"))?;
    let directory = path
        .parent()
        .ok_or_else(|| anyhow!("session_route_unconfirmed"))?;
    if agent == Agent::Omp {
        confirm_omp_migrations(root, accounts.home(), cwd, directory)?;
    }
    let mut budget = DiscoveryBudget::default();
    let mut remaining = crate::SESSION_INCREMENT_READ_LIMIT_BYTES;
    let paths = crate::read_directory(directory, &mut budget).map_err(|error| match error {
        SessionError::Capacity { .. } => anyhow!("session_route_capacity"),
        _ => anyhow!("session_route_unconfirmed"),
    })?;
    // In the folder a checkout's digest names, the program lists no copy it
    // has not yet put in a session's place (`session_file`), so none is a
    // second file of the id there. Pi's own folder is judged as it was.
    let lists_no_staged = agent == Agent::Pi
        && PI_FOLDERS.scoped.is_some_and(|scoped| {
            let canonical = |folder: &Path| hide_platform::fs::identity::canonical(folder).ok();
            scoped(root, cwd).is_ok_and(|folder| canonical(&folder) == canonical(directory))
        });
    let mut matches = 0;
    for candidate in paths {
        if lists_no_staged && is_jsonl(&candidate) && !session_file(&candidate) {
            continue;
        }
        if agent == Agent::Omp
            && let Some(primary) = candidate
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_suffix(".bak"))
                .and_then(|name| name.rsplit_once('.').map(|(primary, _)| primary))
                .filter(|name| name.ends_with(".jsonl"))
        {
            match fs::metadata(directory.join(primary)) {
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(anyhow!("session_route_requires_native_recovery"));
                }
                Err(_) => return Err(anyhow!("session_route_unconfirmed")),
            }
        }
        if !candidate
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with(".jsonl"))
        {
            continue;
        }
        let checked = inside_root(accounts, agent, &candidate)
            .map_err(|_| anyhow!("session_route_unconfirmed"))?;
        let file =
            crate::source::open(&candidate).map_err(|_| anyhow!("session_route_unconfirmed"))?;
        if !file.metadata().is_ok_and(|metadata| metadata.is_file())
            || hide_platform::fs::identity::link_count(file.disk()).ok() != Some(1)
        {
            return Err(anyhow!("session_route_unconfirmed"));
        }
        // A strict first header is a safe subset of native discovery. Any
        // prefixed, malformed, incomplete or unreadable sibling is uncertain.
        let header = header(agent, &candidate, &mut remaining).map_err(|error| {
            if error.to_string() == "session_discovery_read_capacity" {
                anyhow!("session_route_capacity")
            } else {
                anyhow!("session_route_unconfirmed")
            }
        })?;
        let native_match = if agent == Agent::Omp {
            let needle = id.to_ascii_lowercase();
            let stem = candidate
                .file_stem()
                .and_then(|name| name.to_str())
                .filter(|name| name.is_ascii())
                .ok_or_else(|| anyhow!("session_route_unconfirmed"))?
                .to_ascii_lowercase();
            // Native uses ECMAScript Unicode lowercasing. Only ASCII native
            // filenames have the same guaranteed selector semantics here.
            header.id.to_ascii_lowercase().starts_with(&needle)
                || stem.starts_with(&needle)
                || stem
                    .rsplit_once('_')
                    .is_some_and(|(_, suffix)| suffix.starts_with(&needle))
        } else {
            header.id == id
        };
        if native_match {
            matches += 1;
            if matches != 1 || checked != expected {
                return Err(anyhow!("session_route_ambiguous"));
            }
        }
    }
    if matches != 1 {
        return Err(anyhow!("session_route_missing"));
    }
    Ok(())
}

/// Whether `item` is a session's header in a version this reader knows. 3 is
/// Pi's and omp's. 4 to 6 are those of a program of the family whose header
/// carries the title and is changed by the `header_patch` records after it:
/// Gajae-Code 0.24.1 writes 5, and its program text says it takes a patch
/// from 4 on and writes 6, with `filesystemScope` `cwd`, for a session held
/// to its folder; no file of 4 or 6 was seen.
pub(crate) fn session_header(item: &Value) -> bool {
    item["type"] == "session"
        && match item["version"].as_u64() {
            Some(3..=5) => true,
            // Its own program refuses a 6 that does not say so.
            Some(6) => item["filesystemScope"] == "cwd",
            _ => false,
        }
}

/// Only the physical first slot/header may be applied by the parser/cursor.
/// title_change is audit history and never overrides this current snapshot.
pub(crate) fn title_snapshot(item: &Value) -> Option<(String, String)> {
    let source = if item["type"] == "title" {
        if item["v"] != 1 || !item["updatedAt"].is_string() || !item["pad"].is_string() {
            return None;
        }
        item.get("source")
    } else if item["type"] == "session" && item["version"] == 3 {
        item.get("titleSource")
    } else {
        return None;
    };
    if source.is_some_and(|source| source != "auto" && source != "user") {
        return None;
    }
    let title = match item.get("title") {
        Some(Value::String(title)) => title.clone(),
        None if item["type"] == "session" => String::new(),
        _ => return None,
    };
    Some(if source.is_some_and(|source| source == "user") {
        (String::new(), title)
    } else {
        (title, String::new())
    })
}

/// How long the record is that omp keeps its title in, first in the file
/// (19.9.0's `SESSION_TITLE_SLOT_BYTES`).
pub(crate) const TITLE_SLOT_BYTES: usize = 256;

/// Whether `head`, the first [`TITLE_SLOT_BYTES`] of a session's file, is the
/// record omp keeps its title in and rewrites in place, whole.
pub(crate) fn title_slot(head: &[u8]) -> bool {
    head.len() == TITLE_SLOT_BYTES
        && head.iter().position(|byte| *byte == b'\n') == Some(TITLE_SLOT_BYTES - 1)
        && serde_json::from_slice::<Value>(head)
            .is_ok_and(|record| record["type"] == "title" && title_snapshot(&record).is_some())
}

/// Whether a Pi or omp session record is its compaction (`compaction`), one
/// per compaction. The label reader and the thread converter both ask.
pub(crate) fn pi_compaction(item: &Value) -> bool {
    item["type"] == "compaction"
}

pub(crate) fn parse_line(agent: Agent, item: &Value) -> LineResult {
    if agent == Agent::Omp
        && let Some((title, custom_title)) = title_snapshot(item)
    {
        return LineResult::TitleSnapshot {
            title,
            custom_title,
        };
    }
    // Pi's own header names no title. One past version 3 does, and a
    // `header_patch` after it names the one that took its place. Who named
    // it is not kept: Pi's names have one slot, which `/name` and an
    // extension share, and the title of such a session goes there too, so an
    // empty one clears it.
    if agent == Agent::Pi {
        match item["type"].as_str() {
            Some("session") if session_header(item) && item["version"] != 3 => {
                return item["title"].as_str().map_or(LineResult::Ignore, |title| {
                    LineResult::HeaderTitle(title.to_owned())
                });
            }
            Some("header_patch") => {
                return item["patch"]["title"]
                    .as_str()
                    .map_or(LineResult::Ignore, |title| {
                        LineResult::HeaderPatch(title.to_owned())
                    });
            }
            _ => {}
        }
    }
    match item["type"].as_str() {
        Some("session_info") if agent == Agent::Pi => {
            return item["name"].as_str().map_or(LineResult::Ignore, |name| {
                // /name and extensions share this slot without a source flag.
                LineResult::Title(name.to_owned())
            });
        }
        _ if pi_compaction(item) => {
            return match crate::timestamp_ms(item.get("timestamp")) {
                Ok(at) => LineResult::Event(
                    ConversationEvent::new("system", EventKind::Injected, at, "")
                        .with_context_reset(true),
                ),
                Err(reason) => LineResult::Skip(reason),
            };
        }
        Some("message") => (),
        // Hide's own extension writes its hidden message (guidance, letters,
        // Memory) as a custom message the host stores beside the prompt; it is
        // what the agent was given, never what the operator typed, and the
        // Memory receipt inside it is read from here (PRD pi-omp-extension
        // D-03, D-09).
        Some("custom_message") if item["customType"] == "hide" => {
            let at = match crate::timestamp_ms(item.get("timestamp")) {
                Ok(at) => at,
                Err(reason) => return LineResult::Skip(reason),
            };
            let text = crate::session_text(item.get("content")).unwrap_or_default();
            return if text.is_empty() {
                LineResult::Ignore
            } else {
                LineResult::Event(
                    ConversationEvent::new("user", EventKind::Injected, at, text)
                        .with_provider_injected(true),
                )
            };
        }
        // Compaction, branch summaries, other extensions' custom messages and
        // context edits are not human turns. Pi's export retains the raw
        // history.
        _ => return LineResult::Ignore,
    }
    let message = &item["message"];
    let role = message["role"].as_str().unwrap_or("");
    let at = match crate::timestamp_ms(item.get("timestamp").or_else(|| message.get("timestamp"))) {
        Ok(at) => at,
        Err(reason) => return LineResult::Skip(reason),
    };
    if role == "toolResult" || role == "bashExecution" {
        let text = if role == "bashExecution" {
            message["output"].as_str().map(str::to_owned)
        } else {
            crate::session_text(message.get("content"))
        };
        return text.map_or(LineResult::Ignore, |text| {
            LineResult::Sightings(crate::sightings_in(&[&text], at))
        });
    }
    let kind = match role {
        "user" => EventKind::Human,
        "assistant" if message["stopReason"] == "aborted" => EventKind::Interrupted,
        "assistant" => EventKind::Assistant,
        "custom" | "system" | "compactionSummary" | "branchSummary" => EventKind::Injected,
        _ => return LineResult::Ignore,
    };
    let images = message["content"].as_array().map_or(0, |blocks| {
        blocks
            .iter()
            .filter(|block| block["type"] == "image")
            .count() as u32
    });
    let text = crate::session_text(message.get("content")).unwrap_or_default();
    if text.is_empty() && images == 0 && kind != EventKind::Interrupted {
        return LineResult::Ignore;
    }
    let kind = if kind == EventKind::Human && crate::has_injected_prefix(&text) {
        EventKind::Injected
    } else {
        kind
    };
    LineResult::Event(
        ConversationEvent::new(
            if role == "assistant" {
                "assistant"
            } else {
                "user"
            },
            kind,
            at,
            text,
        )
        // Only Hide's own custom message above is provider-injected: a
        // message entry, even one that starts like a reminder, is shown as
        // injected but never asserts a Memory receipt.
        .with_images(images),
    )
}
