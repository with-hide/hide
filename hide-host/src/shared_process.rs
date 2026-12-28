//! Whose pane a caller from an agent's shared background process speaks for
//! (ADR 0009).
//!
//! A pane is spoken for by what runs in it: the kernel shows the caller
//! descending from the pane's shell. An agent that runs every conversation of
//! an account in one background process (`[shared]` in its definition) has
//! its hooks and its commands descend from that process and from no pane, so
//! for it alone the pane is found in two steps, each proved by the kernel:
//!
//! - a program in a pane says which conversation the pane shows. It is taken
//!   only from one the kernel shows in that pane, under the program in front
//!   of its terminal, and only while that program is the agent's: the
//!   arguments the system started it with name one of the definition's
//!   programs, a copy's of it (`based_on`), or the module they run. Hide keeps the word in a record of its
//!   own with that program's pid and start ([`hide_kit::panes::Shown`]);
//! - a caller under the shared process names a conversation, and speaks for
//!   the pane whose record names it, for as long as the program that was in
//!   front when it was said still is.
//!
//! So no other agent's pane is ever spoken for, and a word a program that
//! ended left, a pane that closed and a caller anywhere else that names a
//! conversation count for nothing. The shared process is the one the
//! account's own file names, when it is this user's, one of the agent's by
//! its arguments, and had started when the file was written, since the file
//! outlives its process and the system gives a pid to another program.
//!
//! The conversation is all such a caller is asked for: a pane it names is not
//! read, and a caller that names no conversation is judged as every other
//! agent's, by the pane it runs in. Two panes that show one conversation are
//! told apart by the later word, the pane that came to it last, since a
//! client in either takes the next prompt and nothing says which. Anything
//! that cannot be read or does not agree places the caller nowhere.
//!
//! What it costs: a caller that names no conversation, nothing here, and
//! [`serves`] for one outside every pane that a daemon asks about (one small
//! file of each account of such an agent and the caller's ancestry). One that
//! names one reads one small file of each account of such an agent, and, once found
//! under a process, the node's pane records (at most
//! `hide_kit::panes::MAX_RECORD_FILES`), with a file and a few asks of the
//! system for each pane that shows the conversation.

use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hide_agent_adapter::definition::{Definition, Shared, builtin, run_as};
use hide_agent_adapter::{ADAPTERS, AccountPath};
use hide_agent_hooks::hook_request::PANE_OPENING;
use hide_kit::panes::{RunningPane, Shown};
use hide_platform::{process, program};
use serde::Deserialize;

/// The most of an agent's record that is read; each is one short line.
const RECORD_BYTES: u64 = 64 * 1024;
/// How far a program's start as the kernel tells it can lie after its real
/// one: Linux counts in hundredths of a second.
const START_SLACK: Duration = Duration::from_millis(50);

/// How long after its start a pane's client that has said nothing may still
/// say what the pane shows. The client says it once it has loaded Hide's
/// script, tenths of a second after its first prompt went out, and 34 s after
/// it on a machine short of cores (measured on Hermes 1.1.1, 2026-12-26). One
/// that never says holds back nobody after this.
const OPENING: Duration = Duration::from_secs(60);

/// The most bytes of a conversation's name that are kept.
const SESSION_BYTES: usize = 512;

/// What a caller is to the shared processes of a machine's accounts.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Caller {
    /// Under none of them: what it runs in decides, as for every caller.
    Outside,
    /// Under one, for the conversation this pane shows, by the name the core
    /// gives the pane.
    Pane(String),
    /// Under one, and no pane shows its conversation.
    Nowhere,
    /// As [`Self::Nowhere`], while a pane's client that just started has not
    /// said yet what the pane shows: it may be this conversation.
    Opening,
}

/// The node a caller asks: its home, the state folder its accounts' profiles
/// are kept in, the panes it runs and where it keeps what a pane shows. A
/// device's node keeps its panes apart from the account's own Hide, so the
/// folder does not say which they are.
pub struct Node<'a, P, N> {
    pub home: &'a Path,
    pub state: Option<&'a Path>,
    /// Asked only for a caller under a shared process.
    pub panes: P,
    /// Asked only for a program of such an agent in a pane.
    pub note: N,
}

/// The pane `peer` speaks for, the one decision of the daemon and of a
/// device's node. `named` is the pane the caller names and runs in by the
/// kernel's word, or why not, and `shell` that pane's shell. It is the answer
/// for a caller that names no `conversation` and for one under no shared
/// process, whose word that the pane shows the conversation is then kept; a
/// caller in the pane it names is also that pane's unless the shared process
/// runs in the pane too, so a Hide started from such an agent serves its own
/// panes. Any other caller is `inspect`'s answer for the pane that shows the
/// conversation, or refused, with [`PANE_OPENING`] while a pane that just
/// opened may still say that it shows it.
pub fn place<T>(
    node: Node<
        '_,
        impl FnOnce() -> Vec<RunningPane>,
        impl FnOnce(&T, &Shown) -> std::io::Result<()>,
    >,
    peer: i32,
    conversation: Option<&str>,
    named: Result<T, &'static str>,
    shell: impl FnOnce(&T) -> Option<i32>,
    inspect: impl FnOnce(String) -> Result<T, &'static str>,
) -> Result<T, &'static str> {
    let Some(conversation) = conversation.filter(|named| !named.is_empty()) else {
        return named;
    };
    let (accounts, agents) = crate::profiles::machine(node.state, node.home);
    let shell = named.as_ref().ok().and_then(shell);
    match judge(&accounts, &agents, peer, shell, conversation, node.panes) {
        Caller::Outside => {
            if let (Ok(pane), Some(shell)) = (&named, shell)
                && let Some(shown) = said_to_show(&agents, peer, shell, conversation)
                && let Err(error) = (node.note)(pane, &shown)
            {
                hide_platform::diagnostic!(serde_json::json!({
                    "component": "shared_process",
                    "kind": "conversation.not_kept",
                    "error_kind": format!("{:?}", error.kind()),
                }));
                // The program says it again until it is kept.
                return Err("pane_unavailable");
            }
            named
        }
        Caller::Nowhere => Err("caller_not_in_pane"),
        Caller::Opening => Err(PANE_OPENING),
        Caller::Pane(pane) => inspect(pane),
    }
}

/// The word of `peer`, which runs under `shell`, that the pane shows
/// `conversation`: only from the program in front of the pane or from one
/// under it, and only of an agent whose conversations run elsewhere.
fn said_to_show(agents: &[Definition], peer: i32, shell: i32, conversation: &str) -> Option<Shown> {
    let (peer, shell) = (u32::try_from(peer).ok()?, u32::try_from(shell).ok()?);
    if conversation.len() > SESSION_BYTES {
        return None;
    }
    let front = process::front_of(shell).ok()?;
    let started = process::start_time(front).ok()?;
    let of_such_an_agent = ADAPTERS.iter().any(|row| {
        row.definition.shared.as_ref().is_some_and(|shared| {
            builtin(row.id).is_some_and(|agent| runs(agents, agent, shared, front) == Some(true))
        })
    });
    if !of_such_an_agent || !process::descends_from(peer, front) {
        return None;
    }
    let at = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    // The reads were of one process, not of one that took its pid between.
    (process::start_time(front).ok()? == started).then_some(Shown {
        session: conversation.to_owned(),
        at_unix_ms: u64::try_from(at.as_millis()).ok()?,
        pid: front,
        started,
    })
}

/// Whether an agent runs `peer` from its shared process, whatever `peer`
/// says of itself: a program of an agent's, though it runs in no pane.
pub fn serves(state: Option<&Path>, home: &Path, peer: i32) -> bool {
    let (accounts, agents) = crate::profiles::machine(state, home);
    u32::try_from(peer).is_ok_and(|peer| served(&accounts, &agents, peer).is_some())
}

/// The shared process `peer` descends from, with the account it serves.
fn served<'a>(
    accounts: &hide_session::Accounts,
    agents: &'a [Definition],
    peer: u32,
) -> Option<Served<'a>> {
    accounts.resolved().find_map(|(agent, account)| {
        let row = agent.adapter();
        let shared = row.definition.shared.as_ref()?;
        let agent = builtin(row.id)?;
        let file = account.path(AccountPath::Process)?;
        let process = serving(agents, agent, shared, file)?;
        process::descends_from(peer, process).then_some(Served {
            agents,
            agent,
            shared,
            process,
        })
    })
}

/// An account's shared process and the agent it runs.
struct Served<'a> {
    /// Every agent this machine knows a program as.
    agents: &'a [Definition],
    agent: &'static Definition,
    shared: &'static Shared,
    process: u32,
}

fn judge(
    accounts: &hide_session::Accounts,
    agents: &[Definition],
    peer: i32,
    shell: Option<i32>,
    conversation: &str,
    panes: impl FnOnce() -> Vec<RunningPane>,
) -> Caller {
    let Ok(peer) = u32::try_from(peer) else {
        return Caller::Outside;
    };
    let Some(served) = served(accounts, agents, peer) else {
        return Caller::Outside;
    };
    let shell = shell.and_then(|shell| u32::try_from(shell).ok());
    if shell.is_some_and(|shell| !process::descends_from(served.process, shell)) {
        return Caller::Outside;
    }
    let mut unshown = Unshown::new();
    let panes = panes();
    let shown = panes
        .iter()
        .filter_map(|pane| match shown_at(&served, pane, conversation) {
            Ok(shown) => Some((shown, pane.pane.clone())),
            Err(why) => {
                *unshown.entry(why).or_default() += 1;
                None
            }
        })
        .max();
    if shown.is_none()
        && panes
            .iter()
            .any(|pane| opening(&served, pane) == Some(true))
    {
        return Caller::Opening;
    }
    let why = shown.is_none().then_some(&unshown);
    if TOLD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_news(conversation, why)
    {
        hide_platform::diagnostic!(serde_json::json!({
            "component": "shared_process",
            "kind": "conversation.shown_in_no_pane",
            "agent": served.agent.id,
            "panes": unshown,
        }));
    }
    match shown {
        Some((_, pane)) => Caller::Pane(pane),
        None => Caller::Nowhere,
    }
}

/// Why each pane was not the one, counted by reason.
type Unshown = BTreeMap<&'static str, u32>;

/// The most conversations whose last answer is kept for the log.
const TOLD_CONVERSATIONS: usize = 64;

/// What the log was last told of each conversation no pane shows, so one that
/// asks at every hook is one line until its answer changes.
static TOLD: Mutex<Told> = Mutex::new(Told(VecDeque::new()));

struct Told(VecDeque<(String, Unshown)>);

impl Told {
    /// Whether the log is to hear of `conversation`, shown nowhere for the
    /// reasons in `why`, or shown, which ends what was told of it.
    fn is_news(&mut self, conversation: &str, why: Option<&Unshown>) -> bool {
        let known = self.0.iter().position(|(told, _)| told == conversation);
        let told = known.and_then(|at| self.0.remove(at));
        let Some(why) = why else {
            return false;
        };
        let news = told.is_none_or(|(_, before)| before != *why);
        self.0.push_back((conversation.to_owned(), why.clone()));
        if self.0.len() > TOLD_CONVERSATIONS {
            self.0.pop_front();
        }
        news
    }
}

/// The live process `file` names as its account's shared one, when it is
/// this user's own, a program of `agent`'s, and had started when the file was
/// written: the file outlives its process, and the system gives a pid to
/// another program.
fn serving(agents: &[Definition], agent: &Definition, shared: &Shared, file: &Path) -> Option<u32> {
    #[derive(Deserialize)]
    struct Holder {
        pid: u32,
    }
    let (Holder { pid }, written) = read(file)?;
    (process::same_account(pid).ok()?
        && started_by(pid, written)?
        && runs(agents, agent, shared, pid)?)
    .then_some(pid)
}

/// Whether the process `pid` had started at `written`.
fn started_by(pid: u32, written: SystemTime) -> Option<bool> {
    let running = process::start_time(pid).ok()?;
    let started = process::started_at(pid).ok()?;
    // Both reads are of one process, not of one that took its pid between.
    let held = process::start_time(pid).ok()? == running;
    Some(held && started <= written.checked_add(START_SLACK)?)
}

/// Whether the process `pid` is a program of `agent`'s by the arguments the
/// system started it with: known by one of its names or of a copy of it
/// (`based_on`), or a runtime known as none of `agents` that runs its module.
fn runs(agents: &[Definition], agent: &Definition, shared: &Shared, pid: u32) -> Option<bool> {
    let system_name = process::name_of(pid).ok()?;
    let argv = process::argv_of(pid).unwrap_or_default();
    let name = program::name(&system_name, &argv);
    let package = program::package(&system_name, &argv);
    Some(match run_as(agents, &name, package.as_deref()) {
        Some(known) => known.runtime_id() == agent.id,
        None => shared
            .module
            .as_ref()
            .is_some_and(|module| program::runs_module(&system_name, &argv, module)),
    })
}

/// Whether the program in front of `pane` is a client of the agent's that
/// started within [`OPENING`] and has said nothing of what the pane shows.
fn opening(served: &Served<'_>, pane: &RunningPane) -> Option<bool> {
    let front = process::front_of(pane.shell).ok()?;
    let started = process::start_time(front).ok()?;
    let said = |shown: &Shown| (shown.pid, shown.started) == (front, started);
    if pane.shown.as_ref().is_some_and(said) {
        return Some(false);
    }
    let since = SystemTime::now().duration_since(process::started_at(front).ok()?);
    Some(
        since.is_ok_and(|since| since < OPENING)
            && runs(served.agents, served.agent, served.shared, front)?,
    )
}

/// When `pane` came to show `conversation`, while it still does; otherwise
/// why not, as the log names it.
fn shown_at(
    served: &Served<'_>,
    pane: &RunningPane,
    conversation: &str,
) -> Result<u64, &'static str> {
    let shown = pane.shown.as_ref().ok_or("nothing_said")?;
    if shown.session != conversation {
        return Err("another_conversation");
    }
    let front = process::front_of(pane.shell).map_err(|_| "unreadable_program")?;
    let started = process::start_time(front).map_err(|_| "unreadable_program")?;
    if (front, started) != (shown.pid, shown.started) {
        return Err("another_program_since");
    }
    if !runs(served.agents, served.agent, served.shared, front).ok_or("unreadable_program")? {
        return Err("another_agent");
    }
    Ok(shown.at_unix_ms)
}

/// The JSON `file` holds and when it was last written. One that is missing,
/// is no file, is longer than a record or does not read says nothing.
fn read<T: serde::de::DeserializeOwned>(file: &Path) -> Option<(T, SystemTime)> {
    if !std::fs::metadata(file).ok()?.is_file() {
        return None;
    }
    let file = std::fs::File::open(file).ok()?;
    let mut bytes = Vec::new();
    (&file).take(RECORD_BYTES).read_to_end(&mut bytes).ok()?;
    let written = file.metadata().ok()?.modified().ok()?;
    Some((serde_json::from_slice(&bytes).ok()?, written))
}

#[cfg(test)]
mod tests;
