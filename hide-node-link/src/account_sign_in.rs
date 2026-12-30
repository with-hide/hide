//! A new account of an agent, made by its own sign-in: what a node reports
//! while the operator signs in in their browser, and how it ended
//! ([`crate::protocol::Call::AccountSignIn`]). Nothing here carries a
//! credential: the address is the page the agent opens, and the account is
//! named by the email the agent keeps beside its sign-in.

use std::time::Duration;

use hide_agent_adapter::ProfileId;
use serde::{Deserialize, Serialize};

/// How long the operator has to sign in: time to copy the address into
/// another browser and find a password.
pub const SIGN_IN_WITHIN: Duration = Duration::from_secs(10 * 60);

/// What a node says while the sign-in waits; one is sent at least every
/// second, and one answered with false ends it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "report", rename_all = "snake_case")]
pub enum SignInReport {
    Waiting,
    /// The page the agent signs in on, for a browser it did not open, and the
    /// code that page asks for.
    Address {
        address: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}

/// How a sign-in ended. Only [`SignInAnswer::SignedIn`] leaves anything on
/// the machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum SignInAnswer {
    /// The account waits in `folder`, for a profile that names it or for
    /// [`crate::protocol::Call::AccountSignInDiscard`]. `who` is none when
    /// the agent does not say who signed in.
    SignedIn {
        folder: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        who: Option<String>,
    },
    /// The account is the one `profile` runs in already.
    SameAccount {
        profile: ProfileId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        who: Option<String>,
    },
    Failed {
        failure: SignInFailure,
    },
}

/// Why nobody signed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SignInFailure {
    Cancelled,
    /// Nobody signed in within [`SIGN_IN_WITHIN`].
    Late,
    /// This machine runs another sign-in now.
    Busy,
    /// The agent's program is not found on the machine.
    NotInstalled,
    /// The agent's sign-in ended without one: refused in the browser, or its
    /// program failed.
    Refused,
    /// The account's folder could not be made, or the program not run.
    Io,
}

impl SignInFailure {
    pub fn code(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Late => "late",
            Self::Busy => "busy",
            Self::NotInstalled => "not_installed",
            Self::Refused => "refused",
            Self::Io => "io",
        }
    }
}
