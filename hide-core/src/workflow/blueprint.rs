//! The blueprint: what a plan says, and nothing a run records.

use crate::mission_criteria::CheckInput;
use crate::missions::{
    Delivery, Dependency, GateInput, MissionScope, NodeKind, Preset, Strength, Worker,
};
use crate::waits::WaitTarget;

/// A workflow's blueprint: the mission-wide choices a plan makes and its
/// nodes in plan order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Blueprint {
    pub title: String,
    pub scope: MissionScope,
    /// The branch the results go to; none for the project's default.
    pub destination: Option<String>,
    pub cap: u8,
    pub strength: Option<Strength>,
    pub github: Option<String>,
    /// The command every change node's `check` line runs.
    pub check: Option<String>,
    /// The order the plan merges in, by node key.
    pub merge_order: Vec<String>,
    /// The repositories its nodes name besides the home
    /// (`mission_repos`, PRD mission-multi-repo D-1), each with the main
    /// worktree its path named; empty for a mission working in its home
    /// alone.
    pub repos: Vec<crate::mission_repos::RepoPlan>,
    pub nodes: Vec<NodePlan>,
}

impl NodePlan {
    /// The key of the repository the node works in: its first, else the
    /// home's, which an empty list stands for (PRD mission-multi-repo D-7).
    pub fn repo_key<'a>(&'a self, home: &'a str) -> &'a str {
        self.repos.first().map_or(home, String::as_str)
    }
}

impl Blueprint {
    pub(crate) fn node(&self, key: &str) -> Option<&NodePlan> {
        self.nodes.iter().find(|node| node.key == key)
    }

    /// The repository of the table named `key`; none for the home's key.
    pub(crate) fn repo(&self, key: &str) -> Option<&crate::mission_repos::RepoPlan> {
        self.repos.iter().find(|repo| repo.key == key)
    }
}

/// One node as the plan defines it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodePlan {
    pub key: String,
    pub title: String,
    pub kind: NodeKind,
    /// A general node's preset; none on every other node.
    pub preset: Option<Preset>,
    pub depends_on: Vec<Dependency>,
    pub delivery: Option<Delivery>,
    pub worker: Option<Worker>,
    /// The keys of the repositories it works in, its first one first
    /// (`mission_repos`); empty for the mission's home.
    pub repos: Vec<String>,
    /// The words of the node's own finish lines, `c1` first.
    pub criteria: Vec<String>,
    /// The reviews and verifications other agents give.
    pub checks: Vec<CheckInput>,
    /// Where the operator looks, and when; its look is trimmed.
    pub gate: Option<GateInput>,
    pub steps: Vec<String>,
    /// What a waiting node waits on; none on any other node.
    pub wait_target: Option<WaitTarget>,
    /// When a waiting node's wait passes its deadline: from its plan's
    /// `for`, seven days when it names none, and for a node from before
    /// deadlines, seven days from the first read of a build that has them.
    pub wait_until_unix_ms: Option<u64>,
    /// The project's own issues the node works on, by number.
    pub issues: Vec<u32>,
    /// The issues of another repository it works on
    /// (`mission_issues::OtherIssue`).
    pub other_issues: Vec<crate::mission_issues::OtherIssue>,
    pub paths: Vec<String>,
    /// What the last replan changed here and why.
    pub change: Option<String>,
    /// Why the operator merges this node's pull request, when the plan says
    /// so against a scope that has the Conductor merge.
    pub operator_merge: Option<String>,
}
