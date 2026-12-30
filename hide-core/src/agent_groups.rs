//! Checkout-owned named collections. Every collection reuses the Agent area
//! tree; moving between them never changes an engine tab or its processes.
use crate::agent_layout::{Layout, Tab};
use crate::split_tree::{AreaItem, LayoutError};
use crate::workspace_views::WorkspaceView;
#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};

pub const GROUP_LIMIT: usize = 32;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub layout: Layout,
    /// The group Hide keeps for one of its own surfaces, found by this and
    /// never by its name, so the operator's group of the same name or a
    /// rename leaves it the same group; absent on the operator's own groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<GroupRole>,
    /// The bot a `Desk` group is kept for, by its id: each bot has one group
    /// in a checkout, named after it (operator decision 2026-12-04). Absent
    /// on the operator's own groups; the one group an older Hide kept for
    /// every bot is read as the default bot's (`repair_agent_groups`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<String>,
    /// A bot group's thread tabs: thread number to the tab every session that
    /// thread starts in this checkout is split into. An entry goes when its
    /// tab leaves the group, closed or moved out, so the thread's next
    /// session makes its tab again (`reconcile_agent_groups`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub threads: BTreeMap<u64, String>,
}

impl Group {
    /// The group as a window reads it, with the tabs `tabs` it lists and each
    /// thread tab named by `title`, a thread's title by number.
    pub fn snapshot(
        &self,
        tabs: Vec<String>,
        title: &impl Fn(u64) -> Option<String>,
    ) -> crate::model::AgentGroupSnapshot {
        crate::model::AgentGroupSnapshot {
            id: Some(self.id.clone()),
            name: Some(self.name.clone()),
            tabs,
            role: self.role,
            bot: self.bot.clone(),
            threads: self
                .threads
                .iter()
                .map(|(thread, tab)| crate::model::AgentGroupThreadSnapshot {
                    thread: *thread,
                    tab_id: tab.clone(),
                    title: title(*thread),
                })
                .collect(),
        }
    }
}

/// The ungrouped collection as a window reads it, with the tabs `tabs`.
pub fn ungrouped_snapshot(tabs: Vec<String>) -> crate::model::AgentGroupSnapshot {
    crate::model::AgentGroupSnapshot {
        id: None,
        name: None,
        tabs,
        role: None,
        bot: None,
        threads: Vec::new(),
    }
}

/// `name` as a group is named: trimmed, 1 to 80 characters, with no line
/// break or control character.
pub(crate) fn group_name_text(name: &str) -> Result<String, GroupError> {
    if name
        .chars()
        .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
    {
        return Err(GroupError::InvalidName);
    }
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(GroupError::InvalidName);
    }
    Ok(name.to_owned())
}

/// What a reserved group is kept for.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GroupRole {
    /// A bot's group, which the sessions its threads start are placed in
    /// (PRD desk-2-ui B20; one group per bot since 2026-12-04).
    Desk,
}

/// The bot an older Hide's one bot group is read as: the default bot's, whose
/// threads are every thread that names no bot (PRD Hide Bot 2 D-16).
const BOT_OF_THE_SHARED_GROUP: &str = crate::desk::bots::DEFAULT_BOT;
/// The name Desk's group was made with before it was a reserved group: a
/// saved group of that name is read as the default bot's (`repair_agent_groups`).
const DESK_GROUP_BEFORE_ROLES: &str = "◆ Desk";

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
pub struct Groups {
    /// The first real Agent topology or explicit collection choice settled
    /// the initial canvas. Empty layouts after that are deliberate.
    #[serde(default)]
    pub(crate) initialized: bool,
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    pub items: Vec<Group>,
    #[serde(default)]
    pub selected: Option<String>,
    /// These are Hide identities, never the engine topology identities.
    #[serde(default)]
    pub drafts: BTreeSet<String>,
    #[serde(skip)]
    undo: Option<Box<Undo>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Undo {
    group: Group,
    index: usize,
    selected: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum GroupError {
    MissingGroup,
    InvalidName,
    DuplicateName,
    GroupLimit,
    MissingTab,
    NoUndo,
    StartPending,
    /// A bot's group is named after its bot: renaming the bot renames it.
    BotNamed,
    Layout(LayoutError),
}

impl From<LayoutError> for GroupError {
    fn from(error: LayoutError) -> Self {
        Self::Layout(error)
    }
}

impl WorkspaceView {
    /// The groups as a window reads them, each thread tab named by `title`,
    /// a thread's title by number.
    pub fn agent_groups_snapshot(
        &self,
        title: &impl Fn(u64) -> Option<String>,
    ) -> crate::model::AgentGroupsSnapshot {
        crate::model::AgentGroupsSnapshot {
            selected: self.agent_groups.selected.clone(),
            groups: std::iter::once(ungrouped_snapshot(
                self.agent_layout
                    .tree
                    .displays()
                    .map(|t| t.id.clone())
                    .collect(),
            ))
            .chain(self.agent_groups.items.iter().map(|g| {
                g.snapshot(
                    g.layout.tree.displays().map(|t| t.id.clone()).collect(),
                    title,
                )
            }))
            .collect(),
            drafts: self.agent_groups.drafts.iter().cloned().collect(),
            start_receipts: crate::runtime::group_starts::receipts(self),
        }
    }
    pub fn reconcile_agent_groups(
        &mut self,
        topology: &[(String, bool)],
        reserved: usize,
        admitted: &HashSet<String>,
        unconfirmed: &HashSet<&str>,
    ) -> Result<bool, LayoutError> {
        let before = (self.agent_layout.clone(), self.agent_groups.clone());
        if !self.agent_groups.initialized && !topology.is_empty() {
            let untouched = self.agent_layout == Layout::default()
                && self.agent_groups == Groups::default()
                && self.agent_starts.is_empty();
            if untouched && topology.iter().all(|(_, delegated)| *delegated) {
                // Delegated tabs have canvases but never ordinary strip slots.
                self.agent_layout.select(&topology[0].0, true, 0)?;
            }
            self.agent_groups.initialized = true;
        }
        let mut seen_changed = false;
        let actual_topology = topology;
        let mut topology = std::borrow::Cow::Borrowed(topology);
        for start in self.agent_starts.values_mut() {
            if start.state != crate::runtime::group_starts::StartState::Ready
                || start.seen_in_topology
            {
                continue;
            }
            if let Some(id) = start.live_tab_id.as_ref() {
                if actual_topology.iter().any(|(tab, _)| tab == id)
                    && !unconfirmed.contains(id.as_str())
                {
                    start.seen_in_topology = true;
                    seen_changed = true;
                } else if !actual_topology.iter().any(|(tab, _)| tab == id) {
                    // An acknowledged create can beat the next topology
                    // publication. Its receipt holds the slot only until the
                    // real tab has been observed once.
                    topology.to_mut().push((id.clone(), false));
                }
            }
        }
        // Named groups admit only their existing members. Ordinary arrivals
        // belong to ungrouped until an acknowledged placement moves them.
        let mut grouped = HashSet::new();
        for group in &mut self.agent_groups.items {
            let mut members: Vec<_> = topology
                .iter()
                .filter(|(id, delegated)| *delegated || group.layout.tree.display(id).is_some())
                .cloned()
                .collect();
            members.extend(
                group
                    .layout
                    .tree
                    .displays()
                    .filter(|t| self.agent_groups.drafts.contains(&t.id))
                    .map(|t| (t.id.clone(), false)),
            );
            group
                .layout
                .reconcile_admissions(&members, 0, &HashSet::new())?;
            let layout = &group.layout;
            group
                .threads
                .retain(|_, tab| layout.tree.display(tab).is_some());
            grouped.extend(group.layout.tree.displays().map(|t| t.id.clone()));
        }
        let mut ungrouped: Vec<_> = topology
            .iter()
            .filter(|(id, _)| !grouped.contains(id))
            .cloned()
            .collect();
        ungrouped.extend(
            self.agent_layout
                .tree
                .displays()
                .filter(|t| self.agent_groups.drafts.contains(&t.id))
                .map(|t| (t.id.clone(), false)),
        );
        self.agent_layout
            .reconcile_admissions(&ungrouped, reserved + grouped.len(), admitted)?;
        Ok(seen_changed || self.agent_layout != before.0 || self.agent_groups != before.1)
    }

    pub fn group_layout(&self, group: Option<&str>) -> Option<&Layout> {
        match group {
            None => Some(&self.agent_layout),
            Some(id) => self
                .agent_groups
                .items
                .iter()
                .find(|g| g.id == id)
                .map(|g| &g.layout),
        }
    }

    pub fn group_layout_mut(&mut self, group: Option<&str>) -> Option<&mut Layout> {
        match group {
            None => Some(&mut self.agent_layout),
            Some(id) => self
                .agent_groups
                .items
                .iter_mut()
                .find(|g| g.id == id)
                .map(|g| &mut g.layout),
        }
    }

    pub fn selected_agent_layout(&self) -> &Layout {
        self.group_layout(self.agent_groups.selected.as_deref())
            .expect("selected group is kept valid by group mutation and load repair")
    }

    pub fn selected_agent_layout_mut(&mut self) -> &mut Layout {
        let selected = self.agent_groups.selected.clone();
        self.group_layout_mut(selected.as_deref())
            .expect("selected group is kept valid by group mutation and load repair")
    }

    /// Outer None means absent; inner None means the ungrouped collection.
    pub fn agent_tab_group(&self, tab: &str) -> Option<Option<&str>> {
        if self.agent_layout.tree.display(tab).is_some()
            || self.agent_layout.canvases.values().any(|id| id == tab)
        {
            return Some(None);
        }
        self.agent_groups
            .items
            .iter()
            .find(|g| {
                g.layout.tree.display(tab).is_some()
                    || g.layout.canvases.values().any(|id| id == tab)
            })
            .map(|g| Some(g.id.as_str()))
    }

    pub fn agent_tab_count(&self) -> usize {
        self.agent_layout.tree.display_count()
            + self
                .agent_groups
                .items
                .iter()
                .map(|g| g.layout.tree.display_count())
                .sum::<usize>()
    }

    /// A valid name, unique among the operator's own groups: a bot's group
    /// never clashes with theirs, nor with another bot's of the same name.
    fn group_name(&self, name: &str, excluding: Option<&str>) -> Result<String, GroupError> {
        let name = group_name_text(name)?;
        if self
            .agent_groups
            .items
            .iter()
            .any(|g| Some(g.id.as_str()) != excluding && g.role.is_none() && g.name == name)
        {
            return Err(GroupError::DuplicateName);
        }
        Ok(name)
    }

    pub fn create_agent_group(&mut self, name: &str) -> Result<String, GroupError> {
        let name = self.group_name(name, None)?;
        self.push_agent_group(name, None, None)
    }

    /// The operator's own group named `name`: never a bot's, whatever it is
    /// named.
    fn own_group(&self, name: &str) -> Option<&Group> {
        self.agent_groups
            .items
            .iter()
            .find(|g| g.role.is_none() && g.name == name)
    }

    /// The operator's own group named `name`, made when missing; making it
    /// selects it, as making any group does.
    pub fn ensure_own_group(&mut self, name: &str) -> Result<String, GroupError> {
        if let Some(group) = self.own_group(name) {
            return Ok(group.id.clone());
        }
        self.create_agent_group(name)
    }

    /// Whether `ensure_own_group` would have no room to make `name`.
    pub fn own_group_full(&self, name: &str) -> bool {
        self.agent_groups.items.len() >= GROUP_LIMIT && self.own_group(name).is_none()
    }

    /// Bot `bot`'s group, by the bot's id whatever it is named now.
    pub fn bot_group(&self, bot: &str) -> Option<&Group> {
        self.agent_groups
            .items
            .iter()
            .find(|g| g.role == Some(GroupRole::Desk) && g.bot.as_deref() == Some(bot))
    }

    /// Bot `bot`'s group, made under the bot's `name` when missing; making
    /// it selects it, as making any group does.
    pub fn ensure_bot_group(&mut self, bot: &str, name: &str) -> Result<String, GroupError> {
        if let Some(group) = self.bot_group(bot) {
            return Ok(group.id.clone());
        }
        self.push_agent_group(name.to_owned(), Some(GroupRole::Desk), Some(bot))
    }

    /// The tab thread `thread` of bot `bot` keeps in this checkout, while it
    /// is still in the bot's group.
    pub fn thread_tab(&self, bot: &str, thread: u64) -> Option<&str> {
        self.bot_group(bot)?
            .threads
            .get(&thread)
            .map(String::as_str)
    }

    /// Tab `tab` of bot `bot`'s group becomes thread `thread`'s tab, the one
    /// the thread's later sessions are split into.
    pub fn set_thread_tab(&mut self, bot: &str, thread: u64, tab: &str) -> Result<(), GroupError> {
        let group = self
            .agent_groups
            .items
            .iter_mut()
            .find(|g| g.role == Some(GroupRole::Desk) && g.bot.as_deref() == Some(bot))
            .ok_or(GroupError::MissingGroup)?;
        if group.layout.tree.display(tab).is_none() {
            return Err(GroupError::MissingTab);
        }
        group.threads.insert(thread, tab.to_owned());
        Ok(())
    }

    /// Follows the bots: each bot group takes its bot's name now (`named`
    /// answers a live bot's name, none for a bot that is gone or being
    /// deleted), and the group of a bot that is gone dissolves, its tabs
    /// staying open among the operator's own (PRD Hide Bot 2 D-16). A
    /// dissolve here is no operator's, so it leaves nothing to undo. Answers
    /// whether anything moved.
    pub fn follow_bots(&mut self, named: impl Fn(&str) -> Option<String>) -> bool {
        let mut changed = false;
        let mut gone = Vec::new();
        for group in &mut self.agent_groups.items {
            let Some(bot) = group.bot.as_deref() else {
                continue;
            };
            match named(bot) {
                Some(name) if group.name != name => {
                    group.name = name;
                    changed = true;
                }
                Some(_) => {}
                None => gone.push(group.id.clone()),
            }
        }
        for id in gone {
            if self.dissolve_agent_group(&id).is_ok() {
                self.agent_groups.undo = None;
                changed = true;
            }
        }
        changed
    }

    fn push_agent_group(
        &mut self,
        name: String,
        role: Option<GroupRole>,
        bot: Option<&str>,
    ) -> Result<String, GroupError> {
        if self.agent_groups.items.len() >= GROUP_LIMIT {
            return Err(GroupError::GroupLimit);
        }
        self.agent_groups.next_id += 1;
        let id = format!("g{}", self.agent_groups.next_id);
        self.agent_groups.items.push(Group {
            id: id.clone(),
            name,
            layout: Layout::default(),
            role,
            bot: bot.map(str::to_owned),
            threads: BTreeMap::new(),
        });
        self.agent_groups.selected = Some(id.clone());
        self.agent_groups.initialized = true;
        self.agent_groups.undo = None;
        Ok(id)
    }

    pub fn rename_agent_group(&mut self, id: &str, name: &str) -> Result<(), GroupError> {
        let group = self
            .agent_groups
            .items
            .iter()
            .find(|g| g.id == id)
            .ok_or(GroupError::MissingGroup)?;
        if group.bot.is_some() {
            return Err(GroupError::BotNamed);
        }
        let name = self.group_name(name, Some(id))?;
        let group = self
            .agent_groups
            .items
            .iter_mut()
            .find(|g| g.id == id)
            .ok_or(GroupError::MissingGroup)?;
        group.name = name;
        self.agent_groups.undo = None;
        Ok(())
    }

    /// A checkout the operator chose comes forward on their own collection,
    /// never a bot's (operator decision 2026-12-13): with a bot's group in
    /// front, the own collection whose tab was focused last takes the front,
    /// the ungrouped one when none was. A bot's group comes forward only from
    /// a press on one of its tabs or sessions. Answers whether the front moved.
    pub fn select_own_agent_group(&mut self) -> bool {
        let bot_in_front = self.agent_groups.selected.as_deref().is_some_and(|id| {
            self.agent_groups
                .items
                .iter()
                .any(|group| group.id == id && group.role.is_some())
        });
        if !bot_in_front {
            return false;
        }
        let last_focused = |layout: &Layout| {
            layout
                .tree
                .displays()
                .map(|tab| tab.focus_stamp())
                .max()
                .unwrap_or(0)
        };
        let own = self
            .agent_groups
            .items
            .iter()
            .filter(|group| group.role.is_none())
            .map(|group| (last_focused(&group.layout), Some(group.id.clone())))
            .fold((last_focused(&self.agent_layout), None), |best, next| {
                if next.0 > best.0 { next } else { best }
            })
            .1;
        self.agent_groups.selected = own;
        true
    }

    pub fn select_agent_group(&mut self, id: Option<&str>) -> Result<bool, GroupError> {
        if self.group_layout(id).is_none() {
            return Err(GroupError::MissingGroup);
        }
        let changed = self.agent_groups.selected.as_deref() != id;
        self.agent_groups.selected = id.map(str::to_owned);
        self.agent_groups.initialized = true;
        Ok(changed)
    }

    pub fn move_agent_to_group(
        &mut self,
        tab: &str,
        target: Option<&str>,
        stamp: u64,
    ) -> Result<(), GroupError> {
        if self.agent_starts.values().any(|start| {
            start.is_pending()
                && (start.draft_tab_id.as_deref() == Some(tab)
                    || start.live_tab_id.as_deref() == Some(tab))
        }) {
            return Err(GroupError::StartPending);
        }
        let source = self
            .agent_tab_group(tab)
            .ok_or(GroupError::MissingTab)?
            .map(str::to_owned);
        if self.group_layout(target).is_none() {
            return Err(GroupError::MissingGroup);
        }
        if source.as_deref() != target {
            // Validate the destination before removing anything from the source.
            let mut destination = self.group_layout(target).unwrap().clone();
            let item = self
                .group_layout(source.as_deref())
                .unwrap()
                .tree
                .display(tab)
                .ok_or(GroupError::MissingTab)?
                .clone();
            let area = destination.tree.active_area.clone();
            destination.tree.insert(&area, item, stamp)?;
            destination.select(tab, false, stamp)?;
            let source_layout = self.group_layout_mut(source.as_deref()).unwrap();
            source_layout.tree.remove(tab);
            source_layout
                .canvases
                .retain(|area, _| source_layout.tree.area(area).is_some());
            *self.group_layout_mut(target).unwrap() = destination;
        } else {
            self.group_layout_mut(target)
                .unwrap()
                .select(tab, false, stamp)?;
        }
        self.agent_groups.selected = target.map(str::to_owned);
        self.agent_groups.undo = None;
        Ok(())
    }

    /// Ungrouped tab `tab` joins the end of group `target`'s active area
    /// behind what each area shows, as an arriving tab does
    /// (`Layout::reconcile`): nobody asked to see it, so the group in front,
    /// a delegated canvas and an ungrouping still to undo stay.
    pub fn file_ungrouped_tab(&mut self, tab: &str, target: &str) -> Result<(), GroupError> {
        let item = self
            .agent_layout
            .tree
            .display(tab)
            .ok_or(GroupError::MissingTab)?
            .clone();
        let destination = self
            .group_layout_mut(Some(target))
            .ok_or(GroupError::MissingGroup)?;
        let area = destination.tree.active_area.clone();
        destination.tree.append(&area, item)?;
        let source = &mut self.agent_layout;
        source.tree.remove(tab);
        source
            .canvases
            .retain(|area, _| source.tree.area(area).is_some());
        Ok(())
    }

    pub fn dissolve_agent_group(&mut self, id: &str) -> Result<(), GroupError> {
        if self
            .agent_starts
            .values()
            .any(|start| start.is_pending() && start.group_id.as_deref() == Some(id))
        {
            return Err(GroupError::StartPending);
        }
        let index = self
            .agent_groups
            .items
            .iter()
            .position(|g| g.id == id)
            .ok_or(GroupError::MissingGroup)?;
        let group = self.agent_groups.items[index].clone();
        let mut destination = self.agent_layout.clone();
        let area = destination.tree.active_area.clone();
        for tab in group.layout.tree.displays() {
            destination.tree.append(&area, tab.clone())?;
        }
        // A delegated canvas follows its owning collection without a strip slot.
        if let Some(tab) = group
            .layout
            .active()
            .filter(|id| group.layout.canvases.values().any(|t| t == id))
        {
            // Dissolving a group appends its tabs without replacing what
            // ungrouped already shows. Its prior delegated canvas also has
            // to remain available after Undo restores the removed group.
            destination
                .canvases
                .entry(area)
                .or_insert_with(|| tab.to_owned());
        }
        let undo = Undo {
            group,
            index,
            selected: self.agent_groups.selected.clone(),
        };
        self.agent_layout = destination;
        self.agent_groups.items.remove(index);
        if self.agent_groups.selected.as_deref() == Some(id) {
            self.agent_groups.selected = None;
        }
        self.agent_groups.undo = Some(Box::new(undo));
        Ok(())
    }

    pub fn can_undo_agent_group(&self) -> bool {
        self.agent_groups.undo.is_some()
    }
    pub fn invalidate_agent_group_undo(&mut self) {
        self.agent_groups.undo = None;
    }

    pub fn undo_agent_group(&mut self) -> Result<(), GroupError> {
        let mut undo = self.agent_groups.undo.take().ok_or(GroupError::NoUndo)?;
        let ids: Vec<_> = undo
            .group
            .layout
            .tree
            .displays()
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            if self.agent_layout.tree.remove(&id).is_none() {
                undo.group.layout.tree.remove(&id);
            }
        }
        self.agent_layout
            .canvases
            .retain(|_, id| !undo.group.layout.canvases.values().any(|tab| tab == id));
        self.agent_layout
            .canvases
            .retain(|area, _| self.agent_layout.tree.area(area).is_some());
        self.agent_groups.items.insert(undo.index, undo.group);
        self.agent_groups.selected = undo.selected;
        Ok(())
    }

    pub fn create_agent_draft(&mut self, area: &str, stamp: u64) -> Result<String, GroupError> {
        if self.agent_tab_count() >= 64 {
            return Err(LayoutError::DisplayLimit.into());
        }
        self.agent_groups.next_id += 1;
        let id = format!("draft:{}", self.agent_groups.next_id);
        self.selected_agent_layout_mut()
            .tree
            .insert(area, Tab::new(id.clone()), stamp)?;
        self.selected_agent_layout_mut().select(&id, false, stamp)?;
        self.agent_groups.drafts.insert(id.clone());
        self.agent_groups.initialized = true;
        self.agent_groups.undo = None;
        Ok(id)
    }

    pub fn repair_agent_groups(&mut self) -> Vec<String> {
        let mut notes = self.agent_layout.repair();
        // Desk's group from before reserved groups becomes the reserved one,
        // so it is not made a second time.
        if !self
            .agent_groups
            .items
            .iter()
            .any(|g| g.role == Some(GroupRole::Desk))
            && let Some(group) = self
                .agent_groups
                .items
                .iter_mut()
                .find(|g| g.role.is_none() && g.name == DESK_GROUP_BEFORE_ROLES)
        {
            group.role = Some(GroupRole::Desk);
            notes.push("Desk's group became its reserved group".into());
        }
        // The one group an older Hide kept for every bot is the default
        // bot's; the sessions of other bots in it move to their own bot's
        // group as each is placed (`runtime::desk::jobs`).
        for group in &mut self.agent_groups.items {
            if group.role == Some(GroupRole::Desk) && group.bot.is_none() {
                group.bot = Some(BOT_OF_THE_SHARED_GROUP.to_owned());
                notes.push("the shared bot group became the default bot's".into());
            }
        }
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut bots = BTreeSet::new();
        let mut tabs: BTreeSet<String> = self
            .agent_layout
            .tree
            .displays()
            .map(|t| t.id.clone())
            .collect();
        self.agent_groups.items.retain_mut(|g| {
            // A second group of one bot, or a bot group naming no bot, is
            // the operator's own.
            if g.role.is_some() && !g.bot.clone().is_some_and(|bot| bots.insert(bot)) {
                g.role = None;
                g.bot = None;
                g.threads.clear();
                notes.push("a second reserved Agent group became an ordinary one".into());
            }
            if g.id.is_empty()
                || !ids.insert(g.id.clone())
                || !names.insert((g.bot.clone(), g.name.clone()))
            {
                notes.push("duplicate or empty Agent group identity".into());
                return false;
            }
            notes.extend(g.layout.repair());
            let repeated: Vec<_> = g
                .layout
                .tree
                .displays()
                .filter(|t| !tabs.insert(t.id.clone()))
                .map(|t| t.id.clone())
                .collect();
            for tab in repeated {
                g.layout.tree.remove(&tab);
            }
            let layout = &g.layout;
            g.threads
                .retain(|_, tab| layout.tree.display(tab).is_some());
            true
        });
        if self
            .group_layout(self.agent_groups.selected.as_deref())
            .is_none()
        {
            self.agent_groups.selected = None;
            notes.push("missing selected Agent group".into());
        }
        self.agent_groups.drafts.retain(|id| tabs.contains(id));
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reconcile(view: &mut WorkspaceView, topology: &[(String, bool)]) {
        view.reconcile_agent_groups(topology, 0, &HashSet::new(), &HashSet::new())
            .unwrap();
    }

    #[test]
    fn first_delegated_only_topology_opens_a_canvas_without_a_strip_tab() {
        let mut view = WorkspaceView::new("local", "/child-checkout");
        reconcile(&mut view, &[]);
        reconcile(&mut view, &[("child-tab".into(), true)]);
        assert_eq!(view.selected_agent_layout().active(), Some("child-tab"));
        assert_eq!(view.agent_layout.tree.display_count(), 0);
        reconcile(&mut view, &[]);
        reconcile(&mut view, &[("another-child".into(), true)]);
        assert_eq!(view.selected_agent_layout().active(), None);
    }

    #[test]
    fn explicit_empty_ungrouped_choice_survives_save_and_delegated_arrival() {
        let mut view = WorkspaceView::new("local", "/empty-checkout");
        view.select_agent_group(None).unwrap();
        view.agent_groups =
            serde_json::from_value(serde_json::to_value(&view.agent_groups).unwrap()).unwrap();
        reconcile(&mut view, &[("child-tab".into(), true)]);
        assert_eq!(view.selected_agent_layout().active(), None);
    }

    fn groups(view: &WorkspaceView) -> Vec<(Option<&str>, &str)> {
        view.agent_groups
            .items
            .iter()
            .map(|g| (g.bot.as_deref(), g.name.as_str()))
            .collect()
    }

    /// Operator decision 2026-12-04: one group per bot, found by the bot's
    /// id and named after it, never clashing with the operator's own group
    /// or another bot's of the same name.
    #[test]
    fn each_bot_has_its_own_group_found_by_its_id_and_named_after_it() {
        let mut view = WorkspaceView::new("local", "/bot-checkout");
        let own = view.create_agent_group("리뷰 봇").unwrap();
        let review = view.ensure_bot_group("b1", "리뷰 봇").unwrap();
        let twin = view.ensure_bot_group("b2", "리뷰 봇").unwrap();
        assert_eq!(view.ensure_bot_group("b1", "other name").unwrap(), review);
        assert_eq!(
            groups(&view),
            [
                (None, "리뷰 봇"),
                (Some("b1"), "리뷰 봇"),
                (Some("b2"), "리뷰 봇")
            ]
        );
        assert!(own != review && review != twin);
        // Its name is its bot's: the tab bar cannot rename it.
        assert_eq!(
            view.rename_agent_group(&review, "x"),
            Err(GroupError::BotNamed)
        );
        // Saved and read back, each is still its bot's.
        view.agent_groups =
            serde_json::from_value(serde_json::to_value(&view.agent_groups).unwrap()).unwrap();
        assert!(view.repair_agent_groups().is_empty());
        assert_eq!(view.bot_group("b2").map(|g| g.id.clone()), Some(twin));
    }

    /// The one group an older Hide kept for every bot, under any of the
    /// names it had, is read as the default bot's; nothing else changes.
    #[test]
    fn the_shared_bot_group_an_older_hide_saved_is_read_as_the_default_bot_s() {
        for (name, role) in [
            ("Hide Bot", true),
            ("Desk", true),
            (DESK_GROUP_BEFORE_ROLES, false),
        ] {
            let mut view = WorkspaceView::new("local", "/bot-checkout");
            let old = view.create_agent_group(name).unwrap();
            let mut saved = serde_json::to_value(&view.agent_groups).unwrap();
            if role {
                saved["items"][0]["role"] = serde_json::json!("desk");
            }
            view.agent_groups = serde_json::from_value(saved).unwrap();
            assert!(!view.repair_agent_groups().is_empty());
            assert_eq!(
                view.bot_group("hide").map(|g| g.id.as_str()),
                Some(old.as_str())
            );
            assert_eq!(view.agent_groups.items.len(), 1);
        }
    }

    #[test]
    fn a_second_saved_group_of_one_bot_becomes_the_operator_s_own() {
        let mut view = WorkspaceView::new("local", "/bot-checkout");
        let bot = view.ensure_bot_group("b1", "리뷰 봇").unwrap();
        let other = view.create_agent_group("내 리뷰").unwrap();
        let mut saved = serde_json::to_value(&view.agent_groups).unwrap();
        saved["items"][1]["role"] = serde_json::json!("desk");
        saved["items"][1]["bot"] = serde_json::json!("b1");
        view.agent_groups = serde_json::from_value(saved).unwrap();
        assert_eq!(
            view.repair_agent_groups(),
            ["a second reserved Agent group became an ordinary one"]
        );
        assert_eq!(
            view.bot_group("b1").map(|g| g.id.as_str()),
            Some(bot.as_str())
        );
        let second = view
            .agent_groups
            .items
            .iter()
            .find(|g| g.id == other)
            .unwrap();
        assert_eq!((second.role, second.bot.as_deref()), (None, None));
    }

    /// A thread's tab is remembered while it stays in its bot's group; once
    /// it closed, the thread has none, so its next session makes one.
    #[test]
    fn a_thread_tab_is_forgotten_once_its_tab_leaves_the_bot_group() {
        let mut view = WorkspaceView::new("local", "/bot-checkout");
        reconcile(&mut view, &[("t1".into(), false), ("t2".into(), false)]);
        let group = view.ensure_bot_group("b1", "리뷰 봇").unwrap();
        view.move_agent_to_group("t2", Some(&group), 1).unwrap();
        assert_eq!(
            view.set_thread_tab("b1", 12, "t1"),
            Err(GroupError::MissingTab)
        );
        view.set_thread_tab("b1", 12, "t2").unwrap();
        // Saved and read back, as a restart does.
        view.agent_groups =
            serde_json::from_value(serde_json::to_value(&view.agent_groups).unwrap()).unwrap();
        assert!(view.repair_agent_groups().is_empty());
        assert_eq!(view.thread_tab("b1", 12), Some("t2"));
        reconcile(&mut view, &[("t1".into(), false)]);
        assert_eq!(view.thread_tab("b1", 12), None);
    }

    /// A bot's group follows its bot: its rename, and its delete, after
    /// which its tabs stay open among the operator's own (PRD Hide Bot 2
    /// D-16) with nothing to undo.
    #[test]
    fn a_bot_group_follows_its_bot_s_name_and_delete() {
        let mut view = WorkspaceView::new("local", "/bot-checkout");
        reconcile(&mut view, &[("t1".into(), false), ("t2".into(), false)]);
        let group = view.ensure_bot_group("b1", "리뷰 봇").unwrap();
        view.move_agent_to_group("t1", Some(&group), 1).unwrap();
        view.move_agent_to_group("t2", Some(&group), 2).unwrap();
        view.set_thread_tab("b1", 12, "t1").unwrap();
        let named = |bot: &str| (bot == "b1").then(|| "코드 리뷰".to_owned());
        assert!(view.follow_bots(named));
        assert_eq!(groups(&view), [(Some("b1"), "코드 리뷰")]);
        assert_eq!(view.thread_tab("b1", 12), Some("t1"));
        assert!(!view.follow_bots(named));

        assert!(view.follow_bots(|_| None));
        assert!(view.agent_groups.items.is_empty());
        let open: Vec<_> = view
            .agent_layout
            .tree
            .displays()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(open, ["t1", "t2"]);
        assert!(!view.can_undo_agent_group());
    }

    #[test]
    fn delegated_arrivals_leave_selected_empty_groups_and_drafts_alone() {
        for draft in [false, true] {
            let mut view = WorkspaceView::new("local", "/empty-checkout");
            let group = view.create_agent_group("Work").unwrap();
            let tab = draft.then(|| view.create_agent_draft("a1", 1).unwrap());
            reconcile(&mut view, &[("child-tab".into(), true)]);
            assert_eq!(view.agent_groups.selected, Some(group));
            assert_eq!(view.selected_agent_layout().active(), tab.as_deref());
            assert!(view.agent_layout.canvases.is_empty());
        }
    }

    /// A tab nobody asked to see joins a group behind what it shows: the
    /// group in front, a delegated child's canvas, what comes forward when
    /// the tab in front closes and an ungrouping still to undo all stay.
    #[test]
    fn a_filed_tab_joins_its_group_behind_everything_on_screen() {
        let mut view = WorkspaceView::new("local", "/checkout");
        let tabs = ["t1", "t2", "t3", "t4"].map(|tab| (tab.to_owned(), false));
        let mut topology = tabs.to_vec();
        topology.push(("child".into(), true));
        reconcile(&mut view, &topology);
        let undone = view.create_agent_group("Old").unwrap();
        let group = view.create_agent_group("commander").unwrap();
        view.move_agent_to_group("t1", Some(&group), 1).unwrap();
        view.move_agent_to_group("t2", Some(&group), 2).unwrap();
        view.selected_agent_layout_mut()
            .select("child", true, 3)
            .unwrap();
        view.dissolve_agent_group(&undone).unwrap();

        view.file_ungrouped_tab("t3", &group).unwrap();
        assert_eq!(view.agent_tab_group("t3"), Some(Some(group.as_str())));
        assert_eq!(view.agent_groups.selected.as_deref(), Some(group.as_str()));
        assert_eq!(view.selected_agent_layout().active(), Some("child"));
        let layout = view.selected_agent_layout_mut();
        layout.select("t2", false, 4).unwrap();
        layout.tree.remove("t2");
        assert_eq!(layout.active(), Some("t1"), "t3 was never looked at");
        assert!(view.can_undo_agent_group());

        assert_eq!(
            view.file_ungrouped_tab("t3", &group),
            Err(GroupError::MissingTab),
            "it is no longer ungrouped"
        );
        assert_eq!(
            view.file_ungrouped_tab("t4", "gone"),
            Err(GroupError::MissingGroup)
        );
        assert_eq!(view.agent_tab_group("t4"), Some(None));
    }
}
