//! Desk's own desks (PRD desk-own-desk D-01-D-04, D-10-D-13): the View
//! areas Desk opens files, pages and cards in, the same tree a Workspace's
//! Agent tab keeps and the same operations on it, but no checkout's. Each
//! Hide Bot thread has its own, for what its bot, its sessions and the
//! operator opened in it (operator decision 2026-12-04), and so has each
//! bot's lasting conversation, even before its first message.
//!
//! The trees are kept in Desk's store (`Stored::thread_views`) and
//! reached by the runtime's View code each under its own key,
//! [`Runtime::desk_key`] of its [`DeskSlot`], whose place is always
//! [`Place::Desk`]: a `view_layout`, `browser_open` or `browser_state` that
//! names a desk's key acts on that desk. A file on one names its checkout
//! (`Display::origin`) and is that checkout's own document, read, edited and
//! saved as the Workspace's file view does; the core holds the document
//! while a View of a desk shows it, and no Workspace takes it in for that
//! (`reconcile_view_displays`). A page is the operator's and no agent drives
//! it; a card reads its data while it is in front.
//!
//! One desk is in front, as one Workspace is (`desk_front`): the window
//! names the room it shows, whose thread's or conversation's desk that is,
//! and an open names the one it was made in. Only the desk in front is in the snapshot's `desk_view`, has its
//! documents and its card read, and has its tab in front seen; every desk
//! holds its documents and loads its pages. Whether the desk is drawn is the
//! window's: the core keeps the tabs, the areas and each area's tab in
//! front. Desk switched off lets every document go and keeps the trees, and
//! switched on reads back the front desk's.

use std::collections::HashSet;

use serde::Deserialize;

use crate::desk::{DeskSlot, MAX_THREAD_DESKS, ThreadDesk};
use crate::model::{BrowserViewInventoryRow, DeskViewSnapshot, DetailItem};
use crate::runtime::Runtime;
use crate::runtime::documents::OpenRequestFields;
use crate::runtime::mission_views::KeptOpenRefusal;
use crate::runtime::view_areas::LayoutRefusal;
use crate::runtime::workspace_view::WorkspaceKey;
use crate::view_layout::{
    DisplayKind, ExternalFile, ExternalKind, Layout, LayoutError, MAX_VIEW_DISPLAYS, ViewOrigin,
};
use crate::workspace_views::Place;

/// `desk_view_open`: what a press in Desk's room opens, and the thread it
/// was pressed in, whose desk it opens on and brings in front (none: the
/// room's own).
#[derive(Debug)]
pub(in crate::runtime) struct ViewOpen {
    thread: Option<u64>,
    open: OpenPayload,
}

impl<'de> Deserialize<'de> for ViewOpen {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(deserializer)?;
        let fields = value
            .as_object_mut()
            .ok_or_else(|| D::Error::custom("desk_view_open is an object"))?;
        let thread = match fields.remove("thread") {
            None | Some(serde_json::Value::Null) => None,
            Some(thread) => Some(
                thread
                    .as_u64()
                    .filter(|thread| *thread > 0)
                    .ok_or_else(|| D::Error::custom("desk_view_open.thread is a thread number"))?,
            ),
        };
        let open = OpenPayload::deserialize(value).map_err(D::Error::custom)?;
        Ok(Self { thread, open })
    }
}

/// `desk_front`: what the window's room shows now (operator decisions
/// 2026-12-04): `bot`'s room with `thread` at the right (its replies, or the
/// tab of `session`), a session beside the room (`session`, with `from`, a
/// quick view out of that thread), or with neither, 개요. The desk of the
/// thread it shows comes in front, and the side is kept for its bot.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct FrontPayload {
    pub(in crate::runtime) bot: String,
    /// Absent from a window that still names an empty room with a null thread.
    desk: Option<u64>,
    pub(in crate::runtime) thread: Option<u64>,
    pub(in crate::runtime) session: Option<String>,
    pub(in crate::runtime) from: Option<u64>,
    /// The panel's tab, absent where the side says it: 개요, or 스레드 with
    /// its thread (mission-168).
    pub(in crate::runtime) tab: Option<crate::model::PanelTab>,
}

/// `desk_view_open`: what a press in Desk's room opens on Desk's desk, in
/// front (PRD desk-own-desk B10, B11, B14, B37-B39).
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::runtime) enum OpenPayload {
    /// A file of a registered checkout: `preview` takes the area's italic
    /// tab, `beside` opens it in the area to the right (⌘↵). An HTML file
    /// opens as its page, as a terminal's click on it does, unless `source`
    /// asks for its text (`view_layout::page_of_file`): a page of Desk's at
    /// the file's `file:` address, loading from that checkout on its
    /// machine. `device_id` routes it in hided, which checks the path against
    /// the checkout when it names this machine and hands a device's on, so
    /// the core refuses a page whose `device_id` is not the checkout's
    /// machine.
    File {
        workspace_id: String,
        checkout_id: String,
        path: String,
        #[serde(default)]
        device_id: Option<String>,
        #[serde(default)]
        preview: bool,
        #[serde(default)]
        beside: bool,
        #[serde(default)]
        source: bool,
    },
    /// One of Hide's cards: a mission's map, a pull request.
    Card { card: DetailItem },
    /// A View a session opened (D-12): the same file or address opens as a
    /// tab of Desk's own, and the session's View is seen where it is.
    /// `request_id` names the open: its receipt (`status.browser_opens`)
    /// carries the display it placed, which the keyboard follows.
    Output {
        device_id: String,
        checkout: String,
        id: String,
        #[serde(default)]
        request_id: Option<String>,
    },
    /// A file outside every project, pressed in the room, as the desktop
    /// window on the core's machine granted it: the grant, the file's name
    /// and its viewer (`external_open`'s `kind`), never its path.
    /// `request_id` names the open, as an output's does.
    Outside {
        grant: String,
        name: String,
        file_kind: ExternalKind,
        #[serde(default)]
        request_id: Option<String>,
    },
}

/// Why Desk's desk took no page: `reason` is what its receipt and Desk's
/// agent's answer say, `shown` the error an operator's press shows for it.
pub(in crate::runtime) struct PageRefused {
    pub(in crate::runtime) reason: &'static str,
    shown: LayoutRefusal,
}

impl Runtime {
    /// The key the runtime's View code reaches the desk `slot` under: the
    /// core's own node, where Desk runs, and the desk's own folder (a page a
    /// session opened loads on that session's machine, `Display::origin`).
    pub(in crate::runtime) fn desk_key(&self, slot: DeskSlot) -> WorkspaceKey {
        (self.node.as_str().to_owned(), slot.path())
    }

    /// The desk `key` is, if it is one of Desk's: a desk's folder on the
    /// core's own node, the one answer every place that asks reads.
    pub(in crate::runtime) fn desk_slot_of(&self, key: &WorkspaceKey) -> Option<DeskSlot> {
        (key.0 == self.node.as_str())
            .then(|| DeskSlot::of_path(&key.1))
            .flatten()
    }

    /// Whether `key` is one of Desk's desks.
    pub(in crate::runtime) fn is_desk_key(&self, key: &WorkspaceKey) -> bool {
        self.desk_slot_of(key).is_some()
    }

    /// The key of the desk in front.
    pub(in crate::runtime) fn front_desk_key(&self) -> WorkspaceKey {
        self.desk_key(self.desk.front)
    }

    /// Whether Desk's desks are in use: Desk installed and on, in a shell
    /// that draws View areas.
    pub(in crate::runtime) fn desk_views_on(&self) -> bool {
        self.desk.worker.is_some()
            && self.desk.stored.settings.enabled
            && self.separate_view_areas()
    }

    /// The old room path is only a wire alias. Like a numbered open it
    /// reads and writes one conversation in the thread desk store.
    fn desk_number(&self, slot: DeskSlot) -> u64 {
        slot.thread()
            .or(self.desk.legacy_room)
            .unwrap_or(hide_kit::layout::DESK_CONVERSATION_BASE)
    }

    fn desk_exists(&self, number: u64) -> bool {
        if number < hide_kit::layout::DESK_CONVERSATION_BASE {
            return self.desk.threads.line(number).is_some();
        }
        self.desk
            .bots
            .list
            .live()
            .any(|bot| super::conversation::number(Some(&bot.id)) == Ok(number))
    }

    fn desk_layout(&self, slot: DeskSlot) -> Option<&Layout> {
        let number = self.desk_number(slot);
        self.desk
            .stored
            .thread_views
            .iter()
            .find(|desk| desk.thread == number)
            .map(|desk| &desk.views)
    }

    /// The desk `key` while Desk's desks are in use.
    pub(in crate::runtime) fn desk_views_at(&self, key: &WorkspaceKey) -> Option<&Layout> {
        let slot = self.desk_slot_of(key)?;
        self.desk_views_on()
            .then(|| self.desk_layout(slot))
            .flatten()
    }

    /// The desk in front while Desk's desks are in use; none for a thread
    /// whose desk holds no tab yet.
    pub(in crate::runtime) fn desk_views(&self) -> Option<&Layout> {
        self.desk_views_on()
            .then(|| self.desk_layout(self.desk.front))
            .flatten()
    }

    /// Every desk in use, including the one an older window calls the room.
    pub(in crate::runtime) fn every_desk(&self) -> impl Iterator<Item = (WorkspaceKey, &Layout)> {
        let on = self.desk_views_on();
        let front = self.desk_number(self.desk.front);
        self.desk
            .stored
            .thread_views
            .iter()
            .filter(move |_| on)
            .map(move |desk| {
                let slot = if desk.thread == front {
                    self.desk.front
                } else {
                    DeskSlot::Thread(desk.thread)
                };
                (self.desk_key(slot), &desk.views)
            })
    }

    /// Raised on every change of a desk, and of which one is in front, so
    /// the reconcile and the browser inventory see it as they see the
    /// Workspaces' generation.
    pub(in crate::runtime) fn desk_views_generation(&self) -> u64 {
        self.desk.views_generation
    }

    /// A desk changed: counted, and saved when the change is one the store
    /// keeps (a binding to a document is not).
    pub(in crate::runtime) fn desk_views_changed(&mut self, stored: bool) {
        self.desk.views_generation += 1;
        if stored {
            self.save_desk();
        }
    }

    /// `change_view_layout` on the desk `key`: one change applied whole, or
    /// the tree as it was and why not. A thread's desk is made by its first
    /// tab and goes with its last; one made past [`MAX_THREAD_DESKS`] takes
    /// the place of the thread desk changed longest ago.
    pub(in crate::runtime) fn change_desk_views<T>(
        &mut self,
        key: &WorkspaceKey,
        change: impl FnOnce(&mut Layout, u64) -> Result<(T, bool), LayoutError>,
    ) -> Result<T, LayoutError> {
        let now = crate::runtime::unix_milliseconds();
        let (Some(slot), true) = (self.desk_slot_of(key), self.desk_views_on()) else {
            return Err(LayoutError::UnknownArea(key.1.clone()));
        };
        let thread = self.desk_number(slot);
        if !self.desk_exists(thread) {
            return Err(LayoutError::UnknownArea(key.1.clone()));
        }
        let desks = &mut self.desk.stored.thread_views;
        let at = desks.iter().position(|desk| desk.thread == thread);
        let made = at.is_none();
        let at = at.unwrap_or_else(|| {
            desks.push(ThreadDesk {
                thread,
                used_ms: now,
                views: Layout::default(),
            });
            desks.len() - 1
        });
        let layout = &mut desks[at].views;
        let before = layout.clone();
        let stamp = layout.next_stamp(now);
        let outcome = match change(layout, stamp) {
            Ok((value, true)) => Ok(value),
            Ok((value, false)) => {
                *layout = before;
                self.drop_empty_thread_desk(thread, made);
                return Ok(value);
            }
            Err(error) => {
                *layout = before;
                self.drop_empty_thread_desk(thread, made);
                return Err(error);
            }
        };
        let closed = layout.display_count() < before.display_count();
        // Keep the most recently changed desk last.
        let mut desk = desks.remove(at);
        desk.used_ms = now;
        desks.push(desk);
        if !self.drop_empty_thread_desk(thread, false) && made {
            self.hold_thread_desks(thread);
        }
        if closed && self.desk.stored.views_owner == Some(thread) && self.take_shared_tabs(thread) {
            self.restore_desk_views();
        }
        self.desk_views_changed(true);
        outcome
    }

    /// A thread's desk left with no tab goes: only a desk holding a tab is
    /// kept. `quiet` for one this change made, which was never a desk.
    /// Whether it went.
    fn drop_empty_thread_desk(&mut self, thread: u64, quiet: bool) -> bool {
        let desks = &mut self.desk.stored.thread_views;
        let before = desks.len();
        desks.retain(|desk| desk.thread != thread || desk.views.display_count() > 0);
        let gone = desks.len() < before;
        if gone {
            self.desk.opened_on.remove(&DeskSlot::Thread(thread));
            if !quiet {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk_views.thread_desk_emptied",
                    "thread": thread,
                }));
            }
        }
        gone
    }

    /// Past [`MAX_THREAD_DESKS`], the thread desks changed longest ago go,
    /// the first of the list, never `keep`'s, which just took its first tab,
    /// nor the one in front: their documents are let go as Desk switched off
    /// lets them go and their pages close (engineering principle 15).
    fn hold_thread_desks(&mut self, keep: u64) {
        while self.desk.stored.thread_views.len() > MAX_THREAD_DESKS {
            let front = self.desk_number(self.desk.front);
            let Some(oldest) = self
                .desk
                .stored
                .thread_views
                .iter()
                .find(|desk| desk.thread != keep && desk.thread != front)
                .map(|desk| desk.thread)
            else {
                return;
            };
            self.remove_thread_desk(oldest, "desk_views.thread_desk_dropped");
        }
    }

    /// The desks of threads that left (deleted, their bot deleted, swept
    /// past the cap of threads) go with them, and the room's desk is in
    /// front where one of them was. With a thread index this build could
    /// not read, no thread is known to have left. Whether one went.
    pub(in crate::runtime) fn drop_left_thread_desks(&mut self) -> bool {
        if self.desk.threads.unreadable() || self.desk.bots.unreadable.is_some() {
            return false;
        }
        self.desk_sides_drop_gone_threads();
        let left: Vec<u64> = self
            .desk
            .stored
            .thread_views
            .iter()
            .map(|desk| desk.thread)
            .filter(|thread| !self.desk_exists(*thread))
            .collect();
        if !self.desk_exists(self.desk_number(self.desk.front)) {
            self.desk.legacy_room = None;
            self.desk.front = DeskSlot::Room;
            self.desk.views_generation += 1;
        }
        for thread in &left {
            self.remove_thread_desk(*thread, "desk_views.thread_desk_left");
        }
        let overflow_left = self
            .desk
            .stored
            .views_owner
            .is_some_and(|owner| !self.desk_exists(owner));
        if overflow_left {
            self.desk.stored.views = Layout::default();
            self.desk.stored.views_owner = None;
        }
        let changed = !left.is_empty() || overflow_left;
        if changed {
            self.desk_views_changed(true);
        }
        changed
    }

    /// Thread `thread`'s desk goes: its tabs close, a document no other View
    /// shows and that holds no unsaved work is let go, and the desktop host
    /// closes its pages once the inventory no longer lists them.
    fn remove_thread_desk(&mut self, thread: u64, kind: &'static str) {
        let desks = &mut self.desk.stored.thread_views;
        let Some(at) = desks.iter().position(|desk| desk.thread == thread) else {
            return;
        };
        let mut desk = desks.remove(at);
        self.desk.opened_on.remove(&DeskSlot::Thread(thread));
        let tabs: Vec<String> = desk
            .views
            .displays_mut()
            .into_iter()
            .filter_map(|display| display.tab_id.take())
            .collect();
        let tab_count = desk.views.display_count();
        let released = self.release_desk_documents(tabs);
        self.desk.views_generation += 1;
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": kind,
            "thread": thread,
            "tabs": tab_count,
            "documents": released,
        }));
    }

    /// Lets go of the documents of `tabs`, which a desk no longer shows,
    /// unless another View shows one or it holds unsaved work, which its
    /// checkout then takes in as any document no View shows. How many went.
    fn release_desk_documents(&mut self, tabs: Vec<String>) -> usize {
        let mut released = 0;
        for tab_id in tabs {
            let shown = self
                .every_view()
                .any(|(_, display)| display.tab_id.as_deref() == Some(tab_id.as_str()));
            if shown || self.document_kept(&tab_id) {
                continue;
            }
            if self.close_file_tab_now(&tab_id) {
                released += 1;
            }
        }
        released
    }

    /// Applies `change` to every desk in use, as the View reconcile does to
    /// every Workspace's (`changed`, `stored`); a thread's desk it leaves
    /// with no tab goes.
    pub(in crate::runtime) fn change_every_desk(
        &mut self,
        mut change: impl FnMut(&mut Layout) -> (bool, bool),
    ) {
        if !self.desk_views_on() {
            return;
        }
        let (mut changed, mut stored) = (false, false);
        let mut emptied = Vec::new();
        for desk in &mut self.desk.stored.thread_views {
            let (moved, keeps) = change(&mut desk.views);
            changed |= moved;
            stored |= keeps;
            if desk.views.display_count() == 0 {
                emptied.push(desk.thread);
            }
        }
        for slot in emptied {
            self.drop_empty_thread_desk(slot, false);
        }
        if changed {
            self.desk_views_changed(stored);
        }
    }

    /// A side names its real thread. With no side the bot owns the desk
    /// from the start, independently of whether it has a conversation row.
    pub(in crate::runtime) fn desk_front(&mut self, payload: FrontPayload) -> bool {
        if payload
            .session
            .as_ref()
            .is_some_and(|pane| pane.is_empty() || pane.len() > crate::model::DESK_SIDE_PANE_BYTES)
        {
            return super::refused("desk_front_pane_invalid");
        }
        if payload
            .thread
            .into_iter()
            .chain(payload.from)
            .any(|thread| self.desk.threads.line(thread).is_none())
        {
            return super::refused("desk_front_thread_unknown");
        }
        let side = payload.thread.or(payload.from);
        let owner = side
            .and_then(|n| self.desk.threads.line(n))
            .map_or(payload.bot.as_str(), |line| {
                self.desk.bots.owner(line.bot.as_deref())
            });
        if !self.desk_bot_live(owner) {
            return super::refused("desk_bot_unknown");
        }
        let room = super::conversation::number(Some(owner)).expect("live bot id");
        let shown = side.unwrap_or(room);
        if payload.desk.is_some_and(|desk| desk != shown) {
            return super::refused("desk_front_thread_unknown");
        }
        // A pre-upgrade window matches only a null thread before the first
        // message. Keep its path as an alias, never a separate layout.
        let old =
            payload.desk.is_none() && side.is_none() && self.desk.threads.line(room).is_none();
        let slot = if old {
            DeskSlot::Room
        } else {
            DeskSlot::Thread(shown)
        };
        let renamed = self.desk.front == DeskSlot::Room && old && self.desk_number(slot) != room;
        // A numberless open follows the last room named by either window.
        self.desk.legacy_room = Some(room);
        let moved = self.set_front_desk(slot);
        // Older windows also report the hidden default room at startup.
        // Only a numbered report tells us the room was actually shown.
        let migrated = payload.desk.is_some() && self.take_shared_tabs(room);
        if migrated || renamed {
            self.desk_views_changed(migrated);
            if shown == room {
                self.restore_desk_views();
            }
        }
        self.desk_bot_side_keep(payload) || moved || migrated || renamed
    }

    /// Transfer display objects, including unsaved editor bindings. Only
    /// display ids are local to a layout. Reserve any overflow for this same
    /// room across switches and restarts until a tab closes.
    fn take_shared_tabs(&mut self, room: u64) -> bool {
        let stored = &mut self.desk.stored;
        if stored.views.display_count() == 0
            || stored.views_owner.is_some_and(|owner| owner != room)
        {
            return false;
        }
        let desks = &mut stored.thread_views;
        let views = if let Some(at) = desks.iter().position(|desk| desk.thread == room) {
            let free = MAX_VIEW_DISPLAYS.saturating_sub(desks[at].views.display_count());
            if free == 0 {
                return stored.views_owner.replace(room).is_none();
            }
            let mut views = desks.remove(at).views;
            let area = views.active_area().id.clone();
            let ids: Vec<_> = stored
                .views
                .displays()
                .take(free)
                .map(|tab| tab.id.clone())
                .collect();
            for id in ids {
                let mut tab = stored.views.remove(&id).expect("listed shared tab");
                tab.id = views.mint('d');
                views.append(&area, tab).expect("space in the active area");
            }
            views
        } else {
            std::mem::take(&mut stored.views)
        };
        stored.views_owner = (stored.views.display_count() > 0).then_some(room);
        desks.push(ThreadDesk {
            thread: room,
            used_ms: crate::runtime::unix_milliseconds(),
            views,
        });
        self.hold_thread_desks(room);
        true
    }

    /// Brings the desk `slot` in front, a thread that has left refused, and
    /// reads back the files on it; the opens after this one are the ones a
    /// window that just came to it shows (`front_since`), also when it was
    /// already in front. Whether the snapshot changed.
    fn set_front_desk(&mut self, slot: DeskSlot) -> bool {
        if !self.desk_exists(self.desk_number(slot)) {
            return super::refused("desk_front_thread_unknown");
        }
        let since = self.desk.views_opened;
        if self.desk.front == slot {
            let moved = self.desk.front_since != since;
            self.desk.front_since = since;
            return moved;
        }
        self.desk.front = slot;
        self.desk.front_since = since;
        self.desk.views_generation += 1;
        self.restore_desk_views();
        true
    }

    /// Whether a View of one of Desk's desks shows the document of editor
    /// tab `tab_id`: the core holds it for that, and no Workspace takes it
    /// in.
    pub(in crate::runtime) fn desk_holds_tab(&self, tab_id: &str) -> bool {
        self.every_desk().any(|(_, layout)| {
            layout
                .displays()
                .any(|display| display.tab_id.as_deref() == Some(tab_id))
        })
    }

    /// The checkout a document opened at `key` is of, when `key` is one of
    /// Desk's desks: a View there names it.
    pub(in crate::runtime) fn desk_origin(
        &self,
        key: &WorkspaceKey,
        workspace_id: &str,
        checkout_id: &str,
    ) -> Option<ViewOrigin> {
        if !self.is_desk_key(key) {
            return None;
        }
        self.workspace_key(workspace_id, checkout_id)
            .map(|(device_id, path)| ViewOrigin { device_id, path })
    }

    /// The checkout of editor tab `tab_id`, as a View of Desk's desk names it.
    pub(in crate::runtime) fn tab_origin(&self, tab_id: &str) -> Option<ViewOrigin> {
        let tab = self
            .snapshot
            .editor
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)?;
        self.workspace_key(&tab.workspace_id, &tab.checkout_id)
            .map(|(device_id, path)| ViewOrigin { device_id, path })
    }

    /// `desk_view_open`: the desk of the thread it was pressed in comes in
    /// front, and the open lands on it. Returns whether the snapshot changed.
    pub(in crate::runtime) fn desk_view_open(&mut self, payload: ViewOpen) -> bool {
        if !self.separate_view_areas() {
            return super::refused("desk_views_unsupported");
        }
        let slot = DeskSlot::of_thread(payload.thread);
        if self.desk.front != slot && !self.set_front_desk(slot) {
            return false;
        }
        match payload.open {
            OpenPayload::File {
                workspace_id,
                checkout_id,
                path,
                device_id,
                preview,
                beside,
                source,
            } => {
                // A refused open sets the error the window shows, a change too.
                self.desk_open_file_or_page(
                    &workspace_id,
                    &checkout_id,
                    device_id.as_deref(),
                    &path,
                    (source, preview, beside),
                );
                true
            }
            OpenPayload::Card { card } => {
                self.open_card_on(&self.front_desk_key(), &Place::Desk, card)
            }
            OpenPayload::Output {
                device_id,
                checkout,
                id,
                request_id,
            } => self.desk_open_output((device_id, checkout), &id, request_id),
            OpenPayload::Outside {
                grant,
                name,
                file_kind,
                request_id,
            } => {
                let desk = self.front_desk_key();
                let shown = ExternalFile::admitted(&grant, &name, file_kind)
                    .map_err(|message| LayoutRefusal {
                        kind: "view.external_invalid",
                        message: message.to_owned(),
                    })
                    .and_then(|file| self.desk_place_outside(&desk, file));
                let shown = self.show_layout_refused(shown);
                self.desk_open_receipt(request_id, shown);
                // A refusal sets the error the window shows, a change too.
                true
            }
        }
    }

    /// The file `path` of the checkout `workspace_id`/`checkout_id` in front
    /// of the desk in front, for the operator's press: an HTML file as its
    /// page (`desk_open_file_page`, `named` the machine the press named)
    /// unless `source` asks for its text (`view_layout::page_of_file`), any
    /// other in the file view (`desk_open_file`, `preview` and `beside` as
    /// the press asked). A refusal is the error the window shows.
    fn desk_open_file_or_page(
        &mut self,
        workspace_id: &str,
        checkout_id: &str,
        named: Option<&str>,
        path: &str,
        (source, preview, beside): (bool, bool, bool),
    ) {
        if crate::view_layout::page_of_file(path, source).is_some() {
            let _ = self.desk_open_file_page(workspace_id, checkout_id, named, path, None);
        } else {
            self.desk_open_file(workspace_id, checkout_id, path, preview, beside);
        }
    }

    /// A View a mission's question or done node links, pressed in the Hide
    /// Bot thread `thread` (`mission_view_reopen` naming it): it opens on
    /// that thread's desk, brought in front, and the window stays on the
    /// thread (operator decision 2026-12-09). The open View it stands for
    /// (`kept_display`) opens there as a session's View does
    /// (`desk_open_output`); a closed one opens from what its link kept, a
    /// file (a diff's too, since a desk has no diff tab) or a page from its
    /// checkout. A refusal of the desk itself is the error the window shows.
    pub(in crate::runtime) fn desk_open_linked(
        &mut self,
        thread: u64,
        place: &WorkspaceKey,
        display_id: &str,
        kept: Option<&crate::view_layout::KeptView>,
    ) -> Result<(), KeptOpenRefusal> {
        let slot = DeskSlot::Thread(thread);
        if !self.separate_view_areas() || (self.desk.front != slot && !self.set_front_desk(slot)) {
            return Err(KeptOpenRefusal::Refused);
        }
        let (workspace_id, checkout_id) = self
            .agent_workspace_ids(place)
            .ok_or(KeptOpenRefusal::CheckoutGone)?;
        if let Some(id) = self
            .kept_display(place, Some(display_id), kept)
            .map(|display| display.id.clone())
        {
            self.desk_open_output(place.clone(), &id, None);
            return Ok(());
        }
        let kept = kept.ok_or(KeptOpenRefusal::NotKept)?;
        match kept.kind {
            DisplayKind::File | DisplayKind::Diff => self.desk_open_file_or_page(
                &workspace_id,
                &checkout_id,
                Some(&place.0),
                &kept.address,
                (false, false, false),
            ),
            DisplayKind::Browser => {
                let origin = ViewOrigin {
                    device_id: place.0.clone(),
                    path: place.1.clone(),
                };
                let desk = self.front_desk_key();
                let page = self.desk_place_page(desk, &kept.address, Some(origin));
                self.show_page_refused(page)
                    .map_err(KeptOpenRefusal::Page)?;
            }
            DisplayKind::External | DisplayKind::Card => return Err(KeptOpenRefusal::NotKept),
        }
        Ok(())
    }

    /// The outside file `file` in front of the desk `key`, as an operator's
    /// click puts one in front of a Workspace (`place_external`): the tab
    /// that already stands on its grant brought in front and read again, or
    /// a new one, room made first; refused when no tab may leave for it.
    pub(in crate::runtime) fn desk_place_outside(
        &mut self,
        key: &WorkspaceKey,
        file: ExternalFile,
    ) -> Result<String, LayoutRefusal> {
        self.put_external_with_room(key, &Place::Desk, file)
            .map(|(view, _)| view)
            .map_err(|error| {
                let refusal = LayoutRefusal::from(error);
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk_views.outside_refused",
                    "reason": refusal.kind,
                }));
                refusal
            })
    }

    /// The HTML file `path` of the checkout `workspace_id`/`checkout_id` as a
    /// page of the desk in front, for the operator's own press: the page
    /// `desk_place_file_page` places, its refusal shown on the window. Its
    /// receipt names the display, or why the checkout or the page was
    /// refused; so does what it returns.
    pub(in crate::runtime) fn desk_open_file_page(
        &mut self,
        workspace_id: &str,
        checkout_id: &str,
        named: Option<&str>,
        path: &str,
        request_id: Option<String>,
    ) -> Result<String, &'static str> {
        let desk = self.front_desk_key();
        let page = self.desk_place_file_page(desk, workspace_id, checkout_id, named, path, "");
        let page = self.show_page_refused(page);
        self.desk_open_receipt(request_id, page.clone());
        page
    }

    /// The HTML file `path` of the checkout `workspace_id`/`checkout_id` as a
    /// page of the desk `key`, in front: the page at the file's `file:` address
    /// (`hide_platform::path::to_file_url`, the one spelling a terminal's
    /// click on it opens) with `suffix`, the address's query or fragment,
    /// loading from that checkout on its machine. `named` is the machine the
    /// event named, none or empty for this one: hided checked the path only
    /// when it named this machine, so a name that is not the checkout's
    /// machine, or a path that is not absolute, opens nothing. A refusal is
    /// logged and left to its caller: the operator's press shows it, Desk's
    /// agent reads it in its answer.
    pub(in crate::runtime) fn desk_place_file_page(
        &mut self,
        key: WorkspaceKey,
        workspace_id: &str,
        checkout_id: &str,
        named: Option<&str>,
        path: &str,
        suffix: &str,
    ) -> Result<String, PageRefused> {
        let refused = |reason: &'static str, message: &str| {
            crate::diagnostic!(serde_json::json!({
                "component": "desk",
                "kind": "desk_views.page_refused",
                "reason": reason,
                "workspace_id": workspace_id,
                "checkout_id": checkout_id,
            }));
            Err(PageRefused {
                reason,
                shown: LayoutRefusal {
                    kind: "file.invalid_context",
                    message: message.to_owned(),
                },
            })
        };
        let Some((device_id, checkout)) = self.workspace_key(workspace_id, checkout_id) else {
            return refused(
                "desk_page_checkout_gone",
                "The file's project or checkout is no longer available",
            );
        };
        let named = named
            .filter(|device| !device.is_empty())
            .unwrap_or(self.node.as_str());
        if named != device_id || !hide_platform::path::is_wire_absolute(path) {
            return refused(
                "desk_page_outside_checkout",
                "The file is not in that project's checkout",
            );
        }
        self.desk_place_page(
            key,
            &hide_platform::path::to_file_url(path, suffix),
            Some(ViewOrigin {
                device_id,
                path: checkout,
            }),
        )
    }

    /// An operator's press shows why its page was not placed, as the
    /// window's error; Desk's agent's open never does (design principle 13).
    fn show_page_refused(
        &mut self,
        page: Result<String, PageRefused>,
    ) -> Result<String, &'static str> {
        page.map_err(|refused| {
            self.set_error(refused.shown.kind, refused.shown.message, false);
            refused.reason
        })
    }

    /// An operator's press shows why its tab was not placed, as the window's
    /// error, as `show_page_refused` shows a page's.
    fn show_layout_refused(
        &mut self,
        shown: Result<String, LayoutRefusal>,
    ) -> Result<String, &'static str> {
        shown.map_err(|refused| {
            self.set_error(refused.kind, refused.message, false);
            refused.kind
        })
    }

    /// A file of the checkout `workspace_id`/`checkout_id` in front of the
    /// desk in front, as the Workspace's file view opens one (B14, B37, B38). Returns
    /// whether the file was placed or its read began; a refusal (the checkout
    /// gone, no room, an unreadable file) is the error the window shows.
    pub(in crate::runtime) fn desk_open_file(
        &mut self,
        workspace_id: &str,
        checkout_id: &str,
        path: &str,
        preview: bool,
        beside: bool,
    ) -> bool {
        if self.catalog_checkout(workspace_id, checkout_id).is_none() {
            self.set_error(
                "file.invalid_context",
                "The file's project or checkout is no longer available",
                false,
            );
            return false;
        }
        let placed = self.open_file_in_view(
            &self.front_desk_key(),
            workspace_id,
            checkout_id,
            path,
            preview,
            beside,
        );
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk_views.file_open",
            "checkout": checkout_id,
            "preview": preview,
            "beside": beside,
            "placed": placed,
        }));
        placed
    }

    /// Desk's agent's `hide file open`: the file its host already read, put
    /// in front of the desk `key` (its thread's) now through the tab a
    /// pane's open takes (`read_file_tab`), so the View it lands in is known
    /// here and can carry who opened it. The View's id, or `None` when the
    /// open was refused.
    pub(in crate::runtime) fn desk_open_read_file(
        &mut self,
        key: &WorkspaceKey,
        workspace_id: &str,
        checkout_id: &str,
        material: crate::workspace_control::ActionMaterial,
    ) -> Option<String> {
        let path = material.path;
        let key = key.clone();
        let origin = self.desk_origin(&key, workspace_id, checkout_id);
        // Room first, as a pane's open asks it before its tab exists: a
        // refused open leaves no tab behind for a Workspace to take in (B15).
        let placed = self.catalog_checkout(workspace_id, checkout_id).is_some()
            && self.admit_view_open_from(
                &key,
                &Place::Desk,
                origin.as_ref(),
                &path,
                DisplayKind::File,
                None,
                false,
                false,
            )
            && match self.read_file_tab(workspace_id, checkout_id, &path, material.file) {
                Ok(tab_id) => self.show_file_in_view(
                    super::super::editor::PreparedFileTab::Open(tab_id),
                    &key,
                    workspace_id,
                    checkout_id,
                    &path,
                    false,
                    false,
                    None,
                ),
                Err(refusal) => super::refused(refusal.reason),
            };
        let view = placed
            .then(|| {
                self.view_showing(
                    &key,
                    &Place::Desk,
                    origin.as_ref(),
                    &path,
                    DisplayKind::File,
                    None,
                )
            })
            .flatten();
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk_views.agent_file_open",
            "checkout": checkout_id,
            "placed": view.is_some(),
        }));
        view
    }

    /// A View a session opened, as a tab of the desk in front (D-12): a file
    /// of its checkout, a page at its address as a new page of Desk's that
    /// loads on the session's machine, a card as itself; a diff shows its
    /// file, since Desk's desk has no diff tab; an HTML file shows its page.
    /// The session's View stays where it is, and is seen once it opened here
    /// (B25, B34); one that did not open stays to look at. A View of another
    /// of Desk's desks opens as one of a session's does, from the checkout it
    /// names.
    fn desk_open_output(
        &mut self,
        key: WorkspaceKey,
        id: &str,
        request_id: Option<String>,
    ) -> bool {
        let desk = self.front_desk_key();
        let Some(display) = self.view_display(&key, id).cloned() else {
            self.desk_open_receipt(request_id, Err("desk_output_gone"));
            return super::refused("desk_output_gone");
        };
        // An HTML file an agent opened as a file, a session's or Desk's own
        // agent's (which has no other way to open one), opens as its page,
        // as a terminal's click on it does (operator decision 2026-12-02);
        // the View stays where it is. One whose checkout is gone, or whose
        // file its last read could not read, opens as any file's View does,
        // its tab saying why.
        if display.kind == DisplayKind::File
            && hide_platform::path::is_html_file(&display.path)
            && !self.document_unavailable(&display)
            && let Some((workspace_id, checkout_id)) = self.display_source_of(&key, &display)
        {
            // The core names the checkout's own machine: the path is the
            // View's, checked against that checkout when its agent opened it.
            let machine = self
                .workspace_key(&workspace_id, &checkout_id)
                .map(|(device_id, _)| device_id);
            let opened = self
                .desk_open_file_page(
                    &workspace_id,
                    &checkout_id,
                    machine.as_deref(),
                    &display.path,
                    request_id,
                )
                .is_ok();
            if opened {
                self.mark_view_seen(&key, id);
            }
            // A refusal sets the error the window shows, a change either way.
            return true;
        }
        // A View already on the desk in front (one Desk's agent opened,
        // listed in 한눈에) comes in front where it is, and is seen.
        if key == desk {
            let focused =
                self.change_desk_views(&desk, |layout, stamp| Ok(((), layout.focus(id, stamp)?)));
            if let Err(error) = &focused {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk_views.output_focus_failed",
                    "error": error.kind(),
                }));
            }
            let outcome = focused
                .map(|()| id.to_owned())
                .map_err(|error| error.kind());
            self.desk_open_receipt(request_id, outcome);
            self.mark_view_seen(&key, id);
            return true;
        }
        let opened = match display.kind {
            DisplayKind::File | DisplayKind::Diff => {
                match self.display_source_of(&key, &display) {
                    Some((workspace_id, checkout_id)) => {
                        let opened = self.desk_open_file(
                            &workspace_id,
                            &checkout_id,
                            &display.path,
                            false,
                            false,
                        );
                        if opened {
                            // A file still being read is placed when the
                            // read lands, and its receipt is written then.
                            let request_id = request_id.and_then(|request_id| {
                                self.hold_open_receipt(
                                    &desk,
                                    &Place::Desk,
                                    (&workspace_id, &checkout_id, &display.path),
                                    request_id,
                                )
                            });
                            let origin = self.desk_origin(&desk, &workspace_id, &checkout_id);
                            let shown = self.view_showing(
                                &desk,
                                &Place::Desk,
                                origin.as_ref(),
                                &display.path,
                                DisplayKind::File,
                                None,
                            );
                            self.desk_open_receipt(request_id, shown.ok_or("desk_output_unplaced"));
                        } else {
                            self.desk_open_receipt(request_id, Err("desk_output_refused"));
                        }
                        opened
                    }
                    None => {
                        self.desk_open_receipt(request_id, Err("desk_output_gone"));
                        super::refused("desk_output_gone")
                    }
                }
            }
            DisplayKind::Browser => {
                let url = display
                    .url
                    .clone()
                    .unwrap_or_else(|| crate::view_layout::BLANK_PAGE.to_owned());
                // A page of another desk loads from the checkout it names,
                // or from none when Desk opened it itself.
                let origin = if self.is_desk_key(&key) {
                    display.origin.clone()
                } else {
                    Some(ViewOrigin {
                        device_id: key.0.clone(),
                        path: key.1.clone(),
                    })
                };
                let page = self.desk_place_page(desk.clone(), &url, origin);
                let page = self.show_page_refused(page);
                let opened = page.is_ok();
                self.desk_open_receipt(request_id, page);
                opened
            }
            DisplayKind::Card => match display.card.clone() {
                Some(card) => {
                    let opened = self.place_card_on(&desk, &Place::Desk, card.clone());
                    let shown = self
                        .desk_views()
                        .and_then(|layout| {
                            layout
                                .displays()
                                .find(|shown| shown.card.as_ref() == Some(&card))
                        })
                        .map(|shown| shown.id.clone());
                    self.desk_open_receipt(
                        request_id,
                        shown.filter(|_| opened).ok_or("desk_output_refused"),
                    );
                    opened
                }
                None => {
                    self.desk_open_receipt(request_id, Err("desk_output_gone"));
                    super::refused("desk_output_gone")
                }
            },
            // An outside file opens on the desk by the same grant, which then
            // lives while either tab stands on it.
            DisplayKind::External => match display.external.clone() {
                Some(file) => {
                    let shown = self.desk_place_outside(&desk, file);
                    let shown = self.show_layout_refused(shown);
                    let opened = shown.is_ok();
                    self.desk_open_receipt(request_id, shown);
                    opened
                }
                None => {
                    self.desk_open_receipt(request_id, Err("desk_output_gone"));
                    super::refused("desk_output_gone")
                }
            },
        };
        if opened {
            self.mark_view_seen(&key, id);
        }
        // A refusal sets the error the window shows, a change either way.
        true
    }

    /// Whether the file `display` shows is one its last read could not
    /// read, whose tab says why.
    fn document_unavailable(&self, display: &crate::view_layout::Display) -> bool {
        display.tab_id.as_deref().is_some_and(|tab_id| {
            self.snapshot
                .editor
                .tabs
                .iter()
                .any(|tab| tab.id == tab_id && tab.unavailable_reason.is_some())
        })
    }

    /// The receipt of an output open that named itself: the display of the
    /// desk in front it placed, or why not. `None` writes nothing.
    fn desk_open_receipt(
        &mut self,
        request_id: Option<String>,
        outcome: Result<String, &'static str>,
    ) {
        let Some(request_id) = request_id else {
            return;
        };
        let desk = self.front_desk_key();
        let outcome = outcome
            .map(|display_id| (desk, display_id))
            .map_err(|kind| LayoutRefusal {
                kind,
                message: "The view could not be opened on Desk's desk".to_owned(),
            });
        self.record_open_receipt(request_id, outcome);
    }

    /// A new page of Desk's on the desk `key` at `url` from the checkout
    /// `origin`, or from the core's machine with none (one Desk opened
    /// itself), or the page that desk holds at it from there brought in front
    /// and loaded again; an HTML file whose source that desk shows turns that
    /// tab into its page, one tab per file (`html_views.rs`). Its display, or
    /// why it was refused, logged here and
    /// left to its caller as `desk_place_file_page`'s.
    pub(in crate::runtime) fn desk_place_page(
        &mut self,
        key: WorkspaceKey,
        url: &str,
        origin: Option<ViewOrigin>,
    ) -> Result<String, PageRefused> {
        let turned = hide_platform::path::from_file_url(url).and_then(|(path, suffix)| {
            self.turn_source_to_page(&key, origin.as_ref(), &path, suffix)
        });
        turned
            .unwrap_or_else(|| self.open_browser_at(url, key, origin))
            .map_err(|shown| {
                crate::diagnostic!(serde_json::json!({
                    "component": "desk",
                    "kind": "desk_views.page_refused",
                    "reason": shown.kind,
                }));
                PageRefused {
                    reason: shown.kind,
                    shown,
                }
            })
    }

    /// Desk was switched on or off (B33): off lets every document of Desk's
    /// desks go, unless a Workspace's View shows it or it holds unsaved work,
    /// which its checkout then takes in as any document no View shows; the
    /// trees stay. On reads back the front desk's.
    pub(in crate::runtime) fn desk_views_switched(&mut self, on: bool) {
        self.desk.views_read.clear();
        self.desk.views_generation += 1;
        if on {
            self.restore_desk_views();
            return;
        }
        let stored = &mut self.desk.stored;
        let mut outside = 0;
        let mut tabs: Vec<String> = Vec::new();
        for layout in stored.thread_views.iter_mut().map(|desk| &mut desk.views) {
            // An outside file's tab goes too: its grant ends once no tab the
            // window is told of stands on it, which no desk's is while Desk
            // is off.
            outside += layout.remove_external(|_| false);
            tabs.extend(
                layout
                    .displays_mut()
                    .into_iter()
                    .filter_map(|display| display.tab_id.take()),
            );
        }
        let released = self.release_desk_documents(tabs);
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk_views.released",
            "documents": released,
            "outside_files": outside,
        }));
    }

    /// Reads back the documents of the desk in front whose checkout can be
    /// read now, once per file while Desk is on (B8, B41): after a restart,
    /// after Desk is switched on, as each device's checkouts become readable,
    /// and when another desk comes in front.
    /// Nothing takes the screen: each View binds to its document when it
    /// lands. Returns whether a read began.
    pub(in crate::runtime) fn restore_desk_views(&mut self) -> bool {
        let Some(layout) = self.desk_views() else {
            return false;
        };
        let wanted: Vec<(WorkspaceKey, String)> = layout
            .displays()
            .filter(|display| display.kind == DisplayKind::File && display.tab_id.is_none())
            .filter_map(|display| Some((display.origin.as_ref()?.key(), display.path.clone())))
            .collect::<HashSet<_>>()
            .into_iter()
            .filter(|file| !self.desk.views_read.contains(file))
            .collect();
        let mut began = false;
        for (key, path) in wanted {
            if self.view_root_wait(&key).is_some() {
                continue;
            }
            let Some((workspace_id, checkout_id)) = self.checkout_ids(&key.0, &key.1) else {
                continue;
            };
            self.desk.views_read.insert((key, path.clone()));
            let open = self.snapshot.editor.tabs.iter().any(|tab| {
                tab.kind == crate::model::EditorTabKind::File
                    && tab.workspace_id == workspace_id
                    && tab.checkout_id == checkout_id
                    && tab.path == path
            });
            if open || self.document_opens_path(&workspace_id, &checkout_id, &path) {
                continue;
            }
            began = true;
            match self.document_source(&workspace_id, &checkout_id) {
                Ok((root, channel)) => self.start_document_open(
                    root,
                    channel,
                    OpenRequestFields {
                        follow: false,
                        workspace_id,
                        checkout_id,
                        path,
                        preview: false,
                        reload: false,
                        reveal: None,
                        restore: true,
                        placement: None,
                    },
                ),
                Err(message) => {
                    self.insert_unavailable_file_tab(
                        &workspace_id,
                        &checkout_id,
                        &path,
                        false,
                        message,
                    );
                }
            }
        }
        began
    }

    /// The pages of Desk's desks, for the desktop host's inventory: each
    /// held on its own desk, loaded while hidden as any desk's page is, so a
    /// thread's pages are as they were when its desk comes in front again.
    /// An outside HTML file is a page too, with no address, as a Workspace's
    /// is.
    pub(in crate::runtime) fn desk_browser_inventory(&self) -> Vec<BrowserViewInventoryRow> {
        self.every_desk()
            .flat_map(|((device_id, path), layout)| {
                layout
                    .areas()
                    .into_iter()
                    .flat_map(|area| {
                        area.displays
                            .iter()
                            .filter(|display| {
                                display.kind == DisplayKind::Browser
                                    || display.external.as_ref().is_some_and(|file| {
                                        file.kind == crate::view_layout::ExternalKind::Html
                                    })
                            })
                            .map(|display| BrowserViewInventoryRow {
                                device_id: device_id.clone(),
                                path: path.clone(),
                                area_id: area.id.clone(),
                                view_id: display.id.clone(),
                                tray: Some(path.clone()),
                                url: display.url.clone(),
                                load: display.load,
                            })
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The documents in front of the front desk's areas, which the
    /// snapshot's `documents` section carries beside the front Workspace's.
    pub(in crate::runtime) fn desk_front_documents(&self) -> Vec<String> {
        let Some(layout) = self.desk_views() else {
            return Vec::new();
        };
        layout
            .areas()
            .into_iter()
            .filter_map(|area| {
                let active = area.active.as_ref()?;
                let display = area.displays.iter().find(|display| &display.id == active)?;
                (display.kind == DisplayKind::File)
                    .then(|| display.tab_id.clone())
                    .flatten()
            })
            .collect()
    }

    /// The card in front of the front desk's area in use, read while it is
    /// there (B4).
    pub(in crate::runtime) fn desk_front_card(&self) -> Option<&DetailItem> {
        let layout = self.desk_views()?;
        let area = layout.active_area();
        layout.display(area.active.as_ref()?)?.card.as_ref()
    }

    /// The snapshot's `desk_view`, built on every snapshot read as the front
    /// Workspace's is: absent while Desk's desk is not in use.
    pub(in crate::runtime) fn publish_desk_view(&mut self) {
        let published = self.desk_views_on().then(|| {
            let slot = self.desk.front;
            let key = self.desk_key(slot);
            // A thread whose desk holds no tab yet is an empty desk in front.
            let empty = Layout::default();
            let layout = self.desk_layout(slot).unwrap_or(&empty);
            DeskViewSnapshot {
                device_id: key.0.clone(),
                path: key.1.clone(),
                thread: slot.thread(),
                layout: self.view_layout_snapshot(&key, layout),
                opened: self
                    .desk
                    .opened_on
                    .get(&DeskSlot::Thread(self.desk_number(slot)))
                    .copied()
                    .unwrap_or(0),
                in_front_since: self.desk.front_since,
            }
        });
        self.snapshot.desk_view = published;
    }

    /// Desk's agent's `hide file open` or `hide browser open` placed a View
    /// on the desk `slot` (B35): the window that shows that desk shows it, by
    /// its number moving. With no screen attached the number stays, so the
    /// next window finds the desk as it was left, with one more tab on it.
    pub(in crate::runtime) fn note_desk_agent_open(&mut self, slot: DeskSlot) {
        self.desk.views_opened += 1;
        if !self.ui_attached {
            return;
        }
        let number = self.desk_number(slot);
        self.desk
            .opened_on
            .insert(DeskSlot::Thread(number), self.desk.views_opened);
    }

    /// The checkout Desk's Explorer changes: the registered checkout at
    /// `root` on `device`, which Desk's session shows whatever is in front
    /// (PRD desk-2-ui B35). Desk switched off owns no Explorer.
    pub(in crate::runtime) fn desk_explorer_target(
        &self,
        device: &str,
        root: &str,
    ) -> Option<crate::runtime::ExplorerTarget> {
        if self.desk.worker.is_none() || !self.desk.stored.settings.enabled {
            return None;
        }
        self.catalog_workspaces()
            .filter(|workspace| workspace.device_id == device)
            .find_map(|workspace| {
                workspace
                    .checkouts
                    .iter()
                    .find(|checkout| checkout.path == root)
                    .map(|checkout| crate::runtime::ExplorerTarget {
                        workspace_id: workspace.id.clone(),
                        checkout_id: checkout.id.clone(),
                        device_id: workspace.device_id.clone(),
                        root: checkout.path.clone(),
                        desk: true,
                    })
            })
    }

    /// The room's desk to arrange as a stored one would be, for a test.
    #[cfg(test)]
    pub(in crate::runtime) fn room_desk_for_test(&mut self) -> &mut Layout {
        self.desk.stored.thread_views.push(ThreadDesk {
            thread: hide_kit::layout::DESK_CONVERSATION_BASE,
            used_ms: 1,
            views: Layout::default(),
        });
        &mut self.desk.stored.thread_views.last_mut().unwrap().views
    }

    /// Desk's store as it stands, for a test of what is saved.
    #[cfg(test)]
    pub(in crate::runtime) fn desk_stored_for_test(&self) -> &crate::desk::Stored {
        &self.desk.stored
    }

    /// Desk's store as a start reads it from its file, for a test of a
    /// restart.
    #[cfg(test)]
    pub(in crate::runtime) fn read_desk_store_for_test(&mut self, stored: crate::desk::Stored) {
        self.desk.stored = stored;
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::sent;
    use super::super::thread_call::tests::{call, started};
    use crate::desk::DeskSlot;
    use serde_json::json;

    fn front(runtime: &mut crate::runtime::Runtime, payload: serde_json::Value) -> bool {
        runtime.desk_front(serde_json::from_value(payload).unwrap())
    }

    /// The room with no thread at its right shows the bot's lasting
    /// conversation, so its desk is that conversation's, where its bot's
    /// opens in it land, and the tabs of the desk every room once shared
    /// come to it (contract Q-11).
    #[test]
    fn a_room_with_no_thread_brings_its_conversations_desk_in_front() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        let number = hide_kit::layout::DESK_CONVERSATION_BASE;
        // A file with no owner from an older build, before the first message.
        let views = &mut runtime.desk.stored.views;
        let area = views.active_area().id.clone();
        let mut file = views.new_display("/p/a.md", super::DisplayKind::File, None, false);
        file.origin = Some(super::ViewOrigin {
            device_id: "d".into(),
            path: "/p".into(),
        });
        views.append(&area, file).unwrap();
        front(&mut runtime, json!({"bot": "hide", "desk": number}));
        assert_eq!(runtime.desk.front, DeskSlot::Thread(number));
        assert_eq!(
            runtime
                .desk_layout(runtime.desk.front)
                .unwrap()
                .display_count(),
            1
        );

        call(
            &mut runtime,
            json!({"send": {"source": "conversation", "text": "hello"}}),
        )
        .unwrap();
        let room = sent(&received).thread;
        assert_eq!(number, room);
        let thread = call(
            &mut runtime,
            json!({"send": {"text": "apart", "start": "new"}}),
        )
        .unwrap()["thread"]
            .as_u64()
            .unwrap();
        front(&mut runtime, json!({"bot": "hide", "thread": thread}));
        assert_eq!(runtime.desk.front, DeskSlot::Thread(thread));
        front(&mut runtime, json!({"bot": "hide", "thread": null}));
        assert_eq!(runtime.desk.front, DeskSlot::Thread(room));
        let carried = runtime.desk_layout(DeskSlot::Thread(room)).unwrap();
        assert_eq!(carried.display_count(), 1);
        assert_eq!(runtime.desk.stored.views.display_count(), 0);
    }

    /// Both desks can already have a display named d1 before the operator
    /// comes back. The editor document belongs to the tab, not its display.
    #[test]
    fn an_existing_conversation_desk_takes_the_shared_tabs_once() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        with_views(root.path(), &mut runtime);
        call(
            &mut runtime,
            json!({"send": {"source": "conversation", "text": "hello"}}),
        )
        .unwrap();
        let room = sent(&received).thread;
        let slot = DeskSlot::Thread(room);
        let key = runtime.desk_key(slot);
        let shared = &mut runtime.desk.stored.views;
        let area = shared.active_area().id.clone();
        let mut tab = shared.new_display("/p/edit.md", super::DisplayKind::File, None, false);
        tab.tab_id = Some("draft".into());
        tab.origin = Some(super::ViewOrigin {
            device_id: "other".into(),
            path: "/p".into(),
        });
        let before = tab.clone();
        shared.append(&area, tab).unwrap();
        runtime
            .snapshot
            .editor
            .tabs
            .push(crate::model::EditorTabSnapshot {
                id: "draft".into(),
                device_id: Default::default(),
                workspace_id: "project".into(),
                checkout_id: "checkout".into(),
                path: before.path.clone(),
                label: "edit.md".into(),
                kind: crate::model::EditorTabKind::File,
                diff_committed: None,
                markdown_live: false,
                wrap: false,
                dirty: true,
                preview: false,
                unavailable_reason: None,
            });
        runtime
            .change_desk_views(&key, |views, _| {
                let area = views.active_area().id.clone();
                let tab = views.new_display("/p/own.md", super::DisplayKind::File, None, false);
                assert_eq!(tab.id, before.id);
                views.append(&area, tab)?;
                Ok(((), true))
            })
            .unwrap();
        for _ in 0..2 {
            front(&mut runtime, json!({"bot": "hide", "desk": room}));
        }
        let joined = runtime.desk_layout(slot).unwrap();
        assert_eq!(joined.display_count(), 2);
        assert_eq!(joined.active_area().active.as_ref(), Some(&before.id));
        let moved = joined.displays().nth(1).unwrap();
        assert_ne!(moved.id, before.id);
        assert_eq!(moved.tab_id, before.tab_id);
        assert_eq!(moved.origin, before.origin);
        assert!(runtime.desk_holds_tab("draft"));
        assert!(
            runtime
                .snapshot
                .editor
                .tabs
                .iter()
                .any(|tab| tab.id == "draft" && tab.dirty)
        );
        assert_eq!(runtime.desk.stored.views.display_count(), 0);
    }

    fn with_views(root: &std::path::Path, runtime: &mut crate::runtime::Runtime) {
        runtime.workspace_views = Some(
            crate::runtime::WorkspaceViewStore::open(root.join("views.json"), Default::default()).0,
        );
    }

    #[test]
    fn two_unspoken_rooms_keep_their_own_files_through_restart_first_message_and_delete() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        with_views(root.path(), &mut runtime);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Other", "agent": "claude"}}),
        )
        .unwrap();
        let first = hide_kit::layout::DESK_CONVERSATION_BASE;
        let other = first + 1;
        let bots = &runtime.snapshot.desk_threads.as_deref().unwrap().bots;
        assert_eq!(
            bots.iter().map(|bot| bot.desk).collect::<Vec<_>>(),
            [first, other]
        );
        assert!(bots.iter().all(|bot| bot.conversation.is_none()));
        for (bot, desk, path) in [("hide", first, "/p/first.md"), ("b1", other, "/p/other.md")] {
            front(&mut runtime, json!({"bot": bot, "desk": desk}));
            runtime.publish_desk_view();
            let view = runtime.snapshot.desk_view.as_ref().unwrap();
            assert_eq!(view.thread, Some(desk));
            assert_eq!(view.path, format!("hide:desk/thread/{desk}"));
            let key = runtime.front_desk_key();
            runtime
                .change_desk_views(&key, |views, _| {
                    assert_eq!(views.display_count(), 0);
                    let area = views.active_area().id.clone();
                    let mut file = views.new_display(path, super::DisplayKind::File, None, false);
                    file.origin = Some(super::ViewOrigin {
                        device_id: "d".into(),
                        path: "/p".into(),
                    });
                    views.append(&area, file)?;
                    Ok(((), true))
                })
                .unwrap();
        }
        runtime
            .save_desk_written()
            .unwrap()
            .wait(std::time::Duration::from_secs(30))
            .unwrap();
        drop(runtime);
        let (mut runtime, _received) = started(root.path());
        with_views(root.path(), &mut runtime);
        for (bot, desk, path) in [("b1", other, "/p/other.md"), ("hide", first, "/p/first.md")] {
            front(&mut runtime, json!({"bot": bot, "desk": desk}));
            let views = runtime.desk_views().unwrap();
            assert_eq!(views.display_count(), 1);
            assert_eq!(views.displays().next().unwrap().path, path);
        }
        let before = runtime.desk_views().unwrap().clone();
        let made = call(
            &mut runtime,
            json!({"send": {"source": "conversation", "text": "hello"}}),
        )
        .unwrap();
        assert_eq!(made["thread"], first);
        assert_eq!(runtime.desk_views(), Some(&before));
        call(&mut runtime, json!({"bot_delete": {"id": "b1"}})).unwrap();
        let _ = runtime.desk_bot_drop_threads("b1");
        assert_eq!(runtime.desk_views(), Some(&before));
        assert!(runtime.desk_layout(DeskSlot::Thread(other)).is_none());
        assert!(!front(&mut runtime, json!({"bot": "b1", "desk": other})));
        assert!(!front(&mut runtime, json!({"bot": "hide", "desk": other})));
        assert_eq!(runtime.desk.front, DeskSlot::Thread(first));
    }

    #[test]
    fn only_the_first_visible_numbered_room_gets_legacy_tabs() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        with_views(root.path(), &mut runtime);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Other", "agent": "claude"}}),
        )
        .unwrap();
        let shared = &mut runtime.desk.stored.views;
        let area = shared.active_area().id.clone();
        let file = shared.new_display("/p/other.md", super::DisplayKind::File, None, false);
        shared.append(&area, file).unwrap();

        // The old window's automatic report while still in a workspace
        // must not preempt the first room a new window actually displays.
        front(&mut runtime, json!({"bot": "hide", "thread": null}));
        assert_eq!(runtime.desk.stored.views.display_count(), 1);
        assert!(runtime.desk_views().is_none());
        let other = hide_kit::layout::DESK_CONVERSATION_BASE + 1;
        front(&mut runtime, json!({"bot": "b1", "desk": other}));
        front(&mut runtime, json!({"bot": "b1", "thread": null}));
        runtime.publish_desk_view();
        let view = runtime.snapshot.desk_view.as_ref().unwrap();
        assert_eq!(view.thread, None);
        assert_eq!(view.path, "hide:desk");
        assert_eq!(runtime.desk_views().unwrap().display_count(), 1);
        assert_eq!(runtime.desk.stored.views.display_count(), 0);
        let saved = serde_json::to_value(&runtime.desk.stored).unwrap();
        assert!(saved.get("views").is_none());
        assert_eq!(
            saved["thread_views"][0]["thread"],
            hide_kit::layout::DESK_CONVERSATION_BASE + 1
        );
        front(&mut runtime, json!({"bot": "hide", "thread": null}));
        assert!(runtime.desk_views().is_none());
        front(&mut runtime, json!({"bot": "b1", "thread": null}));
        let made = call(
            &mut runtime,
            json!({"send": {"bot": "b1", "source": "conversation", "text": "hi"}}),
        )
        .unwrap();
        front(&mut runtime, json!({"bot": "b1", "thread": null}));
        assert_eq!(runtime.desk.front.thread(), made["thread"].as_u64());
        assert_eq!(
            runtime
                .desk_views()
                .unwrap()
                .displays()
                .next()
                .unwrap()
                .path,
            "/p/other.md"
        );
    }

    #[test]
    fn a_numberless_open_uses_the_last_room_even_when_a_newer_window_named_it() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, _received) = started(root.path());
        with_views(root.path(), &mut runtime);
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Other", "agent": "claude"}}),
        )
        .unwrap();
        let other = hide_kit::layout::DESK_CONVERSATION_BASE + 1;
        front(&mut runtime, json!({"bot": "hide", "thread": null}));
        front(&mut runtime, json!({"bot": "b1", "desk": other}));
        let open = serde_json::from_value(json!({
            "kind": "card", "thread": null,
            "card": {"kind": "mission", "mission": "m-39"}
        }))
        .unwrap();
        runtime.desk_view_open(open);
        let saved = &runtime.desk.stored.thread_views;
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].thread, other);
        let alias = runtime.desk_key(DeskSlot::Room);
        assert_eq!(runtime.desk_views_at(&alias), Some(&saved[0].views));
    }

    #[test]
    fn a_full_conversation_desk_takes_the_next_shared_tab_when_one_closes() {
        let root = tempfile::tempdir().unwrap();
        let (mut runtime, received) = started(root.path());
        with_views(root.path(), &mut runtime);
        call(
            &mut runtime,
            json!({"send": {"source": "conversation", "text": "hello"}}),
        )
        .unwrap();
        let room = sent(&received).thread;
        let slot = DeskSlot::Thread(room);
        let key = runtime.desk_key(slot);
        let cap = crate::view_layout::MAX_VIEW_DISPLAYS;
        runtime
            .change_desk_views(&key, |views, _| {
                let area = views.active_area().id.clone();
                for n in 1..cap {
                    let path = format!("/p/{n}.md");
                    let file = views.new_display(&path, super::DisplayKind::File, None, false);
                    views.append(&area, file)?;
                }
                Ok(((), true))
            })
            .unwrap();
        let shared = &mut runtime.desk.stored.views;
        let area = shared.active_area().id.clone();
        for path in ["/p/a.md", "/p/b.md"] {
            let file = shared.new_display(path, super::DisplayKind::File, None, false);
            shared.append(&area, file).unwrap();
        }
        front(&mut runtime, json!({"bot": "hide", "desk": room}));
        let views = runtime.desk_layout(slot).unwrap();
        assert_eq!(views.display_count(), cap);
        assert_eq!(views.displays().last().unwrap().path, "/p/a.md");
        assert_eq!(runtime.desk.stored.views.display_count(), 1);
        let close = views.displays().next().unwrap().id.clone();
        call(
            &mut runtime,
            json!({"bot_create": {"name": "Other", "agent": "claude"}}),
        )
        .unwrap();
        front(&mut runtime, json!({"bot": "b1", "desk": room + 1}));
        assert!(
            runtime.desk_views().is_none(),
            "the overflow belongs to the first room"
        );
        front(&mut runtime, json!({"bot": "hide", "desk": room}));
        runtime
            .change_desk_views(&key, |views, _| Ok(((), views.remove(&close).is_some())))
            .unwrap();
        let views = runtime.desk_layout(slot).unwrap();
        assert_eq!(views.display_count(), cap);
        assert_eq!(views.displays().last().unwrap().path, "/p/b.md");
        assert_eq!(runtime.desk.stored.views.display_count(), 0);
    }
}
