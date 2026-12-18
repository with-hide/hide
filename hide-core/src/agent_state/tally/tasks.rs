//! The sidebar's 태스크 list (PRD sidebar-task-lens D-40, after
//! overview-device-tasks D-04, D-05, D-18): one task is a lineage root and
//! every descendant it has on any device, with their checkouts and pull
//! requests. It is published per project and for each device's every
//! project, the one model that decides the rows, their groups and their
//! order; the shell only draws them. It is derived, never stored, and is
//! rebuilt only with the scope cache's compared input. The shell draws the
//! rows, titles and PR marks from the agent rows it already holds.
use crate::model::{PrState, SidebarAgentSnapshot, WorkspaceSnapshot};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Where a task stands, in the order the 태스크 list draws it (B4, B9):
/// Needs You, 막힘, 일하는 중 (working, then waiting), 끝남, 다시 볼 것 (PRD
/// revisit-group D-01), then the folded 쉬는 중 and 정리할 것.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    NeedsYou,
    Blocked,
    Working,
    Waiting,
    Done,
    /// A quiet task the operator starred, a read ask among them.
    Revisit,
    /// Nothing to do and nothing to clean, a resolved task and a read,
    /// unanswered ask included: folded under `쉬는 중 N`.
    Resting,
    /// Resting, every pull request merged and a worktree still on disk:
    /// folded under `정리할 것 N`.
    Cleanup,
}

/// The group of the 태스크 list a task stands in, in the order the list
/// draws them (status-marks D-22, B32): 고정 (a session the operator pinned,
/// with-hide/hide#3587), 내 차례 (a question, an approval or a block), 읽을 것, 다시 볼 것 (PRD revisit-group D-01), 작업 중 (a working task,
/// then one that waits on proven work), then the folds 쉬는 중 and 정리할 것.
/// The one rule every list of tasks is cut by: the desktop's 태스크 list reads
/// it off each card (`web/src/taskList.ts`) and the phone's list off the same
/// cards (`phone::project`), so the two never place a task apart.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskGroup {
    /// The operator pinned the task's root and it asks nothing of them: one
    /// that asks stands in 내 차례 with every other turn until it is answered.
    Pinned,
    NeedsYou,
    Done,
    Revisit,
    Working,
    Resting,
    Cleanup,
}

impl TaskGroup {
    /// Whether the list folds the group behind its count, opened in place
    /// (PRD sidebar-task-lens B5), rather than listing every task of it.
    pub fn folded(self) -> bool {
        matches!(self, Self::Resting | Self::Cleanup)
    }
}

impl TaskState {
    /// The group the task stands in: a block is the operator's turn, and a
    /// wait is work in progress (B32).
    pub fn group(self) -> TaskGroup {
        match self {
            Self::NeedsYou | Self::Blocked => TaskGroup::NeedsYou,
            Self::Working | Self::Waiting => TaskGroup::Working,
            Self::Done => TaskGroup::Done,
            Self::Revisit => TaskGroup::Revisit,
            Self::Resting => TaskGroup::Resting,
            Self::Cleanup => TaskGroup::Cleanup,
        }
    }
}

/// Where a task stands inside its group (B9), the one order every list of
/// tasks keeps: by state first, then 내 차례 newest ask first (operator
/// decision 2026-11-14), 다시 볼 것 longest waiting first (PRD revisit-group
/// D-06), 쉬는 중 by the time each row shows, newest first and an unknown time
/// last (operator decision 2026-11-26), 작업 중, working and waiting alike, by
/// the operator's latest request, newest first and one with none after by its
/// recency, so a turn's end or a wait never moves a row there and only a new
/// request brings one to the top (operator decision 2026-12-06), and every
/// other group most recent first. The phone orders the tasks of every
/// device it mixes by it too.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Standing<'a> {
    pub state: TaskState,
    /// The time the task stands by in its group (`Card::since_unix_ms`).
    since: Option<u64>,
    /// The latest activity of any member (`Card::recency`).
    recency: Cow<'a, str>,
    /// When the operator pinned it, for a task that stands in 고정.
    pinned: Option<u64>,
}

impl<'a> Standing<'a> {
    /// A task's standing from what its card publishes, its state, the time it
    /// stands by and its recency, so every list orders by the card alone.
    pub fn new(state: TaskState, since: Option<u64>, recency: Cow<'a, str>) -> Self {
        Self {
            state,
            since,
            recency,
            pinned: None,
        }
    }

    /// The standing of a task in 고정, pinned at `at`: first of all, in the
    /// order the pins were made, whatever its state or activity.
    pub fn pinned(self, at: Option<u64>) -> Self {
        Self { pinned: at, ..self }
    }

    fn of(card: &'a Card) -> Self {
        Self::new(card.state, card.since_unix_ms, Cow::Borrowed(&card.recency))
            .pinned(card.pinned_at_unix_ms)
    }

    pub fn order(&self, other: &Self) -> Ordering {
        match (self.pinned, other.pinned) {
            (Some(left), Some(right)) => return left.cmp(&right),
            (Some(_), None) => return Ordering::Less,
            (None, Some(_)) => return Ordering::Greater,
            (None, None) => {}
        }
        place(self.state)
            .cmp(&place(other.state))
            .then_with(|| match self.state {
                TaskState::NeedsYou => other.since.cmp(&self.since),
                TaskState::Revisit => self.since.cmp(&other.since),
                TaskState::Resting | TaskState::Working | TaskState::Waiting => {
                    newest_first(self.since, other.since)
                        .then_with(|| other.recency.cmp(&self.recency))
                }
                _ => other.recency.cmp(&self.recency),
            })
    }

    /// The standing as one key that sorts the way `order` does, for a list
    /// that mixes the rows of computers each of whose cores stood its own
    /// (the phone's 모든 기기 list, mission-131): it compares two keys as
    /// text and needs no rule of its own. The state's place, then per state
    /// the time it stands by and the recency, a later one written inverted
    /// so that it sorts first, and an unknown time placed as `order` places
    /// it. `recency` is digits (`SidebarAgentSnapshot::last_activity`).
    pub fn key(&self) -> String {
        // `!` sorts before every state's digits.
        if let Some(at) = self.pinned {
            return format!("!|{at:020}");
        }
        let place = place(self.state);
        let part = match self.state {
            TaskState::NeedsYou => match self.since {
                Some(since) => format!("0{}", later_first(&format!("{since:020}"))),
                None => "1".to_owned(),
            },
            TaskState::Revisit => match self.since {
                Some(since) => format!("1{since:020}"),
                None => "0".to_owned(),
            },
            TaskState::Resting | TaskState::Working | TaskState::Waiting => {
                let since = match self.since {
                    Some(since) => format!("0{}", later_first(&format!("{since:020}"))),
                    None => "1".to_owned(),
                };
                format!("{since}|{}", later_first(&self.recency))
            }
            _ => later_first(&self.recency),
        };
        format!("{place:02}|{part}")
    }
}

/// A state's place in the order of states; working and waiting share one, so
/// a row that starts or ends a wait keeps its place in 작업 중.
fn place(state: TaskState) -> u8 {
    match state {
        TaskState::Waiting => TaskState::Working as u8,
        state => state as u8,
    }
}

/// Digits written so that the later of two sorts first as text: each digit
/// turned around (`0` ↔ `9`), and an end mark above every digit, so a key
/// that is a prefix of a longer one, the earlier as written, sorts after it.
fn later_first(digits: &str) -> String {
    let mut out: String = digits
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_digit(9 - d, 10).expect("a digit turned around is a digit"),
            None => c,
        })
        .collect();
    out.push('~');
    out
}

/// The time a task stands by in its group (B9): in 내 차례 when its ask
/// began (`RowState::request_since`), in 다시 볼 것 since when it waits there
/// (`Revisit::since_unix_ms`), in 쉬는 중 the time its row shows, a read
/// ask's since it was asked (operator decision 2026-11-14) and every other
/// its latest actual prompt, and in 작업 중 its latest actual prompt
/// (operator decision 2026-12-06); none where the latest activity orders.
fn since(state: TaskState, read: bool, agent: &SidebarAgentSnapshot) -> Option<u64> {
    let revisit = agent.revisit.map(|revisit| revisit.since_unix_ms);
    match state {
        TaskState::NeedsYou => agent.state.request_since,
        TaskState::Revisit => revisit,
        TaskState::Resting if read => revisit.or(agent.last_prompt_at_unix_ms),
        TaskState::Resting | TaskState::Working | TaskState::Waiting => {
            agent.last_prompt_at_unix_ms
        }
        _ => None,
    }
}

/// The later time first and an unknown one last.
fn newest_first(left: Option<u64>, right: Option<u64>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => right.cmp(&left),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// A device another one delegated part of the task to (`→ mini`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OutDevice {
    pub device_id: String,
    /// The registered name; `None` names the core's own machine.
    pub label: Option<String>,
    pub project_id: String,
    pub pane_ids: Vec<String>,
}

/// Another project of the same device the task delegated to (`→ sasu`).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OutProject {
    pub project_id: String,
    pub label: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Card {
    /// The root agent's pane.
    pub root: String,
    pub state: TaskState,
    /// The group it stands in: 고정 for a pinned root that asks nothing of
    /// the operator, else its state's (`TaskState::group`).
    pub group: TaskGroup,
    /// When the operator pinned it, the order of 고정 (`Standing`); only on a
    /// card that stands there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pinned_at_unix_ms: Option<u64>,
    /// In `Resting` for an ask the operator read and has not answered: the
    /// list stands it first under 쉬는 중 with a hollow `!`, as every list
    /// leaves a read ask out of 내 차례 (operator decision 2026-11-23,
    /// replacing needs-you-cleanup D-04 and D-10).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub read: bool,
    /// The time the task stands by in its group (`since`), which every list
    /// of tasks orders it by (`Standing`); absent where its recency orders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_unix_ms: Option<u64>,
    /// `작업 → PR → 검토 → 머지` filled up to here (1 to 4); absent for a
    /// task that is only a conversation, with no worktree and no PR (B9).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<u8>,
    /// Every pane of the task on every device, the root first, then its
    /// descendants breadth first.
    pub members: Vec<String>,
    /// This project's checkouts the task works in, the root's first.
    pub checkouts: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out_devices: Vec<OutDevice>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out_projects: Vec<OutProject>,
    /// The latest activity of any member.
    pub recency: String,
}

/// Work a root on another device delegated into this project, drawn dashed
/// on this device's Overview and never counted in it (B14, D-18).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Incoming {
    pub root: String,
    pub root_device_id: String,
    pub root_device_label: Option<String>,
    pub root_project_id: String,
    /// The panes of the task in this project, shallowest first.
    pub pane_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Tasks {
    pub cards: Vec<Card>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub incoming: Vec<Incoming>,
    /// Cards whose root asks for the operator, blocked ones included and
    /// resolved ones not.
    pub needs_you: usize,
    /// The latest activity of the project's tasks, empty with none.
    pub recency: String,
}

impl Tasks {
    pub(crate) fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.incoming.is_empty()
    }
}

/// Where one agent runs.
#[derive(Clone)]
pub(super) struct Place<'a> {
    pub device_id: &'a str,
    pub device_label: Option<&'a str>,
    pub project: &'a WorkspaceSnapshot,
    pub checkout_id: &'a str,
    pub agent: &'a SidebarAgentSnapshot,
}

/// Every agent of every device, placed in its project, with the lineage
/// between them. A pane is counted once, at its first placement.
pub(super) struct Forest<'a> {
    places: HashMap<&'a str, Place<'a>>,
    order: Vec<&'a str>,
    children: HashMap<&'a str, Vec<&'a str>>,
}

/// The tasks of every project, keyed by `(device, project)`, and of every
/// device's projects together, keyed by device (B4, B6).
#[derive(Default)]
pub(super) struct Published {
    pub projects: HashMap<(String, String), Tasks>,
    pub devices: HashMap<String, Tasks>,
}

impl<'a> Forest<'a> {
    pub(super) fn new(places: impl IntoIterator<Item = Place<'a>>) -> Self {
        let mut forest = Self {
            places: HashMap::new(),
            order: Vec::new(),
            children: HashMap::new(),
        };
        for place in places {
            let id = place.agent.pane_id.as_str();
            if forest.places.contains_key(id) {
                continue;
            }
            forest.order.push(id);
            forest.places.insert(id, place);
        }
        for id in &forest.order {
            if let Some(parent) = forest.parent(id) {
                forest.children.entry(parent).or_default().push(id);
            }
        }
        forest
    }

    /// The parent this forest holds; a parent it does not hold makes a root
    /// (an unresolved parent machine included, B15).
    fn parent(&self, id: &str) -> Option<&'a str> {
        let parent = self
            .places
            .get(id)?
            .agent
            .lineage_parent_pane_id
            .as_deref()?;
        let (key, _) = self.places.get_key_value(parent)?;
        (*key != id).then_some(*key)
    }

    fn subtree(&self, root: &'a str) -> Vec<&'a str> {
        let mut seen = HashSet::from([root]);
        let mut result = vec![root];
        let mut index = 0;
        while let Some(id) = result.get(index).copied() {
            index += 1;
            for child in self.children.get(id).into_iter().flatten() {
                if seen.insert(child) {
                    result.push(child);
                }
            }
        }
        result
    }

    /// Every project's tasks and every device's.
    pub(super) fn publish(&self) -> Published {
        let mut result = Published::default();
        for root in self
            .order
            .iter()
            .copied()
            .filter(|id| self.parent(id).is_none())
        {
            let place = &self.places[root];
            let members = self.subtree(root);
            let card = self.card(place, &members);
            let key = (place.device_id.to_owned(), place.project.id.clone());
            for incoming in self.incoming(place, &members) {
                result
                    .projects
                    .entry(incoming.0)
                    .or_default()
                    .incoming
                    .push(incoming.1);
            }
            result
                .devices
                .entry(place.device_id.to_owned())
                .or_default()
                .cards
                .push(card.clone());
            result.projects.entry(key).or_default().cards.push(card);
        }
        for tasks in result
            .projects
            .values_mut()
            .chain(result.devices.values_mut())
        {
            self.settle(tasks);
        }
        result
    }

    /// The order inside each group (`Standing`) and the totals.
    fn settle(&self, tasks: &mut Tasks) {
        tasks
            .cards
            .sort_by(|a, b| Standing::of(a).order(&Standing::of(b)));
        tasks.needs_you = tasks
            .cards
            .iter()
            .filter(|c| {
                let agent = self.places[c.root.as_str()].agent;
                agent.group == "needs_you" && agent.resolved.is_none()
            })
            .count();
        tasks.recency = tasks
            .cards
            .iter()
            .map(|c| c.recency.as_str())
            .max()
            .unwrap_or_default()
            .to_owned();
    }

    fn card(&self, root: &Place<'a>, members: &[&'a str]) -> Card {
        let rows: Vec<&Place<'a>> = members.iter().map(|id| &self.places[*id]).collect();
        let mut checkouts = Vec::new();
        let mut out_devices: Vec<OutDevice> = Vec::new();
        let mut out_projects: Vec<OutProject> = Vec::new();
        for row in &rows {
            if row.device_id != root.device_id {
                match out_devices
                    .iter_mut()
                    .find(|d| d.device_id == row.device_id)
                {
                    Some(device) => device.pane_ids.push(row.agent.pane_id.clone()),
                    None => out_devices.push(OutDevice {
                        device_id: row.device_id.to_owned(),
                        label: row.device_label.map(str::to_owned),
                        project_id: row.project.id.clone(),
                        pane_ids: vec![row.agent.pane_id.clone()],
                    }),
                }
            } else if row.project.id != root.project.id {
                if !out_projects.iter().any(|p| p.project_id == row.project.id) {
                    out_projects.push(OutProject {
                        project_id: row.project.id.clone(),
                        label: row.project.label.clone(),
                    });
                }
            } else if !checkouts.iter().any(|c| c == row.checkout_id) {
                checkouts.push(row.checkout_id.to_owned());
            }
        }
        let stage = stage(&rows);
        let state = state(root, stage, &rows);
        let read = state == TaskState::Resting && read_ask(root.agent);
        let pinned_at_unix_ms = root
            .agent
            .pinned_at_unix_ms
            .filter(|_| state.group() != TaskGroup::NeedsYou);
        Card {
            root: root.agent.pane_id.clone(),
            state,
            group: match pinned_at_unix_ms {
                Some(_) => TaskGroup::Pinned,
                None => state.group(),
            },
            pinned_at_unix_ms,
            read,
            since_unix_ms: since(state, read, root.agent),
            stage,
            members: members.iter().map(|id| (*id).to_owned()).collect(),
            checkouts,
            out_devices,
            out_projects,
            recency: rows
                .iter()
                .map(|r| r.agent.last_activity.as_str())
                .max()
                .unwrap_or_default()
                .to_owned(),
        }
    }

    /// The dashed entries this task leaves on the other devices it reached.
    fn incoming(&self, root: &Place<'a>, members: &[&'a str]) -> Vec<((String, String), Incoming)> {
        let mut result: Vec<((String, String), Incoming)> = Vec::new();
        for id in members {
            let row = &self.places[*id];
            if row.device_id == root.device_id {
                continue;
            }
            let key = (row.device_id.to_owned(), row.project.id.clone());
            match result.iter_mut().find(|(k, _)| *k == key) {
                Some((_, entry)) => entry.pane_ids.push((*id).to_owned()),
                None => result.push((
                    key,
                    Incoming {
                        root: root.agent.pane_id.clone(),
                        root_device_id: root.device_id.to_owned(),
                        root_device_label: root.device_label.map(str::to_owned),
                        root_project_id: root.project.id.clone(),
                        pane_ids: vec![(*id).to_owned()],
                    },
                )),
            }
        }
        result
    }
}

/// A linked worktree of a Git project, not the primary checkout or a folder.
fn linked_worktree<'a>(place: &Place<'a>) -> Option<&'a crate::model::CheckoutSnapshot> {
    place
        .project
        .checkouts
        .iter()
        .find(|c| c.id == place.checkout_id)
        .filter(|c| place.project.is_git && c.is_worktree && !c.is_primary)
}

/// The furthest the task's pull requests reached (B9): one PR not merged
/// keeps the bar where that PR stands; a task with no PR has its work only,
/// and with no worktree either it is a conversation and has no bar.
fn stage(rows: &[&Place<'_>]) -> Option<u8> {
    let mut states: BTreeMap<&str, PrState> = BTreeMap::new();
    for row in rows {
        // The PRs a row holds the duty of; one merged before the operator's
        // last request keeps the row's mark but is not this request's
        // progress.
        for pull in row
            .agent
            .request
            .iter()
            .flat_map(|r| &r.pull_requests)
            .filter(|pull| pull.duty && pull.live)
        {
            states.entry(pull.url.as_str()).or_insert(pull.state());
        }
    }
    let open: Vec<_> = states.values().filter(|s| **s != PrState::Merged).collect();
    if !states.is_empty() {
        return Some(open.iter().map(|s| stage_of(**s)).min().unwrap_or(4));
    }
    rows.iter()
        .any(|r| linked_worktree(r).is_some())
        .then_some(1)
}

pub(crate) fn stage_of(state: PrState) -> u8 {
    match state {
        PrState::Mergeable => 3,
        PrState::Merged => 4,
        PrState::Failed | PrState::Pending | PrState::Draft | PrState::Closed => 2,
    }
}

/// An ask the operator read and has not answered, not put off with ☆.
fn read_ask(agent: &SidebarAgentSnapshot) -> bool {
    agent
        .revisit
        .is_some_and(|revisit| revisit.read_ask && !revisit.starred)
}

fn state(root: &Place<'_>, stage: Option<u8>, rows: &[&Place<'_>]) -> TaskState {
    let agent = root.agent;
    if agent.resolved.is_none() {
        // A block the operator read rests with its other read asks.
        if agent.demand == "error" && agent.group == "needs_you" {
            return TaskState::Blocked;
        }
        match agent.group.as_str() {
            "needs_you" => return TaskState::NeedsYou,
            "done" => return TaskState::Done,
            // The card stands where its row does: a turn whose end reached
            // the core before the screen stopped still works on the row, so
            // its card works too rather than passing 쉬는 중 on its way to
            // 읽을 것 (operator decision 2026-12-06). A wait keeps its own
            // state below.
            "working" if agent.wait.is_none() => return TaskState::Working,
            _ => {}
        }
        if crate::agent_state::is_running(agent) {
            return TaskState::Working;
        }
    }
    // The current state wins over the mark (D-04), a proven wait included
    // (operator decision 2026-11-11): the ★ lifts a task into 다시 볼 것 only
    // where it would otherwise fold away, at rest, after an automatic
    // resolution (an operator's 해결 having taken the ★) or with a read ask ☆
    // put off. A read ask not put off rests, first in 쉬는 중, and never
    // folds into 정리할 것 while it still asks (operator decision 2026-11-23).
    // A person's step the root waits on outside Needs You (a Hide Bot
    // thread's session, PRD Hide Bot 2 B17) is a wait too: the work is in
    // progress, not at rest.
    if agent.resolved.is_none() && (agent.wait.is_some() || agent.human_turn.is_some()) {
        return TaskState::Waiting;
    }
    if agent.revisit.is_some_and(|revisit| revisit.starred) {
        return TaskState::Revisit;
    }
    if read_ask(agent) {
        return TaskState::Resting;
    }
    let leftover = rows
        .iter()
        .filter_map(|r| linked_worktree(r))
        .any(|c| c.exists);
    if stage == Some(4) && leftover {
        TaskState::Cleanup
    } else {
        TaskState::Resting
    }
}

#[cfg(test)]
mod tests {
    use super::{Place, Standing, TaskGroup, TaskState, state};
    use crate::model::{AgentWait, SidebarAgentSnapshot, TurnPhase};
    use crate::sidebar::{SessionSnapshotPayload, project_agents};
    use std::borrow::Cow;

    /// An agent of the operator's own whose screen still works, its row in
    /// `group`, as the row is drawn in the same snapshot as its card.
    fn working_row(group: &str) -> SidebarAgentSnapshot {
        let payload: SessionSnapshotPayload = serde_json::from_value(serde_json::json!({"agents":
            [{"pane_id": "w1:p1", "agent": "claude", "agent_status": "working", "state_change_seq": 1}]
        }))
        .unwrap();
        let mut row = project_agents(payload).agents.remove(0);
        row.set_activity("working");
        row.group = group.into();
        row
    }

    fn card_of(row: &SidebarAgentSnapshot) -> TaskState {
        let project = crate::workspace::inspect_temporary(
            "/fixture/app",
            "device",
            &crate::workspace::PathIndex::default(),
        );
        let place = Place {
            device_id: "device",
            device_label: None,
            project: &project,
            checkout_id: "c1",
            agent: row,
        };
        state(&place, None, &[&place])
    }

    /// 작업 중 stands by the operator's latest request: a turn whose end
    /// bumped its row's latest change, or a row that went to wait, keeps its
    /// place, and only a new request brings a row to the top.
    #[test]
    fn working_tasks_stand_by_their_latest_request_not_their_latest_change() {
        use std::cmp::Ordering;
        let standing =
            |state, prompt, recency| Standing::new(state, Some(prompt), Cow::Borrowed(recency));
        // a asked first; its turn just ended, so its latest change is newer than b's.
        let a = standing(TaskState::Working, 100, "0000000000500");
        let b = standing(TaskState::Working, 200, "0000000000300");
        assert_eq!(
            b.order(&a),
            Ordering::Less,
            "the later request stands first"
        );
        // a goes to wait on its children: still under b, above nothing new.
        let a_waits = standing(TaskState::Waiting, 100, "0000000000600");
        assert_eq!(b.order(&a_waits), Ordering::Less);
        // b goes to wait: it keeps its place above a.
        let b_waits = standing(TaskState::Waiting, 200, "0000000000700");
        assert_eq!(b_waits.order(&a), Ordering::Less);
        // A new request to a brings it to the top.
        let a_asked = standing(TaskState::Working, 800, "0000000000800");
        assert_eq!(a_asked.order(&b), Ordering::Less);
        // A row with no request yet stands after those with one, by its recency.
        let started = Standing::new(TaskState::Working, None, Cow::Borrowed("0000000000900"));
        assert_eq!(b.order(&started), Ordering::Less);
    }

    /// A turn's end can reach the core from the transcript before the screen
    /// stops: the row still works, and its card stands with it in 작업 중
    /// rather than resting for one snapshot and then moving to 읽을 것, which
    /// slid the task list twice for one change (mission-135).
    #[test]
    fn a_card_stands_in_its_rows_group_while_the_screen_still_works() {
        let mut row = working_row("working");
        row.turn.phase = TurnPhase::Resting;
        assert_eq!(card_of(&row).group(), TaskGroup::Working);
        assert_eq!(card_of(&row), TaskState::Working);
        // A row that waits on its children stays a wait, in the same group.
        row.wait = Some(AgentWait::Children);
        assert_eq!(card_of(&row), TaskState::Waiting);
        // A row at rest rests, its card too.
        let mut resting = working_row("seen");
        resting.set_activity("stopped");
        assert_eq!(card_of(&resting).group(), TaskGroup::Resting);
    }

    /// with-hide/hide#3587: a pinned root's card stands in 고정 with its own
    /// state kept, and in 내 차례 while it asks.
    #[test]
    fn a_pinned_card_stands_in_the_pinned_group_unless_it_asks() {
        let card = |row: &SidebarAgentSnapshot| {
            let project = crate::workspace::inspect_temporary(
                "/fixture/app",
                "device",
                &crate::workspace::PathIndex::default(),
            );
            let forest = super::Forest::new([Place {
                device_id: "device",
                device_label: None,
                project: &project,
                checkout_id: "c1",
                agent: row,
            }]);
            forest
                .publish()
                .devices
                .remove("device")
                .unwrap()
                .cards
                .remove(0)
        };
        let mut row = working_row("working");
        row.pinned_at_unix_ms = Some(7);
        let pinned = card(&row);
        assert_eq!(
            (pinned.group, pinned.state, pinned.pinned_at_unix_ms),
            (TaskGroup::Pinned, TaskState::Working, Some(7))
        );
        row.group = "needs_you".into();
        let asks = card(&row);
        assert_eq!(
            (asks.group, asks.pinned_at_unix_ms),
            (TaskGroup::NeedsYou, None)
        );
    }

    /// Every standing of a spread of states, times and recencies, sorted by
    /// its key, lies in the order `order` gives: a mixed list sorted by the
    /// keys alone stands its rows as each core's own list does.
    #[test]
    fn standing_keys_sort_as_standings_order() {
        let states = [
            TaskState::NeedsYou,
            TaskState::Blocked,
            TaskState::Working,
            TaskState::Waiting,
            TaskState::Done,
            TaskState::Revisit,
            TaskState::Resting,
            TaskState::Cleanup,
        ];
        let times = [
            None,
            Some(5),
            Some(1_796_000_000_000),
            Some(1_796_000_000_001),
        ];
        let recencies = [
            "",
            "0000000042",
            "1796000000000",
            "1796000000001",
            "17960000000001",
        ];
        let mut all = Vec::new();
        for state in states {
            for since in times {
                for recency in recencies {
                    all.push(Standing::new(state, since, Cow::Borrowed(recency)));
                }
            }
        }
        for at in [5, 1_796_000_000_000] {
            all.push(Standing::new(TaskState::Resting, None, Cow::Borrowed("")).pinned(Some(at)));
        }
        for left in &all {
            for right in &all {
                assert_eq!(
                    left.key().cmp(&right.key()),
                    left.order(right),
                    "{left:?} against {right:?}"
                );
            }
        }
    }
}
