//! What the readers ask of an agent's store of sessions, answered by each
//! agent in its own file and chosen in one place ([`of`]).
//!
//! An agent keeps its sessions as files in folders (Claude Code, Codex, Pi,
//! omp, Grok), beside an index that says whose they are (agy), as a database
//! each (Cursor) or as rows of one database (Hermes, OpenCode). A reader asks the store
//! and never which agent it has: an agent left out of [`of`], or one that
//! leaves a question of [`Store`] open, does not compile, and one that has no
//! answer says so in its own row. How one record reads is the format's
//! (`crate::Format`, `crate::thread`), not the store's.

use std::path::{Path, PathBuf};

use hide_agent_adapter::AccountKey;

use crate::account::{Accounts, Root};
use crate::catalog::Catalog;
use crate::label_transcript::LabelTranscriptRequest;
use crate::links::Links;
use crate::session_activity::{SessionActivity, SessionActivityRequest};
use crate::source::SessionFile;
use crate::source::facts::Header;
use crate::turns::UserTurnContent;
use crate::usage::Counted;
use crate::{
    Agent, ConfirmedLabelSession, DiscoveryBudget, ParsedSession, ReadRefusal, RootRefusal,
    SessionError, SessionIdentity,
};

/// One agent's answers; each agent's `STORE`.
#[allow(clippy::type_complexity)] // a question reads best with its whole signature
pub(crate) struct Store {
    /// Where its sessions lie below the home, for a retired agent whose
    /// definition names no account; the accounts of every other name their
    /// own place (`crate::account`).
    pub(crate) below_home: Option<&'static str>,
    /// May this path, spelled below the account's place, be read: resolved
    /// when it names a session of the account with no link on the way.
    pub(crate) checked_path: fn(root: &Root, path: &Path) -> Result<PathBuf, RootRefusal>,
    /// Find the session an engine reported, or with none reported the newest
    /// one the operator started in the folder.
    pub(crate) locate: fn(
        accounts: &Accounts,
        reported: Option<&SessionIdentity>,
        cwd: Option<&str>,
        budget: &mut DiscoveryBudget,
    ) -> crate::Result<PathBuf>,
    /// Whose session is it: its owner, proven from the agent's own records,
    /// refused for another id than the one reported and, where the records
    /// name the folder it ran in, for another folder.
    pub(crate) proof: fn(
        accounts: Option<&Accounts>,
        path: &Path,
        reported_id: Option<&str>,
        cwd: Option<&str>,
    ) -> anyhow::Result<ConfirmedLabelSession>,
    /// The id and folder it names beside its records, `None` for an agent
    /// whose records name them (Claude Code, Codex).
    pub(crate) header: Option<fn(accounts: &Accounts, path: &Path) -> anyhow::Result<Header>>,
    /// Prove that the agent's own resume of this id opens this session in
    /// this folder, before an effect; `None` for an agent Hide resumes by the
    /// id alone (Claude Code, Codex).
    pub(crate) route:
        Option<fn(accounts: &Accounts, path: &Path, id: &str, cwd: &Path) -> anyhow::Result<()>>,
    /// When the session last changed, how far it reaches and its write mark,
    /// of the session an earlier proof names, with the incarnation they are of.
    pub(crate) activity: fn(
        accounts: &Accounts,
        request: &SessionActivityRequest,
        path: &Path,
        before: ConfirmedLabelSession,
    ) -> Result<(SessionActivity, String), ReadRefusal>,
    /// Which account holds the session a resume names by its proof reference.
    pub(crate) account:
        fn(accounts: &Accounts, agent: Agent, reference: &str) -> Result<AccountKey, ReadRefusal>,
    /// How its records are kept, which says how a reader goes on reading them.
    pub(crate) records: Records,
    /// The sessions a catalog read lists and the folders they worked in.
    pub(crate) catalog: Catalog,
    /// The sessions a listing for links names.
    pub(crate) links: Links,
    /// Where what its model calls spent is read, `None` for an agent Hide
    /// counts nothing of.
    pub(crate) usage: Option<Counted>,
    /// The session's title as its label takes it, from what a read of its
    /// records gave or from where else the agent keeps it.
    pub(crate) title: fn(
        accounts: &Accounts,
        request: &LabelTranscriptRequest,
        path: &Path,
        parsed: &ParsedSession,
    ) -> Option<String>,
    /// Why a read refuses records of a form Hide does not read: the same read
    /// gives it until the agent or Hide is another release, so nothing asks
    /// again (`ReadRefusal::is_unread_form`). Each word is one agent's own.
    pub(crate) unread_forms: &'static [&'static str],
    /// What says how the session stands now outside the records appended to
    /// its file, read on every poll within its budget and counted in the bytes
    /// it read; `None` for an agent whose records say it all. Asked of
    /// [`Records::Lines`] alone.
    pub(crate) standing: Option<
        fn(
            path: &Path,
            file: &SessionFile,
            budget: u64,
            read_bytes: &mut u64,
        ) -> crate::Result<Standing>,
    >,
    /// The agent puts a new file in the old one's place with every record it
    /// adds, so the file is known by its first line, the session's own header,
    /// and not by the filesystem's name for it (`source::FileIdentity`).
    pub(crate) replaces_file: bool,
    /// The folder a session's subagents keep files of their own in, read as
    /// [`Records::Lines`].
    pub(crate) subagents: Option<fn(session: &Path) -> Option<PathBuf>>,
}

/// How a session stands now, replaced whole by its agent.
pub(crate) struct Standing {
    /// The title the agent gave and the one the operator gave, the one that is
    /// not set empty.
    pub(crate) title: (String, String),
    /// The plan awaiting the operator's approval.
    pub(crate) plan_hold: Option<UserTurnContent>,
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
    /// `Codex`'s rollouts, in whatever folder and in either form, each taken
    /// once under its plain path (`source::rollout`).
    Rollouts,
}

impl SessionFiles {
    /// The session a walked file stands for, for a store that takes its files
    /// by what each is; `None` for one its folders name ([`Self::InEach`]).
    pub(crate) fn listed(self, path: PathBuf) -> Option<PathBuf> {
        match self {
            Self::Named(is_session) => is_session(&path).then_some(path),
            Self::Rollouts => crate::source::rollout::listed(path),
            Self::InEach(_) => None,
        }
    }
}

/// How a store keeps the records of one session.
#[derive(Clone, Copy)]
pub(crate) enum Records {
    /// JSON lines appended to a file of the session's own; a position is an
    /// offset in it, and its stamp moves with it.
    Lines,
    /// Rows of one database, read by this; a position is a row's place, and
    /// the proof of a session is read from the session's own row, so it says
    /// what a stamp says of a file.
    Rows(crate::rows::Read),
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
        Agent::Gjc => &crate::gjc::STORE,
        Agent::OpenCode => &crate::opencode::STORE,
    }
}

/// The session file an engine reported for a pane by its path, for a store
/// whose reader proves it later.
pub(crate) fn reported_file(path: &Path) -> crate::Result<PathBuf> {
    crate::source::metadata(path)
        .is_ok_and(|metadata| metadata.is_file())
        .then(|| path.to_path_buf())
        .ok_or(SessionError::SessionFileMissing)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a definition file says of an agent's records and its store's own
    /// answers are one fact each, asked on the two sides of the node: a file
    /// that said otherwise would have a session listed here and refused there.
    #[test]
    fn a_definition_file_and_its_store_say_the_same_of_the_records() {
        for agent in Agent::ALL {
            let store = of(agent);
            assert_eq!(
                matches!(store.records, Records::Lines),
                agent.is_jsonl(),
                "{agent:?}: [session] jsonl"
            );
            assert_eq!(
                !matches!(store.records, Records::Graph),
                agent.reads_on(),
                "{agent:?}: SessionFormat::reads_on"
            );
            let proven = agent.requires_native_file_proof();
            assert_eq!(store.header.is_some(), proven, "{agent:?}: native_proof");
            assert_eq!(store.route.is_some(), proven, "{agent:?}: native_proof");
        }
    }
}
