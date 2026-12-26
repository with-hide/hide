//! The pages the Overview's `모아보기` gathers: what the operator pinned, the
//! web servers of the projects and the HTML agents opened, each once however
//! often it was opened (`docs/ui-behavior/dashboard.md`).
//!
//! This is the list and its rules alone. The runtime (`runtime/dashboard.rs`)
//! feeds it from what the core already holds (the Views, the listening
//! ports, the page stills worker) and draws the rows; hided reads and writes
//! no part of it but its pictures. The list is kept in a file of its own
//! (`hide_kit::layout::dashboard_store`), so a build that does not know it
//! never reads it.
//!
//! A page's address can carry a secret in its query, so the file is private
//! to its user and no diagnostic names an address, a path or a title.

use std::collections::BTreeSet;
use std::path::PathBuf;

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::latest_file::{LatestFile, read_or_set_aside};
use crate::missions::PageStill;
use crate::view_layout::{ExternalKind, browser_address, external_grant, file_of_page};

const SCHEMA_VERSION: u32 = 1;
/// A page's address is at most 8 KiB, so a full list stays well under it.
const READ_CAP: u64 = 4 * 1024 * 1024;

/// The most pages remembered, the pinned ones among them. Past it the page
/// not pinned that was opened or seen longest ago is forgotten.
pub const PAGES_KEPT: usize = 200;
/// The most pages pinned at once. A pin past it is refused, since a pin is
/// the operator's own and none is let go for another.
pub const PINS_KEPT: usize = 100;
/// The most pictures kept, one a page: at about 100 to 300 KB a picture some
/// 10 to 30 MB on disk. Past it the oldest picture of a page not pinned goes
/// first.
pub const STILLS_KEPT: usize = 100;
/// A name past this many characters is cut; a tile shows far fewer.
pub const MAX_NAME_CHARS: usize = 120;

/// What a remembered page is, which is all that makes two of them the same.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Target {
    /// An HTML file of a registered checkout, by its path on its machine.
    File { checkout: String, path: String },
    /// A web address. `checkout` is the one whose folder the server at it was
    /// started in, or whose agent put it here; none for an address the
    /// operator typed that no project serves.
    Address {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        checkout: Option<String>,
    },
    /// An HTML file outside every checkout, by the desktop app's grant alone:
    /// its path stays there (docs/browser-displays/file-boundary.md, Outside
    /// pages). `checkout` is the one whose agent opened it.
    Outside {
        grant: String,
        name: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        checkout: Option<String>,
    },
}

impl Target {
    pub fn checkout(&self) -> Option<&str> {
        match self {
            Self::File { checkout, .. } => Some(checkout),
            Self::Address { checkout, .. } | Self::Outside { checkout, .. } => checkout.as_deref(),
        }
    }

    /// The same page as `other`: a file by its path, an address by where it
    /// leads and an outside file by its grant, whichever checkout named it.
    pub fn same_page(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::File { path, .. }, Self::File { path: other, .. }) => path == other,
            (Self::Address { url, .. }, Self::Address { url: other, .. }) => {
                same_address(url, other)
            }
            (Self::Outside { grant, .. }, Self::Outside { grant: other, .. }) => grant == other,
            _ => false,
        }
    }

    /// Whether a View showing `url` (or the outside file `grant`) shows this
    /// page. A server's own page is any page of that server: an agent's View
    /// of `localhost:3000/orders` is the same dev server the tile names.
    pub fn shown_by(&self, url: Option<&str>, grant: Option<&str>) -> bool {
        match (self, url, grant) {
            (Self::File { path, .. }, Some(url), _) => file_of_page(url).as_ref() == Some(path),
            (Self::Address { url: own, .. }, Some(url), _) => {
                same_address(own, url)
                    || (server_root(own).is_some() && server_of(own) == server_of(url))
            }
            (Self::Outside { grant: own, .. }, _, Some(grant)) => own == grant,
            _ => false,
        }
    }
}

impl Target {
    /// Whether a View opened for this page still has it: it moved on inside
    /// the page's own server, as a sign-in or a redirect does, and nowhere
    /// else.
    pub fn still_in(&self, url: Option<&str>, grant: Option<&str>) -> bool {
        self.shown_by(url, grant)
            || matches!((self, url), (Self::Address { url: own, .. }, Some(url))
                if server_of(own).is_some() && server_of(own) == server_of(url))
    }

    /// Whether this is the front page of the server `url` is a page of.
    pub fn fronts(&self, url: &str) -> bool {
        matches!(self, Self::Address { url: own, .. }
            if server_root(own).is_some() && server_of(own) == server_of(url))
    }
}

/// One remembered page.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Page {
    /// Never used again for another page of this list.
    pub number: u64,
    /// The machine it is a page of.
    pub device_id: String,
    pub target: Target,
    /// The name the operator or an agent gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The title its page last reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its place among the pinned, the lowest first; none while not pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<u64>,
    /// An agent opened it, so it stands among the pages agents made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub made: bool,
    /// Hide saw a web server listening at it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub served: bool,
    /// When an agent last opened it, or it was put here or first seen
    /// listening: what orders the pages and what is forgotten first.
    pub at_unix_ms: u64,
    /// When the operator took it off the list. The record stays so the View
    /// still open, or the server still running, does not bring it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_unix_ms: Option<u64>,
    /// When its server stopped, if Hide saw it stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_unix_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<PageStill>,
}

impl Page {
    pub fn id(&self) -> String {
        format!("page-{}", self.number)
    }
}

/// A page a View shows now, as the runtime reads it from the Views.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SeenPage {
    pub device_id: String,
    pub target: Target,
    pub title: Option<String>,
    /// When an agent last opened it, for an HTML file; none for one only the
    /// operator opened and for a web address, whose page here takes its title
    /// and nothing else.
    pub agent_opened_unix_ms: Option<u64>,
}

/// A web server listening in a project now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SeenServer {
    pub checkout: String,
    pub host: String,
    pub port: u16,
    pub https: bool,
}

impl SeenServer {
    /// The address its tile opens. Every loopback spelling is `localhost`,
    /// the name a person signs in to a dev server under, so the page shares
    /// that sign-in.
    pub fn url(&self) -> String {
        let host = if loopback(&self.host) {
            "localhost".to_owned()
        } else if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let scheme = if self.https { "https" } else { "http" };
        format!("{scheme}://{host}:{}/", self.port)
    }
}

/// Which group of the tab a page stands in, in the order they are drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema), schemars(rename = "DashboardGroup"))]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Pinned,
    Server,
    Made,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DashboardError {
    /// The pins are full.
    PinLimit,
    /// The address is not one a page loads.
    Address,
    /// The file is not HTML.
    NotHtml,
    /// No page of the list has that id.
    Unknown,
}

impl DashboardError {
    pub fn code(self) -> &'static str {
        match self {
            Self::PinLimit => "pin_limit",
            Self::Address => "invalid_address",
            Self::NotHtml => "not_html",
            Self::Unknown => "page_unknown",
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Dashboard {
    pages: Vec<Page>,
    next: u64,
    /// The pages whose server listens now, by number: what the last reading
    /// of the ports said, never stored.
    on: BTreeSet<u64>,
}

#[derive(Deserialize, Serialize)]
struct Stored {
    schema_version: u32,
    next: u64,
    pages: Vec<Page>,
}

fn encode(book: &Dashboard) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&Stored {
        schema_version: SCHEMA_VERSION,
        next: book.next,
        pages: book.pages.clone(),
    })
    .map_err(|error| error.to_string())
}

fn decode(bytes: &[u8]) -> Result<Dashboard, String> {
    let stored: Stored =
        serde_json::from_slice(bytes).map_err(|error| format!("could not be decoded: {error}"))?;
    if stored.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "has schema version {}, expected {SCHEMA_VERSION}",
            stored.schema_version
        ));
    }
    let highest = stored.pages.iter().map(|page| page.number).max();
    Ok(Dashboard {
        next: stored.next.max(highest.map_or(0, |highest| highest + 1)),
        pages: stored.pages,
        on: BTreeSet::new(),
    })
}

/// The list's file, read before the runtime lock is taken, and whether a
/// file was there: with none, the first look at the Views fills it.
pub(crate) fn restore(path: PathBuf) -> (LatestFile<Dashboard>, Dashboard) {
    let book = match read_or_set_aside(&path, READ_CAP, decode) {
        Ok(book) => book.unwrap_or_default(),
        Err(unread) => {
            crate::diagnostic!(json!({
                "component": "dashboard",
                "kind": "dashboard_store.restore_failed",
                "message": unread.to_string(),
            }));
            Dashboard::default()
        }
    };
    let file = LatestFile::new(
        path,
        "hide-dashboard-save",
        "dashboard",
        "dashboard_store",
        encode,
    );
    (file, book)
}

impl Dashboard {
    pub fn get(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|page| page.id() == id)
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Page, DashboardError> {
        self.pages
            .iter_mut()
            .find(|page| page.id() == id)
            .ok_or(DashboardError::Unknown)
    }

    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Whether the server at `page` listens now.
    pub fn is_on(&self, page: &Page) -> bool {
        self.on.contains(&page.number)
    }

    /// Where `page` stands, or nowhere.
    pub fn group(&self, page: &Page) -> Option<Group> {
        if page.pinned.is_some() {
            return Some(Group::Pinned);
        }
        self.group_unpinned(page)
    }

    /// Where `page` stands with no pin: a server while it runs, and a page
    /// an agent made.
    pub fn group_unpinned(&self, page: &Page) -> Option<Group> {
        if page.removed_unix_ms.is_some() {
            return None;
        }
        match &page.target {
            Target::Address { url, .. } if server_root(url).is_some() && self.is_on(page) => {
                Some(Group::Server)
            }
            Target::File { .. } | Target::Outside { .. } if page.made => Some(Group::Made),
            _ => None,
        }
    }

    /// Every page that stands somewhere, in the order it is drawn: the pinned
    /// as they were pinned, the servers by address, the agents' pages newest
    /// first.
    pub fn listed(&self) -> Vec<(Group, &Page)> {
        let mut rows: Vec<(Group, &Page)> = self
            .pages
            .iter()
            .filter_map(|page| Some((self.group(page)?, page)))
            .collect();
        rows.sort_by(|(left, a), (right, b)| {
            (*left as u8)
                .cmp(&(*right as u8))
                .then_with(|| match left {
                    Group::Pinned => a.pinned.cmp(&b.pinned),
                    Group::Server => server_order(&a.target).cmp(&server_order(&b.target)),
                    Group::Made => b.at_unix_ms.cmp(&a.at_unix_ms),
                })
                .then_with(|| a.number.cmp(&b.number))
        });
        rows
    }

    fn position(&self, device_id: &str, target: &Target) -> Option<usize> {
        self.pages
            .iter()
            .position(|page| page.device_id == device_id && page.target.same_page(target))
    }

    /// A new record, at the end of the list. The caller holds the caps
    /// afterwards.
    fn push(&mut self, device_id: &str, target: Target, now: u64) -> usize {
        let number = self.next.max(1);
        self.next = number + 1;
        self.pages.push(Page {
            number,
            device_id: device_id.to_owned(),
            target,
            name: None,
            title: None,
            pinned: None,
            made: false,
            served: false,
            at_unix_ms: now,
            removed_unix_ms: None,
            stopped_unix_ms: None,
            still: None,
        });
        self.pages.len() - 1
    }

    /// Takes in what the Views show now. A page an agent opened since it was
    /// last seen, or since the operator took it off the list, comes to the
    /// front of the agents' pages; every open of one file is one record.
    pub fn see_pages(&mut self, seen: impl IntoIterator<Item = SeenPage>) -> bool {
        let mut changed = false;
        for view in seen {
            let at = self.position(&view.device_id, &view.target);
            let index = match (at, view.agent_opened_unix_ms) {
                (Some(index), _) => index,
                (None, Some(opened)) if self.room_for(opened) => {
                    self.push(&view.device_id, view.target, opened)
                }
                (None, _) => continue,
            };
            let page = &mut self.pages[index];
            let before = page.clone();
            if let Some(opened) = view.agent_opened_unix_ms {
                page.made = true;
                page.at_unix_ms = page.at_unix_ms.max(opened);
                if page.removed_unix_ms.is_some_and(|removed| opened > removed) {
                    page.removed_unix_ms = None;
                }
            }
            if view.title.is_some() {
                page.title = view.title;
            }
            changed |= at.is_none() || *page != before;
        }
        changed
    }

    /// Whether a page last opened at `opened` would be kept: an older page
    /// than all a full list holds is not taken in only to be forgotten again.
    fn room_for(&self, opened: u64) -> bool {
        self.pages.len() < PAGES_KEPT
            || self
                .pages
                .iter()
                .any(|page| page.pinned.is_none() && page.at_unix_ms < opened)
    }

    /// Takes in the web servers that listen on `device_id` now, `seen` one a
    /// port and checkout. A server that stopped says since when, if it was
    /// seen running; one that runs again is itself again.
    pub fn see_servers(&mut self, device_id: &str, seen: &[SeenServer], now: u64) -> bool {
        let mut changed = false;
        let mut on = BTreeSet::new();
        for server in seen {
            let url = server.url();
            let mut root = None;
            for page in &mut self.pages {
                let Target::Address {
                    url: own, checkout, ..
                } = &mut page.target
                else {
                    continue;
                };
                if page.device_id != device_id
                    || server_of(own) != server_of(&url)
                    || checkout
                        .as_ref()
                        .is_some_and(|checkout| *checkout != server.checkout)
                {
                    continue;
                }
                if checkout.is_none() {
                    *checkout = Some(server.checkout.clone());
                    changed = true;
                }
                if server_root(own).is_some() {
                    root = Some(page.number);
                }
                changed |= !std::mem::replace(&mut page.served, true)
                    || page.stopped_unix_ms.take().is_some();
                on.insert(page.number);
            }
            if root.is_none() {
                let target = Target::Address {
                    url,
                    checkout: Some(server.checkout.clone()),
                };
                let index = self.push(device_id, target, now);
                self.pages[index].served = true;
                on.insert(self.pages[index].number);
                changed = true;
            }
        }
        for page in &mut self.pages {
            if page.device_id != device_id {
                // Another machine's servers are as its own last reading said.
                if self.on.contains(&page.number) {
                    on.insert(page.number);
                }
                continue;
            }
            if self.on.contains(&page.number) && !on.contains(&page.number) {
                page.stopped_unix_ms = Some(now);
                // Taking a running server off the list lasts while it runs.
                page.removed_unix_ms = None;
                changed = true;
            }
        }
        changed |= on != self.on;
        self.on = on;
        changed
    }

    /// Puts `target` here and pins it, the page it already is when it is one:
    /// the same page added twice is one. Its id.
    pub fn add(
        &mut self,
        device_id: &str,
        target: Target,
        name: Option<&str>,
        now: u64,
    ) -> Result<String, DashboardError> {
        admitted(&target)?;
        let at = self.position(device_id, &target);
        let pinned = at.is_some_and(|index| self.pages[index].pinned.is_some());
        if !pinned && self.pins() >= PINS_KEPT {
            return Err(DashboardError::PinLimit);
        }
        let index = at.unwrap_or_else(|| self.push(device_id, target, now));
        let next = self.next_pin();
        let page = &mut self.pages[index];
        page.pinned.get_or_insert(next);
        page.removed_unix_ms = None;
        if let Some(name) = name.and_then(name_of) {
            page.name = Some(name);
        }
        Ok(page.id())
    }

    fn pins(&self) -> usize {
        self.pages
            .iter()
            .filter(|page| page.pinned.is_some())
            .count()
    }

    fn next_pin(&self) -> u64 {
        self.pages
            .iter()
            .filter_map(|page| page.pinned)
            .max()
            .map_or(1, |last| last + 1)
    }

    /// Pins the page, last among the pinned, or takes its pin away. A page
    /// that would then stand nowhere leaves the list.
    pub fn pin(&mut self, id: &str, on: bool) -> Result<bool, DashboardError> {
        let pinned = self
            .get(id)
            .ok_or(DashboardError::Unknown)?
            .pinned
            .is_some();
        if pinned == on {
            return Ok(false);
        }
        if on && self.pins() >= PINS_KEPT {
            return Err(DashboardError::PinLimit);
        }
        let next = self.next_pin();
        self.get_mut(id)?.pinned = on.then_some(next);
        if !on && self.get(id).is_some_and(|page| self.group(page).is_none()) {
            self.pages.retain(|page| page.id() != id);
        }
        Ok(true)
    }

    /// Names the page; a blank name gives it back its own.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<bool, DashboardError> {
        let name = name_of(name);
        let page = self.get_mut(id)?;
        let changed = page.name != name;
        page.name = name;
        Ok(changed)
    }

    /// Takes the page off the list. The file and the server are left alone;
    /// a View still open, or a server still running, does not bring it back.
    pub fn remove(&mut self, id: &str, now: u64) -> Result<(), DashboardError> {
        let page = self.get(id).ok_or(DashboardError::Unknown)?;
        if page.made || self.is_on(page) {
            let page = self.get_mut(id)?;
            page.pinned = None;
            page.name = None;
            page.still = None;
            page.removed_unix_ms = Some(now);
        } else {
            self.pages.retain(|page| page.id() != id);
        }
        Ok(())
    }

    /// Points a pinned file that is gone at another page, keeping its place
    /// and its name (다시 고르기). The page it is now, if the list held it
    /// already, is taken into this one.
    pub fn point(
        &mut self,
        id: &str,
        device_id: &str,
        target: Target,
        now: u64,
    ) -> Result<(), DashboardError> {
        admitted(&target)?;
        self.get(id).ok_or(DashboardError::Unknown)?;
        self.pages.retain(|page| {
            page.id() == id || page.device_id != device_id || !page.target.same_page(&target)
        });
        let page = self.get_mut(id)?;
        device_id.clone_into(&mut page.device_id);
        page.target = target;
        page.at_unix_ms = now;
        page.title = None;
        page.still = None;
        page.stopped_unix_ms = None;
        Ok(())
    }

    /// Keeps `still` as the page's picture, in place of its earlier one.
    pub fn keep_still(&mut self, id: &str, still: PageStill) -> Result<(), DashboardError> {
        self.get_mut(id)?.still = Some(still);
        Ok(())
    }

    /// Holds the list and its pictures to their caps: the pages not pinned
    /// go first, the oldest of them, then of the pictures the same. What
    /// went, as (pages, pictures).
    pub fn hold_caps(&mut self) -> (usize, usize) {
        let mut pages = 0;
        while self.pages.len() > PAGES_KEPT {
            // One taken off the list keeps only its mark, so it goes before
            // a page that stands.
            let Some(oldest) = self
                .pages
                .iter()
                .enumerate()
                .filter(|(_, page)| page.pinned.is_none() && !self.on.contains(&page.number))
                .min_by_key(|(_, page)| (page.removed_unix_ms.is_none(), page.at_unix_ms))
                .map(|(index, _)| index)
            else {
                break;
            };
            self.pages.remove(oldest);
            pages += 1;
        }
        let mut pictured: Vec<&mut Page> = self
            .pages
            .iter_mut()
            .filter(|page| page.still.is_some())
            .collect();
        let over = pictured.len().saturating_sub(STILLS_KEPT);
        pictured.sort_by_key(|page| {
            (
                page.pinned.is_some(),
                page.still.as_ref().map(|still| still.at_unix_ms),
            )
        });
        for page in pictured.into_iter().take(over) {
            page.still = None;
        }
        (pages, over)
    }

    /// The names of the pictures kept.
    pub fn still_names(&self) -> BTreeSet<String> {
        self.pages
            .iter()
            .filter_map(|page| page.still.as_ref().map(|still| still.name.clone()))
            .collect()
    }

    /// The grants the list stands on, which the desktop app keeps while it
    /// does.
    pub fn grants(&self) -> impl Iterator<Item = &str> {
        self.pages
            .iter()
            .filter(|page| page.removed_unix_ms.is_none())
            .filter_map(|page| match &page.target {
                Target::Outside { grant, .. } => Some(grant.as_str()),
                _ => None,
            })
    }

    /// Forgets the outside pages the desktop app no longer knows the file of,
    /// but a pinned one, which stays and says so.
    pub fn forget_grants(&mut self, gone: impl Fn(&str) -> bool) -> bool {
        let before = self.pages.len();
        self.pages.retain(|page| match &page.target {
            Target::Outside { grant, .. } => page.pinned.is_some() || !gone(grant),
            _ => true,
        });
        self.pages.len() != before
    }

    /// Forgets the pages of a machine that was removed.
    pub fn forget_device(&mut self, device_id: &str) -> bool {
        let before = self.pages.len();
        self.pages.retain(|page| page.device_id != device_id);
        self.pages.len() != before
    }
}

/// A name as it is kept: one line, cut at the cap; none when blank.
fn name_of(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

fn admitted(target: &Target) -> Result<(), DashboardError> {
    match target {
        Target::File { path, .. } => hide_platform::path::is_html_file(path)
            .then_some(())
            .ok_or(DashboardError::NotHtml),
        Target::Address { url, .. } => (browser_address(url) && server_of(url).is_some())
            .then_some(())
            .ok_or(DashboardError::Address),
        Target::Outside { grant, name, .. } => {
            crate::view_layout::ExternalFile::admitted(grant, name, ExternalKind::Html)
                .map_err(|_| DashboardError::Address)?;
            debug_assert!(external_grant(grant));
            Ok(())
        }
    }
}

/// Whether `host` is this machine to itself.
fn loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<core::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback() || ip.is_unspecified())
}

/// A web address's server: its scheme, host and port, every loopback host
/// the same one. None for what is no web address.
type Server = (&'static str, String, u16);

/// `url` as its server and the rest after it.
fn web_parts(url: &str) -> Option<(Server, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let (scheme, default_port) = if scheme.eq_ignore_ascii_case("http") {
        ("http", 80)
    } else if scheme.eq_ignore_ascii_case("https") {
        ("https", 443)
    } else {
        return None;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, rest) = rest.split_at(end);
    // A sign-in written into the address is part of neither.
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let (host, port) = match authority.rfind(':') {
        // The colons of an IPv6 address are inside its brackets.
        Some(at) if !authority[at..].contains(']') => {
            let port = &authority[at + 1..];
            let port = if port.is_empty() {
                default_port
            } else {
                port.parse().ok()?
            };
            (&authority[..at], port)
        }
        _ => (authority, default_port),
    };
    if host.is_empty() {
        return None;
    }
    let host = if loopback(host) {
        "localhost".to_owned()
    } else {
        host.to_ascii_lowercase()
    };
    Some(((scheme, host, port), rest))
}

fn server_of(url: &str) -> Option<Server> {
    web_parts(url).map(|(server, _)| server)
}

/// The server `url` is the front page of, or none for a page below it.
fn server_root(url: &str) -> Option<Server> {
    web_parts(url)
        .filter(|(_, rest)| matches!(*rest, "" | "/"))
        .map(|(server, _)| server)
}

/// Whether two addresses lead to one page: the same server and the same path
/// and query, a place inside the page (`#…`) aside.
fn same_address(a: &str, b: &str) -> bool {
    let page = |url| {
        web_parts(url).map(|(server, rest)| {
            let rest = rest.split('#').next().unwrap_or("");
            (server, if rest.is_empty() { "/" } else { rest })
        })
    };
    match (page(a), page(b)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

fn server_order(target: &Target) -> Option<(u16, String)> {
    match target {
        Target::Address { url, .. } => server_of(url).map(|(_, host, port)| (port, host)),
        _ => None,
    }
}

/// How an address reads on a tile: without its scheme, and without what may
/// be a secret, its sign-in, query and place in the page.
pub fn shown_address(url: &str) -> String {
    let Some(((_, _, _), rest)) = web_parts(url) else {
        return String::new();
    };
    let authority = url
        .split_once("://")
        .map_or("", |(_, after)| after)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let path = rest.split(['?', '#']).next().unwrap_or("");
    format!("{authority}{}", path.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> Target {
        Target::File {
            checkout: "/repo".into(),
            path: path.into(),
        }
    }

    fn address(url: &str) -> Target {
        Target::Address {
            url: url.into(),
            checkout: None,
        }
    }

    fn page(path: &str, opened: Option<u64>) -> SeenPage {
        SeenPage {
            device_id: "here".into(),
            target: file(path),
            title: None,
            agent_opened_unix_ms: opened,
        }
    }

    fn server(checkout: &str, port: u16) -> SeenServer {
        SeenServer {
            checkout: checkout.into(),
            host: "127.0.0.1".into(),
            port,
            https: false,
        }
    }

    fn drawn(book: &Dashboard) -> Vec<(Group, String)> {
        book.listed()
            .into_iter()
            .map(|(group, page)| {
                let what = match &page.target {
                    Target::File { path, .. } => path.clone(),
                    Target::Address { url, .. } => shown_address(url),
                    Target::Outside { name, .. } => name.clone(),
                };
                (group, what)
            })
            .collect()
    }

    fn still(name: &str, at: u64) -> PageStill {
        PageStill {
            name: name.into(),
            at_unix_ms: at,
        }
    }

    #[test]
    fn a_file_opened_again_is_one_page_that_comes_to_the_front() {
        let mut book = Dashboard::default();
        assert!(book.see_pages([
            page("/repo/a.html", Some(10)),
            page("/repo/b.html", Some(20))
        ]));
        assert!(book.see_pages([page("/repo/a.html", Some(30))]));
        // A page only the operator opened is no agent's.
        assert!(!book.see_pages([page("/repo/mine.html", None)]));
        assert_eq!(
            drawn(&book),
            [
                (Group::Made, "/repo/a.html".into()),
                (Group::Made, "/repo/b.html".into())
            ]
        );
        assert!(
            !book.see_pages([page("/repo/a.html", Some(30))]),
            "nothing new"
        );
    }

    #[test]
    fn a_page_taken_off_the_list_comes_back_only_when_an_agent_opens_it_again() {
        let mut book = Dashboard::default();
        book.see_pages([page("/repo/a.html", Some(10))]);
        let id = book.listed()[0].1.id();
        book.remove(&id, 50).unwrap();
        book.see_pages([page("/repo/a.html", Some(10))]);
        assert!(drawn(&book).is_empty(), "its View is still open");
        book.see_pages([page("/repo/a.html", Some(60))]);
        assert_eq!(drawn(&book).len(), 1);
    }

    #[test]
    fn the_same_page_added_twice_is_one_and_stands_only_among_the_pinned() {
        let mut book = Dashboard::default();
        book.see_pages([page("/repo/a.html", Some(10))]);
        book.see_servers("here", &[server("/repo", 3000)], 20);
        let first = book
            .add("here", file("/repo/a.html"), Some(" 내 투자 "), 30)
            .unwrap();
        let again = book.add("here", file("/repo/a.html"), None, 40).unwrap();
        assert_eq!(first, again);
        // Every spelling of this machine's port 3000 is the server listed.
        for url in [
            "http://localhost:3000",
            "http://127.0.0.1:3000/",
            "http://[::1]:3000/#top",
        ] {
            book.add("here", address(url), None, 50).unwrap();
        }
        assert_eq!(
            drawn(&book),
            [
                (Group::Pinned, "/repo/a.html".into()),
                (Group::Pinned, "localhost:3000".into())
            ]
        );
        assert_eq!(book.get(&first).unwrap().name.as_deref(), Some("내 투자"));
        // A page below the server is another page, and so is another machine's.
        book.add("here", address("http://localhost:3000/orders"), None, 60)
            .unwrap();
        book.add("there", address("http://localhost:3000/"), None, 70)
            .unwrap();
        assert_eq!(drawn(&book).len(), 4);
    }

    #[test]
    fn a_pinned_server_says_when_it_stopped_and_is_itself_again_when_it_listens() {
        let mut book = Dashboard::default();
        book.see_servers("here", &[server("/repo", 3000), server("/repo", 4000)], 10);
        let id = book.listed()[0].1.id();
        book.pin(&id, true).unwrap();
        book.keep_still(&id, still("a", 11)).unwrap();
        assert!(book.see_servers("here", &[], 20));
        assert_eq!(drawn(&book), [(Group::Pinned, "localhost:3000".into())]);
        let stopped = book.get(&id).unwrap();
        assert!(!book.is_on(stopped));
        assert_eq!(stopped.stopped_unix_ms, Some(20));
        assert!(stopped.still.is_some(), "its last picture stays");
        // Another project's server on the port is not this one.
        book.see_servers("here", &[server("/other", 3000)], 30);
        assert!(!book.is_on(book.get(&id).unwrap()));
        // Another machine's reading says nothing of it.
        book.see_servers("there", &[server("/repo", 3000)], 35);
        assert!(!book.is_on(book.get(&id).unwrap()));
        book.see_servers("here", &[server("/repo", 3000)], 40);
        let back = book.get(&id).unwrap();
        assert!(book.is_on(back));
        assert_eq!(back.stopped_unix_ms, None);
    }

    #[test]
    fn a_server_that_was_not_seen_running_says_no_time_it_stopped() {
        let mut book = Dashboard::default();
        book.see_servers("here", &[server("/repo", 3000)], 10);
        let id = book.listed()[0].1.id();
        book.pin(&id, true).unwrap();
        let mut started = decode(&encode(&book).unwrap()).unwrap();
        started.see_servers("here", &[], 90);
        let page = started.get(&id).unwrap();
        assert!(page.served && !started.is_on(page));
        assert_eq!(page.stopped_unix_ms, None);
    }

    #[test]
    fn a_running_server_taken_off_the_list_stays_off_while_it_runs() {
        let mut book = Dashboard::default();
        book.see_servers("here", &[server("/repo", 3000)], 10);
        let id = book.listed()[0].1.id();
        book.remove(&id, 20).unwrap();
        book.see_servers("here", &[server("/repo", 3000)], 30);
        assert!(drawn(&book).is_empty());
        book.see_servers("here", &[], 40);
        book.see_servers("here", &[server("/repo", 3000)], 50);
        assert_eq!(drawn(&book).len(), 1);
    }

    #[test]
    fn a_page_whose_pin_is_taken_away_stands_where_it_would_or_leaves() {
        let mut book = Dashboard::default();
        book.see_pages([page("/repo/a.html", Some(10))]);
        let made = book.listed()[0].1.id();
        book.pin(&made, true).unwrap();
        let typed = book
            .add("here", address("https://example.com/board"), None, 20)
            .unwrap();
        book.pin(&made, false).unwrap();
        book.pin(&typed, false).unwrap();
        assert_eq!(drawn(&book), [(Group::Made, "/repo/a.html".into())]);
        assert!(book.get(&typed).is_none());
    }

    #[test]
    fn a_pinned_file_pointed_at_another_keeps_its_place_and_name() {
        let mut book = Dashboard::default();
        let first = book
            .add("here", file("/repo/a.html"), Some("하나"), 1)
            .unwrap();
        book.add("here", file("/repo/b.html"), None, 2).unwrap();
        book.see_pages([page("/repo/moved.html", Some(3))]);
        book.point(&first, "here", file("/repo/moved.html"), 4)
            .unwrap();
        assert_eq!(
            drawn(&book),
            [
                (Group::Pinned, "/repo/moved.html".into()),
                (Group::Pinned, "/repo/b.html".into())
            ]
        );
        assert_eq!(book.get(&first).unwrap().name.as_deref(), Some("하나"));
    }

    #[test]
    fn past_the_caps_the_oldest_unpinned_pages_and_pictures_go_first() {
        let mut book = Dashboard::default();
        book.see_pages(
            (0..PAGES_KEPT as u64).map(|n| page(&format!("/repo/{n}.html"), Some(n + 1))),
        );
        let oldest = book.get("page-1").unwrap().id();
        book.pin(&oldest, true).unwrap();
        for page in book.pages.clone() {
            book.keep_still(&page.id(), still(&page.id(), page.number))
                .unwrap();
        }
        assert!(book.see_pages([page("/repo/new.html", Some(9_000))]));
        assert_eq!(book.hold_caps(), (1, PAGES_KEPT - 1 - STILLS_KEPT));
        assert_eq!(book.pages.len(), PAGES_KEPT);
        assert!(book.get(&oldest).unwrap().still.is_some(), "pinned stays");
        assert!(book.get("page-2").is_none(), "the oldest unpinned went");
        assert_eq!(book.still_names().len(), STILLS_KEPT);
        // A View older than all of a full list is not taken in and let go
        // again at every look.
        assert!(!book.see_pages([page("/repo/1.html", Some(2))]));
        for n in 0..PINS_KEPT as u64 - 1 {
            book.add("here", address(&format!("https://e.com/{n}")), None, n)
                .unwrap();
        }
        assert_eq!(
            book.add("here", address("https://e.com/over"), None, 1),
            Err(DashboardError::PinLimit)
        );
    }

    #[test]
    fn what_a_tile_shows_of_an_address_leaves_out_what_may_be_a_secret() {
        for (url, shown) in [
            ("http://localhost:3000/", "localhost:3000"),
            (
                "https://me:pw@Board.example.com/a/b?token=abc#x",
                "Board.example.com/a/b",
            ),
            ("https://example.com?key=1", "example.com"),
        ] {
            assert_eq!(shown_address(url), shown);
        }
        let mut book = Dashboard::default();
        for url in [
            "file:///a.html",
            "javascript:1",
            "about:blank",
            "http://",
            "http://a:b/",
        ] {
            assert_eq!(
                book.add("here", address(url), None, 1),
                Err(DashboardError::Address),
                "{url}"
            );
        }
        assert_eq!(
            book.add("here", file("/repo/a.txt"), None, 1),
            Err(DashboardError::NotHtml)
        );
    }

    #[test]
    fn the_list_reads_back_as_it_was_saved() {
        let mut book = Dashboard::default();
        book.see_pages([page("/repo/a.html", Some(10))]);
        let id = book
            .add("here", address("https://example.com/"), Some("보드"), 20)
            .unwrap();
        book.keep_still(&id, still("a", 21)).unwrap();
        assert_eq!(decode(&encode(&book).unwrap()).unwrap(), book);
    }
}
