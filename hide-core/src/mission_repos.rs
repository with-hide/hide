//! A mission's repositories (PRD mission-multi-repo D-1..D-3): the folder
//! the mission lives in (its home, `Mission::project`, Git or a plain
//! folder) and the other Git repositories its plan names, each by a key a
//! node lists in `repos`. A node works in its repository: its worktree,
//! branch, pull requests, CI and destination are that repository's. A
//! mission with one repository is this table with its home alone, and its
//! plan and record are what they were before it.
//!
//! A repository is any Git repository on the mission's machine, inside its
//! home or outside it, registered in the sidebar or not (operator decision
//! d1): its path is read on that machine when a plan names it, and its main
//! worktree (`root`) is its identity from then on (D-22).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::missions::{Landed, PrSeen};

/// The most repositories one node names (D-23).
pub const NODE_REPO_LIMIT: usize = 8;

/// The most repositories a node of each kind names in this build: one
/// (D-5, D-17). A change node and a general node take up to
/// [`NODE_REPO_LIMIT`] once a node can work in a folder of several
/// worktrees; a waiting node waits on one target, so one repository.
pub const NODE_REPO_STAGE_LIMIT: usize = 1;

/// The most repositories one mission holds, its home included: those its
/// nodes name or hold work in (D-23).
pub const MISSION_REPO_LIMIT: usize = 16;

/// One repository of a plan's table besides the home, as the blueprint
/// keeps it: the key nodes name it by, the path the plan wrote (below the
/// home or absolute), the main worktree that path named when the plan was
/// taken, and what the plan sets for it alone.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct RepoPlan {
    pub key: String,
    pub path: String,
    /// The repository's main worktree on the mission's machine, as that
    /// machine read the path (`Call::PathFacts`).
    pub root: String,
    /// The branch its results go to: the one its checkout was on when the
    /// plan first named it, or the plan's own (`repos.<key>.destination`);
    /// none for its default branch (D-6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    /// Its check command, in place of the mission's (D-11).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

/// One repository as a plan's top `repos` table writes it: where it is
/// (its key's folder below the home when left out) and what is set for it
/// alone. Left out, a field keeps what the table held.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RepoInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub destination: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<String>,
}

/// One repository of a mission as every reader takes it
/// (`Mission::repositories`): the home first, then the plan's table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Repository {
    pub key: String,
    /// The main worktree, or the plain folder of a home that is no
    /// repository, on the mission's machine.
    pub root: String,
    /// A Git repository: a node works on a branch and a pull request here.
    pub git: bool,
    pub home: bool,
    /// The branch its results go to; none for its default branch.
    pub destination: Option<String>,
    /// The check command its change nodes' `check` line runs.
    pub check: Option<String>,
}

/// A pull request with the repository it is in (D-7): two repositories of
/// one mission may each have a `#12`.
#[derive(Clone, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub struct RepoPr {
    pub repo: String,
    pub number: u32,
}

/// A node's work in one of its repositories after its first (D-14): the
/// first repository's work is the node's own fields
/// (`NodeState::prs`…), as every record holds it, and each other one is a
/// `RepoWork` named by its key. A node names one repository in this build,
/// so a node read from a record of a later build keeps these as written.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct RepoWork {
    pub repo: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prs: Vec<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_pr: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pr_seen: Vec<PrSeen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_folder: Option<(String, String)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_main: Option<Landed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_head: Option<String>,
}

/// A mission's code-host reads by repository key (D-9): every judgment of
/// a node's pull requests reads them from the repository the node works
/// in (`of`), so two repositories' `#12` are two pull requests. A home that
/// is a plain folder has no read.
#[derive(Clone, Debug)]
pub(crate) struct RepoPulls<'a> {
    home: String,
    reads: Vec<(String, Option<&'a crate::model::GithubProjectSnapshot>)>,
}

impl<'a> RepoPulls<'a> {
    /// The reads of `mission`'s repositories, each `read` from its root.
    pub(crate) fn new(
        mission: &crate::missions::Mission,
        read: impl Fn(&str) -> Option<&'a crate::model::GithubProjectSnapshot>,
    ) -> Self {
        let repositories = mission.repositories();
        Self {
            home: repositories[0].key.clone(),
            reads: repositories
                .into_iter()
                .map(|repo| {
                    let read = repo.git.then(|| read(&repo.root)).flatten();
                    (repo.key, read)
                })
                .collect(),
        }
    }

    /// One read standing for every repository, as a test hands one list.
    #[cfg(test)]
    pub(crate) fn every(read: Option<&'a crate::model::GithubProjectSnapshot>) -> Self {
        Self {
            home: String::new(),
            reads: vec![(String::new(), read)],
        }
    }

    /// The read of the repository `key` names; none for a key the mission
    /// does not hold or one not read.
    pub(crate) fn repo(&self, key: &str) -> Option<&'a crate::model::GithubProjectSnapshot> {
        self.reads
            .iter()
            .find(|(known, _)| known == key)
            .and_then(|(_, read)| *read)
    }

    /// The read of the repository `node` works in, its first (D-4, D-19).
    pub(crate) fn of(
        &self,
        node: crate::missions::Node<'_>,
    ) -> Option<&'a crate::model::GithubProjectSnapshot> {
        self.of_plan(node.plan)
    }

    /// `of` the node `plan` defines.
    pub(crate) fn of_plan(
        &self,
        plan: &crate::workflow::NodePlan,
    ) -> Option<&'a crate::model::GithubProjectSnapshot> {
        self.repo(plan.repo_key(&self.home))
    }

    /// Whether any repository of the mission was read.
    pub(crate) fn any(&self) -> bool {
        self.reads.iter().any(|(_, read)| read.is_some())
    }

    /// Each read there is, the home's first.
    pub(crate) fn all(&self) -> impl Iterator<Item = &'a crate::model::GithubProjectSnapshot> + '_ {
        self.reads.iter().filter_map(|(_, read)| *read)
    }
}

/// Where a judgment over a mission's nodes reads each node's pull
/// requests: a mission's reads by repository (`RepoPulls`), or one list
/// standing for every node, as a judgment of one repository is handed.
pub(crate) trait NodePulls<'a>: Copy {
    fn of(self, node: crate::missions::Node<'_>)
    -> Option<&'a crate::model::GithubProjectSnapshot>;

    /// The key of the repository `node` works in, by which a pull request
    /// of its is told from another repository's of the same number; empty
    /// where one list stands for every node.
    fn key_of(self, node: crate::missions::Node<'_>) -> String;
}

impl<'a> NodePulls<'a> for Option<&'a crate::model::GithubProjectSnapshot> {
    fn of(self, _: crate::missions::Node<'_>) -> Option<&'a crate::model::GithubProjectSnapshot> {
        self
    }

    fn key_of(self, _: crate::missions::Node<'_>) -> String {
        String::new()
    }
}

impl<'a> NodePulls<'a> for &RepoPulls<'a> {
    fn of(
        self,
        node: crate::missions::Node<'_>,
    ) -> Option<&'a crate::model::GithubProjectSnapshot> {
        RepoPulls::of(self, node)
    }

    fn key_of(self, node: crate::missions::Node<'_>) -> String {
        node.plan.repo_key(&self.home).to_owned()
    }
}

/// The longest key [`auto_key`] makes before its `-2`, `-3`… (D-19).
const AUTO_KEY_CHARS: usize = 48;

/// The key Hide gives a repository it names itself, the home and a
/// worker's repository (D-2, D-19), from its folder's name: lower case,
/// each run of letters other than `a-z` and `0-9` one `-`, at most
/// [`AUTO_KEY_CHARS`] letters, no `-` at either end; then the first of it,
/// `it-2`, `it-3`… that is a portable name (`hide_platform::path::portable_name`)
/// and that none of `taken` spells in any case. A name left empty (`서비스`)
/// or that no system keeps (`con`) starts from `repo` instead. It never
/// fails, so a mission starts whatever its folders are called.
pub fn auto_key<'a>(folder: &str, taken: impl IntoIterator<Item = &'a str> + Clone) -> String {
    let mut base = String::new();
    for letter in folder.chars().flat_map(char::to_lowercase) {
        if letter.is_ascii_lowercase() || letter.is_ascii_digit() {
            base.push(letter);
        } else if !base.ends_with('-') {
            base.push('-');
        }
    }
    let base: String = base.chars().take(AUTO_KEY_CHARS).collect();
    let base = base.trim_matches('-');
    let free = |key: &str| {
        hide_platform::path::portable_name(key)
            && !taken
                .clone()
                .into_iter()
                .any(|other| other.eq_ignore_ascii_case(key))
    };
    let base = if base.is_empty() || !hide_platform::path::portable_name(base) {
        "repo"
    } else {
        base
    };
    if free(base) {
        return base.to_owned();
    }
    (2u32..)
        .map(|count| format!("{base}-{count}"))
        .find(|key| free(key))
        .expect("a free key is found below the mission's repository limit")
}

/// The folder a plan's `path` names on the mission's machine: an absolute
/// spelling as it is, one below the home joined to it by names, `.` and
/// `..` read as names do (`../fe-a` beside the home). None when a `..`
/// climbs above a root.
pub fn resolve_path(home: &str, path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let (mut out, rest) = if let Some(rest) = path.strip_prefix("//") {
        ("//".to_owned(), rest.to_owned())
    } else if let Some(rest) = path.strip_prefix('/') {
        ("/".to_owned(), rest.to_owned())
    } else if hide_platform::path::is_wire_absolute(&path) {
        let (drive, rest) = path.split_at(2);
        (format!("{drive}/"), rest.trim_start_matches('/').to_owned())
    } else {
        (home.replace('\\', "/"), path.clone())
    };
    for name in rest.split('/') {
        match name {
            "" | "." => {}
            ".." => out = hide_platform::path::wire_parent(&out)?.to_owned(),
            name => {
                if !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(name);
            }
        }
    }
    Some(out)
}

/// A pull request written with the key of a mission repository,
/// `<key>#<number>` (D-7): the key and the number; none for any other form.
pub fn written_repo_pr(word: &str) -> Option<(&str, u32)> {
    let (key, number) = word.trim().split_once('#')?;
    let number: u32 = number
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| number.parse().ok())
        .flatten()
        .filter(|number| *number > 0)?;
    hide_platform::path::portable_name(key).then_some((key, number))
}

/// A commit as a command writes it for a node's repository (D-14, D-16):
/// the commit alone, or `<key>@<commit>` with a repository's key.
pub fn written_commit(word: &str) -> Option<(Option<&str>, &str)> {
    match word.split_once('@') {
        Some((key, commit)) => (hide_platform::path::portable_name(key)
            && crate::missions::valid_commit(commit))
        .then_some((Some(key), commit)),
        None => crate::missions::valid_commit(word).then_some((None, word)),
    }
}

/// The commit `written` names in the repository `repo` node `node` works
/// in: the commit alone, or one written with that repository's key; one
/// written with another key is refused (`mission_commit_invalid`, with the
/// node's repository), as the node holds no commit there.
pub(crate) fn node_commit(written: &str, node: &str, repo: &str) -> Result<String, String> {
    match written_commit(written) {
        Some((None, commit)) => Ok(commit.to_owned()),
        Some((Some(key), commit)) if key == repo => Ok(commit.to_owned()),
        Some((Some(key), _)) => Err(crate::coordination::refusal(
            "mission_commit_invalid",
            &format!("{key} is not a repository of {node}, which works in {repo}"),
        )),
        None => Err("mission_commit_invalid".into()),
    }
}

/// What the mission's machine read of one path a plan names (D-3), off the
/// runtime's lock before the plan is judged: the repository's main
/// worktree and the branch the named checkout is on, or why it is no
/// repository a node can work in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RepoRead {
    Repository {
        root: String,
        branch: Option<String>,
        /// Its remotes' addresses as its machine read them, which place it
        /// on a code host before Hide reads it there (review S13); empty
        /// when none were read.
        remotes: Vec<String>,
    },
    /// Not a repository, missing, a submodule's folder or unreadable: the
    /// reason, in words the Conductor acts on.
    Refused(String),
}

/// The paths a plan names read on the mission's machine, by the path as
/// [`resolve_path`] spelled it.
pub type RepoReads = BTreeMap<String, RepoRead>;

/// Whether a main worktree as its machine read it is a submodule's: Git
/// keeps a submodule's repository inside its parent's `.git/modules`, so
/// the root read from its files lies inside a `.git` folder (D-3).
pub fn submodule_root(root: &str) -> bool {
    root.split('/').any(|name| name == ".git")
}

/// What the mission's machine read of a path a plan names (D-3), from the
/// facts its node answers (`Call::PathFacts`): the repository holding it,
/// by its main worktree and the branch the named checkout is on, or why it
/// is no repository a node can work in. A folder that is no repository's,
/// a missing one and a submodule's are refused with what to write instead.
pub fn read_of(fact: Option<&hide_node_link::catalog::PathFact>) -> RepoRead {
    let Some(fact) = fact else {
        return RepoRead::Refused("its machine did not answer".to_owned());
    };
    if !fact.exists {
        return RepoRead::Refused("no such folder".to_owned());
    }
    let Some(place) = &fact.repository else {
        return RepoRead::Refused("not a Git repository".to_owned());
    };
    if submodule_root(&place.main_root) {
        return RepoRead::Refused(
            "a submodule's folder: name the repository that holds it".to_owned(),
        );
    }
    RepoRead::Repository {
        root: place.main_root.clone(),
        branch: place.branch.clone(),
        remotes: Vec::new(),
    }
}

/// The keys spelled the same in any case as `key` among `keys`, but not
/// `key` itself.
pub fn case_twin<'a>(key: &str, keys: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    keys.into_iter()
        .find(|other| *other != key && other.eq_ignore_ascii_case(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verification table row 1 (upgrade fixture): the keys Hide gives
    /// the folders a worker's repository may be called.
    #[test]
    fn a_key_hide_names_is_portable_and_free_of_the_missions_others() {
        let home = ["work"];
        for (folder, key) in [
            ("Web App", "web-app"),
            ("FE-A", "fe-a"),
            ("서비스", "repo"),
            ("_web", "web"),
            ("con", "repo"),
            ("work", "work-2"),
        ] {
            assert_eq!(auto_key(folder, home), key, "{folder}");
        }
        // Cut to 48 letters, then its trailing `-` taken off.
        let long = format!("{}.x", "a".repeat(47));
        assert_eq!(auto_key(&long, home), "a".repeat(47));
        // Taken in another case is taken.
        assert_eq!(auto_key("Hide", ["hide"]), "hide-2");
        assert_eq!(auto_key("hide", ["hide", "Hide-2"]), "hide-3");
        // The same folder and table answer the same key.
        assert_eq!(auto_key("Web App", home), auto_key("Web App", home));
    }

    use crate::missions::tests::{mission, node, plan, planned_mission};
    use crate::missions::{
        Attention, AttentionReason, Mission, MissionLine, NodeKind, NodeStatus, SCHEMA_VERSION,
        apply_plan, apply_plan_read, decode, encode_mission,
    };
    use crate::model::InterfaceLanguage;
    use serde_json::{Value, json};

    /// A mission made in `/work/shop`, a plain folder holding repositories.
    fn shop() -> Mission {
        let mut shop = mission();
        shop.project = "/work/shop".into();
        shop.checkout_path = "/work/shop".into();
        shop.plain_folder = true;
        shop
    }

    /// What the mission's machine read: each path a repository whose main
    /// worktree is the path itself, checked out on `branch`.
    fn read(paths: &[(&str, Option<&str>)]) -> RepoReads {
        paths
            .iter()
            .map(|(path, branch)| {
                (
                    (*path).to_owned(),
                    RepoRead::Repository {
                        root: (*path).to_owned(),
                        branch: branch.map(str::to_owned),
                        remotes: Vec::new(),
                    },
                )
            })
            .collect()
    }

    fn in_repos(key: &str, kind: NodeKind, repos: &[&str]) -> crate::missions::NodeInput {
        let mut node = node(key, kind, &[]);
        node.repos = Some(repos.iter().map(|repo| (*repo).to_owned()).collect());
        node
    }

    fn refused(
        mission: &Mission,
        input: &crate::missions::PlanInput,
        reads: &RepoReads,
    ) -> (String, String) {
        let code =
            apply_plan_read(mission, input, 2, InterfaceLanguage::English, reads).unwrap_err();
        let (code, detail) = crate::coordination::split_refusal(&code);
        (code.to_owned(), detail.unwrap_or_default().to_owned())
    }

    /// c1, B-1, B-35: the record names a repository besides the home only
    /// where one is: the table, a node's `repos`, and a node's work in a
    /// repository after its first (`more`, a later build's, kept as
    /// written), in schema 6; the first repository's work stays unnamed in
    /// the node's own fields, and the index line lists the other roots.
    #[test]
    fn a_mission_with_another_repository_is_written_in_schema_six_naming_only_the_others() {
        let mut input = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("lib", NodeKind::Change, &["lib"]),
        ]);
        input.repos.insert(
            "lib".into(),
            RepoInput {
                path: Some("/srv/shared-lib".into()),
                ..RepoInput::default()
            },
        );
        input.repos.insert(
            "be-a".into(),
            RepoInput {
                check: Some("cargo test".into()),
                ..RepoInput::default()
            },
        );
        let reads = read(&[("/work/shop/be-a", Some("main")), ("/srv/shared-lib", None)]);
        let mut planned =
            apply_plan_read(&shop(), &input, 2, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(
            planned.blueprint.repos,
            [
                RepoPlan {
                    key: "be-a".into(),
                    path: "be-a".into(),
                    root: "/work/shop/be-a".into(),
                    destination: Some("main".into()),
                    check: Some("cargo test".into()),
                },
                RepoPlan {
                    key: "lib".into(),
                    path: "/srv/shared-lib".into(),
                    root: "/srv/shared-lib".into(),
                    destination: None,
                    check: None,
                },
            ]
        );
        planned.nodes[0].prs = vec![12];
        planned.nodes[0].attention = Some(Attention {
            reason: AttentionReason::PrClosed,
            pr: Some(12),
            repo: None,
            agent: None,
            key: 1,
            since_unix_ms: 1,
            notified: false,
        });
        planned.nodes[1].more = vec![RepoWork {
            repo: "fe-b".into(),
            prs: vec![12],
            ..RepoWork::default()
        }];
        planned.nodes[1].work_folder = Some("/w/lib".into());
        let bytes = encode_mission(&planned).unwrap();
        let file: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(file["schema_version"], 6);
        let record = &file["missions"][0];
        assert_eq!(
            record["repos"],
            json!([
                {"key": "be-a", "path": "be-a", "root": "/work/shop/be-a",
                 "destination": "main", "check": "cargo test"},
                {"key": "lib", "path": "/srv/shared-lib", "root": "/srv/shared-lib"},
            ])
        );
        let api = &record["nodes"][0];
        assert_eq!(api["repos"], json!(["be-a"]));
        assert_eq!(api["prs"], json!([12]));
        assert_eq!(api["attention"]["pr"], 12);
        assert!(api["attention"].get("repo").is_none());
        assert!(api.get("more").is_none() && api.get("work_folder").is_none());
        let lib = &record["nodes"][1];
        assert_eq!(lib["more"], json!([{"repo": "fe-b", "prs": [12]}]));
        assert_eq!(lib["work_folder"], "/w/lib");
        let again = decode(&bytes).unwrap();
        assert_eq!(again.from, 6);
        assert_eq!(again.book.missions[0], planned);
        assert_eq!(encode_mission(&again.book.missions[0]).unwrap(), bytes);
        let line = MissionLine::of(&planned);
        assert_eq!(line.repos, ["/work/shop/be-a", "/srv/shared-lib"]);
        assert!(line.in_project("node-a", "/srv/shared-lib"));
        assert!(line.in_project("node-a", "/work/shop"));
        assert!(!line.in_project("node-b", "/srv/shared-lib"));
        // A mission in its home alone names none of it, in schema 5.
        let one = planned_mission();
        let file: Value = serde_json::from_slice(&encode_mission(&one).unwrap()).unwrap();
        assert_eq!(file["schema_version"], SCHEMA_VERSION);
        let record = &file["missions"][0];
        assert!(record.get("repos").is_none());
        for field in ["repos", "more", "work_folder"] {
            assert!(record["nodes"][0].get(field).is_none(), "{field}");
        }
        assert!(MissionLine::of(&one).repos.is_empty());
    }

    /// B-1, B-2, B-3: in a plain folder a code node names a Git repository
    /// by its key below the home, and one that names none is refused;
    /// a path its machine did not read as a repository is refused with why.
    #[test]
    fn a_plan_takes_a_repository_its_machine_read_and_refuses_what_is_none() {
        let reads = read(&[("/work/shop/be-a", Some("main"))]);
        let alone = plan(vec![node("api", NodeKind::Change, &[])]);
        assert_eq!(
            refused(&shop(), &alone, &reads),
            ("mission_needs_git".to_owned(), "api".to_owned())
        );
        let named = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            node("look", NodeKind::General, &[]),
        ]);
        let planned =
            apply_plan_read(&shop(), &named, 2, InterfaceLanguage::English, &reads).unwrap();
        let repo = planned.node_repository(planned.node_at(0)).unwrap();
        assert_eq!(
            (repo.key.as_str(), repo.root.as_str(), repo.git),
            ("be-a", "/work/shop/be-a", true)
        );
        let home = planned.node_repository(planned.node_at(1)).unwrap();
        assert_eq!(
            (home.key.as_str(), home.git, home.home),
            ("shop", false, true)
        );
        let mut refusing = reads.clone();
        refusing.insert(
            "/work/shop/fe-a".into(),
            RepoRead::Refused("not a Git repository".into()),
        );
        let other = plan(vec![in_repos("ui", NodeKind::Change, &["fe-a"])]);
        assert_eq!(
            refused(&shop(), &other, &refusing),
            (
                "mission_repo_unknown".to_owned(),
                "fe-a (fe-a): not a Git repository".to_owned()
            )
        );
        assert_eq!(refused(&shop(), &other, &reads).0, "mission_repo_unknown");
        // A Git home's node names the home by its key or by nothing.
        let mut git = mission();
        git.project = "/work/My Shop".into();
        let by_key = plan(vec![in_repos("a", NodeKind::Change, &["my-shop"])]);
        let planned = apply_plan(&git, &by_key, 2, InterfaceLanguage::English).unwrap();
        assert!(planned.blueprint.repos.is_empty());
        assert!(planned.node_repository(planned.node_at(0)).unwrap().home);
    }

    /// The facts a machine answers become a repository or a reason (D-3):
    /// a submodule's folder is refused with the repository to name.
    #[test]
    fn a_path_its_machine_reads_as_a_submodule_or_no_repository_is_refused() {
        use hide_node_link::catalog::{PathFact, RepositoryPlace};
        let fact = |main_root: Option<&str>| PathFact {
            comparison: "/work/shop/x".into(),
            exists: true,
            project: None,
            project_unread: None,
            repository: main_root.map(|main_root| RepositoryPlace {
                root: "/work/shop/x".into(),
                main_root: main_root.into(),
                branch: Some("main".into()),
                head_oid: None,
            }),
        };
        assert_eq!(
            read_of(Some(&fact(Some("/work/shop/x")))),
            RepoRead::Repository {
                root: "/work/shop/x".into(),
                branch: Some("main".into()),
                remotes: Vec::new(),
            }
        );
        assert!(matches!(
            read_of(Some(&fact(Some("/work/shop/.git/modules")))),
            RepoRead::Refused(why) if why.starts_with("a submodule's folder")
        ));
        assert_eq!(
            read_of(Some(&fact(None))),
            RepoRead::Refused("not a Git repository".into())
        );
        assert_eq!(
            read_of(None),
            RepoRead::Refused("its machine did not answer".into())
        );
    }

    /// B-32, B-33: a key a plan writes is one portable folder name, no two
    /// spelled alike in another case, never the home's; one root is one key.
    #[test]
    fn a_plans_repository_keys_are_portable_and_each_root_is_one_key() {
        let reads = read(&[
            ("/work/shop/be-a", None),
            ("/work/shop/con", None),
            ("/work/shop/a.", None),
        ]);
        for key in ["con", "a.", "Be-A", "a#1"] {
            let input = plan(vec![in_repos("api", NodeKind::Change, &[key])]);
            assert_eq!(
                refused(&shop(), &input, &reads).0,
                "mission_repo_key_invalid",
                "{key}"
            );
        }
        let twins = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("web", NodeKind::General, &["be-A"]),
        ]);
        assert_eq!(
            refused(&shop(), &twins, &reads).0,
            "mission_repo_key_invalid"
        );
        let mut home = plan(vec![node("look", NodeKind::General, &[])]);
        home.repos.insert("shop".into(), RepoInput::default());
        assert_eq!(
            refused(&shop(), &home, &reads),
            (
                "mission_repo_key_invalid".to_owned(),
                "shop is the mission's home".to_owned()
            )
        );
        let mut twice = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("web", NodeKind::Change, &["back"]),
        ]);
        twice.repos.insert(
            "back".into(),
            RepoInput {
                path: Some("be-a".into()),
                ..RepoInput::default()
            },
        );
        assert_eq!(refused(&shop(), &twice, &reads).0, "mission_repo_twice");
        let mut homely = plan(vec![in_repos("api", NodeKind::General, &["here"])]);
        homely.repos.insert(
            "here".into(),
            RepoInput {
                path: Some(".".into()),
                ..RepoInput::default()
            },
        );
        let mut at_home = reads.clone();
        at_home.extend(read(&[("/work/shop", None)]));
        assert_eq!(refused(&shop(), &homely, &at_home).0, "mission_repo_twice");
        let doubled = plan(vec![in_repos("api", NodeKind::General, &["be-a", "be-a"])]);
        assert_eq!(
            refused(&shop(), &doubled, &reads).0,
            "mission_repos_too_many"
        );
    }

    /// B-4, B-29: a node names one repository in this build and a mission
    /// sixteen with its home; the refusal says the limit, and the mission
    /// it would have changed stands.
    #[test]
    fn a_node_names_one_repository_and_a_mission_sixteen() {
        let reads = read(&[("/work/shop/be-a", None), ("/work/shop/fe-a", None)]);
        let two = plan(vec![in_repos("api", NodeKind::Change, &["be-a", "fe-a"])]);
        assert_eq!(
            refused(&shop(), &two, &reads),
            (
                "mission_repos_too_many".to_owned(),
                "api: at most 1".to_owned()
            )
        );
        let keys: Vec<String> = (0..MISSION_REPO_LIMIT).map(|at| format!("r{at}")).collect();
        let paths: Vec<String> = keys.iter().map(|key| format!("/work/shop/{key}")).collect();
        let reads = read(
            &paths
                .iter()
                .map(|path| (path.as_str(), None))
                .collect::<Vec<_>>(),
        );
        let nodes = |count: usize| {
            plan(
                keys[..count]
                    .iter()
                    .map(|key| in_repos(&format!("n-{key}"), NodeKind::Change, &[key]))
                    .collect(),
            )
        };
        let mut full = apply_plan_read(
            &shop(),
            &nodes(MISSION_REPO_LIMIT - 1),
            2,
            InterfaceLanguage::English,
            &reads,
        )
        .unwrap();
        full.nodes[0].status = NodeStatus::Working;
        full.nodes[0].prs = vec![42];
        full.nodes[0].criteria[0].evidence = Some("parser accepts v1".into());
        assert_eq!(full.repositories().len(), MISSION_REPO_LIMIT);
        assert_eq!(
            refused(&full, &nodes(MISSION_REPO_LIMIT), &reads),
            (
                "mission_repos_too_many".to_owned(),
                format!("the mission: at most {MISSION_REPO_LIMIT}")
            )
        );
        assert_eq!(full.repositories().len(), MISSION_REPO_LIMIT);
        let kept = full.node("n-r0").unwrap();
        assert_eq!(kept.plan.repos, ["r0"]);
        assert_eq!(kept.prs, [42]);
        assert_eq!(
            kept.criteria[0].evidence.as_deref(),
            Some("parser accepts v1")
        );
        // A `repos` entry no node works in takes no room: it leaves the
        // table, and the plan is taken at the limit (review O2).
        let mut spare = nodes(MISSION_REPO_LIMIT - 1);
        spare.repos.insert(
            keys[MISSION_REPO_LIMIT - 1].clone(),
            RepoInput {
                path: Some(paths[MISSION_REPO_LIMIT - 1].clone()),
                ..RepoInput::default()
            },
        );
        let taken =
            apply_plan_read(&shop(), &spare, 2, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(taken.repositories().len(), MISSION_REPO_LIMIT);
    }

    #[test]
    fn a_replan_in_reverse_order_keeps_both_checks_with_their_repositories() {
        use crate::mission_criteria::CriterionState;
        let reads = read(&[("/work/shop/be-a", None), ("/work/shop/fe-a", None)]);
        let mut input = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        input.check = Some("run checks".into());
        let mut planned =
            apply_plan_read(&shop(), &input, 2, InterfaceLanguage::English, &reads).unwrap();
        let cases = [
            ("api", "be-a", "a".repeat(40), "API passed"),
            ("ui", "fe-a", "b".repeat(40), "UI passed"),
        ];
        for (node, (_, repo, head, evidence)) in planned.nodes.iter_mut().zip(&cases) {
            node.folder = Some(format!("/work/shop/{repo}"));
            let check = node
                .criteria
                .iter_mut()
                .find(|line| line.key == "check")
                .unwrap();
            check.state = CriterionState::Pass;
            check.commit = Some(head.clone());
            check.evidence = Some((*evidence).into());
        }
        input.nodes.reverse();
        let again =
            apply_plan_read(&planned, &input, 3, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(again.blueprint.repos[0].key, "fe-a");
        for (key, repo, head, evidence) in cases {
            let node = again.node(key).unwrap();
            assert_eq!(node.plan.repos, [repo]);
            assert_eq!(node.folder.as_ref().unwrap(), &format!("/work/shop/{repo}"));
            let check = node
                .criteria
                .iter()
                .find(|line| line.key == "check")
                .unwrap();
            assert_eq!(check.state, CriterionState::Pass);
            assert_eq!(check.commit.as_deref(), Some(head.as_str()));
            assert_eq!(check.evidence.as_deref(), Some(evidence));
        }
    }

    /// B-28, D-22: the order of the table moves nothing, a key with work
    /// keeps its repository, and a started node keeps the one it works in.
    #[test]
    fn a_replan_keeps_each_repositorys_work_where_it_is() {
        let reads = read(&[("/work/shop/be-a", None), ("/work/shop/fe-a", None)]);
        let input = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        let mut planned =
            apply_plan_read(&shop(), &input, 2, InterfaceLanguage::English, &reads).unwrap();
        planned.nodes[0].prs = vec![12];
        planned.nodes[0].status = NodeStatus::Working;
        let reordered = plan(vec![
            in_repos("ui", NodeKind::Change, &["fe-a"]),
            in_repos("api", NodeKind::Change, &["be-a"]),
        ]);
        let again =
            apply_plan_read(&planned, &reordered, 3, InterfaceLanguage::English, &reads).unwrap();
        let api = again.node("api").unwrap();
        assert_eq!(
            (api.prs.as_slice(), api.plan.repos.as_slice()),
            (&[12][..], &["be-a".to_owned()][..])
        );
        // Left out, a node's repositories stay.
        let kept = plan(vec![
            node("api", NodeKind::Change, &[]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        let again =
            apply_plan_read(&planned, &kept, 3, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(again.node("api").unwrap().plan.repos, ["be-a"]);
        // Moving the started node is refused.
        let moved = plan(vec![
            in_repos("api", NodeKind::Change, &["fe-a"]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        assert_eq!(
            refused(&planned, &moved, &reads),
            (
                "mission_repo_in_use".to_owned(),
                "api: started in be-a".to_owned()
            )
        );
        // Its key named at another repository is refused while it holds work.
        let mut rebound = input.clone();
        rebound.repos.insert(
            "be-a".into(),
            RepoInput {
                path: Some("fe-a".into()),
                ..RepoInput::default()
            },
        );
        assert_eq!(refused(&planned, &rebound, &reads).0, "mission_repo_in_use");
        // Without work it may move: the plan names another folder for it.
        let mut idle = planned.clone();
        idle.nodes[0].prs.clear();
        idle.nodes[0].status = NodeStatus::Planned;
        let mut elsewhere = plan(vec![in_repos("api", NodeKind::Change, &["be-a"])]);
        elsewhere.repos.insert(
            "be-a".into(),
            RepoInput {
                path: Some("../shop/fe-a".into()),
                ..RepoInput::default()
            },
        );
        let moved =
            apply_plan_read(&idle, &elsewhere, 3, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(
            moved.blueprint.repo("be-a").unwrap().root,
            "/work/shop/fe-a"
        );
        assert!(moved.blueprint.repo("fe-a").is_none());
        // A check recorded before any worker is work too: neither its key
        // nor its key's path moves (review S10).
        let mut checked = idle.clone();
        checked.nodes[0].folder = Some("/work/shop/be-a".into());
        let other_key = plan(vec![
            in_repos("api", NodeKind::Change, &["fe-a"]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        assert_eq!(
            refused(&checked, &other_key, &reads).0,
            "mission_repo_in_use"
        );
        assert_eq!(
            refused(&checked, &elsewhere, &reads).0,
            "mission_repo_in_use"
        );
    }

    /// D-19, review S8: a plain-folder home's general node a build before
    /// repositories kept with its worker's pull request may be given the Git
    /// repository by a replan while the ledger cannot say it; one that keeps
    /// folder work in the home stays.
    #[test]
    fn an_unbound_plain_folder_node_may_be_given_its_repository_by_a_replan() {
        let reads = read(&[("/work/shop/web", None)]);
        let input = plan(vec![node("deploy", NodeKind::General, &[])]);
        let mut planned =
            apply_plan_read(&shop(), &input, 2, InterfaceLanguage::English, &reads).unwrap();
        planned.nodes[0].prs = vec![17];
        planned.nodes[0].status = NodeStatus::Working;
        planned.nodes[0].agent_id = Some("agent-2".into());
        let named = plan(vec![in_repos("deploy", NodeKind::General, &["web"])]);
        let again =
            apply_plan_read(&planned, &named, 3, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(again.node("deploy").unwrap().plan.repos, ["web"]);
        assert_eq!(again.node("deploy").unwrap().prs, [17]);
        let mut kept = planned.clone();
        kept.nodes[0].folder = Some("/work/shop".into());
        assert_eq!(refused(&kept, &named, &reads).0, "mission_repo_in_use");
    }

    /// B-5, B-13, D-6, D-11: each repository has its destination and check
    /// command; changing one reopens the check lines and the landing of
    /// its own nodes alone.
    #[test]
    fn a_repositorys_destination_and_check_command_are_its_own() {
        let reads = read(&[
            ("/work/shop/be-a", Some("develop")),
            ("/work/shop/fe-a", Some("main")),
        ]);
        let mut input = plan(vec![
            in_repos("api", NodeKind::Change, &["be-a"]),
            in_repos("ui", NodeKind::Change, &["fe-a"]),
        ]);
        input.check = Some("pnpm test".into());
        input.repos.insert(
            "be-a".into(),
            RepoInput {
                check: Some("cargo test".into()),
                ..RepoInput::default()
            },
        );
        let mut planned =
            apply_plan_read(&shop(), &input, 2, InterfaceLanguage::English, &reads).unwrap();
        let repos = planned.repositories();
        assert_eq!(repos[1].destination.as_deref(), Some("develop"));
        assert_eq!(repos[1].check.as_deref(), Some("cargo test"));
        assert_eq!(repos[2].check.as_deref(), Some("pnpm test"));
        for node in &mut planned.nodes {
            node.in_main = Some(crate::missions::Landed {
                branch: "feat".into(),
                commit: "a".repeat(40),
            });
        }
        input.repos.insert(
            "be-a".into(),
            RepoInput {
                check: Some("cargo nextest".into()),
                destination: Some("release".into()),
                ..RepoInput::default()
            },
        );
        let again =
            apply_plan_read(&planned, &input, 3, InterfaceLanguage::English, &reads).unwrap();
        assert_eq!(
            again.blueprint.repo("be-a").unwrap().destination.as_deref(),
            Some("release")
        );
        assert!(again.node("api").unwrap().in_main.is_none());
        assert!(again.node("ui").unwrap().in_main.is_some());
        // The destination its checkout was on stays the one first recorded.
        let reread = read(&[
            ("/work/shop/be-a", Some("other")),
            ("/work/shop/fe-a", Some("other")),
        ]);
        let same = apply_plan_read(
            &planned,
            &plan(vec![
                in_repos("api", NodeKind::Change, &["be-a"]),
                in_repos("ui", NodeKind::Change, &["fe-a"]),
            ]),
            3,
            InterfaceLanguage::English,
            &reread,
        )
        .unwrap();
        assert_eq!(
            same.blueprint.repo("fe-a").unwrap().destination.as_deref(),
            Some("main")
        );
    }

    /// c1: the repositories reach every screen in the shape the hided-ws
    /// contract names, each field it requires sent and none it lacks.
    #[test]
    fn a_missions_repositories_reach_the_wire_as_the_contract_names_them() {
        use crate::runtime::mission_landing::{LandingAction, NodeLanding};
        use crate::runtime::missions::{MissionRepoView, NodeRepoView};
        let schema: Value =
            serde_json::from_str(include_str!("../../contracts/hided-ws.schema.json")).unwrap();
        let fits = |name: &str, value: Value| {
            let def = &schema["$defs"][name];
            let properties = def["properties"].as_object().unwrap();
            let object = value.as_object().unwrap();
            for key in object.keys() {
                assert!(properties.contains_key(key), "{name} lacks {key}");
            }
            for required in def["required"].as_array().unwrap() {
                assert!(
                    object.contains_key(required.as_str().unwrap()),
                    "{name} {required}"
                );
            }
        };
        let full = MissionRepoView {
            key: "web-app".into(),
            label: "Web App".into(),
            root: "/work/Web App".into(),
            git: true,
            destination: Some("main".into()),
            workspace_id: Some("ws-2".into()),
            worked: true,
        };
        fits("missionRepo", serde_json::to_value(&full).unwrap());
        fits(
            "missionRepo",
            serde_json::to_value(MissionRepoView {
                destination: None,
                workspace_id: None,
                ..full
            })
            .unwrap(),
        );
        fits(
            "missionNodeRepo",
            serde_json::to_value(NodeRepoView {
                key: "be-a".into(),
                destination: Some("develop".into()),
                landing: Some(NodeLanding::Left {
                    action: LandingAction::Merge,
                }),
                stack: None,
            })
            .unwrap(),
        );
        fits(
            "missionPrRef",
            serde_json::to_value(RepoPr {
                repo: "fe-a".into(),
                number: 12,
            })
            .unwrap(),
        );
    }

    #[test]
    fn a_plans_path_is_read_below_its_home_or_as_written() {
        assert_eq!(
            resolve_path("/work/shop", "be-a").unwrap(),
            "/work/shop/be-a"
        );
        assert_eq!(
            resolve_path("/work/shop/be-a", "../fe-a").unwrap(),
            "/work/shop/fe-a"
        );
        assert_eq!(
            resolve_path("/work/shop", "./a/./b/").unwrap(),
            "/work/shop/a/b"
        );
        assert_eq!(resolve_path("/work/shop", "/srv/lib").unwrap(), "/srv/lib");
        assert_eq!(resolve_path("C:/work", "../lib").unwrap(), "C:/lib");
        assert_eq!(resolve_path("/work", "C:/lib").unwrap(), "C:/lib");
        assert_eq!(resolve_path("/work", "../../x"), None);
        assert!(submodule_root("/work/shop/.git/modules"));
        assert!(!submodule_root("/work/shop/be-a"));
    }
}
