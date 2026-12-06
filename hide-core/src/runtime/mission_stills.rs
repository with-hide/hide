//! Pictures of the pages a mission node's worker opened (mission-136), so a
//! done node's `결과` row shows what was made rather than three rows named
//! `index.html`, and a closed page still has something to show.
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
//! 2. hided's stills worker takes the asks on the core's next announcement,
//!    has the window that draws the page take its picture (the one still path,
//!    `BrowserControl::display_still`), writes it under a new random name, and
//!    hands the name back ([`Runtime::keep_page_still`]), which the link keeps
//!    in place of its earlier picture.
//! 3. The kept names are the ones the loaded missions' node links hold; the
//!    worker deletes every other picture in the folder when that set moves, so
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
/// The asks waiting for hided's worker; past it the oldest goes, which a
/// later draw of the same page asks again.
const ASKS_KEPT: usize = 32;

/// Whether `name` is a picture's name as hided writes it: 32 lowercase hex
/// digits, so it never names a path (`linkedView.still` in
/// `contracts/hided-ws.schema.json`).
pub fn valid_name(name: &str) -> bool {
    name.len() == 32 && name.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A picture wanted of a page a node's link names: the page drew in View
/// `display_id` of the checkout, which is the link's own View, or the one
/// that opened again from it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct StillAsk {
    pub mission: String,
    pub node: String,
    pub attempt: u8,
    pub device_id: String,
    pub checkout_path: String,
    /// The View that drew, whose picture the window takes.
    pub display_id: String,
    /// The View id the link names, which finds the link again.
    pub link_display_id: String,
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
#[derive(Default)]
pub(crate) struct Stills {
    asks: VecDeque<StillAsk>,
    names: BTreeSet<String>,
    /// The book edit `names` was read at.
    names_from: Option<u64>,
    names_edit: u64,
}

/// Every picture a link of `missions` keeps, by name.
fn kept_names(missions: &[Mission]) -> BTreeSet<String> {
    missions
        .iter()
        .flat_map(|mission| &mission.nodes)
        .flat_map(|node| &node.views)
        .filter_map(|link| link.still.as_ref().map(|still| still.name.clone()))
        .collect()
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
    /// opened again from. Whether anything was asked, which the caller
    /// announces so hided's worker takes it.
    pub(super) fn ask_page_stills(&mut self, key: &WorkspaceKey, display_id: &str) -> bool {
        let mut asks = Vec::new();
        for mission in &self.missions.book.missions {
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
                            mission: mission.id.clone(),
                            node: node.key.clone(),
                            attempt: link.attempt,
                            device_id: key.0.clone(),
                            checkout_path: key.1.clone(),
                            display_id: display_id.to_owned(),
                            link_display_id: link.display_id.clone(),
                        });
                    }
                }
            }
        }
        let asked = !asks.is_empty();
        for ask in asks {
            let stills = &mut self.missions.stills;
            stills.asks.retain(|known| {
                !(known.mission == ask.mission
                    && known.node == ask.node
                    && known.attempt == ask.attempt
                    && known.link_display_id == ask.link_display_id)
            });
            if stills.asks.len() >= ASKS_KEPT
                && let Some(dropped) = stills.asks.pop_front()
            {
                crate::diagnostic!(json!({
                    "component": "missions", "kind": "mission.still_ask_dropped",
                    "mission": dropped.mission, "node": dropped.node, "limit": ASKS_KEPT,
                }));
            }
            stills.asks.push_back(ask);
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
        display.kind == crate::view_layout::DisplayKind::Browser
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
        if let Some(page) =
            self.browser_pages
                .get_mut(&(key.0.clone(), key.1.clone(), display_id.to_owned()))
        {
            page.owed = true;
        }
        if self.page_owes_still(key, display_id) {
            self.ask_page_stills(key, display_id);
        }
    }

    /// The asks waiting, taken, and the kept names when they moved since
    /// `seen` (`StillWork::names_edit`).
    pub(crate) fn take_still_work(&mut self, seen: u64) -> StillWork {
        let ready = self.missions.store.is_some() && self.missions.unreadable.is_none();
        let book_edit = self.missions.book_edit;
        let stills = &mut self.missions.stills;
        if ready && stills.names_from != Some(book_edit) {
            let names = kept_names(&self.missions.book.missions);
            if stills.names_from.is_none() || names != stills.names {
                stills.names = names;
                stills.names_edit = stills.names_edit.wrapping_add(1);
            }
            stills.names_from = Some(book_edit);
        }
        StillWork {
            asks: stills.asks.drain(..).collect(),
            names: (ready && stills.names_from.is_some() && stills.names_edit != seen)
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
        let link = self
            .missions
            .book
            .get_mut(&ask.mission)
            .and_then(|mission| mission.nodes.iter_mut().find(|node| node.key == ask.node))
            .filter(|node| node.attempts == ask.attempt)
            .and_then(|node| {
                node.views.iter_mut().find(|link| {
                    link.attempt == ask.attempt
                        && link.device_id == ask.device_id
                        && link.checkout_path == ask.checkout_path
                        && link.display_id == ask.link_display_id
                })
            })
            .ok_or("still_link_gone")?;
        link.still = Some(PageStill {
            name: name.to_owned(),
            at_unix_ms,
        });
        // Its page owes no picture until it loads again or is linked again.
        if let Some(page) = self.browser_pages.get_mut(&(
            ask.device_id.clone(),
            ask.checkout_path.clone(),
            ask.display_id.clone(),
        )) {
            page.owed = false;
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
        kept_names(missions).into_iter().collect()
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
