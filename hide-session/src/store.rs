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

use crate::account::Root;
use crate::{Agent, RootRefusal};

/// One agent's answers; each agent's `STORE`.
pub(crate) struct Store {
    /// Where its sessions lie below the home, for a retired agent whose
    /// definition names no account; the accounts of every other name their
    /// own place (`crate::account`).
    pub(crate) below_home: Option<&'static str>,
    /// May this path, spelled below the account's place, be read: resolved
    /// when it names a session of the account with no link on the way.
    pub(crate) checked_path: fn(&Root, &Path) -> Result<PathBuf, RootRefusal>,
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
