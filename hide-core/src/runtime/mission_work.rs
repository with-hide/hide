//! Which work a finish line was recorded on (with-hide/hide#4467, #4469):
//! a worker's record is for the commit it names, else the one its folder has
//! out, and it finishes its node only while that commit is in a pull request
//! the node holds or in their base. The folder is read on its own machine
//! off the runtime's lock, before the record is made, as a plan's
//! repositories are (`Core::mission_command`); what it found is kept with
//! the node (`NodeState::line_work`), which `mission_health::evaluate`
//! reads.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{Duration, Instant};

use hide_node_link::git::GitCommand;
use hide_node_link::protocol::Call;
use serde_json::{Value, json};

use super::Runtime;
use super::mission_criteria::{Caller, merged, pull_in};
use super::mission_outside::{Main, held, resolve_mains};
use crate::delivery::Actor;
use crate::mission_criteria::{CriterionKind, CriterionState};
use crate::missions::{LineWork, Mission, MissionCommand, Node};
use crate::model::PullRequestBadge;
use crate::node_access::{LinkError, NodeLink};

/// How long a record waits for its worker's folder to be read, all of its
/// questions together.
const WORK_READ_TIME: Duration = Duration::from_secs(5);

/// The question a worker's record asks its folder's machine.
pub(crate) struct WorkAsk {
    node: Arc<dyn NodeLink>,
    folder: String,
    /// The commit the record names; none reads the folder's own.
    commit: Option<String>,
    /// The branches the node's pull requests go to.
    bases: Vec<String>,
    /// The pull requests the node holds, oldest first, each with what names
    /// its work.
    pulls: Vec<(u32, PullWork)>,
}

/// What names the work of one of a node's pull requests.
enum PullWork {
    /// Hide has read nothing of it yet, just named by its worker: its work
    /// is the worker's.
    Unread,
    /// A merged one's head alone, since its branch may carry new work after
    /// the merge, and an open one's branch too, which may be ahead of what
    /// the code host last answered.
    Read {
        head: Option<String>,
        branch: Option<String>,
    },
}

/// What a worker's folder answered: the commit the record is for, and
/// whether the node's work holds it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct RecordedWork {
    /// None when Hide could not read it.
    commit: Option<String>,
    /// The commit is in a base, so it is no work apart from the node's.
    in_base: bool,
    /// The pull request of the node that holds it.
    pr: Option<u32>,
}

impl RecordedWork {
    /// What the node keeps of it for `line`; nothing for a commit a base
    /// holds.
    pub(super) fn of_line(self, line: &str) -> Option<LineWork> {
        (!self.in_base).then(|| LineWork {
            line: line.to_owned(),
            commit: self.commit,
            pr: self.pr,
        })
    }
}

impl WorkAsk {
    pub(crate) fn read(self) -> RecordedWork {
        let until = Instant::now() + WORK_READ_TIME;
        // A question the machine did not answer, unlike one its Git refused,
        // says nothing of the commit.
        let unanswered = Cell::new(false);
        let git = |command: GitCommand| {
            crate::node_access::call_as::<String>(
                self.node.as_ref(),
                Call::Git {
                    root: self.folder.clone(),
                    command,
                },
                until.saturating_duration_since(Instant::now()),
            )
            .map_err(|error| {
                if !matches!(error, LinkError::Refused(_)) {
                    unanswered.set(true);
                }
                error.to_string()
            })
        };
        let unread = |cause: &str| {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.record_folder_unread", "cause": cause,
            }));
            RecordedWork::default()
        };
        let commit = match &self.commit {
            Some(commit) => commit.clone(),
            None => match git(GitCommand::RefCommit {
                name: "HEAD".into(),
            }) {
                Ok(head) => head.trim().to_owned(),
                Err(cause) => return unread(&cause),
            },
        };
        let holds = |branch: &str| {
            resolve_mains(&git, branch)
                .is_ok_and(|mains| held(&git, &mains, &commit).unwrap_or(false))
        };
        let at_head = |head: &String| {
            let head = Main {
                name: head.clone(),
                commit: head.clone(),
            };
            held(&git, &[head], &commit).unwrap_or(false)
        };
        let in_base = self.bases.iter().any(|base| holds(base));
        let holder = || {
            self.pulls
                .iter()
                .find(|(_, work)| match work {
                    PullWork::Unread => false,
                    PullWork::Read { head, branch } => {
                        head.as_ref().is_some_and(at_head) || branch.as_deref().is_some_and(holds)
                    }
                })
                .or_else(|| {
                    self.pulls
                        .iter()
                        .find(|(_, work)| matches!(work, PullWork::Unread))
                })
                .map(|(number, _)| *number)
        };
        let pr = if in_base { None } else { holder() };
        if !in_base && pr.is_none() && unanswered.get() {
            return unread("the folder's machine stopped answering");
        }
        RecordedWork {
            commit: Some(commit),
            in_base,
            pr,
        }
    }
}

impl Runtime {
    /// What to ask the worker's folder before `command` records a passed
    /// line of its own, taken under the lock and asked after it is released;
    /// none for any other command, a record another role makes, or a node
    /// with no pull request, whose lines alone finish it. None too when the
    /// folder or its machine cannot be reached, which the record keeps as
    /// not read.
    pub(crate) fn record_work_ask(
        &mut self,
        device: &str,
        caller: &str,
        command: &MissionCommand,
    ) -> Option<WorkAsk> {
        let MissionCommand::Record {
            mission,
            node,
            line,
            pass: true,
            commit,
            ..
        } = command
        else {
            return None;
        };
        let actor = self.command_actor(device, caller, command)?;
        let (machine, folder, bases, pulls) = {
            let ledger = self.delivery_state().ok();
            let caller = Caller::of(&actor, ledger.as_deref(), &self.missions.book.missions);
            let id = self.line_mission(&caller, mission.as_deref(), node).ok()?;
            let mission = self.missions.book.get(&id)?;
            let row = mission.node(node)?;
            let kind = row.criteria.iter().find(|kept| kept.key == *line)?.kind;
            if !judges_work(mission, row)
                || !kind.worker_answers()
                || !caller.owns(row.agent_id.as_deref())
            {
                return None;
            }
            let (machine, folder) = self.record_folder(mission, row, &actor)?;
            let (bases, pulls) = self.node_work(mission, row);
            (machine, folder, bases, pulls)
        };
        Some(WorkAsk {
            node: self.node_link(&machine).ok()?,
            folder,
            commit: commit
                .as_deref()
                .and_then(crate::mission_repos::written_commit)
                .map(|(_, commit)| commit.to_owned()),
            bases,
            pulls,
        })
    }

    /// The branches `row`'s pull requests go to and what names the work of
    /// each it holds (`WorkAsk`), a closed one left out: its work reaches
    /// nothing. A stale answer of the code host serves, and one no answer
    /// lists is read from what Hide last saw of it and the node's branch.
    fn node_work(&self, mission: &Mission, row: Node<'_>) -> (Vec<String>, Vec<(u32, PullWork)>) {
        let listed = self.mission_reads(mission).of(row);
        let mut bases: Vec<String> = mission
            .node_repository(row)
            .and_then(|repository| {
                repository
                    .destination
                    .or_else(|| self.project_default_branch(&mission.device_id, &repository.root))
            })
            .into_iter()
            .collect();
        let mut pulls = Vec::new();
        for &number in &row.prs {
            let work = match (pull_in(listed, number), row.seen(number)) {
                (Some(pull), _) => {
                    if !bases.contains(&pull.base_branch) {
                        bases.push(pull.base_branch.clone());
                    }
                    if pull.badge == PullRequestBadge::Closed {
                        continue;
                    }
                    PullWork::Read {
                        head: pull.head_oid.clone(),
                        branch: (!merged(pull)).then(|| pull.head_branch.clone()),
                    }
                }
                (None, Some(seen)) if seen.closed => continue,
                (None, Some(seen)) => PullWork::Read {
                    head: seen.head.clone(),
                    branch: row.branch.clone().filter(|_| !seen.merged),
                },
                (None, None) => PullWork::Unread,
            };
            pulls.push((number, work));
        }
        (bases, pulls)
    }

    /// The machine and folder a record `actor` makes on `row` is for: its
    /// pane's checkout, or, for a Hide Bot thread Conductor, which has no
    /// pane, the folder its mission works in (PRD bot-thread-conductor
    /// D-20). A node of another repository than that folder's is recorded in
    /// that repository: a checkout of it where the pane is, else its main
    /// worktree on the mission's machine (PRD mission-multi-repo D-16,
    /// review S9). None when Hide lists no checkout for the pane.
    pub(super) fn record_folder(
        &self,
        mission: &Mission,
        row: Node<'_>,
        actor: &Actor,
    ) -> Option<(String, String)> {
        let folder = match actor.desk_thread_number() {
            Some(_) => mission.checkout_path.clone(),
            None => self
                .pane_checkout(&actor.device_id, &actor.pane_id)
                .map(|checkout| checkout.path.clone())?,
        };
        Some(
            match mission
                .node_repository(row)
                .filter(|repository| repository.git && repository.root != mission.project)
            {
                Some(repository)
                    if self
                        .catalog_project_of(&actor.device_id, &folder)
                        .is_none_or(|project| project.root_path != repository.root)
                        && (actor.device_id == mission.device_id
                            || actor.desk_thread_number().is_some()) =>
                {
                    (mission.device_id.clone(), repository.root)
                }
                _ => (actor.device_id.clone(), folder),
            },
        )
    }

    /// Why line `key` of `node`, recorded as passed, does not count now, as
    /// the record's own answer says it (with-hide/hide#4469): the commit it
    /// was recorded for, the one it is judged by and what to do. None for a
    /// line that counts.
    pub(super) fn not_counted(&self, mission: &str, node: &str, key: &str) -> Option<Value> {
        let mission = self.missions.book.get(mission)?;
        let row = mission.node(node)?;
        let line = row.criteria.iter().find(|line| line.key == key)?;
        if mission.exempt || line.state != CriterionState::Pass || !line.kind.worker_answers() {
            return None;
        }
        let listed = self.mission_pulls(mission).of(row);
        let current = row.current_pr();
        let pull = current.and_then(|number| pull_in(listed, number));
        let head = pull
            .and_then(|pull| pull.head_oid.clone())
            .or_else(|| row.seen(current?)?.head.clone());
        let number = current.unwrap_or_default();
        let answer = |commit: Option<&str>, judged_by: Option<&str>, next: String| json!({"line": key, "commit": commit, "judged_by": judged_by, "next_action": next});
        if line.kind == CriterionKind::Check
            && self.node_unmet(mission, row).iter().any(|open| open == key)
        {
            let commit = line.commit.as_deref();
            let named = commit.unwrap_or("the commit you checked");
            if current.is_none() {
                let folder = self.node_head(mission, &row, listed);
                let next = match &folder {
                    Some(_) => format!(
                        "The line counts while the checkout you record from has {named} out: record it from a pane in the checkout the check ran in"
                    ),
                    None => "Hide cannot read the commit your checkout has out now; the line counts once it reads it there, with nothing to record again".to_owned(),
                };
                return Some(answer(commit, folder.as_deref(), next));
            }
            let next = if pull.is_some_and(merged) {
                format!(
                    "#{number} merged at another commit: run the check on that one and record it, or have your Conductor skip the line"
                )
            } else {
                format!(
                    "The line counts once Hide reads #{number} at {named}: push that commit if you have not, and nothing has to be recorded again"
                )
            };
            return Some(answer(commit, head.as_deref(), next));
        }
        let apart = row.apart().find(|work| work.line == key)?;
        let next = match &apart.commit {
            Some(commit) => format!(
                "The line passes, but Hide does not finish the node on it: {commit} is in none of the pull requests the node holds. Attach the one that carries it with hide mission node {node} --pr <n>, and nothing has to be recorded again"
            ),
            None => "The line passes, but Hide does not finish the node on it, since it could not read the commit your checkout has out: record it again once the checkout reads, or have your Conductor set the node".to_owned(),
        };
        Some(answer(apart.commit.as_deref(), head.as_deref(), next))
    }
}

/// Whether the work `row`'s lines are recorded on decides that Hide may
/// finish it: a node with a pull request, in a mission with finish lines.
pub(super) fn judges_work(mission: &Mission, row: Node<'_>) -> bool {
    !mission.exempt && !row.prs.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn git(root: &Path, args: &[&str]) -> String {
        hide_host::worktrees::git(root, args)
            .unwrap_or_else(|error| panic!("git {args:?}: {error}"))
            .trim()
            .to_owned()
    }

    fn commit(root: &Path, name: &str) -> String {
        std::fs::write(root.join(name), name).unwrap();
        git(root, &["add", "-A"]);
        git(
            root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-qm",
                name,
            ],
        );
        git(root, &["rev-parse", "HEAD"])
    }

    /// The folder's own Git says whose work a commit is: a commit of a pull
    /// request's branch, an earlier one of a head that moved on, a commit
    /// the base holds, and new work, on the merged branch itself or on
    /// another, that nothing of the node holds.
    #[test]
    fn a_folder_answers_which_of_the_nodes_pull_requests_holds_its_commit() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        git(root, &["init", "-q", "-b", "main"]);
        commit(root, "start");
        git(root, &["switch", "-qc", "feat/one"]);
        let early = commit(root, "early");
        let merged = commit(root, "one");
        git(root, &["switch", "-qc", "feat/two", "main"]);
        commit(root, "two-pushed");
        let two_listed = git(root, &["rev-parse", "HEAD"]);
        let two = commit(root, "two");
        // #1 merged at its head (a squash, so main holds none of it); #2 is
        // open and its branch is a commit past the code host's answer.
        let at = |head: Option<&str>, branch: Option<&str>| PullWork::Read {
            head: head.map(str::to_owned),
            branch: branch.map(str::to_owned),
        };
        let ask = |named: Option<&str>| {
            WorkAsk {
                node: Arc::new(hide_node::Local::of_process()),
                folder: root.to_string_lossy().into_owned(),
                commit: named.map(str::to_owned),
                bases: vec!["main".into()],
                pulls: vec![
                    (1, at(Some(&merged), None)),
                    (2, at(Some(&two_listed), Some("feat/two"))),
                    // Merged with a head its host did not name: it holds
                    // nothing, unlike one not read yet.
                    (3, at(None, None)),
                ],
            }
            .read()
        };
        let found = |commit: &str, in_base, pr| RecordedWork {
            commit: Some(commit.to_owned()),
            in_base,
            pr,
        };
        assert_eq!(ask(None), found(&two, false, Some(2)));
        assert_eq!(ask(Some(&early)), found(&early, false, Some(1)));
        // The pane's folder stays elsewhere; the named commit is judged.
        assert_eq!(
            ask(Some(&merged[..10])),
            found(&merged[..10], false, Some(1))
        );
        git(root, &["switch", "-q", "--detach", "main"]);
        let start = git(root, &["rev-parse", "HEAD"]);
        assert_eq!(ask(None), found(&start, true, None));
        git(root, &["switch", "-q", "feat/one"]);
        let after = commit(root, "after");
        assert_eq!(ask(None), found(&after, false, None));
        git(root, &["switch", "-qc", "feat/three", "main"]);
        let three = commit(root, "three");
        assert_eq!(ask(None), found(&three, false, None));

        let gone = WorkAsk {
            node: Arc::new(hide_node::Local::of_process()),
            folder: root.join("gone").to_string_lossy().into_owned(),
            commit: None,
            bases: vec!["main".into()],
            pulls: vec![(1, at(Some(&merged), None))],
        };
        assert_eq!(gone.read(), RecordedWork::default());

        // The machine goes away after it named the commit: not read, never
        // "in none of them"; one just named and not read yet holds it.
        struct Leaves;
        impl NodeLink for Leaves {
            fn call(
                &self,
                call: Call,
                _: Duration,
            ) -> Result<crate::node_access::LinkAnswer, LinkError> {
                match call {
                    Call::Git {
                        command: GitCommand::RefCommit { name },
                        ..
                    } if name == "HEAD" => Ok(crate::node_access::LinkAnswer::Parsed(json!(
                        "f".repeat(40)
                    ))),
                    _ => Err(LinkError::NotConnected("gone".into())),
                }
            }
        }
        let left = |pulls| {
            WorkAsk {
                node: Arc::new(Leaves),
                folder: "/anywhere".into(),
                commit: None,
                bases: vec!["main".into()],
                pulls,
            }
            .read()
        };
        assert_eq!(
            left(vec![(1, at(Some(&merged), None))]),
            RecordedWork::default()
        );
        assert_eq!(left(vec![(8, PullWork::Unread)]).pr, Some(8));
    }
}
