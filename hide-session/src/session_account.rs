//! Which account the node registered holds a session that a resume names
//! without one (PRD agent-profiles B19): a session line of the Sessions tab
//! or a session record carries the session's file or id, and the profile the
//! resume runs with is the one whose account holds it, as the node that keeps
//! the accounts answers ([`crate::Accounts`]), never a guess from the path's
//! spelling by the core.

use std::path::Path;

use hide_agent_adapter::AccountKey;
use serde::{Deserialize, Serialize};

use crate::{Accounts, Agent, ReadRefusal, RootRefusal};

/// A Claude Code or Codex resume names its session by id alone while the
/// node keeps an account of a profile for the agent besides the default, so
/// which account holds it is not known.
pub const UNPROVEN: &str = "session_account_unproven";

/// Two accounts' databases both keep the session (a folder copied whole), so
/// no one account can be named for it.
pub const AMBIGUOUS: &str = "session_account_ambiguous";

/// The session a resume names: its file (`path`) or, for an agent that keeps
/// no file per session, its id (`id`), as the agent's proof reference kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionAccountRequest {
    pub agent: Agent,
    pub reference_kind: String,
    pub reference_value: String,
}

/// The account that holds the session `request` names.
///
/// A file is proven where every read of it is ([`crate::inside_session_root`],
/// D-36) and belongs to the innermost account that holds it. An id of an
/// agent that keeps no profile account (agy, retired Cursor) is the default
/// account's, and an id of Hermes's is the account's whose database keeps it.
///
/// A Claude Code or Codex id with no file is the start these agents always
/// had, which their own command finds and resumes: it keeps the default
/// account while that is the only one the node keeps for the agent, and is
/// [`UNPROVEN`] once a profile adds another; this proves nothing of the
/// session itself.
pub fn read(
    accounts: &Accounts,
    request: &SessionAccountRequest,
) -> Result<AccountKey, ReadRefusal> {
    let agent = request.agent;
    if request.reference_kind == "id" && !agent.requires_native_proof() {
        return default_alone(accounts, agent, &request.reference_value);
    }
    if request.reference_kind != agent.proof_reference_kind() {
        return Err("session_kind_unsupported".into());
    }
    match agent {
        // agy's sessions stay in the default account (it keeps no profile
        // account), as do retired Cursor's.
        Agent::Antigravity | Agent::Cursor => Ok(AccountKey::Default),
        Agent::Hermes => hermes(accounts, &request.reference_value),
        agent => file(accounts, agent, Path::new(&request.reference_value)),
    }
}

/// The account whose database of Hermes's keeps session `id`, each database
/// asked once however many accounts name it. One that is not there keeps
/// none; one that cannot be read refuses the answer rather than naming
/// another account.
fn hermes(accounts: &Accounts, id: &str) -> Result<AccountKey, ReadRefusal> {
    if !crate::valid_native_id(id) {
        return Err("session_id_invalid".into());
    }
    let mut asked = Vec::new();
    let mut holding = None;
    for (key, root) in accounts.roots(Agent::Hermes) {
        let database = hide_platform::fs::identity::canonical(&root.place)
            .unwrap_or_else(|_| root.place.clone());
        if asked.contains(&database) {
            continue;
        }
        if crate::hermes::keeps(&database, id)? && holding.replace(key.clone()).is_some() {
            return Err(AMBIGUOUS.into());
        }
        asked.push(database);
    }
    holding.ok_or_else(|| RootRefusal::Missing.reason().into())
}

fn default_alone(accounts: &Accounts, agent: Agent, id: &str) -> Result<AccountKey, ReadRefusal> {
    if !crate::valid_plain_id(id) {
        return Err("session_id_invalid".into());
    }
    if accounts.default_alone(agent)? {
        Ok(AccountKey::Default)
    } else {
        Err(UNPROVEN.into())
    }
}

fn file(accounts: &Accounts, agent: Agent, path: &Path) -> Result<AccountKey, ReadRefusal> {
    if !path.is_absolute() {
        return Err(RootRefusal::Outside.reason().into());
    }
    crate::inside_session_root(accounts, &[agent], path)
        .map_err(|refusal| ReadRefusal::from(refusal.reason()))?;
    Ok(accounts
        .account_of(agent, path)
        .cloned()
        .unwrap_or_default())
}
