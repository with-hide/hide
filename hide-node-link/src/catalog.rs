//! What a node's paths are, as the core's catalog reads them: one answer per
//! catalog rebuild, so the core places panes and lists checkouts by comparing
//! names and never reads a folder itself.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use hide_project::git::BranchNote;

/// The most paths one `Call::PathFacts` answers; a longer request is
/// refused, so the core asks in parts or reports the gap.
pub const PATH_FACTS_LIMIT: usize = 4096;

/// The most bytes of names and branch notes one `Call::PathFacts` answer
/// carries; past it the node refuses the request as too large rather than
/// build an answer that grows with every repository's config.
pub const PATH_FACTS_ANSWER_LIMIT: usize = 16 * 1024 * 1024;

/// `url` without the user and password a `scheme://` address carries; an
/// scp-like `user@host:path` keeps its user, which names an account, never
/// a secret. The node applies it to every remote address it sends (the
/// catalog's addresses and a checkout's origin), and the core again where an
/// address from a node enters it, since an older node sends it raw.
pub fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, None), |(authority, path)| (authority, Some(path)));
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    match path {
        Some(path) => format!("{scheme}://{host}/{path}"),
        None => format!("{scheme}://{host}"),
    }
}

/// The node's answer for the paths the core asked about.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct PathFacts {
    /// Each path, by the exact string it was asked as.
    pub paths: BTreeMap<String, PathFact>,
    /// The branch notes of every repository a path is in, by the
    /// repository's main root, read once however many paths it holds.
    pub repositories: BTreeMap<String, Result<BTreeMap<String, BranchNote>, String>>,
    /// The GitHub-shaped repository each remote names (`[HOST/]OWNER/NAME`,
    /// as `gh::repository_of_remote` reads its URL; never the URL itself,
    /// which can carry a token), by the repository's main root, read from
    /// the same config as its branch notes. An empty list is a repository
    /// with nothing `gh` could read. A repository whose config could not be
    /// read or includes another file is not listed, and neither is any from
    /// a node older than this field: its remotes are unknown.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remotes: BTreeMap<String, Vec<String>>,
    /// Each remote's address, with the user and password a `scheme://`
    /// address can carry removed so a token never leaves the node, by the
    /// repository's main root; a remote that is a path on the node is left
    /// out. The core asks each code host's unit which repository an address
    /// names. Listed for the same repositories as `remotes` (an empty list:
    /// no remote names a server); a node older than this field lists none,
    /// and the core reads its `remotes` instead.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remote_addresses: BTreeMap<String, Vec<String>>,
    /// The address of each repository's `origin`, `None` where it has none,
    /// by the repository's main root and without the user and password a
    /// `scheme://` address can carry; an origin that is a path on the node
    /// is that path. A repository whose config could not be read is not
    /// listed, and neither is any from a node older than this field.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub origins: BTreeMap<String, Option<String>>,
}

/// One path as its node reads it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PathFact {
    /// The path with its links resolved as far as it exists, spelled with
    /// `/` between names: the form two paths of one node are compared in.
    pub comparison: String,
    pub exists: bool,
    /// Native Project facts from the same owner that answers `Call::Project`.
    /// Comparison paths are for matching, never for durable Project IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<hide_project::ProjectFacts>,
    /// Why `project` is absent for a path that exists, so the core's log,
    /// not the node's stderr, which a device's link does not carry, says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_unread: Option<String>,
    /// The repository the path is in, read from its `.git` files.
    pub repository: Option<RepositoryPlace>,
}

/// Where a path sits in its repository, all paths in comparison form.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct RepositoryPlace {
    /// The working tree holding the path.
    pub root: String,
    /// The repository's main working tree, the project's identity.
    pub main_root: String,
    /// The branch checked out in `root`, if any.
    pub branch: Option<String>,
    /// The commit `root`'s HEAD points at, if Git's files name one.
    pub head_oid: Option<String>,
}
