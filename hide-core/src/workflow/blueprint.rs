//! The blueprint: what a plan says, and nothing a run records.

use crate::mission_criteria::{CheckInput, CheckKind};
use crate::missions::{
    Delivery, Dependency, GateInput, MissionScope, NodeKind, Preset, Strength, Worker,
};
use crate::waits::WaitTarget;

/// A workflow's blueprint: the mission-wide choices a plan makes and its
/// nodes in plan order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Blueprint {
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
    pub nodes: Vec<NodePlan>,
}

impl Blueprint {
    pub(crate) fn node(&self, key: &str) -> Option<&NodePlan> {
        self.nodes.iter().find(|node| node.key == key)
    }
}

/// One node as the plan defines it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NodePlan {
    pub key: String,
    pub title: String,
    pub kind: NodeKind,
    /// A general node's preset; none on every other node.
    pub preset: Option<Preset>,
    pub depends_on: Vec<Dependency>,
    pub delivery: Option<Delivery>,
    pub worker: Option<Worker>,
    /// The words of the node's own finish lines, `c1` first.
    pub criteria: Vec<String>,
    /// The reviews and verifications other agents give.
    pub checks: Vec<CheckInput>,
    /// Where the operator looks, and when; its look is trimmed.
    pub gate: Option<GateInput>,
    pub steps: Vec<String>,
    /// What a waiting node waits on and until when.
    pub wait: Option<WaitPlan>,
    pub issues: Vec<u32>,
    pub paths: Vec<String>,
    /// What the last replan changed here and why.
    pub change: Option<String>,
    /// Why the operator merges this node's pull request, when the plan says
    /// so against a scope that has the Conductor merge.
    pub operator_merge: Option<String>,
}

impl NodePlan {
    /// Whether the plan gives the node a finish line of `key`: its own lines
    /// `c1`…, the `check` line a change node gets while the mission has a
    /// check command (`with_check`), its review and verification, and its
    /// human gate. The lines a run adds (`ci`, defects) are the run's.
    pub(crate) fn plans_line(&self, key: &str, with_check: bool) -> bool {
        let own = key
            .strip_prefix('c')
            .and_then(|at| at.parse::<usize>().ok())
            .is_some_and(|at| at >= 1 && at <= self.criteria.len() && key == format!("c{at}"));
        own || (key == "check" && with_check && self.kind == NodeKind::Change)
            || [CheckKind::Review, CheckKind::Verify]
                .into_iter()
                .any(|kind| key == kind.key() && self.checks.iter().any(|c| c.kind == kind))
            || (key == crate::mission_criteria::GATE_KEY && self.gate.is_some())
    }
}

/// A waiting node's wait: its target, and the deadline its plan set, none
/// for a node from before deadlines until a read gives it one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WaitPlan {
    pub target: WaitTarget,
    pub until_unix_ms: Option<u64>,
}

impl crate::dag::Node for NodePlan {
    fn key(&self) -> &str {
        &self.key
    }
    fn depends_on(&self) -> impl Iterator<Item = &str> {
        self.depends_on
            .iter()
            .map(|dependency| dependency.node.as_str())
    }
}
