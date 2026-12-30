//! Carrying a session's conversation to another account of its agent, so the
//! agent resumes it there by id (with-hide/hide#3359).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use hide_agent_adapter::{AccountKey, AccountRef, Profile};
use hide_session::label_transcript::LabelTranscriptRequest;
use hide_session::session_carry::{self, SessionCarried, SessionCarryRequest};
use hide_session::{Accounts, Agent};

const ID: &str = "0b9f5c1e-7c43-4b4e-9d0a-5a0c1f2e3d4c";

fn profile(kind: &str, folder: &Path) -> Profile {
    Profile {
        account: Some(AccountRef::Folder(folder.to_str().unwrap().to_owned())),
        ..Profile::builtin_default(kind)
    }
}

fn key(folder: &Path) -> AccountKey {
    AccountKey::Folder(folder.to_str().unwrap().to_owned())
}

fn write(path: &Path, text: &str) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    path.to_path_buf()
}

fn claude_line(cwd: &str) -> String {
    format!(
        "{{\"type\":\"user\",\"sessionId\":\"{ID}\",\"cwd\":\"{cwd}\",\"message\":{{\"role\":\"user\",\"content\":\"hi\"}}}}\n"
    )
}

struct Fixture {
    _dir: tempfile::TempDir,
    home: PathBuf,
    work: PathBuf,
    accounts: Accounts,
}

fn fixture(kind: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = hide_platform::fs::identity::canonical(dir.path()).unwrap();
    let home = root.join("home");
    let work = root.join("work");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&work).unwrap();
    let accounts = Accounts::new(&home).with_profiles([&profile(kind, &work)]);
    Fixture {
        _dir: dir,
        home,
        work,
        accounts,
    }
}

fn request(agent: Agent, from: AccountKey, to: AccountKey) -> SessionCarryRequest {
    SessionCarryRequest {
        agent,
        session_id: ID.to_owned(),
        cwd: Some("/repo".to_owned()),
        from,
        to,
    }
}

/// A Claude Code session in the default account lands in the profile's
/// account at the same place below its `projects` folder, with the folder of
/// its subagents beside it; the account's other files never move.
#[test]
fn a_claude_session_and_its_companion_folder_land_at_the_same_place_in_the_other_account() {
    let f = fixture("claude-code");
    let projects = f.home.join(".claude/projects/-repo");
    let text = claude_line("/repo");
    write(&projects.join(format!("{ID}.jsonl")), &text);
    write(
        &projects.join(ID).join("subagents/agent-1.jsonl"),
        "{\"sub\":1}\n",
    );
    write(&f.home.join(".claude/.credentials.json"), "{\"secret\":1}");
    write(&f.home.join(".claude.json"), "{\"oauthAccount\":{}}");

    let carried = session_carry::carry(
        &f.accounts,
        &request(Agent::Claude, AccountKey::Default, key(&f.work)),
    )
    .unwrap();

    assert_eq!(carried, SessionCarried { written: 2 });
    let landed = f.work.join("projects/-repo").join(format!("{ID}.jsonl"));
    assert_eq!(fs::read_to_string(&landed).unwrap(), text);
    assert_eq!(
        fs::read_to_string(
            f.work
                .join("projects/-repo")
                .join(ID)
                .join("subagents/agent-1.jsonl")
        )
        .unwrap(),
        "{\"sub\":1}\n"
    );
    assert!(!f.work.join(".credentials.json").exists());
    assert!(!f.work.join(".claude.json").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&landed).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    // Nothing is left beside the file it was written as.
    let names: Vec<_> = fs::read_dir(f.work.join("projects/-repo"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|name| !name.contains("hide-carry")),
        "{names:?}"
    );
}

/// Carrying again after the source went on replaces the earlier copy; the
/// same session again writes nothing; and a copy that went on by itself is
/// refused and left as it is.
#[test]
fn a_carry_replaces_only_a_copy_the_source_went_on_from() {
    let f = fixture("claude-code");
    let source = f
        .home
        .join(".claude/projects/-repo")
        .join(format!("{ID}.jsonl"));
    let first = claude_line("/repo");
    write(&source, &first);
    let forward = request(Agent::Claude, AccountKey::Default, key(&f.work));
    assert_eq!(
        session_carry::carry(&f.accounts, &forward).unwrap().written,
        1
    );
    assert_eq!(
        session_carry::carry(&f.accounts, &forward).unwrap().written,
        0
    );

    let longer = format!("{first}{first}");
    fs::write(&source, &longer).unwrap();
    assert_eq!(
        session_carry::carry(&f.accounts, &forward).unwrap().written,
        1
    );
    let landed = f.work.join("projects/-repo").join(format!("{ID}.jsonl"));
    assert_eq!(fs::read_to_string(&landed).unwrap(), longer);

    let theirs = format!("{longer}{{\"type\":\"user\",\"other\":true}}\n");
    fs::write(&landed, &theirs).unwrap();
    fs::write(
        &source,
        format!("{longer}{{\"type\":\"user\",\"mine\":true}}\n"),
    )
    .unwrap();
    assert_eq!(
        session_carry::carry(&f.accounts, &forward)
            .unwrap_err()
            .reason(),
        session_carry::DIVERGED
    );
    assert_eq!(fs::read_to_string(&landed).unwrap(), theirs);
}

/// A Codex session keeps its dated place below `sessions`.
#[test]
fn a_codex_session_keeps_its_dated_place() {
    let f = fixture("codex");
    let text = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{ID}\",\"cwd\":\"/repo\"}}}}\n"
    );
    let relative = format!("2026/12/04/rollout-2026-12-04T10-00-00-{ID}.jsonl");
    write(&f.work.join("sessions").join(&relative), &text);

    let carried = session_carry::carry(
        &f.accounts,
        &request(Agent::Codex, key(&f.work), AccountKey::Default),
    )
    .unwrap();

    assert_eq!(carried.written, 1);
    assert_eq!(
        fs::read_to_string(f.home.join(".codex/sessions").join(&relative)).unwrap(),
        text
    );
}

/// The bytes of every file below `folder`, by its place there.
fn held(folder: &Path) -> BTreeMap<PathBuf, String> {
    let mut held = BTreeMap::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let place = path.strip_prefix(folder).unwrap().to_path_buf();
                held.insert(place, fs::read_to_string(&path).unwrap());
            }
        }
    }
    held
}

/// Carries the session `named` names from the account `from` to `to`, of the
/// two the home `home` has: the default one and the profile `spare`.
fn carry_between(
    home: &Path,
    named: &LabelTranscriptRequest,
    from: &AccountKey,
    to: &AccountKey,
    spare: AccountRef,
) -> Result<usize, String> {
    let agent = named.agent;
    let kind = match agent {
        Agent::Pi => "pi",
        Agent::Omp => "omp",
        _ => "grok",
    };
    let spare = Profile {
        account: Some(spare),
        ..Profile::builtin_default(kind)
    };
    let request = SessionCarryRequest {
        agent,
        session_id: named.reference_value.clone(),
        cwd: named.cwd.clone(),
        from: from.clone(),
        to: to.clone(),
    };
    session_carry::carry(&Accounts::new(home).with_profiles([&spare]), &request)
        .map(|carried| carried.written)
        .map_err(|refusal| refusal.reason().to_owned())
}

/// Pi's conversation is its dated file, at the same place in the other
/// account; what lies beside it stays.
#[test]
fn a_pi_session_moves_as_its_file() {
    let native = super::adapters::pi::Native::new();
    let sessions = native.home.path().join(".pi/agent/sessions");
    let mine = held(&sessions);
    write(&sessions.join("--elsewhere--/other.jsonl"), "{}\n");
    let work = hide_platform::fs::identity::canonical(native.home.path())
        .unwrap()
        .join("work");
    fs::create_dir(&work).unwrap();
    let spare = AccountRef::Folder(work.to_str().unwrap().to_owned());

    let carried = carry_between(
        native.home.path(),
        &native.request,
        &AccountKey::Default,
        &key(&work),
        spare,
    );
    assert_eq!(carried, Ok(1));
    assert_eq!(held(&work.join("sessions")), mine);
}

/// omp keeps a conversation's subagents and long results in the folder named
/// after its file, and its title on a first line it rewrites in place: a
/// conversation named anew in the other account comes back as it went on.
#[test]
fn an_omp_session_moves_with_its_folder_and_comes_back_under_another_title() {
    let native = super::adapters::omp::Native::new();
    let sessions = native.home.path().join(".omp/agent/sessions");
    let title = |words: &str| {
        let open = format!(
            "{{\"type\":\"title\",\"v\":1,\"title\":\"{words}\",\"updatedAt\":\"2026-12-30T05:08:33.883Z\",\"pad\":\""
        );
        let pad = " ".repeat(256 - open.len() - "\"}\n".len());
        format!("{open}{pad}\"}}\n")
    };
    let titled = |path: &Path, words: &str, more: &str| {
        let text = fs::read_to_string(path).unwrap();
        let (_, records) = text.split_once('\n').unwrap();
        fs::write(path, format!("{}{records}{more}", title(words))).unwrap();
    };
    titled(&native.path, "", "");
    write(&native.path.with_extension("").join("0.bash.log"), "long");
    let theirs = native.home.path().join(".omp/profiles/work/agent/sessions");
    let work = AccountKey::Name("work".to_owned());
    let carry = |from: &AccountKey, to: &AccountKey| {
        let spare = AccountRef::Name("work".to_owned());
        carry_between(native.home.path(), &native.request, from, to, spare)
    };

    assert_eq!(carry(&AccountKey::Default, &work), Ok(2));
    assert_eq!(held(&theirs), held(&sessions));

    let there = theirs.join(native.path.strip_prefix(&sessions).unwrap());
    titled(&there, "Named there", "{\"type\":\"message\"}\n");
    assert_eq!(carry(&work, &AccountKey::Default), Ok(1));
    assert_eq!(held(&theirs), held(&sessions));

    titled(&there, "Named there", "{\"theirs\":1}\n");
    titled(&native.path, "Named here", "{\"mine\":1}\n");
    assert_eq!(
        carry(&work, &AccountKey::Default),
        Err(session_carry::DIVERGED.to_owned())
    );
}

/// Grok keeps a conversation as a folder whose `updates.jsonl` it only adds to
/// and whose other files it rewrites: the folder moves whole when that file
/// went on, and not at all when the other account's went on by itself.
#[test]
fn a_grok_session_moves_as_its_folder_when_its_conversation_went_on() {
    let native = super::adapters::grok::Native::new();
    write(&native.folder().join("chat_history.jsonl"), "one\n");
    write(&native.folder().join("terminal/1.log"), "out");
    let sessions = native.home.path().join(".grok/sessions");
    write(&sessions.join("session_search.sqlite"), "index");
    let work = hide_platform::fs::identity::canonical(native.home.path())
        .unwrap()
        .join("work");
    fs::create_dir(&work).unwrap();
    let there = work
        .join("sessions")
        .join(native.folder().strip_prefix(&sessions).unwrap());
    let carry = |from: &AccountKey, to: &AccountKey| {
        let spare = AccountRef::Folder(work.to_str().unwrap().to_owned());
        carry_between(native.home.path(), &native.request, from, to, spare)
    };
    let add = |folder: &Path, line: &str| {
        let updates = folder.join("updates.jsonl");
        let text = fs::read_to_string(&updates).unwrap();
        fs::write(updates, format!("{text}{line}\n")).unwrap();
    };

    assert_eq!(carry(&AccountKey::Default, &key(&work)), Ok(4));
    assert_eq!(held(&there), held(native.folder()));
    assert!(!work.join("sessions/session_search.sqlite").exists());

    // It goes on there, and Grok writes a shorter history anew.
    add(&there, "{\"there\":1}");
    write(&there.join("chat_history.jsonl"), "1\n");
    assert_eq!(carry(&AccountKey::Default, &key(&work)), Ok(0));
    assert_eq!(carry(&key(&work), &AccountKey::Default), Ok(4));
    assert_eq!(held(&there), held(native.folder()));

    // A carry that stops halfway leaves the conversation's own file behind, so
    // the next one does all of it.
    add(&there, "{\"there\":2}");
    let whole = held(&there);
    let blocked = native.folder().join("summary.json");
    fs::remove_file(&blocked).unwrap();
    write(&blocked.join("in the way"), "");
    let mine = fs::read_to_string(&native.path).unwrap();
    assert_eq!(
        carry(&key(&work), &AccountKey::Default),
        Err(session_carry::UNWRITABLE.to_owned())
    );
    assert_eq!(fs::read_to_string(&native.path).unwrap(), mine);
    fs::remove_dir_all(&blocked).unwrap();
    assert_eq!(carry(&key(&work), &AccountKey::Default), Ok(4));
    assert_eq!(held(native.folder()), whole);

    add(&there, "{\"theirs\":1}");
    add(native.folder(), "{\"mine\":1}");
    let before = held(native.folder());
    assert_eq!(
        carry(&key(&work), &AccountKey::Default),
        Err(session_carry::DIVERGED.to_owned())
    );
    assert_eq!(held(native.folder()), before);
}

/// A carry names only accounts the node registered, a session that is
/// there, an id and an agent whose own resume finds a carried file.
#[test]
fn a_carry_is_refused_for_an_unknown_account_a_missing_session_or_another_agent() {
    let f = fixture("claude-code");
    let stranger = f.home.join("stranger");
    assert_eq!(
        session_carry::carry(
            &f.accounts,
            &request(Agent::Claude, AccountKey::Default, key(&stranger))
        )
        .unwrap_err()
        .reason(),
        hide_session::account::ACCOUNT_UNREGISTERED
    );
    assert_eq!(
        session_carry::carry(
            &f.accounts,
            &request(Agent::Claude, AccountKey::Default, key(&f.work))
        )
        .unwrap_err()
        .reason(),
        session_carry::MISSING
    );
    let mut bad = request(Agent::Claude, AccountKey::Default, key(&f.work));
    bad.session_id = "../../etc".to_owned();
    assert_eq!(
        session_carry::carry(&f.accounts, &bad)
            .unwrap_err()
            .reason(),
        "session_id_invalid"
    );
    assert_eq!(
        session_carry::carry(
            &f.accounts,
            &request(Agent::Hermes, AccountKey::Default, key(&f.work))
        )
        .unwrap_err()
        .reason(),
        session_carry::UNSUPPORTED
    );
    assert_eq!(
        session_carry::carry(
            &f.accounts,
            &request(Agent::Claude, key(&f.work), key(&f.work))
        )
        .unwrap(),
        SessionCarried { written: 0 }
    );
}

/// A link inside the session's companion folder is not followed: what it
/// points at stays where it is.
#[cfg(unix)]
#[test]
fn a_link_in_the_companion_folder_is_not_carried() {
    let f = fixture("claude-code");
    let projects = f.home.join(".claude/projects/-repo");
    write(&projects.join(format!("{ID}.jsonl")), &claude_line("/repo"));
    let secret = write(&f.home.join("secret.txt"), "secret");
    fs::create_dir_all(projects.join(ID)).unwrap();
    std::os::unix::fs::symlink(&secret, projects.join(ID).join("leak.txt")).unwrap();

    let carried = session_carry::carry(
        &f.accounts,
        &request(Agent::Claude, AccountKey::Default, key(&f.work)),
    )
    .unwrap();

    assert_eq!(carried.written, 1);
    assert!(
        !f.work
            .join("projects/-repo")
            .join(ID)
            .join("leak.txt")
            .exists()
    );
}

/// A link inside the target account's sessions folder is not followed: the
/// carry is refused and nothing is written where it points.
#[cfg(unix)]
#[test]
fn a_link_in_the_target_account_refuses_the_carry() {
    let f = fixture("claude-code");
    write(
        &f.home
            .join(".claude/projects/-repo")
            .join(format!("{ID}.jsonl")),
        &claude_line("/repo"),
    );
    let elsewhere = f.home.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::create_dir_all(f.work.join("projects")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, f.work.join("projects/-repo")).unwrap();

    assert_eq!(
        session_carry::carry(
            &f.accounts,
            &request(Agent::Claude, AccountKey::Default, key(&f.work))
        )
        .unwrap_err()
        .reason(),
        session_carry::UNWRITABLE
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
}

/// The companion folder a carry copies is bounded, by how many entries it
/// holds and by how deep it goes: past either the carry is refused whole, with
/// nothing written in the target account.
#[test]
fn a_companion_folder_past_its_bounds_refuses_the_carry_and_writes_nothing() {
    for (entries, below) in [(4097, ""), (1, "a/b/c/d/")] {
        let fixture = fixture("claude-code");
        let place = fixture.home.join(".claude/projects/-work");
        write(&place.join(format!("{ID}.jsonl")), &claude_line("/work"));
        for number in 0..entries {
            write(&place.join(format!("{ID}/{below}{number}")), "");
        }
        assert_eq!(
            session_carry::carry(
                &fixture.accounts,
                &request(Agent::Claude, AccountKey::Default, key(&fixture.work)),
            )
            .unwrap_err()
            .reason(),
            session_carry::TOO_LARGE,
            "{entries} {below}"
        );
        assert!(!fixture.work.join("projects").exists(), "{entries} {below}");
    }
}
