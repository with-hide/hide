//! Pictures of the pages a mission node's worker opened (mission-136), so a
//! done node's `결과` row shows what was made rather than three rows named
//! `index.html`, and a closed page still has something to show. The pages of
//! the Overview's 모아보기 take theirs the same way, as another owner of one
//! ask ([`StillOwner`]); what they keep and its cap are `crate::dashboard`'s.
//!
//! The core decides when a picture is wanted and which ones are kept; hided
//! takes and stores them (`hided/src/page_stills.rs`):
//! 1. A page View linked to a node's current attempt owes a picture after
//!    each load and when its worker links it again (`hide browser open` of
//!    the same page). The first moment the window that draws it reports it
//!    both loaded and shown on screen (`browser_state`, its `shown`: an
//!    agent's page loads off screen, where Chromium draws nothing), the core
//!    queues one ask ([`StillAsk`]) per link. A kept picture pays the debt; a
//!    `not_drawn` answer leaves it owed, and a page never shown stays owed.
//!    Each ask has a process-wide identity; each load records its acceptance
//!    floor, so a picture of an earlier load leaves the newer one owed,
//!    and the asks hold one per link, never dropping an owed one.
//! 2. hided's stills worker takes the asks on the core's next announcement,
//!    has the window that draws the page take its picture (the one still path,
//!    `BrowserControl::display_still`), writes it under a new random name, and
//!    hands the name back ([`Runtime::keep_page_still`]), which the link keeps
//!    in place of its earlier picture.
//! 3. The kept names are the ones the loaded missions' node links hold and
//!    the ones the missions' files on disk may still name, until a written
//!    book lets go of them (`MissionEventStore::stills_on_disk`); the worker
//!    deletes every other picture in the folder when that set moves, and
//!    again at its next look while a sweep did not finish, so
//!    a picture replaced, dropped at a cap, or of a mission removed or
//!    shelved goes with it, and one written before a crash that no link took
//!    goes at the next start.
//!
//! A picture is at most [`hided`'s `STILL_BYTES`] and the caps count pictures,
//! oldest first out (engineering principle 15): [`NODE_STILLS`] per node over
//! its attempts and [`TOTAL_STILLS`] across every mission.

use std::collections::{BTreeSet, VecDeque};

use serde::Serialize;
use serde_json::json;

use super::Runtime;
use super::workspace_view::WorkspaceKey;
use crate::missions::{Mission, PageStill};

/// The most pictures one node keeps, over its attempts: a node links at most
/// `VIEW_LINK_LIMIT` (16) Views an attempt, and a node's results rarely show
/// more than a handful of pages.
pub const NODE_STILLS: usize = 12;
/// The most pictures kept across every mission: at about 100 to 300 KB a
/// picture, some 20 to 60 MB on disk, and never past 200 times hided's
/// per-picture cap.
pub const TOTAL_STILLS: usize = 200;
/// Whether `name` is a picture's name as hided writes it: 32 lowercase hex
/// digits, so it never names a path (`linkedView.still` in
/// `contracts/hided-ws.schema.json`).
pub fn valid_name(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Whose picture a page's is.
#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize)]
#[serde(tag = "owner", rename_all = "snake_case")]
pub enum StillOwner {
    /// A mission node's link of its current attempt.
    Node {
        mission: String,
        node: String,
        attempt: u8,
        /// The View id the link names, which finds the link again.
        link_display_id: String,
    },
    /// A page of the Overview's 모아보기 (`runtime/dashboard.rs`).
    Dashboard { id: String },
}

/// A picture wanted of a page its owner names: the page drew in View
/// `display_id` of the checkout, which is a link's own View, or the one
/// that opened again from it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct StillAsk {
    #[serde(flatten)]
    pub owner: StillOwner,
    pub device_id: String,
    pub checkout_path: String,
    /// The View that drew, whose picture the window takes.
    pub display_id: String,
    /// Process-wide ask identity, never reused during this runtime's life.
    /// Owners accept only identities from their current incarnation and
    /// strictly after the last picture they kept.
    pub turn: u64,
}

impl StillAsk {
    /// What it pictures, whichever View drew it. A gathered page is one page
    /// in every checkout.
    fn link(&self) -> LinkKey {
        let checkout = match self.owner {
            StillOwner::Node { .. } => (self.device_id.clone(), self.checkout_path.clone()),
            StillOwner::Dashboard { .. } => Default::default(),
        };
        (self.owner.clone(), checkout)
    }
}

/// The one View whose page a picture is taken of, as its window finds it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StillView {
    pub device_id: String,
    pub checkout_path: String,
    pub area_id: String,
    pub display_id: String,
}

/// An owner's link: a node's with its checkout, or a gathered page.
type LinkKey = (StillOwner, WorkspaceKey);

/// Whether a View draws a page a picture can be taken of: a web page, or an
/// outside HTML file.
fn is_page(display: &crate::view_layout::Display) -> bool {
    display.kind == crate::view_layout::DisplayKind::Browser
        || display
            .external
            .as_ref()
            .is_some_and(|file| file.kind == crate::view_layout::ExternalKind::Html)
}

/// Whether `owner` is a link of `mission`, of its node `node` when one is
/// given.
fn of_mission(owner: &StillOwner, mission: &str, node: Option<&str>) -> bool {
    matches!(owner, StillOwner::Node { mission: held, node: at, .. }
        if held == mission && node.is_none_or(|node| at == node))
}

/// A live link incarnation's acceptance floor and last kept ask. The View
/// drawing it may be reopened under another id, which starts a new floor.
struct Turns {
    first: u64,
    kept: u64,
    display: String,
}

/// What hided's stills worker has to do (`Runtime::take_still_work`).
#[derive(Debug, Default)]
pub struct StillWork {
    pub asks: Vec<StillAsk>,
    /// The names the links keep, when they moved since the worker's last
    /// look; never given before the missions are read, so a book not yet
    /// read deletes nothing.
    pub names: Option<BTreeSet<String>>,
    /// The kept names' edit, which the worker hands back next time.
    pub names_edit: u64,
}

/// The asks and the kept names, in memory only: a restart reads the names
/// from the missions again, and a page drawn before it is asked again at its
/// next draw.
///
/// The asks hold at most one per node link, a newer ask of a link replacing
/// its older one, so they never outnumber the links the book keeps (16 per
/// node, `VIEW_LINK_LIMIT`); none is dropped while its debt is owed.
#[derive(Default)]
pub(crate) struct Stills {
    /// Never pruned or persisted. No work survives the process's restart.
    last_ask: u64,
    asks: VecDeque<StillAsk>,
    /// The names the loaded links keep, and those the missions' files on
    /// disk may still name: a picture is deleted only once neither does, so
    /// a restart before a save lands finds the picture its file names.
    names: BTreeSet<String>,
    /// The book edit `names` was read at.
    names_from: Option<u64>,
    names_edit: u64,
    /// The names the files on disk may name, as the writer last said
    /// (`MissionEventStore::stills_on_disk`), and that edit.
    on_disk: BTreeSet<String>,
    on_disk_edit: u64,
    /// The names 모아보기 keeps, or whose file may still name them
    /// (`DashboardState::take_still_names`).
    of_dashboard: BTreeSet<String>,
    /// Each live link's asks, which order its pictures across the Views
    /// that draw it; one per live link, pruned with the asks.
    turns: std::collections::HashMap<LinkKey, Turns>,
}

impl Stills {
    pub(super) fn reopen_node(&mut self, mission: &str, node: &str) {
        self.asks
            .retain(|ask| !of_mission(&ask.owner, mission, Some(node)));
        self.turns
            .retain(|link, _| !of_mission(&link.0, mission, Some(node)));
    }

    pub(super) fn reopen_mission(&mut self, mission: &str) {
        self.asks
            .retain(|ask| !of_mission(&ask.owner, mission, None));
        self.turns
            .retain(|link, _| !of_mission(&link.0, mission, None));
    }

    /// The lowest identity an owner starting now may accept. Exhaustion
    /// must never wrap into an identity an old completion can carry.
    pub(super) fn floor(&self) -> u64 {
        self.last_ask
            .checked_add(1)
            .expect("still ask identities exhausted")
    }

    /// Queues `ask` with a new process-wide identity, replacing a queued
    /// ask of the same link. A reopened View starts a new incarnation.
    fn ask(&mut self, mut ask: StillAsk) {
        ask.turn = self.floor();
        self.last_ask = ask.turn;
        let link = ask.link();
        let turns = self.turns.entry(link.clone()).or_insert_with(|| Turns {
            first: ask.turn,
            kept: 0,
            display: ask.display_id.clone(),
        });
        if turns.display != ask.display_id {
            *turns = Turns {
                first: ask.turn,
                kept: 0,
                display: ask.display_id.clone(),
            };
        }
        self.asks.retain(|known| known.link() != link);
        self.asks.push_back(ask);
    }
}

/// Drops the pictures past the caps, oldest first: each node's past
/// `node_cap`, then any past `total_cap` across `missions`. The names
/// dropped, oldest first.
pub(crate) fn cap_stills(
    missions: &mut [Mission],
    node_cap: usize,
    total_cap: usize,
) -> Vec<String> {
    let mut dropped = Vec::new();
    for node in missions.iter_mut().flat_map(|mission| &mut mission.nodes) {
        let mut kept: Vec<&mut Option<PageStill>> = node
            .views
            .iter_mut()
            .map(|link| &mut link.still)
            .filter(|still| still.is_some())
            .collect();
        let over = kept.len().saturating_sub(node_cap);
        kept.sort_by_key(|still| still.as_ref().map(|still| still.at_unix_ms));
        for still in kept.into_iter().take(over) {
            dropped.extend(still.take().map(|still| still.name));
        }
    }
    let mut kept: Vec<&mut Option<PageStill>> = missions
        .iter_mut()
        .flat_map(|mission| &mut mission.nodes)
        .flat_map(|node| &mut node.views)
        .map(|link| &mut link.still)
        .filter(|still| still.is_some())
        .collect();
    let over = kept.len().saturating_sub(total_cap);
    kept.sort_by_key(|still| still.as_ref().map(|still| still.at_unix_ms));
    for still in kept.into_iter().take(over) {
        dropped.extend(still.take().map(|still| still.name));
    }
    dropped
}

/// Takes the pictures off `missions` leaving memory (shelved), whose files
/// the worker then deletes: a shelved mission's record keeps no name that no
/// file answers.
pub(super) fn strip_stills(missions: &mut [Mission]) {
    for link in missions
        .iter_mut()
        .flat_map(|mission| &mut mission.nodes)
        .flat_map(|node| &mut node.views)
    {
        link.still = None;
    }
}

impl Runtime {
    /// Page View `display_id` of `key` finished drawing: asks a picture for
    /// each link of a node's current attempt that names it, or that it
    /// opened again from, and for the page of 모아보기 it shows. An outside
    /// page is pictured for 모아보기 alone. Whether anything was asked, which
    /// the caller announces so hided's worker takes it.
    pub(super) fn ask_page_stills(&mut self, key: &WorkspaceKey, display_id: &str) -> bool {
        let mut asks = Vec::new();
        let linked = self
            .view_display(key, display_id)
            .is_some_and(|display| display.kind == crate::view_layout::DisplayKind::Browser);
        for mission in self.missions.book.missions.iter().filter(|_| linked) {
            for node in &mission.nodes {
                for link in node.views.iter().filter(|link| {
                    link.attempt == node.attempts
                        && link.device_id == key.0
                        && link.checkout_path == key.1
                }) {
                    let names_it = link.display_id == display_id
                        || self
                            .kept_display(key, Some(&link.display_id), link.kept.as_ref())
                            .is_some_and(|display| display.id == display_id);
                    if names_it {
                        asks.push(StillAsk {
                            owner: StillOwner::Node {
                                mission: mission.id.clone(),
                                node: node.key.clone(),
                                attempt: link.attempt,
                                link_display_id: link.display_id.clone(),
                            },
                            device_id: key.0.clone(),
                            checkout_path: key.1.clone(),
                            display_id: display_id.to_owned(),
                            turn: 0,
                        });
                    }
                }
            }
        }
        if let Some(id) = self.dashboard_page_shown(key, display_id) {
            asks.push(StillAsk {
                owner: StillOwner::Dashboard { id },
                device_id: key.0.clone(),
                checkout_path: key.1.clone(),
                display_id: display_id.to_owned(),
                turn: 0,
            });
        }
        let asked = !asks.is_empty();
        self.prune_still_asks();
        for ask in asks {
            self.missions.stills.ask(ask);
        }
        asked
    }

    /// Whether page View `display_id` of `key` is owed a picture its window
    /// can take now: its current load settled, present and not failed, a slot
    /// on screen shows it, and no picture of it was kept since that load
    /// started or a node linked it. A page never shown stays owed, and its row
    /// draws its name.
    pub(super) fn page_owes_still(&self, key: &WorkspaceKey, display_id: &str) -> bool {
        let Some(display) = self.view_display(key, display_id) else {
            return false;
        };
        is_page(display)
            && self
                .browser_pages
                .get(&(key.0.clone(), key.1.clone(), display_id.to_owned()))
                .is_some_and(|page| {
                    page.load == display.load
                        && page.present
                        && !page.loading
                        && page.failure.is_none()
                        && page.shown
                        && page.owed
                })
    }

    /// A node linked page View `display_id` of `key`: it owes a picture
    /// again, and is asked one now when its window can take it.
    pub(super) fn owe_page_still(&mut self, key: &WorkspaceKey, display_id: &str) {
        // A relink is a new owner even when it reuses the same display id.
        let relinked = |owner: &StillOwner, checkout: &WorkspaceKey| {
            checkout == key
                && matches!(owner, StillOwner::Node { link_display_id, .. }
                    if link_display_id == display_id)
        };
        self.missions.stills.asks.retain(|ask| {
            let link = ask.link();
            !relinked(&link.0, &link.1)
        });
        self.missions
            .stills
            .turns
            .retain(|link, _| !relinked(&link.0, &link.1));
        let floor = self.missions.stills.floor();
        if let Some(page) =
            self.browser_pages
                .get_mut(&(key.0.clone(), key.1.clone(), display_id.to_owned()))
        {
            page.owed = true;
            page.still_floor = floor;
        }
        if self.page_owes_still(key, display_id) {
            self.ask_page_stills(key, display_id);
        }
    }

    /// Drops the asks whose link is gone: its mission removed or shelved,
    /// its node on another attempt, or the link itself let go. The asks
    /// then hold one per live link at most.
    pub(super) fn prune_still_asks(&mut self) {
        let book = &self.missions.book;
        let dashboard = &self.dashboard.book;
        let live = |(owner, (device, checkout)): &LinkKey| match owner {
            StillOwner::Dashboard { id } => dashboard
                .get(id)
                .is_some_and(|page| dashboard.group(page).is_some()),
            StillOwner::Node {
                mission,
                node,
                attempt,
                link_display_id: display,
            } => book
                .get(mission)
                .and_then(|known| known.nodes.iter().find(|one| one.key == *node))
                .filter(|one| one.attempts == *attempt)
                .filter(|one| {
                    one.views.iter().any(|link| {
                        link.attempt == *attempt
                            && link.device_id == *device
                            && link.checkout_path == *checkout
                            && link.display_id == *display
                    })
                })
                .is_some(),
        };
        let stills = &mut self.missions.stills;
        stills.turns.retain(|link, _| live(link));
        stills
            .asks
            .retain(|ask| stills.turns.contains_key(&ask.link()));
    }

    /// The View `ask` pictures, in the area it stands in now; none once it
    /// closed, or for a View that is no page.
    pub(crate) fn still_view(&self, ask: &StillAsk) -> Option<StillView> {
        let key = (ask.device_id.clone(), ask.checkout_path.clone());
        let display = self.view_display(&key, &ask.display_id)?;
        let page = is_page(display);
        let area_id = match self.view_place(&key, &ask.display_id) {
            Some(place) => self
                .view_layout_at(&key, &place)?
                .area_of(&ask.display_id)?
                .id
                .clone(),
            None => super::dashboard::HELD_AREA.to_owned(),
        };
        page.then(|| StillView {
            device_id: key.0,
            checkout_path: key.1,
            area_id,
            display_id: ask.display_id.clone(),
        })
    }

    /// The asks waiting, taken, and the kept names when they moved since
    /// `seen` (`StillWork::names_edit`), or always when `seen` is none, as
    /// for a worker whose last sweep did not finish.
    pub(crate) fn take_still_work(&mut self, seen: Option<u64>) -> StillWork {
        let ready = self.missions.store.is_some() && self.missions.unreadable.is_none();
        let book_edit = self.missions.book_edit;
        let stills = &mut self.missions.stills;
        let mut on_disk_moved = false;
        if let Some(store) = &self.missions.event_store
            && let Some((edit, names)) = store.stills_on_disk(stills.on_disk_edit)
        {
            stills.on_disk = names;
            stills.on_disk_edit = edit;
            on_disk_moved = true;
        }
        let gathered = ready.then(|| self.dashboard.take_still_names()).flatten();
        if ready && (stills.names_from != Some(book_edit) || on_disk_moved || gathered.is_some()) {
            if let Some(names) = gathered {
                stills.of_dashboard = names;
            }
            let mut names = self.missions.book.still_names();
            names.extend(stills.on_disk.iter().cloned());
            names.extend(stills.of_dashboard.iter().cloned());
            if stills.names_from.is_none() || names != stills.names {
                stills.names = names;
                stills.names_edit = stills.names_edit.wrapping_add(1);
            }
            stills.names_from = Some(book_edit);
        }
        self.prune_still_asks();
        let stills = &mut self.missions.stills;
        StillWork {
            asks: stills.asks.drain(..).collect(),
            names: (ready && stills.names_from.is_some() && Some(stills.names_edit) != seen)
                .then(|| stills.names.clone()),
            names_edit: stills.names_edit,
        }
    }

    /// The picture named `name`, taken at `at_unix_ms`, of the page `ask`
    /// asked for: its link keeps it in place of its earlier one, and the
    /// caps drop the oldest past them. Refused when the link is gone (the
    /// node moved on to another attempt, the mission went) or the name is
    /// not one hided writes; the picture is then not kept.
    pub(crate) fn keep_page_still(
        &mut self,
        ask: &StillAsk,
        name: &str,
        at_unix_ms: u64,
    ) -> Result<(), &'static str> {
        if !valid_name(name) {
            return Err("still_name_invalid");
        }
        let page = (
            ask.device_id.clone(),
            ask.checkout_path.clone(),
            ask.display_id.clone(),
        );
        self.prune_still_asks();
        // No completion may recreate its owner. This also rejects a take
        // whose blocking write outlived its timeout and the link's life.
        if !self
            .missions
            .stills
            .turns
            .get(&ask.link())
            .is_some_and(|turns| ask.turn >= turns.first && ask.turn > turns.kept)
        {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "page_still.superseded",
                "of": ask.owner, "view_id": ask.display_id,
                "request_id": ask.turn,
            }));
            return Err("still_superseded");
        }
        let still = PageStill {
            name: name.to_owned(),
            at_unix_ms,
        };
        match &ask.owner {
            StillOwner::Dashboard { id } => self.keep_dashboard_still(id, still)?,
            StillOwner::Node {
                mission,
                node,
                attempt,
                link_display_id,
            } => {
                let link = self
                    .missions
                    .book
                    .get_mut(mission)
                    .and_then(|mission| mission.nodes.iter_mut().find(|one| one.key == *node))
                    .filter(|node| node.attempts == *attempt)
                    .and_then(|node| {
                        node.views.iter_mut().find(|link| {
                            link.attempt == *attempt
                                && link.device_id == ask.device_id
                                && link.checkout_path == ask.checkout_path
                                && link.display_id == *link_display_id
                        })
                    })
                    .ok_or("still_link_gone")?;
                link.still = Some(still);
            }
        }
        // Its page owes no picture until it loads again or is linked again;
        // a picture of an earlier load leaves the newer debt owed.
        if let Some(page) = self.browser_pages.get_mut(&page)
            && ask.turn >= page.still_floor
        {
            page.owed = false;
        }
        self.missions
            .stills
            .turns
            .get_mut(&ask.link())
            .expect("accepted owner")
            .kept = ask.turn;
        if matches!(ask.owner, StillOwner::Dashboard { .. }) {
            return Ok(());
        }
        let dropped = cap_stills(&mut self.missions.book.missions, NODE_STILLS, TOTAL_STILLS);
        if !dropped.is_empty() {
            crate::diagnostic!(json!({
                "component": "missions", "kind": "mission.stills_capped",
                "dropped": dropped.len(), "node_cap": NODE_STILLS, "total_cap": TOTAL_STILLS,
            }));
        }
        self.save_missions();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::missions::ViewLink;

    fn link(display: &str, still: Option<(&str, u64)>) -> ViewLink {
        ViewLink {
            device_id: "local".into(),
            checkout_path: "/repo".into(),
            display_id: display.into(),
            attempt: 0,
            at_unix_ms: 0,
            worker: false,
            kept: None,
            still: still.map(|(name, at_unix_ms)| PageStill {
                name: name.into(),
                at_unix_ms,
            }),
        }
    }

    fn mission(id: &str, nodes: Vec<Vec<ViewLink>>) -> Mission {
        let mut mission = crate::missions::tests::mission();
        mission.id = id.into();
        mission.nodes = nodes
            .into_iter()
            .enumerate()
            .map(|(index, views)| {
                let mut node = crate::missions::NodeState::planned(&format!("n{index}"));
                node.views = views;
                node
            })
            .collect();
        mission
    }

    fn names(missions: &[Mission]) -> Vec<String> {
        crate::missions::MissionBook {
            missions: missions.to_vec(),
            ..Default::default()
        }
        .still_names()
        .into_iter()
        .collect()
    }

    /// The pictures kept for the missions' files are those the files read
    /// or written name, and those of the book handed to the writer from the
    /// moment it is handed until it is written whole: a start reads them, a
    /// save whose one
    /// mission's file cannot be written keeps that file's names and takes
    /// the others' new ones, so replacements tried again and again never
    /// pile up, and a whole write names only its own and announces the move,
    /// which a later start reads back.
    #[test]
    fn the_pictures_on_disk_are_the_files_own_through_failed_and_partial_saves() {
        use crate::mission_events::MissionEventStore;
        use crate::mission_store::{MissionFiles, MissionStore, Restored};
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let root = tempfile::tempdir().unwrap();
        let dir = hide_kit::layout::missions_dir(root.path());
        let histories = hide_kit::layout::mission_histories(root.path());
        // Two missions as their blueprints plan them, which files can hold,
        // each keeping one picture.
        let book = |first: &str, second: &str| {
            let one = |id: &str, name: &str| {
                let mut mission = crate::missions::tests::planned_mission();
                mission.id = id.into();
                mission.nodes[0].views = vec![link("d1", Some((name, 1)))];
                mission
            };
            crate::missions::MissionBook {
                missions: vec![one("mission-1", first), one("mission-2", second)],
                next: 3,
                ..Default::default()
            }
        };
        let name = |tag: char, n: u8| format!("{tag}{n:031}");
        let on_disk = |store: &MissionEventStore| {
            store
                .stills_on_disk(0)
                .unwrap()
                .1
                .into_iter()
                .collect::<Vec<_>>()
        };
        {
            let first = MissionEventStore::with_book(
                histories.clone(),
                MissionFiles::new(dir.clone(), None),
            );
            first.save_book(Arc::new(book(&name('a', 1), &name('a', 2))), Vec::new());
            first.read_barrier().wait().unwrap();
        }
        let read = |root: &std::path::Path| match MissionStore::new(root).restore() {
            Restored::Read(book) => book,
            _ => panic!("the book reads back"),
        };
        let started = read(root.path());
        let store = MissionEventStore::with_book(
            histories.clone(),
            MissionFiles::new(dir.clone(), Some(&started)),
        );
        let moves = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&moves);
        store.announce_stills(crate::handle::ChangeNotifier::announcing(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        assert_eq!(on_disk(&store), [name('a', 1), name('a', 2)]);
        // The second mission's file cannot be written: each replacement
        // tried leaves it naming its old picture, and the first names only
        // its newest.
        let blocked = hide_kit::layout::mission_file(&dir, "mission-2");
        std::fs::remove_file(&blocked).unwrap();
        std::fs::create_dir(&blocked).unwrap();
        std::fs::write(blocked.join("block"), b"").unwrap();
        for tag in ['b', 'c', 'd'] {
            store.save_book(Arc::new(book(&name(tag, 1), &name(tag, 2))), Vec::new());
            // Kept from the moment the book is handed over, before the
            // writer reaches any file, so a sweep then cannot delete a
            // picture a file is about to name.
            let handed = on_disk(&store);
            assert!(handed.contains(&name(tag, 1)) && handed.contains(&name(tag, 2)));
            assert!(handed.contains(&name('a', 2)));
            assert!(store.read_barrier().wait().is_err());
            // The second file still names its old picture, the first its
            // newest, and the book held names its own; no earlier try's.
            assert_eq!(on_disk(&store), [name('a', 2), name(tag, 1), name(tag, 2)]);
        }
        // Written whole, only the newest pictures are named, the move is
        // announced, and a later start reads them back.
        std::fs::remove_dir_all(&blocked).unwrap();
        let announced = moves.load(Ordering::SeqCst);
        store.save_book(Arc::new(book(&name('d', 1), &name('d', 2))), Vec::new());
        store.read_barrier().wait().unwrap();
        assert_eq!(on_disk(&store), [name('d', 1), name('d', 2)]);
        assert!(moves.load(Ordering::SeqCst) > announced);
        drop(store);
        assert_eq!(
            read(root.path())
                .still_names()
                .into_iter()
                .collect::<Vec<_>>(),
            [name('d', 1), name('d', 2)]
        );
    }

    /// The asks hold one per live link however many links ask while the
    /// worker is busy, and an ask whose link went (its mission removed, its
    /// node on another attempt) goes with it before the worker takes any.
    #[test]
    fn asks_wait_one_per_live_link_and_go_with_their_link() {
        let ask = |mission: &str, node: usize, display: &str| StillAsk {
            owner: StillOwner::Node {
                mission: mission.into(),
                node: format!("n{node}"),
                attempt: 0,
                link_display_id: display.into(),
            },
            device_id: "local".into(),
            checkout_path: "/repo".into(),
            display_id: display.into(),
            turn: 0,
        };
        let links = |mission: usize, node: usize| -> Vec<ViewLink> {
            (0..crate::missions::VIEW_LINK_LIMIT)
                .map(|at| link(&format!("d{mission}-{node}-{at}"), None))
                .collect()
        };
        let mut runtime = crate::runtime::tests::runtime();
        runtime.missions.book.missions = vec![
            mission("mission-1", vec![links(1, 0), links(1, 1)]),
            mission("mission-2", vec![links(2, 0), links(2, 1)]),
        ];
        for (id, at) in [("mission-1", 1), ("mission-2", 2)] {
            for node in 0..2 {
                for link in 0..crate::missions::VIEW_LINK_LIMIT {
                    let display = format!("d{at}-{node}-{link}");
                    runtime.missions.stills.ask(ask(id, node, &display));
                    runtime.missions.stills.ask(ask(id, node, &display));
                }
            }
        }
        runtime.prune_still_asks();
        assert_eq!(
            runtime.missions.stills.asks.len(),
            64,
            "one per live link, none dropped"
        );
        // The second mission is removed and the first's second node starts
        // another attempt while nothing is taken.
        runtime.missions.book.missions.truncate(1);
        runtime.missions.book.missions[0].nodes[1].attempts = 1;
        runtime.prune_still_asks();
        assert_eq!(
            runtime.missions.stills.asks.len(),
            crate::missions::VIEW_LINK_LIMIT
        );
        let taken = runtime.take_still_work(None).asks;
        assert!(
            taken
                .iter()
                .all(|ask| of_mission(&ask.owner, "mission-1", Some("n0")))
        );
        assert_eq!(taken.len(), crate::missions::VIEW_LINK_LIMIT);
    }

    /// A node past its cap drops its oldest pictures, whichever of its
    /// links holds them, and keeps its newest; another node is untouched.
    #[test]
    fn a_node_past_its_cap_drops_its_oldest_pictures_first() {
        let mut missions = vec![mission(
            "mission-1",
            vec![
                vec![
                    link("d1", Some(("b", 20))),
                    link("d2", Some(("a", 10))),
                    link("d3", Some(("d", 40))),
                    link("d4", None),
                    link("d5", Some(("c", 30))),
                ],
                vec![link("d6", Some(("e", 5)))],
            ],
        )];
        let dropped = cap_stills(&mut missions, 2, 100);
        assert_eq!(dropped, ["a", "b"]);
        assert_eq!(names(&missions), ["c", "d", "e"]);
        assert!(missions[0].nodes[0].views[0].still.is_none());
        assert!(missions[0].nodes[0].views[1].still.is_none());
    }

    /// Past the total cap the oldest pictures across every mission go,
    /// after each node's own cap, and under both caps nothing goes.
    #[test]
    fn past_the_total_cap_the_oldest_pictures_of_every_mission_go_first() {
        let mut missions = vec![
            mission(
                "mission-1",
                vec![vec![
                    link("d1", Some(("a", 10))),
                    link("d2", Some(("d", 40))),
                ]],
            ),
            mission(
                "mission-2",
                vec![
                    vec![link("d1", Some(("b", 20)))],
                    vec![link("d2", Some(("c", 30)))],
                ],
            ),
        ];
        assert!(cap_stills(&mut missions, 2, 4).is_empty());
        assert_eq!(names(&missions), ["a", "b", "c", "d"]);
        let dropped = cap_stills(&mut missions, 2, 2);
        assert_eq!(dropped, ["a", "b"]);
        assert_eq!(names(&missions), ["c", "d"]);
    }

    #[test]
    fn a_shelved_missions_links_keep_no_picture() {
        let mut missions = vec![mission(
            "mission-1",
            vec![vec![link("d1", Some(("a", 10)))]],
        )];
        strip_stills(&mut missions);
        assert!(names(&missions).is_empty());
    }
}
