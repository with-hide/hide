//! Per-surface scope membership and counts. Physical groups, root headings
//! and request rows deliberately have different membership.
use crate::agent_state::{AgentGroup, RequestVerb};
use crate::model::{MarkCountsSnapshot, SidebarAgentSnapshot, WorkspaceSnapshot};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

/// One connection request that waits for the operator (PRD
/// external-connections B21): the line the sidebar's 내 차례 draws and the
/// one notice reads, so neither joins the `access` section.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ConnectionRequestLine {
    /// The request an approval or a refusal names; a newer request of the
    /// name replaces it.
    pub id: String,
    /// The line it stands on, which the newer request keeps.
    pub line: String,
    pub name: String,
    /// The bot it asks to talk with, by name; absent for a full connection.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    pub since_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct GroupCounts {
    pub needs_you: usize,
    pub done: usize,
    pub working: usize,
    pub seen: usize,
}
impl GroupCounts {
    fn add(&mut self, group: &str) {
        match group {
            "needs_you" => self.needs_you += 1,
            "done" => self.done += 1,
            "working" => self.working += 1,
            "seen" => self.seen += 1,
            _ => {} // An unfamiliar group is still a named section below.
        }
    }
}

/// The group each kind of a scope's own lines, the items with no agent row
/// to carry them, stands in: the one place it is decided (operator decision
/// 2026-12-03). The scope counts each list in the group named here and
/// publishes the table (`Scope::own_groups`, the phone's automations frame
/// for an automation's lines), so the desktop and the phone place each line
/// where its count stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct OwnGroups {
    /// A mission's own item: a node waits on the operator.
    pub mission_asks: AgentGroup,
    /// An automation stopped for a person to fix.
    pub automation_asks: AgentGroup,
    /// A once automation's ended run, a result to read.
    pub automation_looks: AgentGroup,
    /// A Hide Bot thread that asks.
    pub desk_asks: AgentGroup,
    /// A Hide Bot thread's finished reply not read yet, a result to read as
    /// a session's finished turn is (mission-132 bot-reads).
    pub desk_reads: AgentGroup,
    /// A connection request that waits for the operator's approval.
    pub connection_requests: AgentGroup,
}

pub const OWN_GROUPS: OwnGroups = OwnGroups {
    mission_asks: AgentGroup::NeedsYou,
    automation_asks: AgentGroup::NeedsYou,
    automation_looks: AgentGroup::Done,
    desk_asks: AgentGroup::NeedsYou,
    desk_reads: AgentGroup::Done,
    connection_requests: AgentGroup::NeedsYou,
};

impl Default for OwnGroups {
    fn default() -> Self {
        OWN_GROUPS
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct GroupRows {
    pub group: String,
    pub rows: Vec<RowRef>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Member {
    pub pane_id: String,
    pub project_id: String,
    pub checkout_id: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TreeRow {
    pub pane_id: String,
    pub occurrence: usize,
    pub depth: usize,
    pub descendants: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Section {
    pub group: String,
    pub rows: Vec<TreeRow>,
    pub count: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RequestRow {
    /// Index into this scope's members; a pane can belong to two projects.
    pub member: usize,
    pub children: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RequestGroup {
    pub verb: RequestVerb,
    /// Index into this scope's request rows, already in display order.
    pub rows: Vec<usize>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Requests {
    pub rows: Vec<RequestRow>,
    pub groups: Vec<RequestGroup>,
    pub counts: BTreeMap<RequestVerb, usize>,
    pub todo: usize,
    pub answer: usize,
}

impl Default for Requests {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            groups: Vec::new(),
            counts: VERBS.into_iter().map(|verb| (verb, 0)).collect(),
            todo: 0,
            answer: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Buckets {
    pub turn: usize,
    pub working: usize,
    pub delegating: usize,
    pub resting: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
pub struct TurnCounts {
    pub question: usize,
    pub approval: usize,
    pub error: usize,
    pub done: usize,
}

/// The raised sections and how many rows each lists before its "N more": the
/// sidebar's Needs You and Done, and the phone's 내 차례 and 읽을 것, which
/// stop at the same counts.
pub const RAISED_SHOWN: [(&str, usize); 2] = [("needs_you", 5), ("done", 3)];

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Raised {
    pub group: String,
    pub shown: Vec<RowRef>,
    pub more: Vec<RowRef>,
}

/// A scope carries both physical totals and Overview membership. The latter
/// uses the first checkout owner and deduplicates inside each project, as the
/// former web scope did; the checkout badge still uses its last-owner tally.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
pub struct Scope {
    pub overview_needs_you: usize,
    pub has_working: bool,
    pub relations: BTreeMap<String, Vec<super::relations::Group>>,
    pub listed: Vec<Listed>,
    pub places: BTreeMap<String, Place>,
    pub places_live: bool,
    #[serde(skip_serializing_if = "super::tasks::Tasks::is_empty")]
    pub tasks: super::tasks::Tasks,
    pub closes: BTreeMap<String, super::close::Consequence>,
    pub prs: crate::agent_state::work::board::Board,
    /// A project's 현황 (PRD lane-two-columns B27-B38); absent elsewhere.
    #[serde(skip_serializing_if = "super::project_status::ProjectStatus::is_absent")]
    pub status: super::project_status::ProjectStatus,
    /// A Git checkout's mark, the one its project's dots use (B30); absent
    /// on a project's or device's scope and while the worktree is unread.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_mark: Option<&'static str>,
    pub raised: Vec<Raised>,
    /// The missions that are their own Needs You item on a device's scope:
    /// a node waits on the operator and no Conductor or worker row carries
    /// it (PRD mission-node-simple D-19, B14), oldest first. Each is counted
    /// in `overview_needs_you` and `groups.needs_you`, so the Overview, the
    /// device rail and the sidebar's Needs You read one number.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mission_asks: Vec<String>,
    /// The automations that stopped for a person to fix, each its own
    /// Needs You line on its machine's scope (PRD automations D-12, B23),
    /// oldest first, counted as a mission's own ask is.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automation_asks: Vec<String>,
    /// The once automations whose run ended and waits for the operator to
    /// open it (mission-104 O-4, `AutomationSnapshot::look_run`), each its
    /// own line to read on its machine's scope, the one that ended first
    /// first, counted in `groups.done` beside the finished agents: a result
    /// to read is not the operator's turn (operator decision 2026-12-03).
    /// No phone is pushed for them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automation_looks: Vec<String>,
    /// The Hide Bot threads that ask the operator, by number, each its own
    /// Needs You line on the scope of the machine that runs Hide Bot (PRD
    /// hide-bot-threads D-29, B53, B54), in `desk_threads.asks`' order and
    /// counted as an automation's ask is; no phone reads it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub desk_asks: Vec<u64>,
    /// The Hide Bot threads that hold a finished reply no window has read,
    /// by number, each its own line to read on the scope of the machine that
    /// runs Hide Bot, in `desk_threads.reads`' order and counted in
    /// `groups.done` beside the finished agents, as a session's finished
    /// turn is (mission-132 bot-reads); never in Needs You nor pushed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub desk_reads: Vec<u64>,
    /// The connection requests waiting for the operator, each its own Needs
    /// You line on the scope of the core's machine, oldest first, counted in
    /// `overview_needs_you` and `groups.needs_you` as `desk_asks` are; no
    /// phone reads it (PRD external-connections B21).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connection_requests: Vec<ConnectionRequestLine>,
    /// The group each of the lists above stands in, which its lines are
    /// counted in and drawn in.
    pub own_groups: OwnGroups,
    /// How many lines 내 차례 lists: on a device's scope its `needs_you`
    /// `raised` rows and the own lines `own_groups` puts there; on the
    /// navigator's scope every device's together, the one number the app
    /// icon shows (operator decision 2026-12-03).
    pub needs_you_lines: usize,
    pub owners: BTreeMap<String, String>,
    pub badge_total: usize,
    pub rows: Vec<RowRef>,
    pub total: usize,
    pub overview_total: usize,
    pub roots: Vec<RowRef>,
    pub groups: GroupCounts,
    pub group_rows: Vec<GroupRows>,
    pub descendants: BTreeMap<String, usize>,
    pub children: BTreeMap<String, Vec<String>>,
    pub marks: MarkCountsSnapshot,
    pub sections: Vec<Section>,
    pub members: Vec<Member>,
    pub buckets: Buckets,
    pub turns: TurnCounts,
    pub requests: Requests,
    pub folded: BTreeMap<String, super::lineage::Folded>,
    pub tree: super::lineage::Tree,
    pub sidebar_tree: super::lineage::Tree,
    pub global_tree: super::lineage::Tree,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Listed {
    pub pane_id: String,
    pub device_id: String,
    pub device_label: Option<String>,
    pub remote: bool,
    pub index: usize,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Place {
    pub project_id: String,
    pub checkout_id: String,
    pub kind: &'static str,
}

/// An external tool's cell beside the devices (PRD hide-external-control
/// D-45, D-46, D-47): one per tool connected at Act, work or none, holding
/// only the rows and missions the tool keeps, on every device it reached.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ToolCell {
    /// The connection's id, as the access section and a row's `tool` name it.
    pub connection: String,
    pub name: String,
    /// What waits on the tool's answer, the cell's grey number: its tasks
    /// whose root asks or is blocked, and its missions that are their own
    /// ask. Never counted in the operator's Needs You, badge or notices
    /// (D-46, B41).
    pub turn: usize,
    /// The tool's work per device that holds any, in the devices' order.
    pub devices: Vec<ToolDevice>,
    /// The tool's missions that are their own ask, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mission_asks: Vec<String>,
}

/// An external tool's work on one device: its 태스크 cards, grouped by the
/// tool's turn (`tool_cell_group`), the Overview's members, and the
/// checkouts its sessions work in, which the cell's 프로젝트 tab draws.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ToolDevice {
    pub device_id: String,
    pub tasks: super::tasks::Tasks,
    pub members: Vec<Member>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checkouts: Vec<ToolCheckout>,
}

/// A checkout that holds a session an external tool keeps, as the cell's
/// 프로젝트 tab draws it in place of the operator's (operator decision
/// 2026-11-15, the tool's space reads as the operator's own, D-55): the tree
/// of the tool's sessions there, built by the operator's checkout tree's
/// rule (`lineage::sidebar_tree`), which leaves the tool's rows out of
/// theirs, and the marks its row's badge counts, as a checkout's
/// `agent_summary.marks` are. A checkout where the tool has only a delegated
/// child has none: the child is drawn under its root, as on the operator's
/// side.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ToolCheckout {
    pub project_id: String,
    pub checkout_id: String,
    pub sidebar_tree: super::lineage::Tree,
    pub marks: MarkCountsSnapshot,
}

/// The rows connection `connection`'s tool keeps on each connected device,
/// each carrying the group it stands in within the tool's cell.
fn tool_rows(devices: &[DeviceRows<'_>], connection: &str) -> Vec<Vec<SidebarAgentSnapshot>> {
    devices
        .iter()
        .map(|device| {
            if !device.connected {
                return Vec::new();
            }
            device
                .agents
                .iter()
                .filter(|row| {
                    row.tool
                        .as_ref()
                        .is_some_and(|tool| tool.owns && tool.connection == connection)
                })
                .map(|row| {
                    let mut row = (*row).clone();
                    row.group = crate::agent_state::tool_cell_group(&row).name().to_owned();
                    row
                })
                .collect()
        })
        .collect()
}

/// One tool's cell, from the rows it keeps (`tool_rows`, in `devices`'
/// order), without its mission asks, which `Cache::apply` lays on. A tool
/// keeping no row has an empty cell, built without a pass over the panes.
/// `family` is the refresh's index of every device's rows, which a
/// checkout's tree opens its children from, as the operator's trees do.
fn tool_cell(
    connection: &str,
    name: &str,
    devices: &[DeviceRows<'_>],
    rows: &[Vec<SidebarAgentSnapshot>],
    family: &super::lineage::Family<'_>,
) -> ToolCell {
    if rows.iter().all(Vec::is_empty) {
        return ToolCell {
            connection: connection.to_owned(),
            name: name.to_owned(),
            turn: 0,
            devices: Vec::new(),
            mission_asks: Vec::new(),
        };
    }
    let mut places = Vec::new();
    let mut checkouts = Vec::with_capacity(devices.len());
    for (device, rows) in devices.iter().zip(rows) {
        let by_pane: HashMap<_, _> = rows.iter().map(|row| (row.pane_id.as_str(), row)).collect();
        // The kept rows as the device lists them, which a tree's references
        // name; `rows` are copies regrouped for the cell's 태스크 list.
        let kept: Vec<_> = device
            .agents
            .iter()
            .copied()
            .filter(|row| by_pane.contains_key(row.pane_id.as_str()))
            .collect();
        let mut held = Vec::new();
        for project in &device.projects {
            for checkout in &project.checkouts {
                let mut here = Vec::new();
                for pane in checkout.tabs.iter().flat_map(|t| &t.panes) {
                    if let Some(agent) = by_pane.get(pane.id.as_str()) {
                        places.push(super::tasks::Place {
                            device_id: device.id,
                            device_label: device.label,
                            project,
                            checkout_id: checkout.id.as_str(),
                            agent,
                        });
                        here.push(pane.id.as_str());
                    }
                }
                if here.is_empty() {
                    continue;
                }
                let physical: Vec<_> = kept
                    .iter()
                    .copied()
                    .filter(|row| here.contains(&row.pane_id.as_str()))
                    .collect();
                let sidebar_tree = super::lineage::sidebar_tree(&physical, family);
                if sidebar_tree.rows.is_empty() {
                    continue;
                }
                let mut marks = MarkCountsSnapshot::default();
                let mut counted = HashSet::new();
                for row in physical {
                    if counted.insert(row.pane_id.as_str()) {
                        crate::agent_state::RowMark::count_row(row, &mut marks);
                    }
                }
                held.push(ToolCheckout {
                    project_id: project.id.clone(),
                    checkout_id: checkout.id.clone(),
                    sidebar_tree,
                    marks,
                });
            }
        }
        checkouts.push(held);
    }
    let mut tasks = super::tasks::Forest::new(places).publish().devices;
    let devices: Vec<ToolDevice> = devices
        .iter()
        .zip(rows)
        .zip(checkouts)
        .filter_map(|((device, rows), checkouts)| {
            let listed: Vec<_> = rows.iter().collect();
            let members = members(&device.projects, &listed);
            let tasks = tasks.remove(device.id).unwrap_or_default();
            (!tasks.is_empty() || !members.is_empty() || !checkouts.is_empty()).then(|| {
                ToolDevice {
                    device_id: device.id.to_owned(),
                    tasks,
                    members,
                    checkouts,
                }
            })
        })
        .collect();
    ToolCell {
        connection: connection.to_owned(),
        name: name.to_owned(),
        turn: devices.iter().map(|device| device.tasks.needs_you).sum(),
        devices,
        mission_asks: Vec::new(),
    }
}

const GROUPS: [&str; 4] = ["needs_you", "done", "working", "seen"];
const VERBS: [RequestVerb; 8] = [
    RequestVerb::Answer,
    RequestVerb::Fix,
    RequestVerb::Review,
    RequestVerb::Stopped,
    RequestVerb::Result,
    RequestVerb::Working,
    RequestVerb::Waiting,
    RequestVerb::Idle,
];

pub(super) fn members(
    projects: &[&WorkspaceSnapshot],
    agents: &[&SidebarAgentSnapshot],
) -> Vec<Member> {
    let mut result = Vec::new();
    for project in projects {
        let mut owners = HashMap::new();
        for checkout in &project.checkouts {
            for pane in checkout.tabs.iter().flat_map(|tab| &tab.panes) {
                owners
                    .entry(pane.id.as_str())
                    .or_insert(checkout.id.as_str());
            }
        }
        let mut seen = HashSet::new();
        for agent in agents {
            if let Some(checkout) = owners.get(agent.pane_id.as_str())
                && seen.insert(agent.pane_id.as_str())
            {
                result.push(Member {
                    pane_id: agent.pane_id.clone(),
                    project_id: project.id.clone(),
                    checkout_id: (*checkout).to_owned(),
                });
            }
        }
    }
    result
}

pub(super) fn project_marks(projects: &[&WorkspaceSnapshot]) -> MarkCountsSnapshot {
    let mut counts = MarkCountsSnapshot::default();
    for marks in projects
        .iter()
        .flat_map(|p| &p.checkouts)
        .map(|c| c.agent_summary.marks)
    {
        counts.turn += marks.turn;
        counts.going += marks.going;
        counts.done += marks.done;
        counts.unread += marks.unread;
    }
    counts
}

/// A BFS over rows this particular surface actually holds. A disconnected
/// device's retained row is not a descendant of its connected-device list.
pub(super) fn descendants<'a>(
    agent: &SidebarAgentSnapshot,
    rows: &HashMap<&str, &'a SidebarAgentSnapshot>,
) -> Vec<&'a SidebarAgentSnapshot> {
    let mut seen = HashSet::new();
    let mut queue = std::collections::VecDeque::from(agent.lineage_child_pane_ids.clone());
    let mut result = Vec::new();
    while let Some(id) = queue.pop_front() {
        if id == agent.pane_id || !seen.insert(id.clone()) {
            continue;
        }
        let Some(row) = rows.get(id.as_str()) else {
            continue;
        };
        result.push(*row);
        queue.extend(row.lineage_child_pane_ids.iter().cloned());
    }
    result
}

fn sections(agents: &[&SidebarAgentSnapshot]) -> Vec<Section> {
    let references = row_references(agents);
    let by_pane: HashMap<_, _> = agents
        .iter()
        .map(|row| (row.pane_id.as_str(), *row))
        .collect();
    let mut groups: Vec<&str> = GROUPS.into();
    for row in agents {
        if !groups.contains(&row.group.as_str()) {
            groups.push(&row.group);
        }
    }
    fn visit(
        agent: &SidebarAgentSnapshot,
        depth: usize,
        by_pane: &HashMap<&str, &SidebarAgentSnapshot>,
        references: &HashMap<*const SidebarAgentSnapshot, RowRef>,
        seen: &mut HashSet<String>,
        rows: &mut Vec<TreeRow>,
    ) {
        if !seen.insert(agent.pane_id.clone()) {
            return;
        }
        rows.push(TreeRow {
            pane_id: agent.pane_id.clone(),
            occurrence: references[&(agent as *const _)].occurrence,
            depth,
            descendants: descendants(agent, by_pane).len(),
        });
        if agent.lineage_collapsed {
            return;
        }
        for id in &agent.lineage_child_pane_ids {
            if let Some(child) = by_pane.get(id.as_str()) {
                visit(child, depth + 1, by_pane, references, seen, rows);
            }
        }
    }
    groups
        .into_iter()
        .filter_map(|group| {
            let roots: Vec<_> = agents
                .iter()
                .filter(|row| row.state.root && row.group == group)
                .collect();
            if roots.is_empty() {
                return None;
            }
            let mut rows = Vec::new();
            let mut count = 0;
            for root in roots {
                count += 1 + descendants(root, &by_pane).len();
                visit(
                    root,
                    0,
                    &by_pane,
                    &references,
                    &mut HashSet::new(),
                    &mut rows,
                );
            }
            Some(Section {
                group: group.to_owned(),
                rows,
                count,
            })
        })
        .collect()
}

/// `all` is the rows of the scope's own device, which its requests and close
/// lists read. `family` indexes every device's rows once per refresh, and a
/// tree opens its children there: a delegation crosses machines
/// (`spawn --device`), so a parent's child is not always on its device.
/// `threads` is a checkout's bot group sessions, which only its sidebar tree
/// draws (`tree_rows`); none for a project, a device or the whole.
pub(super) fn scope(
    physical: &[&SidebarAgentSnapshot],
    threads: &[&SidebarAgentSnapshot],
    members: Vec<Member>,
    all: &[&SidebarAgentSnapshot],
    family: &super::lineage::Family<'_>,
    marks: MarkCountsSnapshot,
) -> Scope {
    let by_pane: HashMap<_, _> = all.iter().map(|row| (row.pane_id.as_str(), *row)).collect();
    let in_scope: HashSet<_> = members
        .iter()
        .map(|member| member.pane_id.as_str())
        .collect();
    let mut value = Scope {
        marks,
        sections: sections(physical),
        sidebar_tree: super::lineage::sidebar_tree(&tree_rows(physical, threads), family),
        ..Scope::default()
    };
    let references = row_references(physical);
    for row in physical {
        value.rows.push(references[&(*row as *const _)].clone());
        value.groups.add(&row.group);
        if row.state.needs_you {
            value.overview_needs_you += 1;
        }
        if row.state.root {
            value.roots.push(references[&(*row as *const _)].clone());
        }
    }
    let mut groups: Vec<&str> = GROUPS.into();
    for row in physical {
        if !groups.contains(&row.group.as_str()) {
            groups.push(&row.group);
        }
    }
    value.group_rows = groups
        .into_iter()
        .filter_map(|group| {
            let rows: Vec<_> = physical
                .iter()
                .filter(|row| row.group == group)
                .map(|row| references[&(*row as *const _)].clone())
                .collect();
            if rows.is_empty() {
                None
            } else {
                Some(GroupRows {
                    group: group.to_owned(),
                    rows,
                })
            }
        })
        .collect();
    let physical_index: HashMap<_, _> = physical
        .iter()
        .map(|row| (row.pane_id.as_str(), *row))
        .collect();
    value.descendants = physical
        .iter()
        .map(|row| (row.pane_id.clone(), descendants(row, &physical_index).len()))
        .collect();
    value.children = physical
        .iter()
        .map(|row| {
            (
                row.pane_id.clone(),
                row.lineage_child_pane_ids
                    .iter()
                    .filter(|id| physical_index.contains_key(id.as_str()))
                    .cloned()
                    .collect(),
            )
        })
        .collect();
    let first_by_pane: HashMap<_, _> = all
        .iter()
        .rev()
        .map(|row| (row.pane_id.as_str(), *row))
        .collect();
    for (member, place) in members.iter().enumerate() {
        let row = first_by_pane[place.pane_id.as_str()];
        match row.state.bucket {
            "turn" => value.buckets.turn += 1,
            "working" => value.buckets.working += 1,
            "delegating" => value.buckets.delegating += 1,
            "resting" => value.buckets.resting += 1,
            other => unreachable!("core emitted unknown bucket {other}"),
        }
        if row.group == "done" {
            value.turns.done += 1;
        }
        if row.state.needs_you {
            match row.demand.as_str() {
                "question" => value.turns.question += 1,
                "approval" => value.turns.approval += 1,
                "error" => value.turns.error += 1,
                _ => {}
            }
        }
        if row.delegated
            && row
                .lineage_parent_pane_id
                .as_deref()
                .is_some_and(|parent| in_scope.contains(parent))
        {
            continue;
        }
        value.requests.rows.push(RequestRow {
            member,
            children: row
                .close_descendant_pane_ids
                .iter()
                .filter(|id| by_pane.contains_key(id.as_str()))
                .rev()
                .cloned()
                .collect(),
        });
    }
    for verb in VERBS {
        let row_of = |index: usize| {
            first_by_pane[members[value.requests.rows[index].member].pane_id.as_str()]
        };
        let mut indices: Vec<_> = (0..value.requests.rows.len())
            .filter(|&index| row_of(index).state.verb == verb)
            .collect();
        let todo = matches!(
            verb,
            RequestVerb::Answer
                | RequestVerb::Fix
                | RequestVerb::Review
                | RequestVerb::Stopped
                | RequestVerb::Result
        );
        indices.sort_by(|&a, &b| {
            let (a, b) = (row_of(a), row_of(b));
            if todo {
                // The old client used MAX_SAFE_INTEGER for a missing block.
                a.request
                    .as_ref()
                    .map_or(9_007_199_254_740_991, |r| r.verb_since_unix_ms)
                    .cmp(
                        &b.request
                            .as_ref()
                            .map_or(9_007_199_254_740_991, |r| r.verb_since_unix_ms),
                    )
            } else {
                b.last_activity.cmp(&a.last_activity)
            }
        });
        value.requests.counts.insert(verb, indices.len());
        if todo {
            value.requests.todo += indices.len();
        }
        if verb == RequestVerb::Answer {
            value.requests.answer = indices.len();
        }
        if !indices.is_empty() {
            value.requests.groups.push(RequestGroup {
                verb,
                rows: indices,
            });
        }
    }
    value.total = physical.len();
    value.overview_total = members.len();
    value.members = members;
    value
}

#[derive(Clone, Debug, PartialEq)]
struct TaskInput {
    is_git: bool,
    label: String,
    checkouts: Vec<TaskCheckoutInput>,
}

type TaskCheckoutInput = (
    bool,
    bool,
    bool,
    bool,
    Option<crate::model::PullRequestBadge>,
);

#[derive(Clone, Debug, PartialEq)]
struct CheckoutInput {
    closes_task_keys: Vec<String>,
    id: String,
    summary: crate::model::CheckoutAgentSummary,
    tabs: Vec<(Option<String>, Vec<super::close::PaneInput>)>,
    /// Its bot groups' tabs, whose sessions its sidebar tree draws
    /// (`bot_tab_rows`).
    bot_tabs: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct PlaceInput {
    task_facts: TaskInput,
    device: String,
    project: String,
    pull_requests: Vec<crate::model::PullRequestSnapshot>,
    tasks: Vec<crate::tasks::TaskSnapshot>,
    repository: Option<String>,
    checkout_work: Vec<(Option<String>, bool, bool, Option<String>)>,
    checkout_labels: Vec<(String, Option<String>, Option<u32>)>,
    checkouts: Vec<CheckoutInput>,
    /// What the Project tool's Git counts read (B30).
    git_facts: Vec<GitInput>,
    /// What the Project tool's 흘린 것 reads beyond `git_facts`
    /// (project-panel-results B6, B7): each checkout's branch, base, changed
    /// file count, head, last commit and pull request checks.
    stray_facts: Vec<StrayInput>,
    /// The last session the record says ran in each worktree with something
    /// left.
    recorded_runs: Vec<super::project_status::RecordedRun>,
}

/// A checkout's branch and base, changed files, head, last commit time, and
/// its pull request's number, badge, draft and checks.
type StrayInput = (
    Option<String>,
    Option<String>,
    u32,
    Option<String>,
    Option<u64>,
    Option<(
        u32,
        crate::model::PullRequestBadge,
        bool,
        crate::model::PullRequestChecks,
    )>,
);

/// A checkout's worktree (missing, main, dirty, behind its upstream), its
/// unpushed count, commits since its base, whether it has a pull request,
/// is primary and has landed.
type GitInput = (
    Option<(bool, bool, bool, Option<u32>, Option<bool>)>,
    Option<u32>,
    u32,
    bool,
    bool,
    bool,
);

#[derive(Clone, Debug, PartialEq)]
struct DeviceInput {
    id: String,
    label: Option<String>,
    connected: bool,
    agents: Vec<SidebarAgentSnapshot>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Input {
    places: Vec<PlaceInput>,
    devices: Vec<DeviceInput>,
    /// The minute the PRs list was last judged in: a working agent turns
    /// stalled and a pull request turns old with the clock alone (PRD
    /// work-tab-pr-lens D-10, D-11), and nothing else would republish.
    clock_minute: u64,
    /// The operator's 놔두기 on 흘린 것 rows (project-panel-results D-17).
    stray_dismissals: std::collections::BTreeMap<String, super::project_status::StrayDismissal>,
    /// The tools that have a cell (`Cache::tools`).
    tools: Vec<(String, String)>,
}

/// One owned comparison input, bounded by the snapshot's agents and catalog.
/// Terminal output, elapsed clocks and unrelated UI changes never enter it.
#[derive(Default)]
pub(crate) struct Cache {
    previous: Option<Input>,
    /// Counts the projections whose input moved, for a reader that follows
    /// the same input (the project tasks).
    pub(crate) input_generation: u64,
    output: Output,
    /// Where each pull request stood on the last projection, by project: a
    /// pull request GitHub has not judged yet keeps its place (B12).
    placements: HashMap<(String, String), HashMap<u32, &'static str>>,
    /// The projects whose 흘린 것 was past its cap on the last projection,
    /// so a crossing is logged once.
    strays_over: HashSet<(String, String)>,
    /// Each device's missions that are their own Needs You item, as the
    /// mission views last marked them; laid on the device scopes and the
    /// overall one at every apply, never into the cached output.
    mission_asks: BTreeMap<String, Vec<String>>,
    /// Each device's automations that are their own Needs You line: those
    /// stopped for a person, and the once ones whose run waits to be opened.
    automation_asks: BTreeMap<String, Vec<String>>,
    automation_looks: BTreeMap<String, Vec<String>>,
    /// The Hide Bot threads that ask, and those with a finished reply not
    /// read, on the machine that runs Hide Bot.
    desk_asks: BTreeMap<String, Vec<u64>>,
    desk_reads: BTreeMap<String, Vec<u64>>,
    /// The connection requests that wait, on the core's machine.
    connection_requests: BTreeMap<String, Vec<ConnectionRequestLine>>,
    /// The bots in own mode, by connection id and name, in the access list's
    /// order: each has a cell (PRD hide-external-control D-47, mission-87);
    /// an all-mode bot's work is the operator's and has none.
    tools: Vec<(String, String)>,
    /// Each tool's missions that are their own ask, by connection, laid on
    /// its cell at every apply as `mission_asks` is on a device's.
    tool_asks: BTreeMap<String, Vec<String>>,
}

#[derive(Default)]
struct Output {
    projects: HashMap<(String, String), Scope>,
    checkouts: HashMap<(String, String), Scope>,
    devices: HashMap<String, Scope>,
    overall: Scope,
    tools: Vec<ToolCell>,
}

struct DeviceRows<'a> {
    id: &'a str,
    /// The registered name; `None` for the core's own machine, which the
    /// shell names in its language.
    label: Option<&'a str>,
    connected: bool,
    projects: Vec<&'a WorkspaceSnapshot>,
    /// Every row the device lists, for lookups by pane.
    agents: Vec<&'a SidebarAgentSnapshot>,
    /// The rows the operator's own lists enumerate: a row a home or an
    /// external tool keeps is left out unless it is in Needs You (PRD
    /// hide-ai-work-home D-13, PRD hide-external-control B26), so no tree,
    /// section, count, request or graph names it.
    listed: Vec<&'a SidebarAgentSnapshot>,
}

/// The rows a checkout's tree draws: `listed` without the rows a home, an
/// external tool or a bot thread keeps, which the raised Needs You and
/// Sessions lists draw and no checkout's tree does (PRD hide-ai-work-home
/// D-17, PRD hide-external-control B29, PRD Hide Bot 2 B20), then the
/// sessions in the tabs of the checkout's bot groups (`threads`, from
/// `bot_tab_rows`), which the tree draws under their tab while every other
/// list still leaves them out (operator 2026-12-04).
fn tree_rows<'a>(
    listed: &[&'a SidebarAgentSnapshot],
    threads: &[&'a SidebarAgentSnapshot],
) -> Vec<&'a SidebarAgentSnapshot> {
    listed
        .iter()
        .copied()
        .filter(|row| !crate::agent_state::kept_elsewhere(row))
        .chain(threads.iter().copied())
        .collect()
}

/// A checkout's bot thread sessions: the rows a bot thread keeps whose pane
/// is in a tab of one of the checkout's bot groups, its thread's tab or one
/// the operator moved it to there.
fn bot_tab_rows<'a>(
    checkout: &crate::model::CheckoutSnapshot,
    agents: &[&'a SidebarAgentSnapshot],
) -> Vec<&'a SidebarAgentSnapshot> {
    let tabs = bot_tabs(checkout);
    if tabs.is_empty() {
        return Vec::new();
    }
    let panes: HashSet<_> = checkout
        .tabs
        .iter()
        .filter(|tab| tab.id.as_deref().is_some_and(|id| tabs.contains(&id)))
        .flat_map(|tab| &tab.panes)
        .map(|pane| pane.id.as_str())
        .collect();
    agents
        .iter()
        .copied()
        .filter(|row| row.bot_thread.is_some() && panes.contains(row.pane_id.as_str()))
        .collect()
}

/// The tabs of the checkout's bot groups.
fn bot_tabs(checkout: &crate::model::CheckoutSnapshot) -> Vec<&str> {
    checkout
        .agent_groups
        .iter()
        .flat_map(|groups| &groups.groups)
        .filter(|group| group.role == Some(crate::agent_groups::GroupRole::Desk))
        .flat_map(|group| &group.tabs)
        .map(String::as_str)
        .collect()
}

fn operator_listed<'a>(agents: &[&'a SidebarAgentSnapshot]) -> Vec<&'a SidebarAgentSnapshot> {
    agents
        .iter()
        .copied()
        .filter(|row| crate::agent_state::listed_for_operator(row))
        .collect()
}

fn device_rows(snapshot: &crate::model::Snapshot) -> Vec<DeviceRows<'_>> {
    let local = snapshot
        .navigator
        .devices
        .iter()
        .find(|d| d.kind != "remote");
    let mut devices = vec![DeviceRows {
        id: local.map_or("", |d| d.id.as_str()),
        label: local.and_then(|d| d.label.as_deref()),
        connected: true,
        projects: snapshot.navigator.workspaces.iter().collect(),
        listed: operator_listed(&snapshot.navigator.agents.iter().collect::<Vec<_>>()),
        agents: snapshot.navigator.agents.iter().collect(),
    }];
    for remote in &snapshot.status.remote {
        let device = snapshot
            .navigator
            .devices
            .iter()
            .find(|d| d.id == remote.target_id);
        devices.push(DeviceRows {
            id: &remote.target_id,
            label: Some(
                device
                    .and_then(|d| d.label.as_deref())
                    .unwrap_or(remote.target_id.as_str()),
            ),
            connected: remote.state == "connected",
            projects: remote
                .session
                .as_ref()
                .map_or_else(Vec::new, |s| s.workspaces.iter().collect()),
            listed: operator_listed(
                &remote
                    .session
                    .as_ref()
                    .map_or_else(Vec::new, |s| s.agents.iter().collect::<Vec<_>>()),
            ),
            agents: remote
                .session
                .as_ref()
                .map_or_else(Vec::new, |s| s.agents.iter().collect()),
        });
    }
    devices
}

impl Cache {
    pub(crate) fn refresh(&mut self, snapshot: &mut crate::model::Snapshot, now: u64) -> bool {
        let devices = device_rows(snapshot);
        let recorded_runs = super::project_status::recorded_runs(
            snapshot.link_summaries.as_ref(),
            devices[0].id,
            &devices[0].projects,
        );
        let input = Input {
            clock_minute: now / 60_000,
            stray_dismissals: snapshot.ui_state.stray_dismissals.clone(),
            tools: self.tools.clone(),
            devices: devices
                .iter()
                .map(|d| DeviceInput {
                    id: d.id.to_owned(),
                    label: d.label.map(str::to_owned),
                    connected: d.connected,
                    agents: d.agents.iter().map(|r| (*r).clone()).collect(),
                })
                .collect(),
            places: devices
                .iter()
                .flat_map(|d| &d.projects)
                .map(|p| PlaceInput {
                    task_facts: TaskInput {
                        is_git: p.is_git,
                        label: p.label.clone(),
                        checkouts: p
                            .checkouts
                            .iter()
                            .map(|c| {
                                (
                                    c.is_primary,
                                    c.is_worktree,
                                    c.exists,
                                    c.landed,
                                    c.pull_request.as_ref().map(|p| p.badge),
                                )
                            })
                            .collect(),
                    },
                    device: p.device_id.clone(),
                    project: p.id.clone(),
                    pull_requests: p.pull_requests.clone(),
                    tasks: p.tasks.tasks.clone(),
                    repository: p.home_issues.repository.clone(),
                    checkout_work: p
                        .checkouts
                        .iter()
                        .map(|c| {
                            (
                                c.pull_request.as_ref().map(|p| p.url.clone()),
                                c.is_worktree,
                                c.exists,
                                c.task_key.clone(),
                            )
                        })
                        .collect(),
                    checkout_labels: p
                        .checkouts
                        .iter()
                        .map(|c| {
                            (
                                c.label.clone(),
                                c.branch.clone(),
                                c.pull_request.as_ref().map(|p| p.number),
                            )
                        })
                        .collect(),
                    recorded_runs: recorded_runs
                        .get(&(p.device_id.clone(), p.id.clone()))
                        .cloned()
                        .unwrap_or_default(),
                    stray_facts: p
                        .checkouts
                        .iter()
                        .map(|c| {
                            (
                                c.branch.clone(),
                                c.base_branch.clone(),
                                c.worktree.as_ref().map_or(0, |w| w.changed_file_count),
                                c.head_sha().map(str::to_owned),
                                c.worktree.as_ref().and_then(|w| w.last_commit_unix_seconds),
                                c.pull_request
                                    .as_ref()
                                    .map(|pr| (pr.number, pr.badge, pr.is_draft, pr.checks)),
                            )
                        })
                        .collect(),
                    git_facts: p
                        .checkouts
                        .iter()
                        .map(|c| {
                            (
                                c.worktree.as_ref().map(|w| {
                                    (w.missing, w.is_main, w.dirty, w.behind_upstream, w.merged)
                                }),
                                c.unpushed.as_ref().map(|u| u.count),
                                c.ahead,
                                c.pull_request.is_some(),
                                c.is_primary,
                                c.landed,
                            )
                        })
                        .collect(),
                    checkouts: p
                        .checkouts
                        .iter()
                        .map(|c| CheckoutInput {
                            closes_task_keys: c.closes_task_keys.clone(),
                            id: c.id.clone(),
                            summary: c.agent_summary.clone(),
                            tabs: c
                                .tabs
                                .iter()
                                .map(|t| {
                                    (
                                        t.id.clone(),
                                        t.panes.iter().map(super::close::PaneInput::from).collect(),
                                    )
                                })
                                .collect(),
                            bot_tabs: bot_tabs(c).into_iter().map(str::to_owned).collect(),
                        })
                        .collect(),
                })
                .collect(),
        };
        if self.previous.as_ref() == Some(&input) {
            return self.apply(snapshot);
        }
        self.input_generation = self.input_generation.wrapping_add(1);
        let mut projects = HashMap::new();
        let mut checkouts = HashMap::new();
        let mut device_scopes = HashMap::new();
        let mut placements = HashMap::new();
        let mut strays_over = HashSet::new();
        let all: Vec<_> = devices
            .iter()
            .flat_map(|d| d.agents.iter().copied())
            .collect();
        let live: Vec<_> = devices
            .iter()
            .filter(|d| d.connected)
            .flat_map(|d| d.agents.iter().copied())
            .collect();
        let live_listed: Vec<_> = devices
            .iter()
            .filter(|d| d.connected)
            .flat_map(|d| d.listed.iter().copied())
            .collect();
        let live_projects: Vec<_> = devices
            .iter()
            .filter(|d| d.connected)
            .flat_map(|d| d.projects.iter().copied())
            .collect();
        let places: HashMap<_, _> = devices
            .iter()
            .flat_map(|d| d.agents.iter().map(move |a| (a.pane_id.as_str(), d.id)))
            .collect();
        let mut task_places = Vec::new();
        for device in &devices {
            // A row its home owns is a task only while it calls the operator,
            // as the sidebar lists it (PRD hide-ai-work-home D-13).
            let by_pane: HashMap<_, _> = device
                .listed
                .iter()
                .rev()
                .map(|agent| (agent.pane_id.as_str(), *agent))
                .collect();
            for project in &device.projects {
                for checkout in &project.checkouts {
                    for pane in checkout.tabs.iter().flat_map(|t| &t.panes) {
                        if let Some(agent) = by_pane.get(pane.id.as_str()) {
                            task_places.push(super::tasks::Place {
                                device_id: device.id,
                                device_label: device.label,
                                project,
                                checkout_id: checkout.id.as_str(),
                                agent,
                            });
                        }
                    }
                }
            }
        }
        let super::tasks::Published {
            projects: mut tasks,
            devices: mut device_tasks,
        } = super::tasks::Forest::new(task_places).publish();
        // One index of every device's rows for every tree this refresh draws.
        let family =
            super::lineage::Family::new(devices.iter().map(|device| device.agents.as_slice()));
        let mut overall_listed = Vec::new();
        let mut overall_members = Vec::new();
        let mut overall_projects = Vec::new();
        let live_tree = tree_rows(&live_listed, &[]);
        for (device_index, device) in devices.iter().enumerate() {
            let device_tree = tree_rows(&device.listed, &[]);
            for project in &device.projects {
                let mut trees = super::lineage::checkout_trees(project, &device_tree);
                let mut global_trees = super::lineage::checkout_trees(project, &live_tree);
                let pane_ids: HashSet<_> = project
                    .checkouts
                    .iter()
                    .flat_map(|c| &c.tabs)
                    .flat_map(|t| &t.panes)
                    .map(|p| p.id.as_str())
                    .collect();
                let physical: Vec<_> = device
                    .listed
                    .iter()
                    .copied()
                    .filter(|r| pane_ids.contains(r.pane_id.as_str()))
                    .collect();
                projects.insert(
                    (project.device_id.clone(), project.id.clone()),
                    scope(
                        &physical,
                        &[],
                        members(&[project], &device.listed),
                        &device.agents,
                        &family,
                        project_marks(&[project]),
                    ),
                );
                let projected = projects
                    .get_mut(&(project.device_id.clone(), project.id.clone()))
                    .expect("project scope inserted");
                let key = (project.device_id.clone(), project.id.clone());
                let previous = self.placements.get(&key).cloned().unwrap_or_default();
                projected.prs = crate::agent_state::work::board::project(
                    project,
                    &device.agents,
                    &previous,
                    now,
                );
                placements.insert(
                    key,
                    projected
                        .prs
                        .rows
                        .iter()
                        .map(|row| (row.number, row.group))
                        .collect(),
                );
                projected.tasks = tasks
                    .remove(&(project.device_id.clone(), project.id.clone()))
                    .unwrap_or_default();
                projected.status = super::project_status::project(
                    project,
                    &projected.prs,
                    &device.agents,
                    &input.stray_dismissals,
                    recorded_runs
                        .get(&(project.device_id.clone(), project.id.clone()))
                        .map_or(&[], Vec::as_slice),
                );
                let key = (project.device_id.clone(), project.id.clone());
                let over = projected.status.strays_total > super::project_status::STRAY_LIMIT;
                if over && !self.strays_over.contains(&key) {
                    crate::diagnostic!(serde_json::json!({
                        "component": "project_status", "kind": "stray_capacity",
                        "device": project.device_id, "project": project.id,
                        "count": projected.status.strays_total,
                        "limit": super::project_status::STRAY_LIMIT,
                    }));
                }
                if over {
                    strays_over.insert(key);
                }
                for checkout in &project.checkouts {
                    let pane_ids: HashSet<_> = checkout
                        .tabs
                        .iter()
                        .flat_map(|t| &t.panes)
                        .map(|p| p.id.as_str())
                        .collect();
                    let physical: Vec<_> = device
                        .listed
                        .iter()
                        .copied()
                        .filter(|r| pane_ids.contains(r.pane_id.as_str()))
                        .collect();
                    let mut seen = HashSet::new();
                    let members = physical
                        .iter()
                        .filter(|r| seen.insert(r.pane_id.as_str()))
                        .map(|r| Member {
                            pane_id: r.pane_id.clone(),
                            project_id: project.id.clone(),
                            checkout_id: checkout.id.clone(),
                        })
                        .collect();
                    checkouts.insert(
                        (project.device_id.clone(), checkout.id.clone()),
                        scope(
                            &physical,
                            &bot_tab_rows(checkout, &device.agents),
                            members,
                            &device.agents,
                            &family,
                            checkout.agent_summary.marks,
                        ),
                    );
                    let value = checkouts
                        .get_mut(&(project.device_id.clone(), checkout.id.clone()))
                        .expect("checkout scope just inserted");
                    value.has_working = checkout.agent_summary.working > 0;
                    value.git_mark = super::project_status::checkout_mark(project, checkout);
                    value.badge_total = checkout.agent_summary.needs_you
                        + checkout.agent_summary.done
                        + checkout.agent_summary.working
                        + checkout.agent_summary.seen;
                    value.tree = trees.remove(&checkout.id).expect("checkout tree projected");
                    value.global_tree = global_trees
                        .remove(&checkout.id)
                        .expect("global checkout tree projected");
                }
            }
            let overview: Vec<_> = device.projects.to_vec();
            let scoped_members = members(&overview, &device.listed);
            overall_members.extend(scoped_members.iter().cloned());
            overall_projects.extend(overview.iter().copied());
            let physical = if device.connected {
                device.listed.as_slice()
            } else {
                &[]
            };
            device_scopes.insert(
                device.id.to_owned(),
                scope(
                    physical,
                    &[],
                    scoped_members,
                    &device.agents,
                    &family,
                    project_marks(&device.projects),
                ),
            );
            let mut owners = BTreeMap::new();
            let mut drawn = HashSet::new();
            for project in &device.projects {
                for checkout in &project.checkouts {
                    for pane in checkout.tabs.iter().flat_map(|t| &t.panes) {
                        drawn.insert(pane.id.as_str());
                        owners
                            .entry(pane.id.clone())
                            .or_insert_with(|| checkout.id.clone());
                    }
                }
            }
            let live_references = row_references(&live);
            let raised = RAISED_SHOWN
                .into_iter()
                .filter_map(|(group, cap)| {
                    let ids: Vec<_> = live
                        .iter()
                        .filter(|a| {
                            a.resolved.is_none()
                                && a.group == group
                                && !a.delegated
                                && drawn.contains(a.pane_id.as_str())
                        })
                        .map(|a| live_references[&(*a as *const _)].clone())
                        .collect();
                    if ids.is_empty() {
                        None
                    } else {
                        Some(Raised {
                            group: group.into(),
                            shown: ids.iter().take(cap).cloned().collect(),
                            more: ids.into_iter().skip(cap).collect(),
                        })
                    }
                })
                .collect();
            let device_scope = device_scopes
                .get_mut(device.id)
                .expect("device scope inserted");
            // Every row the device has, a home-owned one included: this is the
            // pool search, links and tabs find an agent in, not a list (B5).
            device_scope.listed = if device.connected {
                device.agents.as_slice()
            } else {
                &[]
            }
            .iter()
            .enumerate()
            .map(|(index, a)| Listed {
                pane_id: a.pane_id.clone(),
                device_id: device.id.into(),
                device_label: device.label.map(str::to_owned),
                remote: device_index > 0,
                index,
            })
            .collect();
            overall_listed.extend(device_scope.listed.iter().cloned());
            device_scope.places_live = device.connected;
            device_scope.relations = super::relations::project(&device.projects, &device.agents);
            for project in &device.projects {
                let folder = !project.is_git && project.checkouts.len() == 1;
                for checkout in &project.checkouts {
                    for pane in checkout.tabs.iter().flat_map(|t| &t.panes) {
                        device_scope
                            .places
                            .entry(pane.id.clone())
                            .or_insert_with(|| Place {
                                project_id: project.id.clone(),
                                checkout_id: checkout.id.clone(),
                                kind: if folder { "folder" } else { "checkout" },
                            });
                    }
                }
            }
            for project in &device.projects {
                let projection = projects
                    .get_mut(&(project.device_id.clone(), project.id.clone()))
                    .expect("project scope inserted");
                projection.places_live = device.connected;
                projection.places = device_scope
                    .places
                    .iter()
                    .filter(|(_, place)| place.project_id == project.id)
                    .map(|(id, place)| (id.clone(), place.clone()))
                    .collect();
            }
            device_scope.raised = raised;
            device_scope.owners = owners;
            device_scope.tasks = device_tasks.remove(device.id).unwrap_or_default();
            device_scopes
                .get_mut(device.id)
                .expect("device scope just inserted")
                .folded = super::lineage::folded(&device.listed, &live_projects, &places);
        }
        let mut overall = scope(
            &live_listed,
            &[],
            overall_members,
            &all,
            &family,
            project_marks(&overall_projects),
        );
        overall.folded = super::lineage::folded(&live_listed, &live_projects, &places);
        overall.listed = overall_listed;
        for device in &devices {
            super::close::add(&mut overall.closes, &device.projects, &device.agents, &live);
        }
        let tools = self
            .tools
            .iter()
            .map(|(connection, name)| {
                tool_cell(
                    connection,
                    name,
                    &devices,
                    &tool_rows(&devices, connection),
                    &family,
                )
            })
            .collect();
        self.output = Output {
            projects,
            checkouts,
            devices: device_scopes,
            overall,
            tools,
        };
        self.placements = placements;
        self.strays_over = strays_over;
        self.previous = Some(input);
        self.apply(snapshot)
    }

    /// Catalog constructors project only facts. Retain the previous derived
    /// values until the complete agent/catalog input has been reconciled, so
    /// comparing a fresh catalog does not report a spurious state transition.
    pub(crate) fn restore_projects(&self, workspaces: &mut [WorkspaceSnapshot]) {
        for workspace in workspaces {
            if let Some(scope) = self
                .output
                .projects
                .get(&(workspace.device_id.clone(), workspace.id.clone()))
            {
                workspace.agent_scope.clone_from(scope);
            }
            for checkout in &mut workspace.checkouts {
                if let Some(scope) = self
                    .output
                    .checkouts
                    .get(&(workspace.device_id.clone(), checkout.id.clone()))
                {
                    checkout.agent_scope.clone_from(scope);
                }
            }
        }
    }

    /// Takes each device's missions that are their own Needs You item, laid
    /// on the scopes at the next refresh; true when they moved, so the
    /// caller refreshes (the output may predate the catalog, so this never
    /// applies on its own).
    pub(crate) fn note_mission_asks(&mut self, asks: BTreeMap<String, Vec<String>>) -> bool {
        if self.mission_asks == asks {
            return false;
        }
        self.mission_asks = asks;
        true
    }

    /// Takes each device's automations that are their own Needs You line,
    /// stopped for a person (`asks`) or with a once run to open (`looks`),
    /// laid as `note_mission_asks` lays missions; true when they moved.
    pub(crate) fn note_automation_asks(
        &mut self,
        asks: BTreeMap<String, Vec<String>>,
        looks: BTreeMap<String, Vec<String>>,
    ) -> bool {
        if self.automation_asks == asks && self.automation_looks == looks {
            return false;
        }
        self.automation_asks = asks;
        self.automation_looks = looks;
        true
    }

    /// Takes the Hide Bot threads that ask (`asks`) and those with a
    /// finished reply not read (`reads`), by the machine that runs Hide Bot,
    /// laid as `note_automation_asks` lays automations; true when they
    /// moved.
    pub(crate) fn note_desk_asks(
        &mut self,
        asks: BTreeMap<String, Vec<u64>>,
        reads: BTreeMap<String, Vec<u64>>,
    ) -> bool {
        if self.desk_asks == asks && self.desk_reads == reads {
            return false;
        }
        self.desk_asks = asks;
        self.desk_reads = reads;
        true
    }

    /// Takes the connection requests that wait, by the core's machine, laid
    /// as `note_desk_asks` lays threads; true when they moved.
    pub(crate) fn note_connection_requests(
        &mut self,
        requests: BTreeMap<String, Vec<ConnectionRequestLine>>,
    ) -> bool {
        if self.connection_requests == requests {
            return false;
        }
        self.connection_requests = requests;
        true
    }

    /// Takes the tools that have a cell and each one's missions that are
    /// their own ask, laid at the next refresh; true when either moved, so
    /// the caller refreshes.
    pub(crate) fn note_tools(
        &mut self,
        tools: Vec<(String, String)>,
        asks: BTreeMap<String, Vec<String>>,
    ) -> bool {
        if self.tools == tools && self.tool_asks == asks {
            return false;
        }
        self.tools = tools;
        self.tool_asks = asks;
        true
    }

    fn apply(&self, snapshot: &mut crate::model::Snapshot) -> bool {
        let mut overall = self.output.overall.clone();
        for asks in self.mission_asks.values() {
            with_mission_asks(&mut overall, asks);
        }
        for asks in self.automation_asks.values() {
            with_automation_asks(&mut overall, asks);
        }
        for looks in self.automation_looks.values() {
            with_automation_looks(&mut overall, looks);
        }
        for asks in self.desk_asks.values() {
            with_desk_asks(&mut overall, asks);
        }
        for reads in self.desk_reads.values() {
            with_desk_reads(&mut overall, reads);
        }
        for requests in self.connection_requests.values() {
            with_connection_requests(&mut overall, requests);
        }
        let mut changed = false;
        overall.needs_you_lines = 0;
        for device in &mut snapshot.navigator.devices {
            let mut next = self
                .output
                .devices
                .get(&device.id)
                .cloned()
                .unwrap_or_default();
            if let Some(asks) = self.mission_asks.get(&device.id) {
                with_mission_asks(&mut next, asks);
            }
            if let Some(asks) = self.automation_asks.get(&device.id) {
                with_automation_asks(&mut next, asks);
            }
            if let Some(looks) = self.automation_looks.get(&device.id) {
                with_automation_looks(&mut next, looks);
            }
            if let Some(asks) = self.desk_asks.get(&device.id) {
                with_desk_asks(&mut next, asks);
            }
            if let Some(reads) = self.desk_reads.get(&device.id) {
                with_desk_reads(&mut next, reads);
            }
            if let Some(requests) = self.connection_requests.get(&device.id) {
                with_connection_requests(&mut next, requests);
            }
            next.needs_you_lines = next
                .raised
                .iter()
                .filter(|raised| raised.group == "needs_you")
                .map(|raised| raised.shown.len() + raised.more.len())
                .sum::<usize>()
                + next.own_lines_in(AgentGroup::NeedsYou);
            overall.needs_you_lines += next.needs_you_lines;
            changed |= device.agent_scope != next;
            device.agent_scope = next;
        }
        changed |= snapshot.navigator.agent_scope != overall;
        snapshot.navigator.agent_scope = overall;
        let tools: Vec<ToolCell> = self
            .output
            .tools
            .iter()
            .map(|cell| {
                let mut cell = cell.clone();
                if let Some(asks) = self.tool_asks.get(&cell.connection) {
                    cell.turn += asks.len();
                    cell.mission_asks.clone_from(asks);
                }
                cell
            })
            .collect();
        changed |= snapshot.navigator.tools != tools;
        snapshot.navigator.tools = tools;
        let workspaces = snapshot.navigator.workspaces.iter_mut().chain(
            snapshot
                .status
                .remote
                .iter_mut()
                .filter_map(|r| r.session.as_mut())
                .flat_map(|s| s.workspaces.iter_mut()),
        );
        for workspace in workspaces {
            let key = (workspace.device_id.clone(), workspace.id.clone());
            let next = self
                .output
                .projects
                .get(&key)
                .expect("scope was projected for every physical project")
                .clone();
            changed |= workspace.agent_scope != next;
            workspace.agent_scope = next;
            for checkout in &mut workspace.checkouts {
                let next = self
                    .output
                    .checkouts
                    .get(&(workspace.device_id.clone(), checkout.id.clone()))
                    .expect("scope was projected for every checkout")
                    .clone();
                {
                    changed |= checkout.agent_scope != next;
                    checkout.agent_scope = next;
                }
            }
        }
        changed
    }
}

/// Counts a device's missions that are their own Needs You item with its
/// agents that are, so every surface that reads the scope's Needs You
/// number reads them too.
fn with_mission_asks(scope: &mut Scope, asks: &[String]) {
    count_own(scope, OWN_GROUPS.mission_asks, asks.len());
    scope.mission_asks.extend(asks.iter().cloned());
}

/// Counts a device's automations that stopped for a person with its
/// agents that are Needs You, as a mission's own ask is counted.
fn with_automation_asks(scope: &mut Scope, asks: &[String]) {
    count_own(scope, OWN_GROUPS.automation_asks, asks.len());
    scope.automation_asks.extend(asks.iter().cloned());
}

/// Counts a device's once automations whose run waits to be opened with
/// its finished agents to read, never in Needs You (operator decision
/// 2026-12-03).
fn with_automation_looks(scope: &mut Scope, looks: &[String]) {
    count_own(scope, OWN_GROUPS.automation_looks, looks.len());
    scope.automation_looks.extend(looks.iter().cloned());
}

/// Counts the Hide Bot threads that ask with the agents that are Needs
/// You, as an automation's ask is counted.
fn with_desk_asks(scope: &mut Scope, asks: &[u64]) {
    count_own(scope, OWN_GROUPS.desk_asks, asks.len());
    scope.desk_asks.extend(asks.iter().copied());
}

/// Counts the Hide Bot threads with a finished reply not read with the
/// finished agents to read, never in Needs You (mission-132 bot-reads).
fn with_desk_reads(scope: &mut Scope, reads: &[u64]) {
    count_own(scope, OWN_GROUPS.desk_reads, reads.len());
    scope.desk_reads.extend(reads.iter().copied());
}

/// Counts the connection requests that wait with the agents that are Needs
/// You, as a Hide Bot thread's ask is counted.
fn with_connection_requests(scope: &mut Scope, requests: &[ConnectionRequestLine]) {
    count_own(scope, OWN_GROUPS.connection_requests, requests.len());
    scope.connection_requests.extend(requests.iter().cloned());
}

/// Counts `lines` own lines in `group`, the Overview's Needs You with the
/// group's when it is Needs You.
fn count_own(scope: &mut Scope, group: AgentGroup, lines: usize) {
    match group {
        AgentGroup::NeedsYou => {
            scope.overview_needs_you += lines;
            scope.groups.needs_you += lines;
        }
        AgentGroup::Done => scope.groups.done += lines,
        AgentGroup::Working => scope.groups.working += lines,
        AgentGroup::Seen => scope.groups.seen += lines,
    }
}

impl Scope {
    /// How many of the scope's own lines stand in `group`.
    fn own_lines_in(&self, group: AgentGroup) -> usize {
        let groups = self.own_groups;
        [
            (groups.mission_asks, self.mission_asks.len()),
            (groups.automation_asks, self.automation_asks.len()),
            (groups.automation_looks, self.automation_looks.len()),
            (groups.desk_asks, self.desk_asks.len()),
            (groups.desk_reads, self.desk_reads.len()),
            (groups.connection_requests, self.connection_requests.len()),
        ]
        .into_iter()
        .filter(|(own, _)| *own == group)
        .map(|(_, lines)| lines)
        .sum()
    }
}

/// A physical source occurrence. Pane identity alone cannot distinguish
/// duplicate reported rows that intentionally remain on physical lists.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RowRef {
    pub pane_id: String,
    pub occurrence: usize,
}

pub(crate) fn row_references(
    agents: &[&SidebarAgentSnapshot],
) -> HashMap<*const SidebarAgentSnapshot, RowRef> {
    let mut counts = HashMap::new();
    agents
        .iter()
        .map(|agent| {
            let count = counts.entry(agent.pane_id.as_str()).or_insert(0);
            let value = RowRef {
                pane_id: agent.pane_id.clone(),
                occurrence: *count,
            };
            *count += 1;
            (*agent as *const _, value)
        })
        .collect()
}

#[cfg(test)]
mod own_group_tests {
    use super::*;

    /// Operator decision 2026-12-03: an own line is counted in, and published
    /// with, the group the one table names; 내 차례's count holds only the
    /// lines that table puts there, and a table that moved one would move
    /// its count and its published group together.
    #[test]
    fn each_own_line_is_counted_in_the_group_the_table_names_and_published_with_it() {
        let mut scope = Scope::default();
        with_mission_asks(&mut scope, &["m".into()]);
        with_automation_asks(&mut scope, &["a".into()]);
        with_automation_looks(&mut scope, &["once".into(), "again".into()]);
        with_desk_asks(&mut scope, &[7]);
        with_desk_reads(&mut scope, &[8]);
        with_connection_requests(
            &mut scope,
            &[ConnectionRequestLine {
                id: "r".into(),
                line: "r".into(),
                name: "claude-code".into(),
                bot: None,
                since_unix_ms: 1,
            }],
        );
        assert_eq!(
            (
                scope.groups.needs_you,
                scope.groups.done,
                scope.overview_needs_you
            ),
            (4, 3, 4)
        );
        assert_eq!(scope.own_lines_in(AgentGroup::NeedsYou), 4);
        assert_eq!(scope.own_lines_in(AgentGroup::Done), 3);
        let wire = serde_json::to_value(&scope).unwrap();
        assert_eq!(
            wire["own_groups"],
            serde_json::json!({
                "mission_asks": "needs_you", "automation_asks": "needs_you",
                "automation_looks": "done", "desk_asks": "needs_you",
                "desk_reads": "done", "connection_requests": "needs_you",
            })
        );
        scope.own_groups.automation_looks = AgentGroup::NeedsYou;
        assert_eq!(scope.own_lines_in(AgentGroup::NeedsYou), 6);
    }
}
