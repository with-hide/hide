//! Why a read of an agent's native records produced nothing, typed by what
//! it says about what an earlier read proved.

use std::fmt::{self, Display, Formatter};

use crate::{Agent, SessionError};

/// Why a read produced nothing; its reason is a stable code, never a path or
/// record text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadRefusal {
    /// The read met the agent writing its database: the database was held
    /// when the read took its snapshot, or its files changed during the read.
    /// A read a moment later can answer, and nothing an earlier read proved
    /// is disproven by this one.
    InMotion(&'static str),
    /// The read refused.
    Refused(String),
}

impl ReadRefusal {
    pub fn reason(&self) -> &str {
        match self {
            Self::InMotion(reason) => reason,
            Self::Refused(reason) => reason,
        }
    }

    /// Whether the records are of a form Hide does not read, as their agent's
    /// store names it.
    pub fn is_unread_form(&self) -> bool {
        Agent::ALL.into_iter().any(|agent| {
            crate::store::of(agent)
                .unread_forms
                .contains(&self.reason())
        })
    }

    /// The refusal `error` carries, or a refusal with its message as reason.
    pub(crate) fn of(error: &anyhow::Error) -> Self {
        error
            .downcast_ref::<Self>()
            .cloned()
            .unwrap_or_else(|| Self::Refused(error.to_string()))
    }
}

impl Display for ReadRefusal {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.reason())
    }
}

impl std::error::Error for ReadRefusal {}

impl From<String> for ReadRefusal {
    fn from(reason: String) -> Self {
        Self::Refused(reason)
    }
}

impl From<&str> for ReadRefusal {
    fn from(reason: &str) -> Self {
        Self::Refused(reason.to_owned())
    }
}

/// Why a session could not be located or read, by its cause, so a session the
/// reader cannot confirm says in the log which step refused it: no folder
/// to look in, a kind the locator does not read, a proof the session's
/// records refused, or a file operation that failed (named, without the
/// path or the system's words).
impl From<SessionError> for ReadRefusal {
    fn from(error: SessionError) -> Self {
        match error {
            SessionError::SessionFileMissing => "session_file_missing".into(),
            SessionError::Capacity { resource, limit } => {
                format!("session_capacity:{resource}:{limit}").into()
            }
            SessionError::InMotion(reason) => Self::InMotion(reason),
            SessionError::CwdUnavailable => "session_cwd_unavailable".into(),
            SessionError::UnsupportedSessionKind => "session_kind_unsupported".into(),
            SessionError::Checkpoint(reason) => reason.into(),
            SessionError::Io { operation, .. } => format!("session_{operation}_failed").into(),
        }
    }
}

impl From<ReadRefusal> for String {
    fn from(refusal: ReadRefusal) -> Self {
        refusal.reason().to_owned()
    }
}
