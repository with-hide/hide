//! The conversation agy's `/fork` made, found in agy's own index in the
//! account the forked pane runs in (`hide_session::antigravity`).

use std::path::PathBuf;

use hide_agent_adapter::{AccountKey, AccountPath};
use hide_session::antigravity::ForkMark;
use hide_session::{Accounts, Agent, ReadRefusal};

use crate::error::{ErrorCode, HostError, HostResult};
use crate::protocol::AntigravityForkMark;
use crate::serve::Env;

/// What agy's index holds in `cwd` before Hide types `/fork` into a pane that
/// resumed `source`.
pub(crate) fn fork_mark(
    env: &Env,
    account: &AccountKey,
    source: &str,
    cwd: &str,
) -> HostResult<AntigravityForkMark> {
    let accounts = accounts(env, account)?;
    let cwd = checkout(cwd)?;
    // A pane agy resumes in a folder it does not trust opens on its trust
    // question, which the screen rules read as idle; `/fork` and Enter would
    // answer it.
    let trusted = accounts
        .resolved()
        .find(|(agent, _)| *agent == Agent::Antigravity)
        .and_then(|(_, account)| account.path(AccountPath::FolderTrust))
        .is_some_and(|settings| hide_ai::antigravity_trusts(settings, &cwd));
    if !trusted {
        return Err(HostError::new(ErrorCode::Io, "antigravity_fork_untrusted"));
    }
    let mark = hide_session::antigravity::fork_mark(&accounts, source, &cwd).map_err(refusal)?;
    Ok(AntigravityForkMark {
        known: mark.known,
        steps: mark.steps,
    })
}

/// The conversation the fork made since `mark`, `None` while agy has not
/// written it.
pub(crate) fn forked(
    env: &Env,
    account: &AccountKey,
    source: &str,
    cwd: &str,
    mark: AntigravityForkMark,
) -> HostResult<Option<String>> {
    let accounts = accounts(env, account)?;
    let mark = ForkMark {
        known: mark.known,
        steps: mark.steps,
    };
    hide_session::antigravity::forked(&accounts, source, &checkout(cwd)?, &mark).map_err(refusal)
}

/// This machine's accounts with agy read in `account` alone.
fn accounts(env: &Env, account: &AccountKey) -> HostResult<Accounts> {
    let home = env.home("antigravity_fork_home_unavailable")?;
    crate::profiles::session_accounts(env.state.as_deref(), &home)
        .reading(Agent::Antigravity, account)
        .map_err(refusal)
}

/// The checkout a fork is looked for in, as agy's index names it.
fn checkout(cwd: &str) -> HostResult<PathBuf> {
    crate::root::native_absolute(cwd)
        .and_then(|cwd| hide_platform::fs::identity::canonical(&cwd).ok())
        .ok_or_else(|| HostError::new(ErrorCode::InvalidPath, "session_route_cwd_unconfirmed"))
}

/// An index read refused: busy while it met agy writing its index, which the
/// fork reads again, and otherwise the fork's reason.
fn refusal(refusal: ReadRefusal) -> HostError {
    let code = match refusal {
        ReadRefusal::InMotion(_) => ErrorCode::Busy,
        ReadRefusal::Refused(_) => ErrorCode::Io,
    };
    HostError::new(code, refusal.reason())
}
