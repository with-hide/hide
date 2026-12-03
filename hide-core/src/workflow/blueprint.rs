//! The blueprint: what a plan says, and nothing a run records.

use crate::mission_criteria::CheckInput;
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

    /// Whether a change node gets a `check` line: the plan names a check
    /// command, in a mission made after finish lines (`exempt` is one made
    /// before them).
    pub(crate) fn runs_check(&self, exempt: bool) -> bool {
        self.check.is_some() && !exempt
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

/// A waiting node's wait: its target, and the deadline its plan set, none
/// for a node from before deadlines until a read gives it one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WaitPlan {
    pub target: WaitTarget,
    pub until_unix_ms: Option<u64>,
}
