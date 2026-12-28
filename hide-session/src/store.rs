//! What the readers ask of an agent's store of sessions, answered by each
//! agent in its own file and chosen in one place ([`of`]).
//!
//! An agent keeps its sessions as files in folders (Claude Code, Codex, Pi,
//! omp, Grok), beside an index that says whose they are (agy), as a database
//! each (Cursor) or as rows of one database (Hermes). A reader asks the store
//! and never which agent it has: an agent left out of [`of`], or one that
//! leaves a question of [`Store`] open, does not compile, and one that has no
//! answer says so in its own row. How one record reads is the format's
//! (`crate::Format`, `crate::thread`), not the store's.

use std::path::{Path, PathBuf};

use hide_agent_adapter::AccountKey;

use crate::account::{Accounts, Root};
use crate::catalog::Catalog;
use crate::links::Links;
use crate::session_activity::{SessionActivity, SessionActivityRequest};
use crate::source::facts::Header;
use crate::usage::Counted;
use crate::{
    Agent, ConfirmedLabelSession, DiscoveryBudget, ReadRefusal, RootRefusal, SessionError,
    SessionIdentity,
};

/// One agent's answers; each agent's `STORE`.
pub(crate) struct Store {
    /// Where its sessions lie below the home, for a retired agent whose
    /// definition names no account; the accounts of every other name their
    /// own place (`crate::account`).
    pub(crate) below_home: Option<&'static str>,
    /// May this path, spelled below the account's place, be read: resolved
    /// when it names a session of the account with no link on the way.
    pub(crate) checked_path: fn(&Root, &Path) -> Result<PathBuf, RootRefusal>,
    /// Find the session an engine reported, or with none reported the newest
    /// one the operator started in the folder.
    pub(crate) locate: fn(
        &Accounts,
        Option<&SessionIdentity>,
        Option<&str>,
        &mut DiscoveryBudget,
    ) -> crate::Result<PathBuf>,
    /// Whose session is it: its owner, proven from the agent's own records,
    /// refused for another id than the one reported and, where the records
    /// name the folder it ran in, for another folder.
    pub(crate) proof: fn(
        Option<&Accounts>,
        &Path,
        Option<&str>,
        Option<&str>,
    ) -> anyhow::Result<ConfirmedLabelSession>,
    /// The id and folder it names beside its records, `None` for an agent
    /// whose records name them (Claude Code, Codex).
    pub(crate) header: Option<fn(&Accounts, &Path) -> anyhow::Result<Header>>,
    /// Prove that the agent's own resume of this id opens this session in
    /// this folder, before an effect; `None` for an agent Hide resumes by the
    /// id alone (Claude Code, Codex).
    pub(crate) route: Option<fn(&Accounts, &Path, &str, &Path) -> anyhow::Result<()>>,
    /// When the session last changed, how far it reaches and its write mark,
    /// of the session an earlier proof names, with the incarnation they are of.
    pub(crate) activity: fn(
        &Accounts,
        &SessionActivityRequest,
        &Path,
        ConfirmedLabelSession,
    ) -> Result<(SessionActivity, String), ReadRefusal>,
    /// Which account holds the session a resume names by its proof reference.
    pub(crate) account: fn(&Accounts, &str) -> Result<AccountKey, ReadRefusal>,
    /// How its records are kept, which says how a reader goes on reading them.
    pub(crate) records: Records,
    /// The sessions a catalog read lists and the folders they worked in.
    pub(crate) catalog: Catalog,
    /// The sessions a listing for links names.
    pub(crate) links: Links,
    /// The files that hold what its model calls spent, `None` for an agent
    /// Hide counts nothing of.
    pub(crate) usage: Option<Counted>,
}

/// Which files below a store's place are its sessions', for a listing that
/// walks them.
#[derive(Clone, Copy)]
pub(crate) enum SessionFiles {
    /// The files this takes, in whatever folder.
    Named(fn(&Path) -> bool),
    /// Each entry of the place is a session's own folder, which names its one
    /// file; nothing else in it is looked at.
    InEach(fn(&Path) -> Option<PathBuf>),
}

/// How a store keeps the records of one session.
#[derive(Clone, Copy)]
pub(crate) enum Records {
    /// JSON lines appended to a file of the session's own; a position is an
    /// offset in it, and its stamp moves with it.
    Lines,
    /// Rows of one database; a position is a row's id, and the proof of a
    /// session is read from the session's own row, so it says what a stamp
    /// says of a file. `ConversationCursor::read_rows` reads Hermes's.
    Rows,
    /// A graph with no order to read on in, read whole by its scope
    /// (`ConversationCursor::read_confirmed`, Cursor's).
    Graph,
}

/// The store `agent` keeps its sessions in.
pub(crate) fn of(agent: Agent) -> &'static Store {
    match agent {
        Agent::Claude => &crate::claude::STORE,
        Agent::Codex => &crate::codex::STORE,
        Agent::Grok => &crate::grok::STORE,
        Agent::Pi => &crate::pi::PI,
        Agent::Omp => &crate::pi::OMP,
        Agent::Cursor => &crate::cursor::STORE,
        Agent::Antigravity => &crate::antigravity::STORE,
        Agent::Hermes => &crate::hermes::STORE,
    }
}

/// The session file an engine reported for a pane by its path, for a store
/// whose reader proves it later.
pub(crate) fn reported_file(path: &Path) -> crate::Result<PathBuf> {
    path.is_file()
        .then(|| path.to_path_buf())
        .ok_or(SessionError::SessionFileMissing)
}
