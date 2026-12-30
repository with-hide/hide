//! What a profile's account shares with its agent's default one
//! (`[account.shared]` in the agent's definition): the operator's own rules,
//! skills, commands and subagents, each a link in the account to the one in
//! the default account's folder, so a change of either is the other's too.
//!
//! A link is made only at a name the account has nothing at, and only a link
//! into the default account's own folder is ever taken out: when the profile
//! no longer shares or goes, and when what it led to is gone. Settings files are never
//! shared, since they hold Hide's hooks and each account's own choices, and
//! what Hide keeps in every account itself (its own skills, and the store's,
//! which takes such a link's place) is no link's.

use std::collections::BTreeSet;
use std::io::{Error, ErrorKind};
use std::path::Path;

use hide_agent_adapter::{AccountPath, NodeEnv, Profile};
use hide_platform::fs::identity::canonical;
use hide_platform::fs::link;

/// Makes the account `profile` runs in share with the default one of its
/// agent under `home`, or no more. Answers whether all of it was done: what
/// cannot be is logged, and a start goes on without it.
pub(crate) fn settle(home: &Path, profile: &Profile, shares: bool) -> bool {
    let resolve = |profile: &Profile| {
        let adapter = hide_agent_adapter::adapter(&profile.kind)?;
        let env = NodeEnv::new(Some(home.to_path_buf()));
        let account = adapter.resolve(profile, &env).ok()?;
        let state = account.path(AccountPath::State)?.to_path_buf();
        Some((adapter.account_rule()?.shared.as_ref()?, state))
    };
    let (Some((rule, ours)), Some((_, theirs))) = (
        resolve(&Profile::builtin_default(&profile.kind)),
        resolve(profile),
    ) else {
        return true;
    };
    // No folder of its own, none to share, or the default account's by another
    // name, or one inside the other: nothing to link.
    let Ok(own) = canonical(&theirs) else {
        return true;
    };
    match canonical(&ours) {
        Ok(real) if own.starts_with(&real) || real.starts_with(&own) => return true,
        Err(_) if shares => return true,
        _ => {}
    }
    // Its reason names the folder, which is the operator's.
    if hide_kit::account_writable(home, profile).is_err() {
        log(&profile.kind, "account_not_writable");
        return false;
    }
    let one = |of: &Path, at: &Path| match share(of, at, shares) {
        Ok(()) => true,
        Err(error) => {
            log(&profile.kind, &reason_of(&error));
            false
        }
    };
    let mut whole = true;
    for name in &rule.whole {
        whole &= one(&ours.join(name), &theirs.join(name));
    }
    for folder in &rule.each {
        let (from, into) = (ours.join(folder), theirs.join(folder));
        // A folder the operator linked is theirs to fill, on either side.
        let linked = std::fs::symlink_metadata(&into).is_ok_and(|m| m.file_type().is_symlink());
        if linked || matches!((canonical(&from), canonical(&into)), (Ok(a), Ok(b)) if a == b) {
            continue;
        }
        let mut names = entries(&into);
        if shares {
            names.extend(entries(&from));
        }
        names.retain(|name| !is_hides(name));
        if shares && !names.is_empty() && hide_platform::fs::private::create_dir_all(&into).is_err()
        {
            log(&profile.kind, "folder_not_made");
            whole = false;
            continue;
        }
        for name in &names {
            whole &= one(&from.join(name), &into.join(name));
        }
    }
    whole
}

/// The names in `folder` but for hidden ones, which are the agent's.
fn entries(folder: &Path) -> BTreeSet<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return BTreeSet::new();
    };
    entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

/// Whether `name` is a skill the kit writes in every account itself, or once
/// did: it judges all of them as one piece, which a link among them stops.
fn is_hides(name: &str) -> bool {
    use hide_kit::agents::{RETIRED_SKILLS, SKILLS};
    SKILLS.iter().any(|skill| skill.name == name)
        || RETIRED_SKILLS.iter().any(|skill| skill.name == name)
}

/// Makes `at` a link to `of` while the account `shares`, or takes the one
/// there out.
fn share(of: &Path, at: &Path, shares: bool) -> std::io::Result<()> {
    let there = match std::fs::symlink_metadata(at) {
        Ok(there) => Some(there),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let wanted = shares && of.exists();
    match there {
        None if wanted => link::create_link(of, at),
        Some(there) if !wanted && there.file_type().is_symlink() && leads_to(at, of) => {
            link::remove_link(at)
        }
        _ => Ok(()),
    }
}

/// Whether the link `at` leads to `of`, which may be gone: its folder is not.
fn leads_to(at: &Path, of: &Path) -> bool {
    let Ok(target) = std::fs::read_link(at) else {
        return false;
    };
    let folder = |path: &Path| canonical(path.parent()?).ok();
    target.file_name() == of.file_name()
        && match (folder(&target), folder(of)) {
            (Some(at), Some(of)) => at == of,
            // The default account's folder is gone too.
            _ => target.parent() == of.parent(),
        }
}

fn reason_of(error: &Error) -> String {
    if link::needs_privilege(error) {
        "needs_privilege".to_owned()
    } else {
        format!("{:?}", error.kind())
    }
}

fn log(agent: &str, reason: &str) {
    hide_platform::diagnostic!(serde_json::json!({
        "component": "profiles", "kind": "account_share.failed", "agent": agent,
        "reason": reason,
    }));
}
