//! Whether a mission's work reached main and what is left before it (PRD
//! mission-map-git-criteria B17, B18, B27; software-factory-conductor B41):
//! the one place that decides it. A waiting mission's close and the map's
//! view both read `node_landing`, so the card's `머지 남음` or `합치기 남음`,
//! the 내 차례 merge order and the close Hide makes itself cannot disagree.
//!
//! What it reads is the record only: a pull request's state as GitHub last
//! answered it (`pr_seen`), and a direct change's branch as Hide last read it
//! in main (`in_main`), which `mission_outside` reads off the lock.

#[cfg(test)]
use schemars::JsonSchema;
use serde::Serialize;

use crate::missions::{Delivery, Mission, MissionStatus, Node, NodeKind, NodeState, NodeStatus};

/// Where a node's work is on its way to main; none for a node that never
/// goes there (research, a verify node, a change with no pull request or
/// branch to follow), one not done, and a pull request closed unmerged.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "state", rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionLanding"))]
pub enum NodeLanding {
    /// In main, and how Hide knows.
    Landed { proof: LandingProof },
    /// Waits on the operator's merge of its pull request or join of its
    /// branch.
    Left { action: LandingAction },
    /// The mission waits on it, but Hide has not read where it is: a pull
    /// request GitHub never answered for, or a branch a read could not see
    /// or that the node does not name. The reason is in the diagnostic log.
    Unread { action: LandingAction },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum LandingProof {
    /// GitHub answered its pull request merged.
    Merged,
    /// Hide read the node's branch in main at this commit (B17 `→ main
    /// <sha7>`).
    InMain { commit: String },
    /// An outside node is done only once its pull request or branch reached
    /// main (B19).
    Outside,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionLandingAction"))]
pub enum LandingAction {
    Merge,
    Join,
}

/// Who merges a node's pull request and where that merge stands (PRD
/// mission-destination D-10, D-11, D-35, D-45): the person before the
/// card's destination and its `머지할 차례` band (D-53), and what the
/// operator's turn reads. Only for a change delivered by pull request.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNodeMerge"))]
pub struct NodeMerge {
    pub by: MergeBy,
    /// Why the plan has the operator merge this node; none when the
    /// mission's scope decides who merges it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub state: MergeStep,
    /// Still-open held PRs in held order, from the same read as landing,
    /// by number: a summary of `pulls` a phone app from before it reads.
    pub prs: Vec<u32>,
    /// The same pull requests with their repositories (PRD
    /// mission-multi-repo D-7), which every screen reads as the authority.
    pub pulls: Vec<crate::mission_repos::RepoPr>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionMergeBy"))]
pub enum MergeBy {
    Operator,
    Conductor,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "MissionMergeStep"))]
pub enum MergeStep {
    /// Not merged, and not the operator's to do now.
    Ahead,
    /// The operator's turn: a node the plan gave the operator is done, its
    /// pull request ready as GitHub last answered and not merged, in a
    /// mission still open. A node the scope gives the operator is never
    /// due: the operator chose to merge them all after the report (D-35).
    Due,
    /// GitHub answered its pull request merged.
    Merged,
}

/// Who merges `node` of `mission` and where it stands; `ready` is whether
/// every pull request it holds that is not closed is ready to merge as
/// GitHub last answered (`mission_health::merge_ready`). None for a node that
/// merges nothing of the mission's: research, verify, an outside node and
/// a `direct` change.
pub(super) fn node_merge(mission: &Mission, node: Node<'_>, ready: bool) -> Option<NodeMerge> {
    if node.plan.kind != NodeKind::Change || node.plan.delivery != Some(Delivery::Pr) {
        return None;
    }
    let by = if mission.operator_merges(node) {
        MergeBy::Operator
    } else {
        MergeBy::Conductor
    };
    let why = node.plan.operator_merge.clone();
    let state = match pull_state(node) {
        Some(PullState::Merged) => MergeStep::Merged,
        Some(PullState::Open)
            if why.is_some()
                && ready
                && node.status == NodeStatus::Done
                && merges_after_other(mission, node).is_none()
                && matches!(
                    mission.status,
                    MissionStatus::Running | MissionStatus::MergeWait
                ) =>
        {
            MergeStep::Due
        }
        _ => MergeStep::Ahead,
    };
    let repo = node_repo_key(mission, node);
    Some(NodeMerge {
        by,
        why,
        state,
        prs: open_pulls(node.state).collect(),
        pulls: open_pulls(node.state)
            .map(|number| crate::mission_repos::RepoPr {
                repo: repo.clone(),
                number,
            })
            .collect(),
    })
}

/// The key of the repository `node` works in, its first (D-4, D-19).
pub(super) fn node_repo_key(mission: &Mission, node: Node<'_>) -> String {
    node.plan.repo_key(&mission.home_key()).to_owned()
}

/// Held PRs GitHub last read open. Unknown PRs are not evidence of an
/// open merge; settled PRs stay in the history but never in a merge turn.
pub(super) fn open_pulls(node: &NodeState) -> impl Iterator<Item = u32> + '_ {
    node.prs.iter().copied().filter(|number| {
        node.seen(*number)
            .is_some_and(|seen| !seen.merged && !seen.closed)
    })
}

/// A change that reaches main as its branch, with no pull request.
pub(super) fn lands_by_branch(node: Node<'_>) -> bool {
    node.plan.kind == NodeKind::Change
        && node.plan.delivery == Some(Delivery::Direct)
        && node.prs.is_empty()
}

/// A done direct change whose branch Hide reads for main: while its mission
/// runs or waits on its merges, read again on every read, since its branch
/// can move on after it was seen in main (B17, B18).
pub(super) fn reads_branch(status: MissionStatus, node: Node<'_>) -> bool {
    matches!(status, MissionStatus::Running | MissionStatus::MergeWait)
        && lands_by_branch(node)
        && node.status == NodeStatus::Done
}

/// Where a node's pull request is, as GitHub last answered for it
/// (`pr_seen`): the one reading both the close and the view use.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PullState {
    Merged,
    Closed,
    Open,
    /// GitHub never answered for it.
    Unread,
}

/// The node's pull requests taken together (D-10): open while any is open,
/// unread while any GitHub never answered, merged once each is settled and
/// one is merged, and closed only when every one closed without its merge.
fn pull_state(node: Node<'_>) -> Option<PullState> {
    let states: Vec<PullState> = node
        .prs
        .iter()
        .map(|number| match node.seen(*number) {
            Some(seen) if seen.merged => PullState::Merged,
            Some(seen) if seen.closed => PullState::Closed,
            Some(_) => PullState::Open,
            None => PullState::Unread,
        })
        .collect();
    [
        PullState::Open,
        PullState::Unread,
        PullState::Merged,
        PullState::Closed,
    ]
    .into_iter()
    .find(|state| states.contains(state))
}

/// The commit Hide read in main for the branch the node names now, while
/// that read stands.
fn in_main(node: &NodeState) -> Option<&str> {
    node.in_main
        .as_ref()
        .filter(|landed| node.branch.as_deref() == Some(landed.branch.as_str()))
        .map(|landed| landed.commit.as_str())
}

/// Where `node` of `mission` is on its way to main. `unread` is whether the
/// last read of its branch could not answer, which only tells a wait Hide
/// cannot see apart from one it can.
///
/// A commit the Conductor recorded (`commit`) is the node's shown result,
/// not proof: a mission waits until Hide reads the branch in main itself.
/// A pull request that is not merged is left for a mission at any state
/// but cancelled, and a branch only while it is read.
pub(super) fn node_landing(mission: &Mission, node: Node<'_>, unread: bool) -> Option<NodeLanding> {
    if node.status != NodeStatus::Done {
        return None;
    }
    match node.plan.kind {
        // A met wait on a pull request or a branch is that work in main; a
        // wait on CI, a mission or a node lands nothing (PRD core-wait D-04).
        NodeKind::Wait => {
            return matches!(
                node.plan.wait_target,
                Some(crate::waits::WaitTarget::Pr(_) | crate::waits::WaitTarget::Branch(_))
            )
            .then_some(NodeLanding::Landed {
                proof: LandingProof::Outside,
            });
        }
        NodeKind::Change => {}
        NodeKind::General => return None,
    }
    if let Some(pull) = pull_state(node) {
        let action = LandingAction::Merge;
        return match pull {
            PullState::Merged => Some(NodeLanding::Landed {
                proof: LandingProof::Merged,
            }),
            PullState::Closed => None,
            _ if mission.status == MissionStatus::Cancelled => None,
            PullState::Open => Some(NodeLanding::Left { action }),
            PullState::Unread => Some(NodeLanding::Unread { action }),
        };
    }
    if !lands_by_branch(node) {
        return None;
    }
    if let Some(commit) = in_main(node.state) {
        return Some(NodeLanding::Landed {
            proof: LandingProof::InMain {
                commit: commit.to_owned(),
            },
        });
    }
    if !reads_branch(mission.status, node) {
        return None;
    }
    let action = LandingAction::Join;
    Some(if unread || node.branch.is_none() {
        NodeLanding::Unread { action }
    } else {
        NodeLanding::Left { action }
    })
}

/// Whether a mission waiting on its merges must still wait on `node` (B18,
/// B41): its pull request until GitHub answers it merged or closed, a
/// direct change until its branch is read in main. This holds for a node in
/// any state but dropped, apart from what the map shows for it
/// (`node_landing`, done nodes only): a mission from before criteria is
/// closed without the gate that refuses unfinished nodes (`close_held`), so
/// its unfinished pull request still keeps it waiting here.
fn holds_close(node: Node<'_>) -> bool {
    if node.status == NodeStatus::Dropped {
        return false;
    }
    match pull_state(node) {
        Some(pull) => !matches!(pull, PullState::Merged | PullState::Closed),
        None => lands_by_branch(node) && in_main(node.state).is_none(),
    }
}

/// The node `node` stacks on (`Mission::stacks_on`) while that one's work
/// has not reached main: its pull request merges first, and `node`'s waits.
/// None once the lower pull request merged or its branch is read in main;
/// the stack's own rules move what is left (`stack_waiting`, the merge into
/// the one above, `hide mission help`).
pub(crate) fn stacked_below<'a>(mission: &'a Mission, node: Node<'_>) -> Option<Node<'a>> {
    mission.stacks_on(node).filter(|lower| unlanded(*lower))
}

/// The node `node` merges after (`Mission::merges_after`), in any
/// repository, while that one's work has not reached main: `node` waits on
/// its merge first (PRD mission-multi-repo D-8, B-9).
pub(crate) fn merges_after_below<'a>(mission: &'a Mission, node: Node<'_>) -> Option<Node<'a>> {
    mission.merges_after(node).filter(|lower| unlanded(*lower))
}

/// The node of another repository `node` merges after, while that one's
/// work has not reached main, its pull request not opened yet included:
/// `node` may start and open its own (B-9), but is not ready, not finished
/// on its readiness and not the operator's merge turn until that one's is
/// in (PRD mission-multi-repo D-8, review S4). A node stacked on its own
/// repository's keeps the stack's rules.
pub(crate) fn merges_after_other<'a>(mission: &'a Mission, node: Node<'_>) -> Option<Node<'a>> {
    if mission.stacks_on(node).is_some() {
        return None;
    }
    merges_after_below(mission, node)
}

/// Whether `node`'s work has not reached main: its pull request not merged
/// and its branch not read there.
fn unlanded(node: Node<'_>) -> bool {
    pull_state(node) != Some(PullState::Merged) && in_main(node.state).is_none()
}

/// Where a stacked node starts and what its pull request is based on: the
/// node below (`stacked_below`), its branch and its current pull request,
/// which `hide mission show` and the map name.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "MissionNodeStack"))]
pub struct NodeStack {
    pub on: String,
    /// The branch the stacked node starts from and its pull request's base;
    /// none until the node below names one.
    pub branch: Option<String>,
    pub pr: Option<u32>,
}

pub(super) fn node_stack(mission: &Mission, node: Node<'_>) -> Option<NodeStack> {
    stacked_below(mission, node).map(|lower| NodeStack {
        on: lower.key.clone(),
        branch: lower.branch.clone(),
        pr: lower.current_pr(),
    })
}

/// Every pull request the mission still stands behind is merged or closed,
/// and every direct change's branch is in main.
pub(super) fn stack_settled(mission: &Mission) -> bool {
    !mission.nodes().any(holds_close)
}

/// The pull requests of a stack still waiting on the one below: those based
/// on another and not merged or closed as GitHub last answered, of nodes
/// still in the plan (the map's `스택 머지 대기`).
pub(super) fn stack_waiting(mission: &Mission) -> u32 {
    let waiting = mission
        .nodes()
        .filter(|node| {
            node.base_pr.is_some()
                && node.status != NodeStatus::Dropped
                && matches!(pull_state(*node), Some(PullState::Open | PullState::Unread))
        })
        .count();
    u32::try_from(waiting).unwrap_or(u32::MAX)
}

/// The nodes left for the operator to merge or join, by key, in the order
/// the Conductor gave (B18, B25): the plan's merge order first, then any
/// other, in plan order.
pub(super) fn landing_order(
    mission: &Mission,
    landing: impl Fn(Node<'_>) -> Option<NodeLanding>,
) -> Vec<String> {
    let at = |key: &str| {
        mission
            .blueprint
            .merge_order
            .iter()
            .position(|named| named == key)
            .unwrap_or(mission.blueprint.merge_order.len())
    };
    let mut left: Vec<Node<'_>> = plan_order(mission)
        .into_iter()
        .filter(|node| matches!(landing(*node), Some(NodeLanding::Left { .. })))
        .collect();
    // A stable sort keeps plan order among nodes the merge order does not name.
    left.sort_by_key(|node| at(&node.key));
    left.into_iter().map(|node| node.key.clone()).collect()
}

/// The nodes top down by what they wait on, then as the plan lists them, as
/// the map lays them out (B17). A plan has no cycle (`mission_dependency_cycle`).
fn plan_order(mission: &Mission) -> Vec<Node<'_>> {
    fn depth<'a>(
        mission: &'a Mission,
        node: Node<'a>,
        known: &mut std::collections::HashMap<&'a str, usize>,
    ) -> usize {
        if let Some(depth) = known.get(node.plan.key.as_str()) {
            return *depth;
        }
        // Marked before its dependencies are read, so a cycle in a record
        // written by hand ends rather than recursing.
        known.insert(node.plan.key.as_str(), 0);
        let found = node
            .plan
            .depends_on
            .iter()
            .filter_map(|dependency| mission.node(&dependency.node))
            .map(|dep| depth(mission, dep, known) + 1)
            .max()
            .unwrap_or(0);
        known.insert(node.plan.key.as_str(), found);
        found
    }
    let mut known = std::collections::HashMap::new();
    let mut ordered: Vec<(usize, Node<'_>)> = mission
        .nodes()
        .map(|node| (depth(mission, node, &mut known), node))
        .collect();
    ordered.sort_by_key(|(depth, _)| *depth);
    ordered.into_iter().map(|(_, node)| node).collect()
}
