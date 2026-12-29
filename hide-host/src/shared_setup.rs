//! What a profile's account shares with its agent's default one
//! (`[account.shared]` in the agent's definition): the operator's own rules,
//! skills, commands and subagents, each a link in the account to the one in
//! the default account's folder, so a change of either is the other's too.
//!
//! A link is made only at a name the account has nothing at, and only a link
//! into the default account's own folder is ever taken out: when the profile
//! no longer shares, and when what it led to is gone. Settings files are never
//! shared, since they hold Hide's hooks and each account's own choices, and
//! what Hide keeps in every account itself (its own skills, and the store's,
//! which takes such a link's place) is no link's.

use std::collections::BTreeSet;
use std::io::{Error, ErrorKind};
use std::path::Path;

use hide_agent_adapter::{Account, AccountPath, AgentAdapter, NodeEnv, Profile};
use hide_platform::fs::identity::canonical;
use hide_platform::fs::link;

/// An account of its own, with the agent it is one of.
pub(crate) type AgentAccount = (&'static AgentAdapter, Account);

/// Makes `account` share with the default one of its agent under `home`, or,
/// for one that did, no more. What cannot be linked is logged and left out: a
/// start never waits for it or fails with it.
pub(crate) fn settle(home: &Path, (adapter, account): &AgentAccount, shares: bool) {
    let Some(rule) = adapter.account_rule().and_then(|rule| rule.shared.as_ref()) else {
        return;
    };
    let builtin = Profile::builtin_default(adapter.id);
    let default = adapter.resolve(&builtin, &NodeEnv::new(Some(home.to_path_buf())));
    let Ok(default) = default else { return };
    let (Some(ours), Some(theirs)) = (
        default.path(AccountPath::State),
        account.path(AccountPath::State),
    ) else {
        return;
    };
    // The default account's folder by another name, or one inside the other,
    // would be linked to itself.
    let (Ok(real), Ok(own)) = (canonical(&ours), canonical(&theirs)) else {
        return;
    };
    if own.starts_with(&real) || real.starts_with(&own) {
        return;
    }
    let one = |of: &Path, at: &Path| {
        if let Err(error) = share(of, at, shares) {
            log(adapter.id, &error);
        }
    };
    for name in &rule.whole {
        one(&ours.join(name), &theirs.join(name));
    }
    for folder in &rule.each {
        let (from, into) = (ours.join(folder), theirs.join(folder));
        // A folder the operator linked is theirs to fill.
        if std::fs::symlink_metadata(&into).is_ok_and(|meta| meta.file_type().is_symlink()) {
            continue;
        }
        let mut names = entries(&into);
        if shares {
            let more = entries(&from);
            if !more.is_empty()
                && let Err(error) = hide_platform::fs::private::create_dir_all(&into)
            {
                log(adapter.id, &error);
                continue;
            }
            names.extend(more);
        }
        for name in names.iter().filter(|name| !is_hides(name)) {
            one(&from.join(name), &into.join(name));
        }
    }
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

/// Whether the kit puts `name` in every account's skills itself.
fn is_hides(name: &str) -> bool {
    hide_kit::agents::SKILLS
        .iter()
        .any(|skill| skill.name == name)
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

/// Whether the link `at` leads to `of`, which may be gone.
fn leads_to(at: &Path, of: &Path) -> bool {
    std::fs::read_link(at).is_ok_and(|target| target == of) || link::is_link_to(at, of)
}

fn log(agent: &str, error: &Error) {
    hide_platform::diagnostic!(serde_json::json!({
        "component": "profiles", "kind": "account_share.failed", "agent": agent,
        "reason": if link::needs_privilege(error) {
            "needs_privilege".to_owned()
        } else {
            format!("{:?}", error.kind())
        },
    }));
}
