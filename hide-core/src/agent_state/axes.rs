//! Lifecycle, completion, read and ownership axes, including lineage.
use super::turn::{AgentGroup, derive_from_axes, sort_agents};
use crate::labels::analysis::LabelEnd;
use crate::model::{AgentWait, PaneReadRecord, SidebarAgentSnapshot};
use crate::sidebar::SessionAgentPayload;
use hide_node_link::panes::HookTurn;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What an agent needs from the operator.
///
/// A question is the core label's verdict on the agent's last message;
/// the engine's `blocked` lifecycle is an approval. `Error` is the label's block
/// (`end: blocked`): the agent stopped and named what stopped it, which is
/// the operator's to clear. It keeps the wire name it had when it was a
/// failure, so every consumer of the value reads one meaning, and it is not
/// the engine's `blocked` lifecycle. Whether the operator has read any of them is
/// Hide's own judgment (`apply_read_state`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentDemand {
    Error,
    Question,
    Approval,
    None,
}

impl AgentDemand {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Question => "question",
            Self::Approval => "approval",
            Self::None => "none",
        }
    }
}

/// Whether an agent is running.
///
/// The engine's `done` and `idle` are the same underlying stopped state. Completion
/// is recorded on its own axis; the engine's tab-scoped seen judgment never becomes
/// Hide's pane-level read state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentActivity {
    Working,
    Stopped,
    Unknown,
}

impl AgentActivity {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }
}

/// Who the row belongs to, as the grouping rule needs to know it.
///
/// The distinction exists because delegation is only real if the operator
/// stops being called for the delegated work. A child's question, approval,
/// error or completion is the parent's problem: it shows on the parent's
/// badge, turns the parent's row unread, and never raises the operator's own
/// attention groups (PRD B15, B16, D-35, D-38). There is no clock that hands
/// a child back: the parent is asked for its status, not the child.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ownership {
    /// The operator's own work: a lineage root, or an orphan whose parent is
    /// gone.
    Operator,
    /// Delegated work. Its demands stay with its parent.
    Delegated,
    /// Work Hide AI started for a screen that owns it, its home (PRD
    /// hide-ai-work-home D-13). The row stays in the agent data, so links,
    /// search, tabs and the phone still reach it, but it belongs to no
    /// operator list: it reaches Needs You on the operator's turn alone, and
    /// is Seen otherwise, never Working or Done. `operator_turn` is the
    /// home's own turn (a pull request to review, a failed check), beside
    /// the agent's own demand, which every row carries.
    HideAi {
        operator_turn: bool,
        /// A View the agent opened calls the operator, as on their own row
        /// (`TaskHome::calls_on_look`, PRD automations B15).
        look_calls: bool,
    },
    /// Work an external tool started and keeps (PRD hide-external-control
    /// D-09): a root whose `tool` mark says its connection stands at Act.
    /// Unlike Hide AI's, the agent's own question, approval or block does
    /// not call the operator, since the tool reads and answers its agent
    /// itself (D-09, B28); only a View the agent opened for the operator
    /// does, and a person's turn, as on every root (B29). It is Seen
    /// otherwise, never Working or Done.
    Tool,
}

/// Names each fork's source (`SidebarAgentSnapshot::forked_from`). A fork is
/// the operator's root, so its source is provenance that no ownership,
/// grouping, unread or close rule reads. The source is named only while its
/// pane still hosts the session the fork was made from, as a parent is.
fn apply_fork_sources(agents: &mut [SidebarAgentSnapshot], by_pane: &BTreeMap<String, usize>) {
    for index in 0..agents.len() {
        let Some((pane, session)) = agents[index].declared_fork.clone() else {
            agents[index].forked_from = None;
            continue;
        };
        let source = by_pane.get(&pane).copied().filter(|&source| {
            source != index
                && crate::engine::tokens::session_holds(
                    session.as_deref(),
                    agents[source].lineage_session.as_deref(),
                )
        });
        agents[index].forked_from = Some(crate::model::ForkSourceSnapshot {
            pane_id: source.map(|_| pane),
            label: source.map(|source| agents[source].identity_label.clone()),
        });
    }
}

/// Adds a tree view without reordering, duplicating, or changing the axes of
/// the canonical agent list. Child ordering belongs to this view alone.
/// Missing and cyclic parent references are visible orphan roots, so malformed
/// external lineage cannot hide an agent or recurse forever.
///
/// The same walk that finds each row's ancestors also hands the row's own
/// state up to every one of them, so the descendant badge and the descendant
/// signals the read record compares are derived on this pass and nowhere
/// else (PRD B3, B4, B5, D-05).
pub fn apply_lineage(
    agents: &mut [SidebarAgentSnapshot],
    workspaces: &[crate::model::WorkspaceSnapshot],
    expanded: &[String],
) {
    let by_pane = agents
        .iter()
        .enumerate()
        .map(|(index, agent)| (agent.pane_id.clone(), index))
        .collect::<BTreeMap<_, _>>();
    let checkouts = workspaces
        .iter()
        .flat_map(|workspace| &workspace.checkouts)
        .flat_map(|checkout| {
            checkout
                .tabs
                .iter()
                .flat_map(|tab| &tab.panes)
                // The sidebar names a checkout by its branch, and so does the
                // badge: a device checkout's label is its folder until its
                // worktree facts arrive, and they bring only the branch.
                .map(move |pane| {
                    let name = checkout.branch.as_ref().unwrap_or(&checkout.label);
                    (pane.id.as_str(), (checkout.id.clone(), name.clone()))
                })
        })
        .collect::<BTreeMap<_, _>>();
    apply_fork_sources(agents, &by_pane);
    let mut parents = agents
        .iter()
        .map(|agent| {
            agent
                .spawned_from_pane_id
                .as_ref()
                .and_then(|pane| by_pane.get(pane))
                .copied()
        })
        .collect::<Vec<_>>();
    // A declaration names a pane, and a pane outlives the agent it hosted: it
    // holds only while that pane still reports the session the declaration
    // was written for. One that moved on is no declaration at all - not a
    // line, not an orphan's hint - so its child is a root and the pane's new
    // agent adopts nobody (the child's own session was checked in `wire.rs`).
    for index in 0..agents.len() {
        let Some(parent) = parents[index] else {
            continue;
        };
        if !crate::engine::tokens::session_holds(
            agents[index].declared_parent_session.as_deref(),
            agents[parent].lineage_session.as_deref(),
        ) {
            parents[index] = None;
            agents[index].spawned_from_pane_id = None;
        }
    }
    // Walk parent chains iteratively: depth is data, never a recursion limit.
    let original_parents = parents.clone();
    for index in 0..agents.len() {
        let mut visited = std::collections::BTreeSet::new();
        let mut cursor = Some(index);
        while let Some(node) = cursor {
            if !visited.insert(node) {
                // Break only cycle members; descendants retain valid nesting.
                let mut cycle = node;
                loop {
                    parents[cycle] = None;
                    cycle = original_parents[cycle].expect("cycle has a parent");
                    if cycle == node {
                        break;
                    }
                }
                break;
            }
            cursor = original_parents[node];
        }
    }
    let mut children = vec![Vec::new(); agents.len()];
    for (index, parent) in parents.iter().enumerate() {
        if let Some(parent) = parent {
            children[*parent].push(index);
        }
    }
    for list in &mut children {
        list.sort_by(|left, right| {
            agents[*right]
                .last_activity
                .cmp(&agents[*left].last_activity)
        });
    }
    let close_descendants = close_order(&children, &parents);
    // Walk each row to its root, remembering the way, so the breadcrumb is
    // the same walk the depth already costs rather than a second traversal.
    // The same ancestors hear what this row is doing below, before the rows
    // are written, so an ancestor that comes earlier in the list has heard
    // from every descendant by then. A closed pane is no longer a row, so it
    // drops out of every count on the next projection (PRD D-12).
    let mut ancestry = Vec::with_capacity(agents.len());
    for index in 0..agents.len() {
        let mut ancestors = Vec::new();
        let mut root = index;
        while let Some(parent) = parents[root] {
            ancestors.push(parent);
            root = parent;
        }
        ancestry.push((ancestors, root));
    }
    // What moves on below each row: a descendant working, or stopped on a
    // background task its session proves or on its pull request's running
    // checks. A reply wait is decided from this
    // and is not part of it, so two rows that wait on each other's answer
    // never hold each other up.
    let mut progress_below = vec![false; agents.len()];
    for (index, agent) in agents.iter().enumerate() {
        if progressing(agent) {
            for ancestor in &ancestry[index].0 {
                progress_below[*ancestor] = true;
            }
        }
    }
    let replies = agents
        .iter()
        .map(|agent| {
            agent
                .awaited_replies
                .iter()
                .filter(|reply| {
                    by_pane.get(&reply.recipient_pane_id).is_some_and(|&to| {
                        answer_in_progress(reply, &agents[to], progress_below[to])
                    })
                })
                .count()
        })
        .collect::<Vec<_>>();
    let own_waits = agents
        .iter()
        .zip(&replies)
        .map(|(agent, replies)| own_wait(agent, *replies > 0, false))
        .collect::<Vec<_>>();
    let mut descendant_counts =
        vec![crate::model::DescendantCountsSnapshot::default(); agents.len()];
    let mut direct_child_counts = descendant_counts.clone();
    let mut descendant_signals = vec![BTreeSet::new(); agents.len()];
    for (index, agent) in agents.iter().enumerate() {
        let state = descendant_state(agent, own_waits[index]);
        if let Some(parent) = parents[index] {
            state.count_into(&mut direct_child_counts[parent]);
        }
        let signals = descendant_signals_of(agent);
        for ancestor in &ancestry[index].0 {
            state.count_into(&mut descendant_counts[*ancestor]);
            descendant_signals[*ancestor].extend(signals.iter().cloned());
        }
    }
    for index in 0..agents.len() {
        let (mut ancestors, root) = std::mem::take(&mut ancestry[index]);
        let depth = ancestors.len();
        ancestors.reverse();
        let path = ancestors
            .iter()
            .map(|ancestor| agents[*ancestor].pane_id.clone())
            .collect::<Vec<_>>();
        let siblings = parents[index]
            .map(|parent| {
                children[parent]
                    .iter()
                    .map(|sibling| agents[*sibling].pane_id.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let parent_pane_id = parents[index].map(|parent| agents[parent].pane_id.clone());
        // Where this row came from, for a row whose parent is not drawn above
        // it. The name is the parent agent's when Hide can still see that
        // agent; a pane id is not a name and is never shown as one, because
        // the operator cannot act on an internal id (design principle 10).
        //
        // When it cannot, the line says only that. Hide knows the pane and
        // knows no agent is listed there - not that the agent ended, which
        // is equally consistent with a pane outside this list. Saying
        // "ended" would be a claim the projection cannot make.
        let spawned_from = agents[index].spawned_from_pane_id.clone();
        let spawn_parent = spawned_from
            .as_ref()
            .and_then(|pane| by_pane.get(pane))
            .map(|parent| agents[*parent].identity_label.clone());
        let hint = spawned_from.as_ref().map(|_| match &spawn_parent {
            Some(name) => format!("↳ from {name}"),
            None => "↳ from an agent Hide can't see".to_owned(),
        });
        let orphan = agents[index].spawned_from_pane_id.is_some() && parents[index].is_none();
        let own_checkout = checkouts.get(agents[index].pane_id.as_str());
        let parent_checkout =
            parents[index].and_then(|parent| checkouts.get(agents[parent].pane_id.as_str()));
        let badge = own_checkout
            .filter(|own| parent_checkout.is_some_and(|parent| own.0 != parent.0))
            .map(|(_, label)| label.clone());
        let root_checkout = checkouts
            .get(agents[root].pane_id.as_str())
            .map(|(id, _)| id.clone());
        let child_ids = children[index]
            .iter()
            .map(|child| agents[*child].pane_id.clone())
            .collect();
        let close_ids = close_descendants[index]
            .iter()
            .map(|descendant| agents[*descendant].pane_id.clone())
            .collect();
        let rests = rests_on_work(
            &agents[index],
            replies[index] > 0,
            depth == 0 && progress_below[index],
        );
        let agent = &mut agents[index];
        // Ownership is the depth and nothing else. An orphan resolved to no
        // parent, so it is a root here and the dimming lifts with it.
        agent.delegated = depth > 0;
        agent.lineage_parent_pane_id = parent_pane_id;
        agent.lineage_path_pane_ids = path;
        agent.lineage_sibling_pane_ids = siblings;
        agent.lineage_depth = depth;
        agent.lineage_child_pane_ids = child_ids;
        agent.close_descendant_pane_ids = close_ids;
        agent.lineage_root_checkout_id = root_checkout;
        agent.lineage_worktree_badge = badge;
        agent.lineage_orphan = orphan;
        agent.lineage_hint = orphan.then(|| hint.clone()).flatten();
        agent.raised_hint = hint;
        // The pane the line points at, so the shell can offer the jump rather
        // than printing a dead end. Only set while that pane still holds an
        // agent Hide can name; an ended one is text and nothing more.
        agent.spawn_origin_pane_id = spawn_parent.and(spawned_from);
        // Folded is the default: a row with descendants opens only while
        // the operator has it in the expanded set (PRD D-06).
        agent.lineage_collapsed = !expanded.contains(&agent.pane_id);
        agent.descendant_counts = descendant_counts[index];
        agent.direct_child_counts = direct_child_counts[index];
        // Whether the row waits on its children also depends on whether the
        // operator read its own finished turn, which the read pass after this
        // one decides, so the lineage keeps both inputs and `settle_wait`
        // decides from them each time the row is derived.
        agent.children_moving = depth == 0 && quiet_itself(agent) && progress_below[index];
        agent.own_wait = own_waits[index];
        agent.wait = own_waits[index];
        agent.rests_on_work = rests;
        agent.replies_in_progress = u32::try_from(replies[index]).unwrap_or(u32::MAX);
        agent.descendant_signals = std::mem::take(&mut descendant_signals[index]);
    }
    // Ownership was unknown when the rows were first derived, because it is
    // the lineage that decides it. Rederiving here is what keeps every caller
    // of this function on one answer instead of each remembering to ask
    // (engineering rule 13). The order is left alone: this function is read
    // by index while it walks the tree, and the read pass that follows it
    // on every ingest is what sorts.
    for agent in agents.iter_mut() {
        derive_from_axes(agent);
    }
}

/// Each row's live descendants in the order closing the row takes them:
/// every descendant before its parent, siblings in the tree's own order, so
/// no child is left behind as an orphan root while its parent is still
/// open (PRD close-agent-subtree D-21). In a post-order walk a row's subtree
/// is the run of rows just before it, so one walk per root answers every row.
fn close_order(children: &[Vec<usize>], parents: &[Option<usize>]) -> Vec<Vec<usize>> {
    let mut order = vec![Vec::new(); children.len()];
    for root in (0..children.len()).filter(|index| parents[*index].is_none()) {
        let mut post = Vec::new();
        // (row, next child to visit, position of the row's first descendant)
        let mut stack = vec![(root, 0usize, 0usize)];
        while let Some((node, next, start)) = stack.pop() {
            if let Some(child) = children[node].get(next) {
                stack.push((node, next + 1, start));
                stack.push((*child, 0, post.len()));
            } else {
                order[node] = post[start..].to_vec();
                post.push(node);
            }
        }
    }
    order
}

/// A row with no demand of its own that is stopped, idle or done: the half
/// of the waiting-on-children judgement the row answers for itself.
fn quiet_itself(agent: &SidebarAgentSnapshot) -> bool {
    quiet(agent, false)
}

/// [`quiet_itself`], and with `laid_aside` a question the core laid on the
/// row not counted as its demand: the core lays one only over a row that
/// asks nothing and is not working (`Runtime::lay_plan_reviews`), so the row
/// under it is as quiet as it was.
fn quiet(agent: &SidebarAgentSnapshot, laid_aside: bool) -> bool {
    let (demand, activity, _) = axes_of(agent);
    (demand == AgentDemand::None || laid_aside && !agent.laid_asks.is_empty())
        && activity == AgentActivity::Stopped
        && !agent.blocked
}

/// A quiet row whose session proves a background task it started is still
/// running in the process that started it, on a turn the label did not read
/// as finished: a finished turn is not hidden by tasks it left behind
/// (status-marks D-16, B27, B28).
fn background_wait(agent: &SidebarAgentSnapshot, laid_aside: bool) -> bool {
    quiet(agent, laid_aside) && background_left(agent) > 0 && !turn_read_finished(agent)
}

/// How many background tasks the row's session proves still run, less the
/// subagents its hook counts: a stopped Claude Code turn's running subagent
/// is always one it launched in the background, so its session proves it as
/// a task too, and it is counted once, as a subagent.
pub(crate) fn background_left(agent: &SidebarAgentSnapshot) -> u32 {
    agent
        .row_facts
        .as_ref()
        .map_or(0, |facts| facts.wake_devices)
        .saturating_sub(agent.subagents)
}

/// A quiet row whose session still runs subagents inside itself, by its
/// hook's count. Like its children, they do not hide a finished turn the
/// operator has not read yet, which `settle_wait` decides with the read axis.
pub(crate) fn subagents_running(agent: &SidebarAgentSnapshot) -> bool {
    quiet_itself(agent) && agent.subagents > 0
}

/// How many of its own subagents a row's settled wait waits on: all that
/// run while it waits on them or on its children, else none. The one
/// answer the row's line and its pane head read.
pub(crate) fn subagents_waited_on(agent: &SidebarAgentSnapshot) -> u32 {
    let waits = matches!(
        agent.wait,
        Some(crate::model::AgentWait::Children | crate::model::AgentWait::Subagents)
    );
    if waits && subagents_running(agent) {
        agent.subagents
    } else {
        0
    }
}

/// What a row the lineage found quiet over moving work waits on: its
/// children, unless its own turn completed, the label read it as finished
/// and the operator has not read that turn yet, which they do not hide, as background tasks do
/// not (`background_wait`). Once read, the row waits on them again until they
/// end. A child finishing turns the root unread through its descendant
/// signals, not its own turn (`own_unread`), so it never brings an old result
/// back. Its own wait, a reply or running checks, still holds whatever the
/// verdict. Called first by `derive_from_axes`, the one place derived again
/// whenever the read axis moves, so every reader of `wait` sees one answer.
///
/// Its own subagents still running are settled the same way, after its
/// children and before its own wait.
pub(crate) fn settle_wait(agent: &mut SidebarAgentSnapshot) {
    let subagents = subagents_running(agent);
    if !agent.children_moving && !subagents {
        return;
    }
    agent.wait = if agent.own_unread && agent.completed && turn_read_finished(agent) {
        agent.own_wait
    } else if agent.children_moving {
        Some(AgentWait::Children)
    } else {
        Some(AgentWait::Subagents)
    };
}

/// Whether the label read the turn's end as finished, before any wait is
/// laid: the same reading `stop_verdict` makes once the row is known to wait
/// on nothing.
fn turn_read_finished(agent: &SidebarAgentSnapshot) -> bool {
    agent.row_facts.as_ref().and_then(verdict_of) == Some(StopVerdict::Finished)
}

/// Whether the row moves its own work on: running with nothing asked of
/// anyone, or stopped on a background task its session proves or on its pull
/// request's running checks. A demand waits on someone else, and one whose
/// activity the engine cannot classify is not vouched for, so neither is
/// progress.
fn progressing(agent: &SidebarAgentSnapshot) -> bool {
    let (demand, activity, _) = axes_of(agent);
    (demand == AgentDemand::None && activity == AgentActivity::Working)
        || subagents_running(agent)
        || background_wait(agent, false)
        || checks_wait(agent, false)
}

/// Whether a quiet row waits on its pull request's running checks, or on the
/// GitHub read a turn that printed its address set off (`lay_checks`).
fn checks_wait(agent: &SidebarAgentSnapshot, laid_aside: bool) -> bool {
    agent.checks_wait.is_some() && quiet(agent, laid_aside)
}

/// Whether the answer to one letter is still being made: the recipient, the
/// same agent the letter went to and awake, has not taken it in yet, or is
/// working, or something under it moves on (`progress_below`). Its own wait
/// for a reply does not count, so two agents asking each other never both
/// wait.
fn answer_in_progress(
    reply: &crate::model::AwaitedReply,
    recipient: &SidebarAgentSnapshot,
    progress_below: bool,
) -> bool {
    recipient.sleep.is_none()
        && crate::engine::tokens::session_holds(
            reply.recipient_session.as_deref(),
            recipient.lineage_session.as_deref(),
        )
        && (!reply.taken_in || progressing(recipient) || progress_below)
}

/// What a quiet row waits for on its own account, whatever its depth: a
/// background task its session proves will wake it, else a reply someone is
/// still making for it. Waiting on its children outranks both and is decided
/// with the read axis (`settle_wait`). `laid_aside` as for [`quiet`].
fn own_wait(agent: &SidebarAgentSnapshot, answering: bool, laid_aside: bool) -> Option<AgentWait> {
    if background_wait(agent, laid_aside) {
        Some(AgentWait::Background)
    } else if checks_wait(agent, laid_aside) {
        Some(AgentWait::Checks)
    } else if answering && quiet(agent, laid_aside) {
        Some(AgentWait::Reply)
    } else {
        None
    }
}

/// Whether the row's turn ended with the row still in progress on a proven
/// wait, a question the core laid on it set aside: what keeps a quiet row
/// in progress once its turn is news (`own_wait`, and `settle_wait` with the
/// turn unread), its own background tasks, its pull request's running
/// checks or a reply still being made, or, on a turn not read as finished,
/// its working children (`children`) or its own subagents. Decided on the
/// lineage pass, with no Hide AI needed beyond the finished reading the
/// waits already take; read by `record_covers_turn`.
fn rests_on_work(agent: &SidebarAgentSnapshot, answering: bool, children: bool) -> bool {
    let finished = agent.completed && turn_read_finished(agent);
    own_wait(agent, answering, true).is_some()
        || (!finished && quiet(agent, true) && (children || agent.subagents > 0))
}

/// How the label read a stopped turn that nothing proven will wake: finished,
/// or with work left, which a wait the session cannot prove is running is too
/// (status-marks D-17). A turn whose awaited work died with its process has
/// work left whatever the label said (B16). `None` without a label (summaries
/// off, a failed or pending analysis), and for a row with a demand, running
/// work or a proven wait.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StopVerdict {
    Finished,
    Unfinished,
}

pub(crate) fn stop_verdict(agent: &SidebarAgentSnapshot) -> Option<StopVerdict> {
    let (demand, activity, _) = axes_of(agent);
    if demand != AgentDemand::None || activity != AgentActivity::Stopped || agent.wait.is_some() {
        return None;
    }
    verdict_of(agent.row_facts.as_ref()?)
}

/// How the label read a turn's end, whatever the row now waits on.
fn verdict_of(facts: &crate::request_view::RowFacts) -> Option<StopVerdict> {
    let end = facts.end?;
    if facts.wake_vanished {
        return Some(StopVerdict::Unfinished);
    }
    match end {
        LabelEnd::Done => Some(StopVerdict::Finished),
        LabelEnd::Unfinished | LabelEnd::Waiting => Some(StopVerdict::Unfinished),
        _ => None,
    }
}

/// Whether the label read this stopped turn as not finished and nothing is
/// left to wake the agent: work left, or a wait nothing proves.
pub(crate) fn stopped_unfinished(agent: &SidebarAgentSnapshot) -> bool {
    stop_verdict(agent) == Some(StopVerdict::Unfinished)
}

/// Whether the label read this stopped turn as finished: the one case a dot
/// to read is green (D-03). Without a label nothing is confirmed.
pub(crate) fn finished_verdict(agent: &SidebarAgentSnapshot) -> bool {
    stop_verdict(agent) == Some(StopVerdict::Finished)
}

/// A stopped row whose awaited work died with its process (B16).
pub(crate) fn wake_vanished(agent: &SidebarAgentSnapshot) -> bool {
    stopped_unfinished(agent)
        && agent
            .row_facts
            .as_ref()
            .is_some_and(|facts| facts.wake_vanished)
}

/// What one descendant contributes to its ancestors' badges.
#[derive(Clone, Copy)]
enum DescendantState {
    Error,
    Approval,
    Question,
    Working,
    Done,
    /// Stopped with nothing reported: a ready pane, which is not news.
    Ready,
    Unknown,
}

impl DescendantState {
    fn count_into(self, counts: &mut crate::model::DescendantCountsSnapshot) {
        match self {
            Self::Error => counts.error += 1,
            Self::Approval => counts.approval += 1,
            Self::Question => counts.question += 1,
            Self::Working => counts.working += 1,
            Self::Done => counts.done += 1,
            Self::Ready => {}
            Self::Unknown => counts.unknown += 1,
        }
    }
}

/// The one state a descendant counts under: its demand first, then whether
/// it is running or waits on its own (`own_wait`), then whether it reported a
/// completion. The order is the badge's own, worst first (PRD D-08).
fn descendant_state(agent: &SidebarAgentSnapshot, own_wait: Option<AgentWait>) -> DescendantState {
    let (demand, activity, _) = axes_of(agent);
    match demand {
        AgentDemand::Error => DescendantState::Error,
        AgentDemand::Approval => DescendantState::Approval,
        AgentDemand::Question => DescendantState::Question,
        AgentDemand::None => match activity {
            AgentActivity::Working => DescendantState::Working,
            AgentActivity::Stopped if own_wait.is_some() || subagents_running(agent) => {
                DescendantState::Working
            }
            AgentActivity::Stopped if agent.completed => DescendantState::Done,
            AgentActivity::Stopped => DescendantState::Ready,
            AgentActivity::Unknown => DescendantState::Unknown,
        },
    }
}

/// What each settled pane sends up its lineage now, by pane.
pub(crate) type SentSignals = BTreeMap<String, Vec<crate::model::DescendantSignal>>;

/// The signals `rows` send up their lineage, settled panes only: a pane the
/// engine has not settled says nothing about what it stopped sending.
pub(crate) fn sent_signals<'a>(
    rows: impl IntoIterator<Item = &'a SidebarAgentSnapshot>,
) -> SentSignals {
    rows.into_iter()
        .filter(|agent| settled(agent))
        .map(|agent| (agent.pane_id.clone(), descendant_signals_of(agent)))
        .collect()
}

/// The signals one descendant sends up its lineage: its outstanding demand,
/// and its completion, each on its own so that a demand being cleared from a
/// finished child does not read as a fresh completion (PRD B5, B6).
fn descendant_signals_of(agent: &SidebarAgentSnapshot) -> Vec<crate::model::DescendantSignal> {
    let (demand, activity, _) = axes_of(agent);
    let mut signals = Vec::with_capacity(2 + agent.unseen_views.len());
    if demand != AgentDemand::None {
        signals.push(crate::model::DescendantSignal {
            pane_id: agent.pane_id.clone(),
            kind: demand.name().to_owned(),
        });
    }
    // A person's turn, by its declaration, so another one is news again to
    // the ancestors (PRD ask-human B14).
    if let Some(declared) = &agent.declared_human_turn {
        signals.push(crate::model::DescendantSignal {
            pane_id: agent.pane_id.clone(),
            kind: format!("human:{}", declared.id),
        });
    }
    if activity == AgentActivity::Stopped && agent.completed {
        signals.push(crate::model::DescendantSignal {
            pane_id: agent.pane_id.clone(),
            kind: "completed".to_owned(),
        });
    }
    // Each View it opened that nobody has looked at, by its open's
    // generation, so an open again is news again and an ancestor's read or
    // the operator's look takes it away (PRD unseen-agent-views D-10, D-23).
    for view in agent
        .unseen_views
        .iter()
        .filter(|view| !view.ancestors_read)
    {
        signals.push(crate::model::DescendantSignal {
            pane_id: agent.pane_id.clone(),
            kind: format!("view:{}@{}", view.view_id, view.opened_unix_ms),
        });
    }
    signals
}

/// Expansion state belongs to pane existence, not whether it currently has
/// children. A fresh scoped agent list may evict it; a stale list may not.
pub fn prune_lineage_expansion(
    expanded: &mut Vec<String>,
    agents: &[SidebarAgentSnapshot],
    scope: ReadRecordScope<'_>,
) -> bool {
    let before = expanded.len();
    expanded.retain(|pane| !scope.owns(pane) || agents.iter().any(|agent| &agent.pane_id == pane));
    before != expanded.len()
}

/// Reads the demand, activity and read axes back off a row.
///
/// `derive_from_axes` is the only writer of those fields and writes them from
/// these same enums, so the round trip is total.
pub(crate) fn axes_of(agent: &SidebarAgentSnapshot) -> (AgentDemand, AgentActivity, bool) {
    // A question the core laid only over a row with no demand of its own,
    // so one stepping behind the agent's turn leaves it none.
    let demand = match agent.demand.as_str() {
        _ if laid_ask_steps_back(agent) => AgentDemand::None,
        "error" => AgentDemand::Error,
        "question" => AgentDemand::Question,
        "approval" => AgentDemand::Approval,
        _ => AgentDemand::None,
    };
    let activity = match agent.activity.as_str() {
        "working" => AgentActivity::Working,
        "stopped" => AgentActivity::Stopped,
        _ => AgentActivity::Unknown,
    };
    (demand, activity, agent.unread)
}

/// Reads a row's ownership back off its published fields.
pub fn ownership_of(agent: &SidebarAgentSnapshot) -> Ownership {
    if agent.delegated {
        Ownership::Delegated
    } else if let Some(home) = agent.hide_ai.as_ref().filter(|mark| mark.home.is_some()) {
        Ownership::HideAi {
            operator_turn: home.turn.is_some(),
            // A once automation's run calls by its end instead
            // (mission-104 O-4).
            look_calls: home.home.is_some_and(|home| home.calls_on_look()) && !home.once,
        }
    } else if tool_keeps(agent) {
        Ownership::Tool
    } else {
        Ownership::Operator
    }
}

/// Whether an external tool keeps the row's work now: its agent, or one
/// delegated under it, while the tool's connection stands at Act (PRD
/// hide-external-control D-14). A delegated row of the tool's is still
/// `Delegated` for its group; this is what keeps it off the lists too
/// (B27).
pub(crate) fn tool_keeps(agent: &SidebarAgentSnapshot) -> bool {
    agent.tool.as_ref().is_some_and(|tool| tool.owns)
}

/// Whether a row's work is kept by someone other than the operator: Hide
/// AI's home or an external tool.
pub fn kept_elsewhere(agent: &SidebarAgentSnapshot) -> bool {
    matches!(ownership_of(agent), Ownership::HideAi { .. }) || tool_keeps(agent)
}

/// Whether a row belongs in the lists that enumerate the operator's own work
/// (the sidebar tree's roots, Sessions, Overview's requests and graph, the
/// 태스크 list, the checkout counts, the phone): a row Hide AI's home or an
/// external tool keeps is listed only while it is in Needs You, the one
/// place its owner calls the operator out (PRD hide-ai-work-home D-13, PRD
/// hide-external-control B26, B29). The group is the row's as derived, a
/// raise and a person's turn included, so the lists agree with the raised
/// Needs You and the phone, which read the same group. This is the one
/// decision, so no list filters on its own; `unlisted` publishes it.
pub fn listed_for_operator(agent: &SidebarAgentSnapshot) -> bool {
    !kept_elsewhere(agent) || agent.group == AgentGroup::NeedsYou.name()
}

/// The demand axis of a projected row, for callers outside this module.
///
/// It exists so nothing has to compare the published axis name against a
/// string literal of its own: the vocabulary lives in [`AgentDemand`] and is
/// read back through it.
pub fn demand_of(agent: &SidebarAgentSnapshot) -> AgentDemand {
    axes_of(agent).0
}

/// The prefix every pane id on a remote target carries. A pane id without it
/// belongs to the local engine.
/// Which slice of the read record ledger a pass is allowed to prune.
///
/// The ledger holds records for several engines (this machine's and each device's). A pass that pruned
/// every key its own authoritative topology did not claim would drop a remote
/// pane's record on the next local sync and the reverse, so a stopped remote
/// pane the operator had already read came back as `Done` and demanded a close
/// confirmation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadRecordScope<'a> {
    /// Prune nothing. The caller has no authoritative pane topology.
    Retain,
    /// The caller holds the local engine's full pane topology. Remote records
    /// are left alone, and so is what this machine's import record keeps of
    /// the Herdr panes not moved yet (PRD engine-bundle-4-herdr-removal D-25).
    Local(&'a crate::herdr_import::Held),
    /// The caller holds one remote target's full pane topology. The argument
    /// is that target's device id, and only records of its panes are dropped.
    Remote(&'a str),
}

impl ReadRecordScope<'_> {
    /// Whether this pass owns the record keyed by `pane_id` and may drop it.
    pub(crate) fn owns(self, pane_id: &str) -> bool {
        match self {
            Self::Retain => false,
            Self::Local(held) => {
                !crate::address::is_device_scoped(pane_id) && held.releases(pane_id)
            }
            Self::Remote(device) => crate::address::is_pane_of(pane_id, device),
        }
    }
}

/// One pane's read record moving, for the diagnostic that records it.
///
/// An eviction carries an empty record, so it needs its own flag: without one
/// a dropped record and a record raised on a pane with no sequence and no
/// demand read identically in the log.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadRecordChange {
    pub pane_id: String,
    pub record: PaneReadRecord,
    pub evicted: bool,
}

/// One connection to an engine, as the read axis needs to know it.
///
/// The engine's `state_change_seq` restarts with the engine, and a restored
/// engine can report each pane in steps: first with sequence 0, then `unknown`
/// while it detects the agent again, then settled (Herdr did, measured on the
/// pinned 0.9.3 across a live handoff and a cold restore). A sequence saved on
/// one run says nothing about one read on another, so a saved state names the
/// run it was read on (`PaneReadRecord::server`), and the pane says which
/// run it is on through Hide's mark (`wire::SERVER_MARK_TOKEN`), which
/// the engine drops when it restores.
#[derive(Clone, Debug)]
pub struct ReadConnection {
    /// The mark this connection writes on a pane that carries none, once a
    /// state saved for the pane names it.
    pub mark: String,
    /// The panes the engine has reported settled since this connection began. A
    /// pane is judged against a state saved on another server once, the
    /// first time it is settled here.
    pub settled: HashSet<String>,
}

impl ReadConnection {
    pub fn new(mark: String) -> Self {
        Self {
            mark,
            settled: HashSet::new(),
        }
    }

    /// The server a state saved for `agent` now names: the mark the pane
    /// carries, or, on a pane that carries none, the one this connection is
    /// writing on it.
    fn server_of<'a>(&'a self, agent: &'a SidebarAgentSnapshot) -> &'a str {
        agent.server_mark.as_deref().unwrap_or(&self.mark)
    }

    /// Whether a state saved on `server` was read on the server `agent` is
    /// on now, so its sequence compares with the pane's. A state saved
    /// before servers were named is compared as it always was: Hide cannot
    /// tell which server it came from, and calling it read on a guess would
    /// lose news, so a sequence that no longer matches reads as unread.
    fn compares(&self, server: Option<&str>, agent: &SidebarAgentSnapshot) -> bool {
        server.is_none_or(|server| server == self.server_of(agent))
    }

    /// Whether `record` is judged by sequence against `agent`: saved on its
    /// server, and saved from a settled pane. A record saved while the pane
    /// was still being restored names no sequence worth comparing.
    fn judges_by_sequence(&self, record: &PaneReadRecord, agent: &SidebarAgentSnapshot) -> bool {
        self.compares(record.server.as_deref(), agent) && record_settled(record)
    }
}

/// Whether the engine has settled this pane: it knows what the agent is doing and
/// has numbered that state on this server. A restored engine can list a pane
/// at sequence 0 and then `unknown` before it does.
pub(crate) fn settled(agent: &SidebarAgentSnapshot) -> bool {
    agent.state_change_seq != Some(0) && axes_of(agent).1 != AgentActivity::Unknown
}

/// Whether a record was saved from a settled pane (`settled`).
fn record_settled(record: &PaneReadRecord) -> bool {
    record.state_change_seq != Some(0) && record.activity != AgentActivity::Unknown.name()
}

/// What the operator is looking at on this pane right now, including what
/// its descendants are asking for or have finished.
fn read_fingerprint(agent: &SidebarAgentSnapshot) -> PaneReadRecord {
    PaneReadRecord {
        state_change_seq: agent.state_change_seq,
        session_id: agent.session_id.clone(),
        demand: agent.demand.clone(),
        activity: agent.activity.clone(),
        completed: agent.completed,
        descendant_signals: agent.descendant_signals.clone(),
        server: None,
        unread: false,
        checks_ended: agent.checks_ended,
        human_turn: agent
            .declared_human_turn
            .as_ref()
            .map(|declared| declared.id.clone()),
        read_asks: Some(asks_on(agent)),
        views_opened: views_opened(agent),
    }
}

/// The newest open of a View the row's agent opened that the operator has
/// not looked at. A delegated row's Views go up to its ancestors as
/// descendant signals instead (PRD unseen-agent-views D-10).
fn views_opened(agent: &SidebarAgentSnapshot) -> Option<u64> {
    if agent.delegated {
        return None;
    }
    agent
        .unseen_views
        .iter()
        .map(|view| view.opened_unix_ms)
        .max()
}

/// Whether the row's Views to look at call the operator: one is unseen and
/// the operator has not read the row since, neither the agent's turn nor the
/// View's open. Read, the row stands where its own axes put it and keeps the
/// View's chip (operator decision 2026-11-23).
pub(crate) fn look_calls(agent: &SidebarAgentSnapshot) -> bool {
    !agent.unseen_views.is_empty() && (agent.unread || agent.views_unread)
}

/// Every question the row shows now: the core's questions laid on it and
/// the questions its session put to the operator that still wait, laid or
/// not (`SidebarAgentSnapshot::open_asks`). Reading the row reads them all.
fn asks_on(agent: &SidebarAgentSnapshot) -> BTreeSet<String> {
    let mut asks = agent.laid_asks.clone();
    if let Some(open) = &agent.open_asks {
        asks.extend(open.items.iter().map(|item| open.ask_id(&item.id)));
    }
    asks
}

/// Every question standing for the row: the ones it shows ([`asks_on`]) and
/// the core's questions it holds unlaid while it works or its own demand
/// leads (`SidebarAgentSnapshot::held_asks`).
fn asks_standing(agent: &SidebarAgentSnapshot) -> BTreeSet<String> {
    let mut asks = asks_on(agent);
    asks.extend(agent.held_asks.iter().cloned());
    asks
}

/// What a read of the row now reads of its questions: the ones it shows,
/// and of those it holds unlaid only the ones the record `prior` had read,
/// so a read while a demand leads keeps a question read before and marks
/// none the operator never saw.
fn read_asks_for(
    agent: &SidebarAgentSnapshot,
    prior: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    let mut asks = asks_on(agent);
    if let Some(prior) = prior {
        asks.extend(agent.held_asks.intersection(prior).cloned());
    }
    asks
}

/// The open questions the row's turn only asked again, by the ids the read
/// record keeps (`SidebarAgentSnapshot::open_asks`): None unless the label
/// read the turn as asking nothing else, or when one of them is no question
/// still standing on the row.
fn asks_again(agent: &SidebarAgentSnapshot) -> Option<BTreeSet<String>> {
    let again = &agent.row_facts.as_ref()?.asks_again;
    let open = agent.open_asks.as_ref()?;
    if again.is_empty() {
        return None;
    }
    again
        .iter()
        .map(|id| {
            open.items
                .iter()
                .any(|item| item.id == *id)
                .then(|| open.ask_id(id))
        })
        .collect()
}

/// Records what `agent` shows now as read, as the operator's focus on its
/// pane does; the change, when the record moved. A delayed read reveals no
/// new native state to acknowledge, so it keeps the last confirmed record.
pub fn read_now(
    agent: &SidebarAgentSnapshot,
    records: &mut BTreeMap<String, PaneReadRecord>,
    connection: &ReadConnection,
) -> Option<ReadRecordChange> {
    if agent.telemetry_stale {
        return None;
    }
    let mut current = read_fingerprint(agent);
    current.server = Some(connection.server_of(agent).to_owned());
    let prior = records.get(&agent.pane_id);
    current.read_asks = Some(read_asks_for(
        agent,
        prior.and_then(|record| record.read_asks.as_ref()),
    ));
    if prior == Some(&current) {
        return None;
    }
    records.insert(agent.pane_id.clone(), current.clone());
    Some(ReadRecordChange {
        pane_id: agent.pane_id.clone(),
        record: current,
        evicted: false,
    })
}

/// Whether a completion the row shows is one the operator has not seen.
///
/// A completion is news only when it appears: one going away is the agent
/// working again, which its own change already says, or a restored server
/// that no longer reports it.
fn completion_is_news(record_completed: bool, current_completed: bool) -> bool {
    current_completed && !record_completed
}

/// Whether a record still covers what the row shows now, on the server the
/// record was read on.
///
/// What the row shows has to be what the record holds; only something the
/// row shows that the record does not is news. So a completion going away is
/// not news (`completion_is_news`), nor a demand going away, nor a session
/// the row cannot name yet: another session is news only when both name
/// one. A descendant signal is news only when it is missing from the record:
/// a signal the record holds and the row no longer shows is a question
/// answered or a finished child back at work, neither of which calls the
/// operator (PRD B5, B6). How the checks it waited on ended is news when the
/// record has not seen that end (status-marks D-08).
fn record_covers(
    record: &PaneReadRecord,
    current: &PaneReadRecord,
    agent: &SidebarAgentSnapshot,
) -> bool {
    record_covers_turn(record, current, agent)
        && current
            .descendant_signals
            .is_subset(&record.descendant_signals)
        && (current.checks_ended.is_none() || current.checks_ended == record.checks_ended)
        && (current.human_turn.is_none() || current.human_turn == record.human_turn)
}

/// Whether a record covers the row's own turn: its state, session, demand
/// and completion, with nothing its descendants, its checks or a person's
/// turn sent (`SidebarAgentSnapshot::own_unread`). The one comparison both
/// `record_covers` and the children wait read.
///
/// One read rule holds for every question laid on the row, whoever laid it
/// (docs/status-model.md, A question laid on a row stays read): one the
/// record has not read is news. While every one laid was read, the agent's
/// turn under them is no news only when it asked again nothing but questions
/// the record read (`asks_again`, Hide AI's `only_asks_again`), or when it
/// ended with the row still in progress on a proven wait
/// (`SidebarAgentSnapshot::rests_on_work`), as a Conductor a worker's letter
/// woke rests on its workers again. Any other turn is news, with the read
/// questions behind it (`laid_ask_steps_back`).
fn record_covers_turn(
    record: &PaneReadRecord,
    current: &PaneReadRecord,
    agent: &SidebarAgentSnapshot,
) -> bool {
    let laid = asks_read(record, agent);
    laid != Some(false)
        && (turn_covered(record, current)
            || laid == Some(true) && agent.rests_on_work
            || asks_again(agent).is_some_and(|again| {
                record
                    .read_asks
                    .as_ref()
                    .is_some_and(|read| again.is_subset(read))
            }))
}

/// What the row shows now that `record` does not cover, by the condition
/// of `record_covers` it fails, for the diagnostic of a read row turned
/// unread (`pane.read_lost`). Names only ids and kinds: which questions laid
/// on the row the record never read, which part of the agent's own turn
/// moved, which descendant signals are new, and whether the checks' end or
/// a person's turn is.
fn uncovered(
    record: &PaneReadRecord,
    current: &PaneReadRecord,
    agent: &SidebarAgentSnapshot,
) -> serde_json::Value {
    let mut why = serde_json::Map::new();
    if asks_read(record, agent) == Some(false) {
        let read = record.read_asks.clone().unwrap_or_default();
        why.insert(
            "laid_asks_unread".into(),
            serde_json::json!(agent.laid_asks.difference(&read).collect::<Vec<_>>()),
        );
    }
    if !record_covers_turn(record, current, agent) && !turn_covered(record, current) {
        let mut turn = Vec::new();
        if record.state_change_seq != current.state_change_seq {
            turn.push("state_change_seq");
        }
        if record.session_id.is_some()
            && current.session_id.is_some()
            && record.session_id != current.session_id
        {
            turn.push("session");
        }
        if current.demand != AgentDemand::None.name() && record.demand != current.demand {
            turn.push("demand");
        }
        if record.activity != current.activity {
            turn.push("activity");
        }
        if completion_is_news(record.completed, current.completed) {
            turn.push("completion");
        }
        why.insert("turn".into(), serde_json::json!(turn));
    }
    let signals = current
        .descendant_signals
        .difference(&record.descendant_signals)
        .map(|signal| format!("{}:{}", signal.pane_id, signal.kind))
        .collect::<Vec<_>>();
    if !signals.is_empty() {
        why.insert("descendant_signals".into(), serde_json::json!(signals));
    }
    if current.checks_ended.is_some() && current.checks_ended != record.checks_ended {
        why.insert("checks_ended".into(), serde_json::json!(true));
    }
    if current.human_turn.is_some() && current.human_turn != record.human_turn {
        why.insert("human_turn".into(), serde_json::json!(current.human_turn));
    }
    serde_json::Value::Object(why)
}

/// Whether the record read the questions laid on the row now: Some(true)
/// when one is laid and the record read them all, Some(false) when one is
/// laid that it did not read, and None when none is laid or the record was
/// written before it kept them.
fn asks_read(record: &PaneReadRecord, agent: &SidebarAgentSnapshot) -> Option<bool> {
    let read = record.read_asks.as_ref()?;
    let laid = Some(&agent.laid_asks).filter(|laid| !laid.is_empty())?;
    Some(laid.is_subset(read))
}

/// Whether a question laid on the row steps behind the agent's own turn:
/// every question laid is one the operator read, and the agent's turn since
/// is news, a finish, work left or anything else it did. The row then shows
/// that turn, in 읽을 것 or wherever its own axes put it, and the questions
/// wait behind it (`외 N건`); once the operator reads the turn they lead the
/// row again (docs/status-model.md, A question still waiting).
pub(crate) fn laid_ask_steps_back(agent: &SidebarAgentSnapshot) -> bool {
    !agent.laid_asks.is_empty() && agent.laid_read && agent.own_unread
}

/// Whether a record covers the agent's own turn itself: its sequence,
/// session, demand, activity and completion.
fn turn_covered(record: &PaneReadRecord, current: &PaneReadRecord) -> bool {
    record.state_change_seq == current.state_change_seq
        && (record.session_id.is_none()
            || current.session_id.is_none()
            || record.session_id == current.session_id)
        && (current.demand == AgentDemand::None.name() || record.demand == current.demand)
        && record.activity == current.activity
        && !completion_is_news(record.completed, current.completed)
}

/// Shows each finished pane's completion through an engine that no
/// longer reports it, and saves which panes finished. Runs before the
/// lineage, which hands a completion up to the pane's ancestors.
///
/// A completion is kept while the same session has not changed since:
/// on the server it was seen on, while the pane's sequence is the one it was
/// seen at; on a new server, when the pane first settles stopped. Returns
/// whether the saved completions changed.
pub fn apply_completions(
    agents: &mut [SidebarAgentSnapshot],
    completions: &mut BTreeMap<String, crate::model::PaneCompletion>,
    connection: &ReadConnection,
) -> bool {
    let mut changed = false;
    for agent in agents.iter_mut() {
        if !settled(agent) {
            continue;
        }
        let server = Some(connection.server_of(agent).to_owned());
        let kept = agent.completed
            || (axes_of(agent).1 == AgentActivity::Stopped
                && completions.get(&agent.pane_id).is_some_and(|saved| {
                    saved.session.is_some()
                        && saved.session == agent.lineage_session
                        && if connection.compares(saved.server.as_deref(), agent) {
                            saved.state_change_seq == agent.state_change_seq
                        } else {
                            !connection.settled.contains(&agent.pane_id)
                        }
                }));
        agent.completed |= kept;
        // A completion with no session to prove it later is never carried,
        // so it is not saved either.
        if kept && agent.lineage_session.is_some() {
            let current = crate::model::PaneCompletion {
                session: agent.lineage_session.clone(),
                server,
                state_change_seq: agent.state_change_seq,
            };
            if completions.get(&agent.pane_id) != Some(&current) {
                completions.insert(agent.pane_id.clone(), current);
                changed = true;
            }
        } else {
            changed |= completions.remove(&agent.pane_id).is_some();
        }
    }
    changed
}

/// Drops records only when an authoritative pane topology says the pane is
/// gone, and with them the descendant signals other records keep for it.
/// Agent detection may legitimately be empty or incomplete while a restored
/// server rebuilds its agent list, so it is never an eviction source.
pub fn prune_read_records(
    records: &mut BTreeMap<String, PaneReadRecord>,
    live_pane_ids: &HashSet<String>,
    scope: ReadRecordScope<'_>,
) -> Vec<ReadRecordChange> {
    let gone = |pane_id: &str| scope.owns(pane_id) && !live_pane_ids.contains(pane_id);
    let evicted = records
        .keys()
        .filter(|pane_id| gone(pane_id))
        .cloned()
        .collect::<Vec<_>>();
    let mut changes = Vec::with_capacity(evicted.len());
    for pane_id in evicted {
        records.remove(&pane_id);
        changes.push(ReadRecordChange {
            pane_id,
            record: PaneReadRecord::default(),
            evicted: true,
        });
    }
    for (pane_id, record) in records.iter_mut() {
        let before = record.descendant_signals.len();
        record
            .descendant_signals
            .retain(|signal| !gone(&signal.pane_id));
        if record.descendant_signals.len() != before {
            changes.push(ReadRecordChange {
                pane_id: pane_id.clone(),
                record: record.clone(),
                evicted: false,
            });
        }
    }
    changes
}

/// Drops the saved completions of panes an authoritative topology says are
/// gone. Returns whether any went.
pub fn prune_completions(
    completions: &mut BTreeMap<String, crate::model::PaneCompletion>,
    live_pane_ids: &HashSet<String>,
    scope: ReadRecordScope<'_>,
) -> bool {
    let before = completions.len();
    completions.retain(|pane_id, _| !scope.owns(pane_id) || live_pane_ids.contains(pane_id));
    completions.len() != before
}

/// Raises the read record of every pane the operator is looking at and sets
/// every row's read axis and derived values. Authoritative topology pruning is
/// separate because an agent list is not a pane list during server restoration.
///
/// This is the whole read authority. `looked_at` holds the panes the operator
/// chose to look at: the desktop's focus pane and every agent a phone has open
/// (`LookInputs::phones` in `runtime/look.rs`), never the pane the engine happens to
/// report focused. A tab-scoped seen would mark every pane in a tab seen the
/// moment the tab is focused, so nothing here reads the engine's `done` or
/// `idle` or a token's `_new` suffix to decide it. Running it twice over the
/// same agents and the same panes changes nothing the second time
/// (engineering rule 11).
///
/// A record saved on another engine, or while its pane was still being
/// restored, is carried over rather than compared: until the pane settles on
/// this server it keeps the verdict it was saved with. When the pane first
/// settles here, a read record is moved onto this server's sequence and from
/// then on judged like a record read here (`record_covers`), against what the
/// operator read; nothing is decided from that one first state, which can
/// still be on its way (the label worker laid a label summary before it knew
/// Hide AI was paused, 2026-11-09), so a difference that goes away at the same
/// sequence leaves the row read. An unread record stays unread until read.
/// The verdict a record holds is saved whenever it changes, so a restart
/// that loses the engine's numbers cannot turn an unread pane read or the reverse.
pub fn apply_read_state(
    agents: &mut [SidebarAgentSnapshot],
    beyond: SentSignals,
    records: &mut BTreeMap<String, PaneReadRecord>,
    connection: &mut ReadConnection,
    looked_at: &[&str],
) -> Vec<ReadRecordChange> {
    let mut changes = Vec::new();
    // What each settled pane sends up its lineage now, a descendant on a
    // device (`beyond`) included. A signal a record keeps for a pane that is
    // not settled, or not listed while its lineage tokens are being written
    // again after a restart, stays.
    let mut emitted = beyond;
    emitted.extend(sent_signals(agents.iter()));
    for agent in agents.iter_mut() {
        let settled_here = settled(agent);
        let first_settled = settled_here && connection.settled.insert(agent.pane_id.clone());
        if looked_at.contains(&agent.pane_id.as_str()) {
            changes.extend(read_now(agent, records, connection));
            continue;
        }
        let Some(record) = records.get_mut(&agent.pane_id) else {
            continue;
        };
        let mut moved = false;
        let from_another_server =
            first_settled && !connection.compares(record.server.as_deref(), agent);
        if settled_here && !record.unread && !record_settled(record) {
            // Read while the pane was still being restored, so it holds no
            // state to compare: what the pane settles on is what was read.
            record.state_change_seq = agent.state_change_seq;
            record.server = Some(connection.server_of(agent).to_owned());
            record.session_id = agent.session_id.clone().or(record.session_id.take());
            record.demand = agent.demand.clone();
            record.activity = agent.activity.clone();
            record.completed = agent.completed;
            record.read_asks = Some(read_asks_for(agent, record.read_asks.as_ref()));
            moved = true;
        } else if settled_here && !record.unread && from_another_server {
            // Only this server's numbering is taken; what the operator read
            // stays, so the pane is judged against it from now on.
            record.state_change_seq = agent.state_change_seq;
            record.server = Some(connection.server_of(agent).to_owned());
            moved = true;
        } else if settled_here && record.server.is_none() {
            // Judged by sequence as before, once, then named for this server.
            record.server = Some(connection.server_of(agent).to_owned());
            moved = true;
        }
        // A descendant signal that has gone away is dropped from the record
        // so the same descendant can be news again later; dropping never
        // changes the read axis, because a subset stays a subset. It has gone
        // away only when the descendant is settled and no longer sends it.
        let before = record.descendant_signals.len();
        record.descendant_signals.retain(|signal| {
            emitted
                .get(&signal.pane_id)
                .is_none_or(|now| now.contains(signal))
        });
        moved |= record.descendant_signals.len() != before;
        // A question the record read that does not stand beside those the
        // row carries now is gone: the core lays or holds all of a row's
        // questions at once, and the row carries every open one of its
        // session. Dropping it never changes the read axis, as above.
        let standing = asks_standing(agent);
        if let Some(read) = record.read_asks.as_mut()
            && !standing.is_empty()
            && !read.is_subset(&standing)
        {
            read.retain(|ask| standing.contains(ask));
            moved = true;
        }
        if moved {
            changes.push(ReadRecordChange {
                pane_id: agent.pane_id.clone(),
                record: record.clone(),
                evicted: false,
            });
        }
    }

    derive_read_state(agents, records, connection, looked_at);
    for agent in agents.iter() {
        let Some(record) = records.get_mut(&agent.pane_id) else {
            continue;
        };
        if !agent.telemetry_stale
            && record.unread != agent.unread
            && connection.judges_by_sequence(record, agent)
        {
            if agent.unread {
                // A row read before turns unread: say what it shows now
                // that the read did not, so a row that turns unread again
                // with nothing new is told from one with news.
                crate::diagnostic!(serde_json::json!({
                    "component": "session", "kind": "pane.read_lost",
                    "pane_id": agent.pane_id,
                    "state_change_seq": agent.state_change_seq,
                    "uncovered": uncovered(record, &read_fingerprint(agent), agent),
                }));
            }
            record.unread = agent.unread;
            changes.push(ReadRecordChange {
                pane_id: agent.pane_id.clone(),
                record: record.clone(),
                evicted: false,
            });
        }
    }
    changes
}

/// Sets the read axis and every value derived from it.
///
/// The pane tree is projected from its own `project_agents` call rather than
/// from the navigator's agent rows, and a projection that skipped this
/// published `Done` and demanded a close confirmation for every pane the
/// operator had already read.
pub(crate) fn derive_read_state(
    agents: &mut [SidebarAgentSnapshot],
    records: &BTreeMap<String, PaneReadRecord>,
    connection: &ReadConnection,
    looked_at: &[&str],
) {
    for agent in agents.iter_mut() {
        // A pane the operator is looking at is read as of now whether or not
        // the ledger has caught up in this dispatch, so the two projections
        // agree regardless of which one the runtime builds first. A record
        // saved on another server keeps the verdict it was saved with.
        // Whether the whole row is read, and whether its own turn is. A
        // record that cannot be compared keeps only the whole row's verdict,
        // which may be a descendant's news alone, so it never says the own
        // turn is unread: the children wait stays rather than bringing back
        // an answer already read.
        // Which of the questions standing on the row the operator read: all
        // of them on a pane looked at now, none without a record.
        let looked = looked_at.contains(&agent.pane_id.as_str());
        let record = records.get(&agent.pane_id);
        let (read, own_read) = if looked {
            (true, true)
        } else {
            match record {
                None => (false, false),
                Some(record)
                    if !agent.telemetry_stale && connection.judges_by_sequence(record, agent) =>
                {
                    let current = read_fingerprint(agent);
                    (
                        record_covers(record, &current, agent),
                        record_covers_turn(record, &current, agent),
                    )
                }
                Some(record) => (!record.unread, true),
            }
        };
        let asks_read_now = |ask: &String| {
            looked
                || record
                    .and_then(|record| record.read_asks.as_ref())
                    .is_some_and(|read| read.contains(ask))
        };
        agent.unread = !read;
        agent.own_unread = !own_read;
        // A View's open is compared by its own clock, which a restart keeps,
        // so it is judged on every server.
        agent.views_unread = !looked
            && views_opened(agent).is_some_and(|opened| {
                record
                    .and_then(|record| record.views_opened)
                    .is_none_or(|read| read < opened)
            });
        agent.laid_read = !agent.laid_asks.is_empty() && agent.laid_asks.iter().all(asks_read_now);
        // The questions read that wait behind whatever leads the row, the
        // ones its turn only asked again being that turn itself.
        let again = asks_again(agent).unwrap_or_default();
        agent.asks_read = asks_standing(agent)
            .iter()
            .filter(|ask| asks_read_now(ask) && !again.contains(*ask))
            .count();
        derive_from_axes(agent);
    }
    sort_agents(agents);
}

/// Nothing this agent reports now can be trusted as a demand, a wait or a
/// completion: its list was not confirmed (`telemetry_stale`), or its pane's
/// terminal failed to restore and no process is left to ask or finish
/// anything (`terminal_failed`).
fn reports_nothing(agent: &SessionAgentPayload) -> bool {
    agent.telemetry_stale || agent.terminal_failed
}

/// The demand axis. A block outranks a question and a question an approval,
/// so the worse thing waiting is the one the row names.
pub(crate) fn agent_demand(agent: &SessionAgentPayload) -> AgentDemand {
    if reports_nothing(agent) {
        AgentDemand::None
    } else if agent.label.as_ref().is_some_and(|label| label.blocked) {
        AgentDemand::Error
    } else if native_question(agent) || agent.label.as_ref().is_some_and(|label| label.question) {
        AgentDemand::Question
    } else if agent_blocked(agent) {
        AgentDemand::Approval
    } else {
        AgentDemand::None
    }
}

/// The turn the pane's own session's hook last reported: the first rank of
/// every axis below (PRD engine-bundle-1 D-9). It stands until that session's
/// next hook event; the engine's state decides only an agent whose session has
/// reported no turn (`agent_hooks::facts`).
fn hook_turn(agent: &SessionAgentPayload) -> Option<HookTurn> {
    agent.hook
}

/// Whether the agent waits for the operator's approval: its hook saying it
/// asks for a permission or an answer first; then a plan approval its session
/// read holds, which no hook reports; then the engine's blocked prompt. A wait read
/// from how the last turn ended cannot hold an agent that is already working
/// again; one an agent kind reads from its session's current state can,
/// because the engine keeps that kind `working` while it waits.
pub(crate) fn agent_blocked(agent: &SessionAgentPayload) -> bool {
    approval_prompt(agent) || session_wait(agent)
}

/// A permission prompt or dialog holds the pane: the hook's `waiting` turn,
/// or the engine's blocked prompt. A hook whose dialect reports waits and
/// that reported the turn has said whether it waits, so the engine's blocked
/// prompt is no longer the answer for it; any other hook's turn says nothing
/// of a wait (agy's working turn while its question or permission is on the
/// screen), so the screen says it.
fn approval_prompt(agent: &SessionAgentPayload) -> bool {
    if reports_nothing(agent) {
        return false;
    }
    match hook_turn(agent) {
        Some(turn) if hook_reports_waits(agent) => turn == HookTurn::Waiting,
        Some(HookTurn::Waiting) => true,
        _ => agent.agent_status.as_deref() == Some("blocked"),
    }
}

/// Whether the agent's hook reports a turn that waits on the operator, as
/// its built-in definition's hook dialect says.
fn hook_reports_waits(agent: &SessionAgentPayload) -> bool {
    agent
        .agent
        .as_deref()
        .and_then(hide_agent_adapter::adapter)
        .and_then(|adapter| hide_agent_adapter::definition::builtin_hooks(adapter.id))
        .is_some_and(hide_agent_adapter::definition::Hooks::reports_waits)
}

/// A native question or plan approval the session read holds for the engine's
/// current state, while the activity axis does not say the agent went on
/// working past it (a kind that waits while it works excepted).
fn session_wait(agent: &SessionAgentPayload) -> bool {
    !reports_nothing(agent)
        && agent
            .facts
            .as_ref()
            .is_some_and(|facts| facts.awaiting_operator)
        && (agent_activity(agent) != AgentActivity::Working
            || agent
                .agent
                .as_deref()
                .and_then(hide_session::Agent::from_kind)
                .is_some_and(hide_session::Agent::waits_while_working))
}

/// The agent's own native question, read from its session for the engine's
/// current state. It holds whatever the activity, since an asynchronous
/// question stays open while the agent works (Codex
/// `request_user_input_async`), and the demand axis shows it so.
fn native_question(agent: &SessionAgentPayload) -> bool {
    !reports_nothing(agent)
        && native_user_turn(agent)
            .is_some_and(|turn| turn.kind == hide_session::turns::UserTurnKind::Question)
}

/// The agent's own native question or plan: the one the session read holds
/// for the engine's current state, else, while the hook's open wait is on the
/// agent's question dialog (`hook_question`), a question no read has worded.
/// The engine's state moves as the operator answers, before the session read
/// of that state and the call's end reach the core.
pub(crate) fn native_user_turn(
    agent: &SessionAgentPayload,
) -> Option<hide_session::turns::UserTurnFact> {
    agent
        .facts
        .as_ref()
        .and_then(|facts| facts.user_turn.clone())
        .or_else(|| {
            agent
                .hook_question
                .then_some(hide_session::turns::UserTurnFact {
                    kind: hide_session::turns::UserTurnKind::Question,
                    content: None,
                })
        })
}

/// The turn and approval the core decides for one agent, from the same ranks
/// the row's axes use: the hook first, then the session read, then the engine.
/// The screen's axes, the letter doorbell and the tool-letter handover read
/// this one answer, so a row shown at rest and a letter held as working
/// cannot disagree (`docs/status-model.md`, Where each axis comes from).
/// Whether the pane takes input now (the engine's own blocked prompt, its
/// readiness, a draft in the composer) is not a turn and is decided apart
/// from it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TurnProjection {
    pub activity: AgentActivity,
    /// A permission prompt or dialog holds the pane (`approval_prompt`).
    pub prompt: bool,
    /// The agent's own native question or a plan approval waits for the
    /// operator (`native_question`, `session_wait`).
    pub operator_wait: bool,
    /// The activity is the turn the agent's own hook reported, not the engine's
    /// reading of its screen: proof the agent itself started or ended it.
    pub reported: bool,
    /// The agent rests because its turn was interrupted, by a key in its
    /// terminal or Hide's ■, as its hook or its session record says (PRD
    /// desk-queue D-08): the operator's waiting words stop with it.
    pub interrupted: bool,
}

pub(crate) fn turn_projection(agent: &SessionAgentPayload) -> TurnProjection {
    let activity = agent_activity(agent);
    TurnProjection {
        activity,
        prompt: approval_prompt(agent),
        operator_wait: native_question(agent) || session_wait(agent),
        reported: !reports_nothing(agent) && hook_turn(agent).is_some(),
        interrupted: activity == AgentActivity::Stopped && turn_interrupted(agent),
    }
}

/// Whether the agent's last turn ended interrupted: its hook's `idle` (a
/// prompt it waits at without having finished a turn), or, for an agent
/// whose hook reported no turn, its session record's interrupted end.
fn turn_interrupted(agent: &SessionAgentPayload) -> bool {
    match hook_turn(agent) {
        Some(HookTurn::Idle) => true,
        Some(_) => false,
        None => agent.facts.as_ref().is_some_and(|facts| {
            facts.turn_ended == Some(hide_session::turns::TurnEnded::Interrupted)
        }),
    }
}

/// The activity axis: the hook's turn first, then the engine's `agent_status`. A
/// state the engine does not name is reported as unknown rather than folded into
/// idle (engineering rule 4). A turn that just ended whose session read has
/// not landed is not a stop yet: whether a background task will wake the
/// agent is not known, and a row announced as finished there is taken back
/// when the read lands (#902). It goes on as it was. A pane whose terminal
/// failed to restore runs no process, so its agent is stopped with nothing to
/// interrupt, never unknown: the engine reports it `unknown` for good, and reading
/// that as an unread activity would ask for a status check nothing can give.
pub(crate) fn agent_activity(agent: &SessionAgentPayload) -> AgentActivity {
    if agent.terminal_failed {
        return AgentActivity::Stopped;
    }
    if agent.telemetry_stale {
        return AgentActivity::Unknown;
    }
    match hook_turn(agent) {
        Some(HookTurn::Working) => return AgentActivity::Working,
        // An agent that asks goes on only once it is answered.
        Some(HookTurn::Done | HookTurn::Idle | HookTurn::Waiting) => {
            return AgentActivity::Stopped;
        }
        None => {}
    }
    if turn_end_read_owed(agent) {
        return AgentActivity::Working;
    }
    match agent.agent_status.as_deref() {
        Some("working") => AgentActivity::Working,
        Some("idle") | Some("done") => AgentActivity::Stopped,
        _ => AgentActivity::Unknown,
    }
}

/// Whether the engine ended the agent's turn and its session is not read yet:
/// the row is not yet a stop (#902), so [`agent_activity`] reads it working
/// when no hook turn speaks, though the turn on the engine is over.
pub(crate) fn turn_end_read_owed(agent: &SessionAgentPayload) -> bool {
    matches!(agent.agent_status.as_deref(), Some("idle" | "done"))
        && agent
            .facts
            .as_ref()
            .is_some_and(|facts| facts.turn_end_unread)
}

/// Where an agent stands in the start the engine made of it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AgentStart {
    /// The engine's start of the agent has settled, or it holds none.
    #[default]
    Settled,
    /// The engine is still starting the agent (`agent_starting`).
    Starting {
        /// The start Hide made carried the operator's first prompt, which the
        /// agent took as its argument; the core's own fact from the start
        /// request, laid on by the runtime (`lay_start_prompts`).
        first_prompt: bool,
    },
}

/// Whether the engine is still starting this agent: the start it made of it
/// is pending (`launch_pending`), the agent does not work, and the engine has
/// seen no turn of it end since the start (`completion_seq`, which a new start
/// begins without). The own engine reads a start pending until its program
/// takes input and its screen rests past the settle, so a row that already
/// reads at rest is not yet an agent that takes what is typed to it: a woken
/// agent's pane still shows the last run's screen, and its hook's last
/// report, a finished turn, is the last run's. Input typed then reaches a
/// program still starting, which drops it. An agent whose turn ended within
/// the settle has started, and reads as it rests. A pane on a restored
/// server carries no pending start, and an unconfirmed list says nothing
/// about the agent now.
pub(crate) fn agent_starting(agent: &SessionAgentPayload) -> bool {
    !reports_nothing(agent)
        && agent.launch_pending
        && agent.completion_seq.is_none()
        && agent_activity(agent) != AgentActivity::Working
}

/// Whether this stopped pane has actually completed work: its hook saying the
/// turn ended, or, without a hook's turn, the engine's `done`, or its `idle` with
/// the completion it keeps (`completion_seq`) after its tab-scoped seen turned
/// `done` into `idle`. A ready pane has no completion. It is deliberately
/// separate from activity and read state; the engine's tab-scoped seen value never
/// decides Hide's pane-level read axis.
pub(crate) fn agent_completed(agent: &SessionAgentPayload) -> bool {
    if reports_nothing(agent) {
        return false;
    }
    if let Some(turn) = hook_turn(agent) {
        return turn == HookTurn::Done;
    }
    match agent.agent_status.as_deref() {
        Some("done") => true,
        Some("idle") => agent.completion_seq.is_some(),
        _ => false,
    }
}

/// A tab holding only delegated agent children stays out of the operator strip.
/// Ordinary terminal panes do not turn it back into an operator-owned tab.
pub(crate) fn tab_is_delegated(
    panes: &[crate::model::PaneSnapshot],
    agents: &[SidebarAgentSnapshot],
) -> bool {
    let mut holds_an_agent = false;
    let mut all_delegated = true;
    for pane in panes {
        let Some(agent) = agents.iter().find(|a| a.pane_id == pane.id) else {
            continue;
        };
        holds_an_agent = true;
        all_delegated &= agent.delegated;
    }
    holds_an_agent && all_delegated
}
