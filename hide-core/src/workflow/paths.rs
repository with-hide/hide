//! The code paths a plan's nodes declare, and the rules that compare them.

use std::collections::BTreeSet;

use super::{Blueprint, NodePlan, RunSummary};
use crate::mission_repos::Repository;
use crate::missions::{Dependency, NodeKind};

/// Whether a declared path names documents only: a `*.md` or `*.pen` file
/// or the site under `site/`. Documents merge once with main right before
/// the merge (AGENTS.md, Working Beside Open Pull Requests), so they order
/// no nodes and are no overlap. It reads a [`path_key`], in lower case.
fn document_path(key: &str) -> bool {
    key.ends_with(".md") || key.ends_with(".pen") || key == "site" || key.starts_with("site/")
}

/// A path a node of the mission in `project` declares, in the one spelling
/// both path rules compare: below the project, names joined by `/` (a Windows
/// `\` too), no empty or `.` names, and a `..` taking the name before it, so
/// `./web/src/`, `web\src` and `docs/../web/src` are all `web/src`. An
/// absolute path keeps the root it starts from (`/`, a share's `//server/share`
/// or a drive's `C:`), which no `..` climbs above, and is read below the
/// project when it is inside it (`hide_platform::path::wire_relative`); one
/// outside it keeps a leading `/`, so it never meets a path of the project.
/// Letters compare in lower case: whether the project's volume tells
/// `Web/src` from `web/src` is known only on its machine, and taking them as
/// one path can only order two nodes that did not need it, never let two
/// meet at the merge. The plan keeps the path as it was written; only the
/// comparison reads this.
fn path_key(project: &str, path: &str) -> String {
    let path = path.replace('\\', "/").to_lowercase();
    let absolute = hide_platform::path::is_wire_absolute(&path);
    let (root, rest) = if let Some(rest) = path.strip_prefix("//") {
        ("//", rest)
    } else if let Some(rest) = path.strip_prefix('/') {
        ("/", rest)
    } else {
        ("", path.as_str())
    };
    // The names an absolute path's root holds: a share's server and share,
    // a drive's letter.
    let floor = match root {
        "//" => 2,
        "" if absolute => 1,
        _ => 0,
    };
    let mut names: Vec<&str> = Vec::new();
    for name in rest.split('/') {
        match name {
            "" | "." => {}
            ".." if names.len() > floor && names.last().is_some_and(|last| *last != "..") => {
                names.pop();
            }
            ".." if absolute => {}
            name => names.push(name),
        }
    }
    let key = names.join("/");
    if !absolute {
        return key;
    }
    let spelled = format!("{root}{key}");
    match hide_platform::path::wire_relative(&project.replace('\\', "/").to_lowercase(), &spelled) {
        Ok(below) => below.into_string(),
        Err(_) if spelled.starts_with('/') => spelled,
        Err(_) => format!("/{spelled}"),
    }
}

/// The code paths of `mine` that name a code path of `theirs`, hold it or
/// sit inside it, both declared in `project`; a document path is neither side
/// of one.
pub(crate) fn shared_code_paths<'a>(
    project: &'a str,
    mine: &'a [String],
    theirs: &'a [String],
) -> impl Iterator<Item = &'a String> {
    let theirs: Vec<String> = theirs
        .iter()
        .map(|path| path_key(project, path))
        .filter(|key| !document_path(key))
        .collect();
    mine.iter().filter(move |path| {
        let key = path_key(project, path);
        !document_path(&key) && theirs.iter().any(|other| overlapping(&key, other))
    })
}

/// Whether two path keys ([`path_key`]) name the same file or one holds the
/// other; the project's folder itself (`.`) holds every path in it.
fn overlapping(a: &str, b: &str) -> bool {
    // The project's folder holds a path below it, never one above it or
    // outside it (`../x`, `/elsewhere/x`).
    let inside = |key: &str| !key.starts_with('/') && key != ".." && !key.starts_with("../");
    if a.is_empty() || b.is_empty() {
        return inside(a) && inside(b);
    }
    a == b
        || a.strip_prefix(b).is_some_and(|rest| rest.starts_with('/'))
        || b.strip_prefix(a).is_some_and(|rest| rest.starts_with('/'))
}

/// Whether node `from` waits on node `to` through whole-node dependencies,
/// directly or through other nodes, each node's dependencies read through
/// `depends_on`. A finish-line dependency (`a:c1`) orders no files: the node
/// starts on a line of the other's branch, and their two pull requests still
/// meet at the merge.
pub(crate) fn waits_whole_on<'a>(
    depends_on: impl Fn(&str) -> Option<&'a [Dependency]>,
    from: &str,
    to: &str,
) -> bool {
    let mut seen = BTreeSet::new();
    let mut stack = vec![from.to_owned()];
    while let Some(key) = stack.pop() {
        let Some(dependencies) = depends_on(&key) else {
            continue;
        };
        for dependency in dependencies
            .iter()
            .filter(|dependency| dependency.line.is_none())
        {
            if dependency.node == to {
                return true;
            }
            if seen.insert(dependency.node.as_str()) {
                stack.push(dependency.node.clone());
            }
        }
    }
    false
}

/// Two change nodes not started yet that change the same code run one after
/// the other: one waits on the other through `depends_on`, or the plan is
/// refused naming both and the paths they share. Only nodes not started are
/// held to it, so a node at work, done or dropped is never refused again and
/// a replan of a running mission keeps working. Paths compare within one
/// repository, each read below it: the same path of two repositories is
/// two files (PRD mission-multi-repo D-10).
pub(super) fn check_paths_ordered(
    blueprint: &Blueprint,
    run: &RunSummary,
    repositories: &[Repository],
) -> Result<(), String> {
    let root = |node: &NodePlan| {
        super::plan::node_repository(repositories, &node.repos).map(|repo| repo.root.as_str())
    };
    let fresh: Vec<&NodePlan> = blueprint
        .nodes
        .iter()
        .filter(|node| node.kind == NodeKind::Change && !run.started(&node.key))
        .collect();
    let depends_on = |key: &str| blueprint.node(key).map(|node| node.depends_on.as_slice());
    for (index, a) in fresh.iter().enumerate() {
        for b in &fresh[index + 1..] {
            let (Some(project), true) = (root(a), root(a) == root(b)) else {
                continue;
            };
            let shared: Vec<&str> = shared_code_paths(project, &a.paths, &b.paths)
                .map(String::as_str)
                .collect();
            if shared.is_empty()
                || waits_whole_on(depends_on, &a.key, &b.key)
                || waits_whole_on(depends_on, &b.key, &a.key)
            {
                continue;
            }
            return Err(crate::coordination::refusal(
                "mission_paths_unordered",
                &format!(
                    "{} and {} both change {}; add one's key to the other's depends_on",
                    a.key,
                    b.key,
                    shared.join(", ")
                ),
            ));
        }
    }
    Ok(())
}
