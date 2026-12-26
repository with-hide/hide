//! Whose pane a caller from an agent's shared background process speaks for
//! (ADR 0009).
//!
//! A pane is spoken for by what runs in it: the kernel shows the caller
//! descending from the pane's shell. An agent that runs every conversation of
//! an account in one background process (`[shared]` in its definition) has
//! its hooks and its commands descend from that process and from no pane, so
//! for it alone, and only for a caller the kernel shows under that very
//! process, the pane is the one that shows the caller's conversation:
//!
//! - the account's own file names the process, and the caller descends from
//!   it, so a program anywhere else that names a conversation is nobody;
//! - the account's own file for the pane's terminal, which the kernel names,
//!   says the terminal shows the conversation;
//! - the program in front of that terminal runs the same program file as the
//!   process and had started when the record was written, so what an earlier
//!   program left there, in this pane or in one that had the terminal before,
//!   says nothing.
//!
//! The conversation is all the caller is asked for: a pane or a terminal it
//! names is not read, and a caller that names no conversation is judged as
//! every other agent's, by the pane it runs in. Two panes that show one conversation are told apart by
//! the later record, the pane it was opened in last, since a client in either
//! takes the next prompt and nothing says which. Anything that cannot be read
//! or does not agree places the caller nowhere.

use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hide_agent_adapter::AccountPath;
use hide_agent_adapter::definition::{SHARED_TERMINAL, Shared, builtin};
use hide_kit::panes::RunningPane;
use hide_platform::process;
use serde::Deserialize;

/// The most of an agent's record that is read; each is one short line.
const RECORD_BYTES: u64 = 64 * 1024;
/// How far a program's start as the kernel tells it can lie after its real
/// one: Linux counts in hundredths of a second.
const START_SLACK: Duration = Duration::from_millis(50);

/// What a caller is to the shared processes of a machine's accounts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Caller {
    /// Under none of them: what it runs in decides, as for every caller.
    Outside,
    /// Under one, for the conversation this pane shows, by the name the core
    /// gives the pane.
    Pane(String),
    /// Under one, and no pane shows its conversation.
    Nowhere,
}

/// Judges the process `peer`, which speaks for `conversation`, against the
/// accounts of the node whose state folder is `state`. `panes` answers the
/// panes the node runs, asked only for a caller under such a process: a
/// device's node keeps them apart from the account's own Hide, so the folder
/// `state` does not say. `shell` is the shell
/// of the pane the caller is already known to run in, if any: a caller there
/// is that pane's unless the shared process runs in the pane too, so a Hide
/// started from such an agent keeps its own panes' callers.
pub fn caller(
    state: Option<&Path>,
    home: &Path,
    peer: i32,
    shell: Option<i32>,
    conversation: Option<&str>,
    panes: impl FnOnce() -> Vec<RunningPane>,
) -> Caller {
    let Some(conversation) = conversation.filter(|named| !named.is_empty()) else {
        return Caller::Outside;
    };
    let accounts = crate::profiles::session_accounts(state, home);
    judge(&accounts, peer, shell, conversation, panes)
}

/// Whether an agent runs `peer` from its shared process, whatever `peer`
/// says of itself: a program of an agent's, though it runs in no pane.
pub fn serves(state: Option<&Path>, home: &Path, peer: i32) -> bool {
    let accounts = crate::profiles::session_accounts(state, home);
    u32::try_from(peer).is_ok_and(|peer| served(&accounts, peer).is_some())
}

/// The shared process `peer` descends from, with the account it serves.
fn served(accounts: &hide_session::Accounts, peer: u32) -> Option<(&'static Shared, &Path, u32)> {
    accounts.resolved().find_map(|(agent, account)| {
        let shared = builtin(agent.adapter().id)?.shared.as_ref()?;
        let folder = account.path(AccountPath::State)?;
        let process = serving(&folder.join(&shared.process))?;
        process::descends_from(peer, process).then_some((shared, folder, process))
    })
}

fn judge(
    accounts: &hide_session::Accounts,
    peer: i32,
    shell: Option<i32>,
    conversation: &str,
    panes: impl FnOnce() -> Vec<RunningPane>,
) -> Caller {
    let Ok(peer) = u32::try_from(peer) else {
        return Caller::Outside;
    };
    let Some((shared, folder, process)) = served(accounts, peer) else {
        return Caller::Outside;
    };
    let shell = shell.and_then(|shell| u32::try_from(shell).ok());
    if shell.is_some_and(|shell| !process::descends_from(process, shell)) {
        return Caller::Outside;
    }
    let Ok(program) = process::image_path(process) else {
        return Caller::Nowhere;
    };
    panes()
        .into_iter()
        .filter_map(|pane| {
            let shown = shown_at(shared, folder, &pane, &program, conversation)?;
            Some((shown, pane.pane))
        })
        .max()
        .map_or(Caller::Nowhere, |(_, pane)| Caller::Pane(pane))
}

/// The live process `file` names as its account's shared one, when it is
/// this account's own.
fn serving(file: &Path) -> Option<u32> {
    #[derive(Deserialize)]
    struct Holder {
        pid: u32,
    }
    let pid = read::<Holder>(file)?.pid;
    process::same_account(pid).ok()?.then_some(pid)
}

/// When `pane` last came to show `conversation`, while it still does: the
/// time of its terminal's record, which the program now in front of the
/// terminal, one of `program`, could have written.
fn shown_at(
    shared: &Shared,
    folder: &Path,
    pane: &RunningPane,
    program: &Path,
    conversation: &str,
) -> Option<SystemTime> {
    #[derive(Deserialize)]
    struct Shows {
        session_id: String,
        ts: f64,
    }
    let record: Shows = read(&folder.join(record_name(shared, pane)?))?;
    if record.session_id != conversation {
        return None;
    }
    let written = UNIX_EPOCH.checked_add(Duration::try_from_secs_f64(record.ts).ok()?)?;
    let front = process::front_of(pane.shell).ok()?;
    if front == pane.shell {
        return None;
    }
    let running = process::start_time(front).ok()?;
    let started = process::started_at(front).ok()?;
    let same = process::image_path(front).ok()? == program;
    // The reads are of one process: a pid that changed hands in between is
    // another program's.
    let held = process::start_time(front).ok()? == running;
    (same && held && started <= written + START_SLACK).then_some(written)
}

/// The file `pane`'s terminal is recorded in, below the account's folder.
fn record_name(shared: &Shared, pane: &RunningPane) -> Option<String> {
    let (file, terminal) = if cfg!(windows) {
        (&shared.windows_terminal, pane.pane.clone())
    } else {
        let device = process::controlling_terminal(pane.shell).ok()?;
        (&shared.terminal, device.to_str()?.to_owned())
    };
    let terminal: String = terminal
        .trim_start_matches('/')
        .chars()
        .map(|each| {
            if each.is_ascii_alphanumeric() || matches!(each, '.' | '_' | '-') {
                each
            } else {
                '-'
            }
        })
        .collect();
    Some(file.replace(SHARED_TERMINAL, &terminal))
}

/// The JSON `file` holds. One that is missing, is no file, is longer than a
/// record or does not read says nothing.
fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> {
    if !std::fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(RECORD_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[cfg(test)]
mod tests;
