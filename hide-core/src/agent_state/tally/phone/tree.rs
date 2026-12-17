//! The phone list's tree, order and folds. The phone only draws what this
//! decides (PRD mobile-companion-ui D-01 to D-04): children stand under their
//! parent as the sidebar's tree stands them (`lineage::TREE_LEVELS`,
//! `SIBLINGS_SHOWN`, `children_in_order`), and each top row stands in the
//! group of the task the core holds it in, in the task's order and fold,
//! the desktop 태스크 list's own (`tasks::TaskGroup`, `tasks::Standing`), the
//! rows of this Mac and of every connected device mixed in that one order.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;
use serde_json::Value;

use super::{Descendants, Group, GroupRow, PhoneAgent, PhoneSleepingSession};
use crate::agent_state::tally::lineage::{SIBLINGS_SHOWN, TREE_LEVELS, children_in_order};
use crate::agent_state::tally::tasks::{Standing, TaskGroup, TaskState};

/// The group's id on the phone's wire. 쉬는 중 keeps the id phone protocol 5
/// gave the resting rows (`seen`), so a phone bundle from before it draws
/// the same rows under its own title, and 정리할 것, which the phone does not
/// draw, rests there too (docs/ui-behavior/phone-app.md, The list).
fn wire_id(group: TaskGroup) -> &'static str {
    match group {
        TaskGroup::Pinned => "pinned",
        TaskGroup::NeedsYou => "needs_you",
        TaskGroup::Done => "done",
        TaskGroup::Revisit => "revisit",
        TaskGroup::Working => "working",
        TaskGroup::Resting | TaskGroup::Cleanup => "seen",
    }
}

/// The group the phone lists a task in: its own, but 정리할 것's in 쉬는 중.
fn on_phone(group: TaskGroup) -> TaskGroup {
    match group {
        TaskGroup::Cleanup => TaskGroup::Resting,
        group => group,
    }
}

/// A task card as the core's scope publishes it (`tasks::Card`), the part
/// the phone reads: where the task stands, and the panes it holds.
#[derive(Deserialize)]
struct Card<'a> {
    #[serde(borrow)]
    root: &'a str,
    group: TaskGroup,
    state: TaskState,
    #[serde(default)]
    since_unix_ms: Option<u64>,
    #[serde(default)]
    pinned_at_unix_ms: Option<u64>,
    #[serde(borrow)]
    recency: Cow<'a, str>,
    #[serde(borrow)]
    members: Vec<&'a str>,
}

/// Where one task stands: its group, its place in it and its root, the one
/// row of it a list draws on top.
struct Placed<'a> {
    group: TaskGroup,
    standing: Standing<'a>,
    root: &'a str,
}

/// The tasks the core published for every device (`agent_scope.tasks`), by
/// every pane each one holds, its root and its members.
pub(super) struct Tasks<'a> {
    placed: Vec<Placed<'a>>,
    panes: HashMap<&'a str, usize>,
}

impl<'a> Tasks<'a> {
    /// Every device's cards, read off the navigator's devices.
    pub(super) fn of(rest: &'a Value) -> Self {
        let mut tasks = Self {
            placed: Vec::new(),
            panes: HashMap::new(),
        };
        let cards = rest
            .pointer("/navigator/devices")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|device| device.pointer("/agent_scope/tasks/cards")?.as_array())
            .flatten();
        for card in cards {
            let card = match Card::deserialize(card) {
                Ok(card) => card,
                Err(error) => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "mobile_phone", "kind": "task.card_invalid",
                        "root": card.get("root"), "error": error.to_string(),
                    }));
                    continue;
                }
            };
            for pane in std::iter::once(card.root).chain(card.members) {
                tasks.panes.entry(pane).or_insert(tasks.placed.len());
            }
            tasks.placed.push(Placed {
                group: card.group,
                standing: Standing::new(card.state, card.since_unix_ms, card.recency)
                    .pinned(card.pinned_at_unix_ms),
                root: card.root,
            });
        }
        tasks
    }

    /// Where the task that holds `pane` stands.
    fn of_pane(&self, pane: &str) -> Option<&Placed<'a>> {
        self.panes.get(pane).map(|at| &self.placed[*at])
    }
}

/// The groups in the 태스크 list's order, each with its top rows in the
/// task order, every row's children attached and a folded group's rows all
/// behind its count; and the rows the desktop's list draws on top of no
/// task, which this one leaves out too (no task holds them, or they are not
/// their task's root, whose machine the phone does not reach), kept so a
/// notice or a detail still finds them.
pub(super) fn groups(
    agents: Vec<PhoneAgent>,
    sleeping: Vec<PhoneSleepingSession>,
    tasks: &Tasks<'_>,
) -> (Vec<Group>, Vec<PhoneAgent>) {
    let mut slots: Vec<Option<PhoneAgent>> = agents.into_iter().map(Some).collect();
    let index: HashMap<String, usize> = slots
        .iter()
        .enumerate()
        .filter_map(|(at, agent)| Some((agent.as_ref()?.pane_id.clone(), at)))
        .collect();
    // A delegated row hangs under the parent that lists it among its
    // children, in the sidebar's child order; one whose parent is not on the
    // phone is a root again, as on the desktop (D-52).
    let mut claimed = vec![false; slots.len()];
    for (at, slot) in slots.iter().enumerate() {
        let agent = slot.as_ref().expect("every slot is filled before the tree");
        for id in &agent.child_pane_ids {
            if let Some(kid) = kid_at(&slots, &index, at, id) {
                claimed[kid] = true;
            }
        }
    }
    let mut sections: BTreeMap<TaskGroup, Vec<(GroupRow, Standing<'_>)>> = BTreeMap::new();
    let mut off_list = Vec::new();
    // The roots first, then every row again: a lineage that loops claims all
    // of its rows, so none is a root, and no task holds them; placing what is
    // left puts them off the list, as the desktop's draws them nowhere.
    // A row already placed answers `None`.
    for at in (0..slots.len())
        .filter(|&at| !claimed[at])
        .chain(0..slots.len())
    {
        let Some(mut agent) = attach(&mut slots, &index, at, 0) else {
            continue;
        };
        match tasks.of_pane(&agent.pane_id) {
            Some(placed) if placed.root == agent.pane_id => {
                // The row says the group its task's state stands it in,
                // which is the one the page draws it by (the ★ of 다시 볼
                // 것, a bright title only where the operator still has to
                // deal with it) and its counts and notices read. 고정 is
                // where the list puts it, and changes none of that.
                let group = on_phone(placed.group);
                let own = on_phone(placed.standing.state.group());
                agent.group = wire_id(own).to_owned();
                agent.emphasized = matches!(own, TaskGroup::NeedsYou | TaskGroup::Done);
                agent.standing = Some(placed.standing.key());
                if group == TaskGroup::Pinned {
                    agent.unpinned_standing = Some(placed.standing.clone().pinned(None).key());
                }
                sections
                    .entry(group)
                    .or_default()
                    .push((GroupRow::Agent(Box::new(agent)), placed.standing.clone()));
            }
            _ => off_list.push(agent),
        }
    }
    // A sleeping conversation is a task at rest, standing by when it slept.
    for mut session in sleeping {
        let since = session.since_unix_ms;
        let standing = Standing::new(
            TaskState::Resting,
            Some(since),
            Cow::Owned(format!("{since:013}")),
        );
        session.group = wire_id(TaskGroup::Resting).to_owned();
        session.standing = Some(standing.key());
        sections
            .entry(TaskGroup::Resting)
            .or_default()
            .push((GroupRow::Sleeping(session), standing));
    }
    let groups = sections
        .into_iter()
        .map(|(group, mut rows)| {
            // Stable: rows that stand alike keep the order they were listed
            // in, this Mac's before a device's.
            rows.sort_by(|(_, left), (_, right)| left.order(right));
            let mut rows: Vec<GroupRow> = rows.into_iter().map(|(row, _)| row).collect();
            let count = rows.len();
            let more = if group.folded() {
                std::mem::take(&mut rows)
            } else {
                Vec::new()
            };
            Group {
                more_asleep: more.iter().filter(|row| row.asleep()).count(),
                group: wire_id(group).to_owned(),
                count,
                rows,
                more,
            }
        })
        .collect();
    (groups, off_list)
}

/// `groups` as they stand with nothing pinned, for a phone bundle from before
/// 고정 (with-hide/hide#3587), which has no such group to draw: each pinned
/// row back in its state's group, where its own standing puts it.
pub(super) fn unpinned(groups: &[Group]) -> Cow<'_, [Group]> {
    let pinned = wire_id(TaskGroup::Pinned);
    if !groups.iter().any(|group| group.group == pinned) {
        return Cow::Borrowed(groups);
    }
    let (held, mut groups): (Vec<Group>, Vec<Group>) = groups
        .iter()
        .cloned()
        .partition(|group| group.group == pinned);
    for mut row in held.into_iter().flat_map(|group| group.rows) {
        let GroupRow::Agent(agent) = &mut row else {
            continue;
        };
        agent.standing = agent.unpinned_standing.take();
        let order = PHONE_GROUPS
            .iter()
            .position(|id| wire_id(*id) == agent.group);
        let order = order.expect("a top row's group is one the phone lists");
        let id = agent.group.clone();
        let at = groups.iter().position(|group| group.group == id);
        let at = at.unwrap_or_else(|| {
            let at = groups
                .iter()
                .position(|group| {
                    PHONE_GROUPS[order..]
                        .iter()
                        .any(|later| wire_id(*later) == group.group)
                })
                .unwrap_or(groups.len());
            groups.insert(
                at,
                Group {
                    group: id,
                    count: 0,
                    rows: Vec::new(),
                    more: Vec::new(),
                    more_asleep: 0,
                },
            );
            at
        });
        let group = &mut groups[at];
        group.count += 1;
        let rows = if PHONE_GROUPS[order].folded() {
            &mut group.more
        } else {
            &mut group.rows
        };
        let at = rows.partition_point(|other| other.standing() <= row.standing());
        rows.insert(at, row);
    }
    Cow::Owned(groups)
}

/// The groups the phone lists besides 고정, in the list's order.
const PHONE_GROUPS: [TaskGroup; 5] = [
    TaskGroup::NeedsYou,
    TaskGroup::Done,
    TaskGroup::Revisit,
    TaskGroup::Working,
    TaskGroup::Resting,
];

/// The row at `at` with its children and grandchildren hung under it, the
/// first `SIBLINGS_SHOWN` of each parent's in `children` and the rest in
/// `more_children`. A grandchild's own descendants, which the sidebar opens
/// in its popover, wait flat behind that row's "더 보기", so every agent stays
/// on the phone to open or answer. `None` when another parent placed it.
fn attach(
    slots: &mut [Option<PhoneAgent>],
    index: &HashMap<String, usize>,
    at: usize,
    level: usize,
) -> Option<PhoneAgent> {
    let mut row = slots[at].take()?;
    row.children_open = row.descendants.asking > 0;
    let kids = kids_of(slots, index, at, &row);
    if level >= TREE_LEVELS {
        for kid in kids {
            flatten(slots, index, kid, &mut row.more_children);
        }
        return Some(row);
    }
    let mut kids = kids.into_iter();
    for kid in kids.by_ref().take(SIBLINGS_SHOWN) {
        row.children.extend(attach(slots, index, kid, level + 1));
    }
    for kid in kids {
        row.more_children
            .extend(attach(slots, index, kid, level + 1));
    }
    Some(row)
}

/// The row at `at` and, after it, everything below it, parent first.
fn flatten(
    slots: &mut [Option<PhoneAgent>],
    index: &HashMap<String, usize>,
    at: usize,
    out: &mut Vec<PhoneAgent>,
) {
    let Some(mut row) = slots[at].take() else {
        return;
    };
    row.children_open = row.descendants.asking > 0;
    let kids = kids_of(slots, index, at, &row);
    out.push(row);
    for kid in kids {
        flatten(slots, index, kid, out);
    }
}

/// The delegated rows still unplaced under `row` (the row at `at`), in the
/// order every tree stands them.
fn kids_of(
    slots: &[Option<PhoneAgent>],
    index: &HashMap<String, usize>,
    at: usize,
    row: &PhoneAgent,
) -> Vec<usize> {
    children_in_order(
        &row.child_pane_ids,
        |id| kid_at(slots, index, at, id),
        |kid| slots[kid].as_ref().map_or(u8::MAX, |agent| agent.tree_rank),
    )
}

/// The slot of the delegated row `id` that the row at `at` lists as a child,
/// while that row is on the phone and not yet placed.
fn kid_at(
    slots: &[Option<PhoneAgent>],
    index: &HashMap<String, usize>,
    at: usize,
    id: &str,
) -> Option<usize> {
    let kid = *index.get(id)?;
    (kid != at && slots[kid].as_ref().is_some_and(|agent| agent.delegated)).then_some(kid)
}

impl Descendants {
    /// The core's counts of a row's live descendants as the parent row's
    /// three pills draw them: asking the operator, working, finished.
    pub(super) fn of(counts: Option<&serde_json::Value>) -> Self {
        let count = |field: &str| {
            counts
                .and_then(|counts| counts.get(field))
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        Self {
            asking: count("error") + count("approval") + count("question"),
            working: count("working"),
            done: count("done"),
        }
    }
}

/// Tasks for the phone's tests, laid on a `rest` as the core's scope lays
/// them; what makes a card is `tasks`' rule, proven by its own tests and the
/// runtime's scope tests, so these prove only the tree, the order and the
/// folds on top of it.
#[cfg(test)]
pub(crate) mod fixture {
    use std::collections::HashSet;

    use serde_json::{Value, json};

    /// `rest` with one task for every root its machines list: in the group
    /// its row stands in, a quiet row's (`seen`) resting, unless the row
    /// names one under `task` as `[group, state]`; the root's descendants are
    /// its members and its `last_activity` the task's recency.
    pub(crate) fn with_tasks(mut rest: Value) -> Value {
        let mut agents: Vec<Value> = rest
            .pointer("/navigator/agents")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for status in rest
            .pointer("/status/remote")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(remote) = status.pointer("/session/agents").and_then(Value::as_array) {
                agents.extend(remote.iter().cloned());
            }
        }
        let pane = |row: &Value| row["pane_id"].as_str().unwrap_or_default().to_owned();
        let parent = |row: &Value| {
            row.get("lineage_parent_pane_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let listed: HashSet<String> = agents.iter().map(pane).collect();
        let cards: Vec<Value> = agents
            .iter()
            .filter(|row| parent(row).is_none_or(|parent| !listed.contains(&parent)))
            .map(|row| {
                let root = pane(row);
                let mut members = vec![root.clone()];
                let mut at = 0;
                while let Some(id) = members.get(at).cloned() {
                    at += 1;
                    for kid in agents
                        .iter()
                        .filter(|kid| parent(kid).as_deref() == Some(&id))
                    {
                        if !members.contains(&pane(kid)) {
                            members.push(pane(kid));
                        }
                    }
                }
                let (group, state) = match row.get("task") {
                    Some(task) => (task[0].clone(), task[1].clone()),
                    None => {
                        let group = match row["group"].as_str() {
                            Some("seen") | None => "resting",
                            Some(group) => group,
                        };
                        (json!(group), json!(group))
                    }
                };
                // The time it stands by, as `tasks::since` takes it.
                let fact = |pointer: &str| row.pointer(pointer).and_then(Value::as_u64);
                let read = row.pointer("/revisit/read_ask") == Some(&json!(true))
                    && row.pointer("/revisit/starred") != Some(&json!(true));
                let since = match state.as_str() {
                    Some("needs_you") => fact("/state/request_since"),
                    Some("revisit") => fact("/revisit/since_unix_ms"),
                    Some("resting") if read => {
                        fact("/revisit/since_unix_ms").or_else(|| fact("/last_prompt_at_unix_ms"))
                    }
                    Some("resting" | "working" | "waiting") => fact("/last_prompt_at_unix_ms"),
                    _ => None,
                };
                // A pinned root stands in 고정 unless it asks, as `tasks::card` puts it.
                let pinned = fact("/pinned_at_unix_ms").filter(|_| group != "needs_you");
                let group = if pinned.is_some() {
                    json!("pinned")
                } else {
                    group
                };
                json!({
                    "root": root, "state": state, "group": group, "members": members,
                    "pinned_at_unix_ms": pinned,
                    "checkouts": [], "since_unix_ms": since,
                    "recency": row.get("last_activity").cloned().unwrap_or(json!("")),
                })
            })
            .collect();
        let device = json!({"id": "tasks", "agent_scope": {"tasks": {"cards": cards}}});
        match rest["navigator"]["devices"].as_array_mut() {
            Some(devices) => devices.push(device),
            None => rest["navigator"]["devices"] = json!([device]),
        }
        rest
    }
}

#[cfg(test)]
mod tests {
    use super::super::{DeviceLink, Group, GroupRow, PhoneAgent, Projection, project};
    use super::fixture::with_tasks;
    use serde_json::{Value, json};

    fn agent(pane: &str, group: &str, activity: u64, extra: Value) -> Value {
        let mut value = json!({
            "pane_id": pane, "group": group, "mark": "going", "identity_label": pane,
            "agent_kind": "claude", "status_code": "idle", "demand": "none",
            "last_activity": format!("{activity:013}"),
            "changed_at_unix_ms": activity, "state": {"tree_rank": 2},
        });
        for (key, field) in extra.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    }

    fn child(pane: &str, parent: &str, activity: u64, extra: Value) -> Value {
        let mut value = agent(
            pane,
            "working",
            activity,
            json!({"delegated": true, "lineage_parent_pane_id": parent}),
        );
        for (key, field) in extra.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    }

    /// The rows as the core lists them: a parent names its children in the
    /// order they were listed, unless the row already says (`lineage_child_pane_ids`).
    fn projected(mut agents: Vec<Value>) -> Projection {
        let named: Vec<(String, String)> = agents
            .iter()
            .filter_map(|row| {
                Some((
                    row.get("lineage_parent_pane_id")?.as_str()?.to_owned(),
                    row.get("pane_id")?.as_str()?.to_owned(),
                ))
            })
            .collect();
        for row in &mut agents {
            if row.get("lineage_child_pane_ids").is_some() {
                continue;
            }
            let pane = row["pane_id"].as_str().unwrap().to_owned();
            let kids: Vec<_> = named
                .iter()
                .filter(|(parent, _)| *parent == pane)
                .map(|(_, kid)| kid.clone())
                .collect();
            row["lineage_child_pane_ids"] = json!(kids);
        }
        project(
            &with_tasks(json!({"navigator": {"agents": agents}})),
            "local",
        )
    }

    fn panes(rows: &[GroupRow]) -> Vec<&str> {
        rows.iter()
            .map(|row| match row {
                GroupRow::Agent(agent) => agent.pane_id.as_str(),
                GroupRow::Sleeping(session) => session.sleep_id.as_str(),
            })
            .collect()
    }

    fn group<'a>(projection: &'a Projection, name: &str) -> &'a Group {
        projection
            .groups
            .iter()
            .find(|group| group.group == name)
            .unwrap_or_else(|| panic!("no group {name}"))
    }

    /// The top row `pane` of the group, shown or folded.
    fn top<'a>(projection: &'a Projection, name: &str, pane: &str) -> &'a PhoneAgent {
        let group = group(projection, name);
        group
            .rows
            .iter()
            .chain(&group.more)
            .find_map(|row| match row {
                GroupRow::Agent(agent) if agent.pane_id == pane => Some(agent),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no top row {pane}"))
    }

    fn ids(agents: &[PhoneAgent]) -> Vec<&str> {
        agents.iter().map(|agent| agent.pane_id.as_str()).collect()
    }

    /// B1, B5: a child hangs under its parent and is no row of any group, so
    /// a group's count is its top rows.
    #[test]
    fn a_child_hangs_under_its_parent_and_is_not_counted_in_a_group() {
        let projection = projected(vec![
            agent(
                "p",
                "working",
                10,
                json!({"descendant_counts": {"working": 2}}),
            ),
            child("c1", "p", 9, json!({})),
            child("g1", "c1", 8, json!({})),
        ]);
        let working = group(&projection, "working");
        assert_eq!(working.count, 1);
        let parent = top(&projection, "working", "p");
        assert_eq!(ids(&parent.children), ["c1"]);
        assert_eq!(ids(&parent.children[0].children), ["g1"]);
        assert_eq!(parent.descendants.working, 2);
        assert_eq!(
            projection
                .agents()
                .map(|a| a.pane_id.as_str())
                .collect::<Vec<_>>(),
            ["p", "c1", "g1"],
            "every row stays reachable for a detail or a notice"
        );
    }

    /// mobile-companion-ui B24: a stopped agent with a View to look at stands
    /// in Done (읽을 것) on the phone as on the desktop, never in Needs You
    /// (operator decision 2026-12-03); notices keep the group it has with
    /// nothing to look at and the newest View's name.
    #[test]
    fn a_row_with_a_view_to_look_at_is_listed_to_read_and_notices_follow_the_group_without_it() {
        let projection = projected(vec![
            agent(
                "a",
                "done",
                10,
                json!({"mark": "look", "look": {"group": "seen", "count": 1, "label": "report.html"}}),
            ),
            agent("b", "seen", 9, json!({})),
        ]);
        let row = top(&projection, "done", "a");
        assert_eq!(
            (row.group.as_str(), row.notice_group.as_str()),
            ("done", "seen")
        );
        assert_eq!(row.mark, "look");
        assert_eq!(row.look.as_deref(), Some("report.html"));
        let plain = top(&projection, "seen", "b");
        assert_eq!(
            (plain.group.as_str(), plain.notice_group.as_str()),
            ("seen", "seen")
        );
    }

    /// An orphan whose parent is not on the phone is a root again, so it is
    /// never lost (the desktop's rule for a parent that is gone).
    #[test]
    fn a_child_whose_parent_is_not_listed_is_a_root() {
        let projection = projected(vec![child("c", "gone", 9, json!({}))]);
        assert_eq!(panes(&group(&projection, "working").rows), ["c"]);
    }

    /// B4: two levels open under a root; what lies deeper stays on the phone,
    /// flat and parent first, behind the grandchild's "더 보기", so the phone
    /// can still open or answer it.
    #[test]
    fn what_lies_deeper_than_two_levels_waits_behind_the_grandchild() {
        let projection = projected(vec![
            agent("p", "working", 10, json!({})),
            child("c", "p", 9, json!({})),
            child("g", "c", 8, json!({})),
            child("deep", "g", 7, json!({})),
            child("deeper", "deep", 6, json!({})),
            child("deep-too", "g", 5, json!({})),
        ]);
        let grandchild = &top(&projection, "working", "p").children[0].children[0];
        assert_eq!(grandchild.pane_id, "g");
        assert!(grandchild.children.is_empty());
        assert_eq!(
            ids(&grandchild.more_children),
            ["deep", "deeper", "deep-too"]
        );
        assert!(
            grandchild
                .more_children
                .iter()
                .all(|row| row.children.is_empty() && row.more_children.is_empty())
        );
        let found = |pane: &str| {
            projection
                .agents()
                .find(|row| row.pane_id == pane)
                .is_some_and(|row| projection.find(&row.key()).is_some())
        };
        assert!(
            ["p", "c", "g", "deep", "deeper", "deep-too"]
                .into_iter()
                .all(found)
        );
    }

    /// A lineage that loops has no root, so no task holds it and the
    /// desktop's 태스크 list draws none of it: the phone leaves it out too,
    /// and still finds each row for its notice and its detail.
    #[test]
    fn a_looping_lineage_is_left_off_the_list_and_still_found() {
        let projection = projected(vec![
            child("a", "b", 9, json!({})),
            child("b", "a", 8, json!({})),
        ]);
        assert!(projection.groups.is_empty());
        let mut found: Vec<_> = projection
            .agents()
            .map(|row| {
                assert!(projection.find(&row.key()).is_some());
                row.pane_id.as_str()
            })
            .collect();
        found.sort_unstable();
        assert_eq!(found, ["a", "b"]);
    }

    /// A row no task holds is in no group, as on the desktop, and an ask of
    /// its own still rings: the list leaves it out, 내 차례 does not.
    #[test]
    fn a_row_no_task_holds_is_off_the_list_and_its_ask_still_rings() {
        let mut rest = with_tasks(json!({"navigator": {"agents": [
            agent("ask", "needs_you", 5, json!({"demand": "question", "unread": true})),
        ]}}));
        rest["navigator"]["devices"][0]["agent_scope"]["tasks"]["cards"] = json!([]);
        let projection = project(&rest, "local");
        assert!(projection.groups.is_empty());
        let row = projection.agents().next().expect("the row is still found");
        assert_eq!(row.pane_id, "ask");
        assert!(projection.find(&row.key()).is_some());
        let turn = crate::agent_state::push::TurnList::of(
            &projection,
            &Default::default(),
            &Default::default(),
        );
        assert!(turn.get(&row.key()).is_some());
    }

    /// A task's other row stands under its root, never on top: where the
    /// phone does not reach the root's machine, the desktop draws the task
    /// with no row of it and the phone leaves the row out too.
    #[test]
    fn a_member_whose_root_the_phone_does_not_reach_is_left_off_the_list() {
        let rest = json!({"navigator": {
            "agents": [child("kid", "gone", 5, json!({}))],
            "devices": [{"id": "tasks", "agent_scope": {"tasks": {"cards": [
                {"root": "gone", "state": "working", "group": "working",
                 "members": ["gone", "kid"], "checkouts": [], "recency": "5"},
            ]}}}],
        }});
        let projection = project(&rest, "local");
        assert!(projection.groups.is_empty());
        assert_eq!(ids(&projection.off_list), ["kid"]);
    }

    /// B4, D-02: siblings stand as the sidebar stands them, most urgent
    /// first and then in the parent's own child order whatever their
    /// activity, five to a parent, and the rest wait for "더 보기".
    #[test]
    fn siblings_stand_by_urgency_then_the_parents_order_and_five_are_listed() {
        let mut rows = vec![agent("p", "working", 100, json!({}))];
        for (at, name) in ["a", "b", "c", "d", "e", "f", "g"].iter().enumerate() {
            rows.push(child(name, "p", 10 + at as u64, json!({})));
        }
        // The oldest child asks the operator: most urgent.
        rows.push(child("ask", "p", 1, json!({"state": {"tree_rank": 0}})));
        let projection = projected(rows);
        let parent = top(&projection, "working", "p");
        assert_eq!(ids(&parent.children), ["ask", "a", "b", "c", "d"]);
        assert_eq!(ids(&parent.more_children), ["e", "f", "g"]);
    }

    /// D-02: the order the parent names its children in is the sidebar's, so a
    /// more recently active child does not move above one listed before it.
    #[test]
    fn a_more_recent_child_does_not_pass_one_the_parent_lists_first() {
        let mut parent = agent("p", "working", 100, json!({}));
        parent["lineage_child_pane_ids"] = json!(["old", "new"]);
        let projection = projected(vec![
            parent,
            child("new", "p", 90, json!({})),
            child("old", "p", 10, json!({})),
        ]);
        assert_eq!(
            ids(&top(&projection, "working", "p").children),
            ["old", "new"]
        );
    }

    /// B3: a parent opens while a descendant waits for the operator, and
    /// stays closed otherwise.
    /// A row carries its agent's subagents as the desktop's row does: the
    /// count, and the first five with what the agent named of each, so the
    /// phone lists them after its children and counts the rest.
    #[test]
    fn a_row_carries_its_subagents_five_named_and_the_rest_counted() {
        let named: Vec<Value> = (0..7)
            .map(|at| json!({"id": format!("a{at}"), "kind": "Explore", "task": "찾기", "started_unix_ms": at}))
            .collect();
        let projection = projected(vec![
            agent(
                "busy",
                "working",
                10,
                json!({"subagents": 9, "subagent_rows": named}),
            ),
            agent("alone", "working", 9, json!({})),
        ]);
        let busy = top(&projection, "working", "busy");
        assert_eq!(busy.subagents, 9);
        assert_eq!(
            busy.subagent_rows
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["a0", "a1", "a2", "a3", "a4"]
        );
        assert_eq!(busy.subagent_rows[0].kind.as_deref(), Some("Explore"));
        let alone = serde_json::to_value(top(&projection, "working", "alone")).unwrap();
        assert!(
            alone.get("subagents").is_none() && alone.get("subagent_rows").is_none(),
            "a row with none says nothing new to an older phone"
        );
    }

    /// mission-135 tray-phone: a row carries what the tray over its
    /// conversation's box reads on the desktop, its session's open questions
    /// and how many of its direct children still run, and nothing for a row
    /// with neither, so an older phone reads nothing new.
    #[test]
    fn a_row_carries_its_open_questions_and_running_children_for_the_tray() {
        let projection = projected(vec![
            agent(
                "asking",
                "working",
                10,
                json!({
                    "open_asks": {"session": {"device_id": "d", "agent": "claude", "session_id": "s"},
                        "items": [{"id": "q1", "text": "배포할까요?", "at_unix_ms": 5, "quote": "배포해도 될까요?"},
                                  {"id": "q2", "text": "키를 바꿀까요?", "at_unix_ms": 6}]},
                    "direct_child_counts": {"error": 0, "approval": 0, "question": 0, "working": 2, "done": 1},
                }),
            ),
            agent("quiet", "working", 9, json!({})),
        ]);
        let asking = serde_json::to_value(top(&projection, "working", "asking")).unwrap();
        assert_eq!(
            asking["open_asks"],
            json!([{"id": "q1", "text": "배포할까요?", "at_unix_ms": 5, "quote": "배포해도 될까요?"},
                   {"id": "q2", "text": "키를 바꿀까요?", "at_unix_ms": 6}])
        );
        assert_eq!(asking["children_working"], json!(2));
        let quiet = serde_json::to_value(top(&projection, "working", "quiet")).unwrap();
        assert!(
            quiet.get("open_asks").is_none() && quiet.get("children_working").is_none(),
            "{quiet}"
        );
    }

    #[test]
    fn a_parent_opens_only_while_a_descendant_asks() {
        let projection = projected(vec![
            agent(
                "asked",
                "working",
                10,
                json!({"descendant_counts": {"question": 1, "working": 1}}),
            ),
            agent(
                "quiet",
                "working",
                9,
                json!({"descendant_counts": {"working": 2}}),
            ),
            agent(
                "failed",
                "working",
                8,
                json!({"descendant_counts": {"error": 1}}),
            ),
        ]);
        let open = |pane: &str| top(&projection, "working", pane).children_open;
        assert_eq!(
            (open("asked"), open("quiet"), open("failed")),
            (true, false, true)
        );
        assert_eq!(top(&projection, "working", "asked").descendants.asking, 1);
    }

    /// B6: rows of this Mac and of a connected device stand in one task
    /// order (`tasks::Standing`, 작업 중 most recent first), so a device's
    /// fresh row is above an older local one.
    #[test]
    fn rows_of_every_machine_stand_in_one_task_order() {
        let rest = json!({
            "navigator": {"agents": [
                agent("local-new", "working", 5_000, json!({})),
                agent("local-old", "working", 1_000, json!({})),
            ], "devices": [{"id": "mini", "label": "Mac mini"}]},
            "status": {"remote": [{"target_id": "mini", "state": "connected", "session": {"agents": [
                agent("remote:mini:pane:w1:p1", "working", 3_000, json!({})),
            ]}}]},
        });
        let projection = project(&with_tasks(rest), "local");
        assert_eq!(
            panes(&group(&projection, "working").rows),
            ["local-new", "remote:mini:pane:w1:p1", "local-old"]
        );
    }

    /// The task order inside a group is the desktop's: 내 차례 newest ask
    /// first, 다시 볼 것 longest waiting first, 작업 중 a working task above a
    /// waiting one, whatever their activity.
    #[test]
    fn each_group_stands_in_the_task_order() {
        let asked = |pane: &str, since: u64, activity: u64| {
            agent(
                pane,
                "needs_you",
                activity,
                json!({"state": {"tree_rank": 2, "request_since": since}}),
            )
        };
        let starred = |pane: &str, since: u64, activity: u64| {
            agent(
                pane,
                "seen",
                activity,
                json!({"task": ["revisit", "revisit"],
                "revisit": {"starred": true, "read_ask": false, "since_unix_ms": since}}),
            )
        };
        let projection = projected(vec![
            asked("ask-old", 10, 900),
            asked("ask-new", 50, 100),
            starred("star-new", 70, 900),
            starred("star-old", 20, 100),
            // 작업 중 stands by the latest request, a wait as a working row.
            agent(
                "waits",
                "working",
                900,
                json!({"task": ["working", "waiting"], "last_prompt_at_unix_ms": 50}),
            ),
            agent(
                "works",
                "working",
                100,
                json!({"last_prompt_at_unix_ms": 60}),
            ),
        ]);
        let order = |name: &str| panes(&group(&projection, name).rows);
        assert_eq!(order("needs_you"), ["ask-new", "ask-old"]);
        assert_eq!(order("revisit"), ["star-old", "star-new"]);
        assert_eq!(order("working"), ["works", "waits"]);
    }

    /// with-hide/hide#3587: the core's 고정 comes first, in the order the pins
    /// were made, whatever each row does; a pinned row that asks stays in 내
    /// 차례, and each row keeps its own group, which its counts, its mark and
    /// its notices read.
    #[test]
    fn pinned_tasks_stand_first_in_pin_order_but_one_that_asks() {
        let pinned = |at: u64| json!({"pinned_at_unix_ms": at, "last_prompt_at_unix_ms": 1});
        let projection = projected(vec![
            agent("rests", "seen", 900, pinned(30)),
            agent("works", "working", 100, pinned(10)),
            agent("reads", "done", 500, pinned(20)),
            agent("asks", "needs_you", 700, pinned(5)),
            agent("plain", "working", 999, json!({})),
        ]);
        assert_eq!(projection.groups[0].group, "pinned");
        assert_eq!(projection.groups[0].count, 3);
        assert_eq!(
            panes(&projection.groups[0].rows),
            ["works", "reads", "rests"]
        );
        assert_eq!(panes(&group(&projection, "needs_you").rows), ["asks"]);
        assert_eq!(panes(&group(&projection, "working").rows), ["plain"]);
        assert_eq!(top(&projection, "pinned", "works").group, "working");
        assert!(top(&projection, "pinned", "reads").emphasized);
        assert!(!top(&projection, "pinned", "rests").emphasized);
        let working: usize = projection.devices.iter().map(|d| d.working).sum();
        assert_eq!(working, 2, "a pinned session that works still counts");
    }

    /// A phone that predates 고정 is sent the same list as if nothing were
    /// pinned: the groups, their order, counts, folds and standings.
    #[test]
    fn a_phone_that_predates_pins_gets_the_list_as_unpinned() {
        let rows = |pins: bool| {
            let row = |pane: &str, group: &str, activity: u64, pin: u64| {
                let mut extra = json!({"last_prompt_at_unix_ms": activity});
                if pins {
                    extra["pinned_at_unix_ms"] = json!(pin);
                }
                agent(pane, group, activity, extra)
            };
            projected(vec![
                row("rests", "seen", 500, 1),
                agent("old", "seen", 400, json!({"last_prompt_at_unix_ms": 400})),
                agent("new", "seen", 600, json!({"last_prompt_at_unix_ms": 600})),
                row("reads", "done", 300, 2),
                row("works", "working", 200, 3),
                agent(
                    "first",
                    "working",
                    900,
                    json!({"last_prompt_at_unix_ms": 900}),
                ),
                agent("asks", "needs_you", 100, json!({})),
            ])
        };
        let mut wire = serde_json::to_value(rows(true).wire(false).groups).unwrap();
        for group in wire.as_array_mut().unwrap() {
            for part in ["rows", "more"] {
                let rows = group.get_mut(part).and_then(Value::as_array_mut);
                for row in rows.into_iter().flatten() {
                    row.as_object_mut().unwrap().remove("pinned_at_unix_ms");
                }
            }
        }
        assert_eq!(
            wire,
            serde_json::to_value(rows(false).wire(true).groups).unwrap()
        );
        assert_eq!(rows(true).wire(true).groups[0].group, "pinned");
    }

    /// mission-131: a row carries the times its desktop 태스크 row counts
    /// from, its ask's start and its wait in 다시 볼 것, so the phone shows
    /// the same time; a row with neither carries none.
    #[test]
    fn a_row_carries_the_times_its_task_row_counts_from() {
        let projection = projected(vec![
            agent(
                "asks",
                "needs_you",
                900,
                json!({"state": {"tree_rank": 2, "request_since": 40}}),
            ),
            agent(
                "star",
                "seen",
                900,
                json!({"task": ["revisit", "revisit"],
                "revisit": {"starred": true, "read_ask": false, "since_unix_ms": 70}}),
            ),
            agent("works", "working", 100, json!({})),
        ]);
        let asks = top(&projection, "needs_you", "asks");
        assert_eq!(
            (asks.request_since_unix_ms, asks.revisit_since_unix_ms),
            (Some(40), None)
        );
        assert_eq!(
            top(&projection, "revisit", "star").revisit_since_unix_ms,
            Some(70)
        );
        let works = top(&projection, "working", "works");
        assert_eq!(
            (works.request_since_unix_ms, works.revisit_since_unix_ms),
            (None, None)
        );
    }

    /// B5, B7: as the desktop's 태스크 list, an open group lists every row
    /// and 쉬는 중 (wire id `seen`) folds them all behind its count; a cleanup
    /// task, which only the desktop folds apart, rests there too.
    #[test]
    fn an_open_group_lists_every_row_and_the_resting_fold_counts_them() {
        let mut rows = Vec::new();
        for (group, total) in [("needs_you", 7), ("done", 4), ("working", 6), ("seen", 9)] {
            for at in 0..total {
                rows.push(agent(
                    &format!("{group}-{at}"),
                    group,
                    1_000 + at,
                    json!({}),
                ));
            }
        }
        rows.push(agent(
            "clean",
            "seen",
            500,
            json!({"task": ["cleanup", "cleanup"]}),
        ));
        let projection = projected(rows);
        let shown: Vec<_> = projection
            .groups
            .iter()
            .map(|g| (g.group.as_str(), g.rows.len(), g.more.len(), g.count))
            .collect();
        assert_eq!(
            shown,
            [
                ("needs_you", 7, 0, 7),
                ("done", 4, 0, 4),
                ("working", 6, 0, 6),
                ("seen", 0, 10, 10)
            ]
        );
        assert_eq!(
            panes(&group(&projection, "seen").more)[..3],
            ["seen-8", "seen-7", "seen-6"],
            "the resting tasks before the cleanup one, most recent first"
        );
        assert_eq!(panes(&group(&projection, "seen").more)[9], "clean");
    }

    /// B7: sleeping conversations rest in 쉬는 중 by when they slept, among
    /// the resting tasks by the time each shows, and the fold says how many
    /// of its rows sleep.
    #[test]
    fn sleeping_conversations_follow_the_order_and_the_fold() {
        let sleeping = |id: &str, since: u64| {
            json!({
                "sleep_id": id, "node_id": "local", "kind": "pi", "identity_label": id,
                "group": "seen", "phase": "sleeping", "since_unix_ms": since,
                "wake_available": true, "checking": false, "reason": null,
            })
        };
        let rest = json!({"navigator": {
            "agents": [
                agent("a1", "seen", 9_000, json!({"last_prompt_at_unix_ms": 9_000})),
                agent("a2", "seen", 2_000, json!({"last_prompt_at_unix_ms": 2_000})),
            ],
            "sleeping_sessions": [sleeping("sleep-a-1", 8_000), sleeping("sleep-a-2", 1_000), sleeping("sleep-a-3", 500)],
        }});
        let projection = project(&with_tasks(rest), "local");
        let seen = group(&projection, "seen");
        assert!(seen.rows.is_empty());
        assert_eq!(
            panes(&seen.more),
            ["a1", "sleep-a-1", "a2", "sleep-a-2", "sleep-a-3"]
        );
        assert_eq!((seen.count, seen.more_asleep), (5, 3));
    }

    /// B8, B9: the paired Mac and every device it reaches, each with its
    /// state and its counts, which add up to the groups' counts.
    #[test]
    fn the_devices_of_the_mac_carry_state_and_counts() {
        // 내 차례 as the core's one notice list stands it (mission-135 peer):
        // each machine counts what the phone's 알림 tab counts there, a
        // mission's line with its agents', excluding a paired machine's own line.
        let item =
            |kind: &str, place: Value| json!({"kind": kind, "place": place, "group": "needs_you"});
        let pane =
            |device: &str, pane: &str| json!({"kind": "pane", "device": device, "pane_id": pane});
        let rest = json!({
            "navigator": {"agents": [
                agent("l1", "needs_you", 3, json!({})),
                agent("l2", "working", 2, json!({})),
            ], "devices": [{"id": "mini", "label": "Mac mini"}, {"id": "old", "label": "Old box"}],
            "notices": {"items": [
                item("agent_turn", pane("local", "l1")),
                item("mission_ask", json!({"kind": "mission", "device": "local", "id": "m1"})),
                item("device_agent_turn", pane("mini", "remote:mini:pane:w1:p1")),
                item("peer_own_line", json!({"kind": "peer_line", "device": "mini", "line": "mission", "id": "m2"})),
            ], "tiles": []}},
            "status": {"remote": [
                {"target_id": "mini", "state": "connected", "session": {"agents": [
                    agent("remote:mini:pane:w1:p1", "needs_you", 5, json!({})),
                    agent("remote:mini:pane:w1:p2", "working", 4, json!({})),
                    agent("remote:mini:pane:w1:p3", "working", 3, json!({})),
                ]}},
                {"target_id": "old", "state": "unreachable", "session": {"agents": [
                    agent("remote:old:pane:w1:p1", "needs_you", 9, json!({})),
                ]}},
            ]},
        });
        let projection = project(&with_tasks(rest), "local");
        let summary: Vec<_> = projection
            .devices
            .iter()
            .map(|d| {
                (
                    d.device_id.as_str(),
                    d.label.as_deref(),
                    d.local,
                    d.connected,
                    d.needs_you,
                    d.working,
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                ("local", None, true, true, 2, 1),
                ("mini", Some("Mac mini"), false, true, 1, 2),
                ("old", Some("Old box"), false, false, 0, 0),
            ]
        );
        assert_eq!(group(&projection, "needs_you").count, 2);
        assert_eq!(group(&projection, "working").count, 3);
    }

    /// The phone marks a device row as the desktop's Settings › Devices
    /// does, so each device says how the core reaches it, read off its
    /// registration as the navigator's row carries it; the paired Mac and a
    /// device the navigator does not list say nothing.
    #[test]
    fn each_device_says_how_the_core_reaches_it() {
        let device = |id: &str, extra: Value| {
            let mut row = json!({"id": id, "label": id, "ssh_alias": null, "wsl_distro": null, "peer_key": null, "dials_in": false});
            for (key, value) in extra.as_object().unwrap() {
                row[key] = value.clone();
            }
            row
        };
        let remote: Vec<Value> = ["mini", "ubuntu", "imac", "box", "unlisted"]
            .map(|id| json!({"target_id": id, "state": "unreachable"}))
            .into();
        let rest = json!({
            "navigator": {"agents": [], "devices": [
                device("local", json!({})),
                device("mini", json!({"ssh_alias": "mini"})),
                device("ubuntu", json!({"wsl_distro": "Ubuntu"})),
                device("imac", json!({"peer_key": "a".repeat(64)})),
                device("box", json!({"dials_in": true})),
            ]},
            "status": {"remote": remote},
        });
        let links: Vec<_> = project(&rest, "local")
            .devices
            .iter()
            .map(|d| (d.device_id.clone(), d.link))
            .collect();
        assert_eq!(
            links,
            [
                ("local".to_owned(), None),
                ("mini".to_owned(), Some(DeviceLink::Ssh)),
                ("ubuntu".to_owned(), Some(DeviceLink::Wsl)),
                ("imac".to_owned(), Some(DeviceLink::Peer)),
                ("box".to_owned(), Some(DeviceLink::Inbound)),
                ("unlisted".to_owned(), None),
            ]
        );
        let wire = serde_json::to_value(&project(&rest, "local").devices).unwrap();
        assert_eq!(wire[0].get("link"), None);
        assert_eq!(wire[1]["link"], "ssh");
        assert_eq!(wire[2]["link"], "wsl");
    }
}
