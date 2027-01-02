//! The proof of a session's path, down from its account's folder with no link
//! on the way, and the search of the agents that keep a session's file in a
//! folder they name for its checkout ([`Checkouts`]: Pi, omp, Grok).
//! Native session-manager metadata is the authority; neither folder encoding
//! nor a filename suffix identifies a checkout or session.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Result, anyhow};

use crate::account::{Accounts, Root};
use crate::source::facts::Header;
use crate::{Agent, DiscoveryBudget, RootRefusal, SessionError, SessionIdentity};

/// An agent that keeps each session in a folder it names for the checkout the
/// session ran in.
pub(crate) struct Checkouts {
    pub(crate) agent: Agent,
    /// The folder the agent's default resolver reads a checkout's sessions
    /// from in an account: the session file's folder for Pi and omp, which
    /// names it by the node's home too, the group holding each session's
    /// folder for Grok.
    pub(crate) folder: fn(root: &Root, home: &Path, cwd: &Path) -> Result<PathBuf>,
    /// The other folder a program of the agent's family keeps a checkout's
    /// sessions in, where it has one: a session file is the checkout's in
    /// either, and both are searched for one.
    pub(crate) scoped: Option<fn(root: &Root, cwd: &Path) -> Result<PathBuf>>,
    /// The folder a session file lies in, as `folder` names it.
    pub(crate) folder_of: fn(&Path) -> Option<&Path>,
    /// The session files in that folder that may be the reported id's, or
    /// all of them with none reported.
    pub(crate) files: fn(
        folder: &Path,
        reported_id: Option<&str>,
        budget: &mut DiscoveryBudget,
    ) -> crate::Result<Vec<PathBuf>>,
    /// The header of a session file, charging the bytes it reads.
    pub(crate) header: fn(path: &Path, remaining: &mut u64) -> Result<Header>,
}

/// The account of `agent` whose place holds `path`, as spelled or with the
/// account's folder resolved.
pub(crate) fn root_holding<'a>(
    accounts: &'a Accounts,
    agent: Agent,
    path: &Path,
) -> Option<&'a Root> {
    accounts
        .roots(agent)
        .map(|(_, root)| root)
        .find(|root| below(root, path).is_ok())
}

/// The account's folder itself may have a platform alias. No component below
/// it may be a link, including .pi and the sessions root. Inspect native
/// entry identity rather than relying on canonicalization to hide internal
/// links. A path is read only in an account the node registered
/// (`Accounts::roots`).
pub(crate) fn inside_root(
    accounts: &Accounts,
    agent: Agent,
    path: &Path,
) -> std::result::Result<PathBuf, RootRefusal> {
    let mut refusal = RootRefusal::Outside;
    for (_, root) in accounts.roots(agent) {
        match below(root, path) {
            Ok(()) => return (crate::store::of(agent).checked_path)(root, path),
            Err(RootRefusal::Outside) => {}
            Err(other) => refusal = other,
        }
    }
    Err(refusal)
}

/// Whether `path` names an entry strictly below `root`'s place, spelled
/// from its anchor as given or as resolved.
fn below(root: &Root, path: &Path) -> std::result::Result<(), RootRefusal> {
    let canonical_anchor = hide_platform::fs::identity::canonical(&root.anchor)
        .map_err(|_| RootRefusal::Unreadable)?;
    let suffix = root.suffix();
    let relative = hide_platform::path::strip_prefix(&root.place, path)
        .or_else(|_| hide_platform::path::strip_prefix(&canonical_anchor.join(suffix), path))
        .map_err(|_| RootRefusal::Outside)?;
    if relative.as_os_str().is_empty() {
        return Err(RootRefusal::Outside);
    }
    Ok(())
}

/// The account's place itself, proven down from its anchor.
fn checked_below_place(root: &Root) -> std::result::Result<PathBuf, RootRefusal> {
    checked_path_under(&root.anchor, root.suffix(), &root.place)
}

/// `path` in the account `root`, for a store any file below the place may be
/// read of.
pub(crate) fn checked_below(root: &Root, path: &Path) -> std::result::Result<PathBuf, RootRefusal> {
    checked_path_under(&root.anchor, root.suffix(), path)
}

/// Every folder `agent`'s sessions are kept in that the node registered and
/// that can be proven, the default first: what a listing walks.
pub(crate) fn roots(accounts: &Accounts, agent: Agent) -> Vec<PathBuf> {
    accounts
        .roots(agent)
        .filter_map(|(_, root)| checked_below_place(root).ok())
        .collect()
}

pub(crate) fn checked_path_under(
    home: &Path,
    suffix: &Path,
    path: &Path,
) -> std::result::Result<PathBuf, RootRefusal> {
    let canonical_home =
        hide_platform::fs::identity::canonical(home).map_err(|_| RootRefusal::Unreadable)?;
    let relative = hide_platform::path::strip_prefix(&home.join(suffix), path)
        .or_else(|_| hide_platform::path::strip_prefix(&canonical_home.join(suffix), path))
        .map_err(|_| RootRefusal::Outside)?;
    let mut checked = canonical_home;
    for component in suffix.components().chain(relative.components()) {
        let Component::Normal(part) = component else {
            return Err(RootRefusal::Outside);
        };
        checked.push(part);
        let native = hide_platform::fs::identity::file_id_nofollow(&checked).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                RootRefusal::Missing
            } else {
                RootRefusal::Unreadable
            }
        })?;
        let followed = hide_platform::fs::identity::file_id(&checked).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                RootRefusal::Missing
            } else {
                RootRefusal::Unreadable
            }
        })?;
        if native != followed {
            return Err(RootRefusal::Outside);
        }
    }
    hide_platform::fs::identity::canonical(&checked).map_err(|_| RootRefusal::Unreadable)
}

impl Checkouts {
    pub(crate) fn locate(
        &self,
        accounts: &Accounts,
        identity: Option<&SessionIdentity>,
        cwd: Option<&str>,
        budget: &mut DiscoveryBudget,
    ) -> crate::Result<PathBuf> {
        let agent = self.agent;
        let cwd = cwd.ok_or(SessionError::CwdUnavailable)?;
        if let Some(SessionIdentity::Path(path)) = identity {
            crate::confirm_session_file(accounts, agent, path, None, Some(cwd))
                .map_err(|error| SessionError::Checkpoint(error.to_string()))?;
            return Ok(path.clone());
        }
        let reported_id = match identity {
            Some(SessionIdentity::Id(id)) if crate::label_owner::valid_native_id(id) => {
                Some(id.as_str())
            }
            Some(_) => return Err(SessionError::SessionFileMissing),
            None => None,
        };
        let root = accounts
            .root(agent)
            .ok_or(SessionError::SessionFileMissing)?;
        if checked_below_place(root).is_err() {
            return Err(SessionError::SessionFileMissing);
        }
        let mut candidates = Vec::new();
        let expected_cwd = hide_platform::fs::identity::canonical(Path::new(cwd))
            .map_err(|_| SessionError::CwdUnavailable)?;
        let directory = (self.folder)(root, accounts.home(), &expected_cwd)
            .map_err(|error| SessionError::Checkpoint(error.to_string()))?;
        let scoped = self.scoped.map(|scoped| scoped(root, &expected_cwd));
        // A folder that could not be named is said where no session is
        // found in the other: the session may lie there.
        let unnamed = scoped
            .as_ref()
            .and_then(|scoped| scoped.as_ref().err())
            .map(|error| SessionError::Checkpoint(error.to_string()));
        let mut paths = Vec::new();
        let mut found = false;
        for directory in std::iter::once(directory).chain(scoped.and_then(Result::ok)) {
            if inside_root(accounts, agent, &directory).is_ok() {
                found = true;
                paths.extend((self.files)(&directory, reported_id, budget)?);
            }
        }
        if !found {
            return Err(unnamed.unwrap_or(SessionError::SessionFileMissing));
        }
        let mut remaining = crate::SESSION_INCREMENT_READ_LIMIT_BYTES;
        // A header over the record cap cannot say whose session its file is.
        // When no other file is the one asked for, that is the answer, not a
        // session that is missing.
        let mut oversized = None;
        for path in paths {
            if inside_root(accounts, agent, &path).is_err() {
                continue;
            }
            let header = match (self.header)(&path, &mut remaining) {
                Ok(header) => header,
                Err(error) if error.to_string() == "session_discovery_read_capacity" => {
                    return Err(SessionError::Capacity {
                        resource: "discovery_read_bytes",
                        limit: crate::SESSION_INCREMENT_READ_LIMIT_BYTES,
                    });
                }
                Err(error) if error.to_string() == "label_session_metadata_line_capacity" => {
                    oversized = Some(SessionError::Capacity {
                        resource: "line_bytes",
                        limit: crate::source::facts::NAMING_RECORD_LIMIT_BYTES as u64,
                    });
                    continue;
                }
                Err(_) => continue,
            };
            if reported_id.is_some_and(|id| header.id != id)
                || !hide_platform::fs::identity::canonical(&header.cwd)
                    .is_ok_and(|native| native == expected_cwd)
            {
                continue;
            }
            if let Ok(modified) = fs::metadata(&path).and_then(|m| m.modified()) {
                candidates.push((modified, path));
            }
        }
        candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        let path = candidates
            .into_iter()
            .next()
            .map(|(_, path)| path)
            .ok_or_else(|| {
                oversized
                    .or(unnamed)
                    .unwrap_or(SessionError::SessionFileMissing)
            })?;
        crate::confirm_session_file(accounts, agent, &path, reported_id, Some(cwd))
            .map_err(|error| SessionError::Checkpoint(error.to_string()))?;
        Ok(path)
    }

    /// The id `header` names, once the session ran in `cwd` and its file lies
    /// in the folder the agent itself names for that checkout, in the account
    /// the file lies in.
    pub(crate) fn owner(
        &self,
        header: Header,
        path: &Path,
        cwd: Option<&str>,
        accounts: Option<&Accounts>,
    ) -> Result<Option<String>> {
        owner(
            header,
            cwd,
            accounts,
            (self.folder_of)(path),
            |accounts, _, native, lies_in| {
                let root = root_holding(accounts, self.agent, path)
                    .ok_or_else(|| anyhow!("label_session_outside_roots"))?;
                let named = (self.folder)(root, accounts.home(), native)?;
                // A file outside the folder named for its checkout is held
                // to the other name the checkout has, where there is one.
                match self.scoped {
                    Some(scoped)
                        if hide_platform::fs::identity::canonical(&named)
                            .map_or(true, |named| named != lies_in) =>
                    {
                        scoped(root, native)
                    }
                    _ => Ok(named),
                }
            },
        )
    }
}

/// The id `header` names, once the session ran in `cwd` and `lies_in`, its
/// file's folder, is the one the agent names for it (`folder`, from the id
/// and the resolved checkout).
pub(crate) fn owner(
    header: Header,
    cwd: Option<&str>,
    accounts: Option<&Accounts>,
    lies_in: Option<&Path>,
    folder: impl FnOnce(&Accounts, &str, &Path, &Path) -> Result<PathBuf>,
) -> Result<Option<String>> {
    let expected = cwd.ok_or_else(|| anyhow!("label_session_cwd_unconfirmed"))?;
    let expected = hide_platform::fs::identity::canonical(Path::new(expected))
        .map_err(|_| anyhow!("label_session_cwd_unconfirmed"))?;
    let native = hide_platform::fs::identity::canonical(&header.cwd)
        .map_err(|_| anyhow!("label_session_cwd_unconfirmed"))?;
    if native != expected {
        return Err(anyhow!("label_session_cwd_mismatch"));
    }
    let accounts = accounts.ok_or_else(|| anyhow!("label_session_outside_roots"))?;
    let actual = lies_in
        .and_then(|folder| hide_platform::fs::identity::canonical(folder).ok())
        .ok_or_else(|| anyhow!("label_session_default_directory_required"))?;
    let named = folder(accounts, &header.id, &native, &actual)?;
    if hide_platform::fs::identity::canonical(&named).ok() != Some(actual) {
        return Err(anyhow!("label_session_default_directory_required"));
    }
    Ok(Some(header.id))
}
