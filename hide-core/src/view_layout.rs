//! One Workspace's View areas (PRD S7 D-04, D-06, D-11, D-12): a binary tree
//! of splits whose leaves are areas, each holding an ordered strip of
//! displays, and the pure operations that focus, move, split, resize and
//! close them.
//!
//! A display shows one document, a file or a diff, and names it by what it
//! shows (path, kind, Changes group) so the tree survives a restart that
//! mints new editor tab ids. The runtime binds each display to the editor tab
//! that holds its document (`tab_id`, never stored); several displays may
//! bind one tab, which is how two areas show one buffer (D-03).
//!
//! A browser display (issue 155) shows a page instead: it has no document
//! and no tab, and names its page by the address it holds. The desktop host
//! draws the page; this tree only says where it sits.
//!
//! A card display (PRD lane-desk-pair-view D-13) shows one of Hide's own
//! cards, a pull request, a session's record or plan, a mission's map, a
//! project's worktrees, cost or what a worktree left, or a Hide AI branch:
//! no document and no page, only the card it names (`card`). A card is the
//! operator's, opened by a press, and sits on a desk like any other View.
//!
//! An external display (PRD outside-path-in-hide) shows a file outside every
//! checkout that the operator clicked in the desktop window. It holds no path:
//! only the desktop host's grant id, the file's name and its viewer kind. The
//! host reads the file for its own window; this tree only says where it sits,
//! and it is never stored.
//!
//! Nothing here knows the runtime. Every operation applies completely or
//! returns why it cannot and leaves the tree as it was, so one operator
//! action is one change (B18). The caps are the core's; the shell enforces
//! pixel minimums on top of them because only it has the geometry.

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// View areas one checkout's layout may hold at once.
pub const MAX_VIEW_AREAS: usize = 6;
/// Split nodes on the path from the root to any area.
pub const MAX_SPLIT_DEPTH: usize = 3;
/// Displays one checkout may hold at once; an open past it closes the view
/// looked at longest ago (PRD lane-files-checkout-views D-07).
pub const MAX_VIEW_DISPLAYS: usize = 32;
/// Sessions one View remembers as its openers; a further one forgets the
/// session that opened it longest ago (PRD session-files D-26).
pub const MAX_VIEW_OPENERS: usize = 8;
#[cfg(test)]
use crate::split_tree::successor;
use crate::split_tree::{AreaItem, TreeLimits};
/// The first child's share of a split; the bounds keep either side usable.
pub use crate::split_tree::{Edge, LayoutError, SplitAxis};
#[cfg(test)]
use crate::split_tree::{MAX_SPLIT_RATIO, MIN_SPLIT_RATIO};
#[cfg(test)]
pub type Area = crate::split_tree::Area<Display>;
pub type Node = crate::split_tree::Node<Display>;
#[cfg(test)]
pub type Split = crate::split_tree::Split<Display>;
pub type Layout = crate::split_tree::SplitTree<Display>;
/// The longest address a browser display holds, in bytes; the desktop host
/// drops a longer one too.
pub const MAX_BROWSER_URL_BYTES: usize = 8192;
/// A page title past this many characters is cut; a tab shows far fewer.
pub const MAX_BROWSER_TITLE_CHARS: usize = 512;
/// The page a browser display shows when it has nothing else to show.
pub const BLANK_PAGE: &str = "about:blank";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DisplayKind {
    File,
    Diff,
    /// A page the desktop host draws; `path` is empty and `url` names it.
    Browser,
    /// A file outside every checkout the desktop host granted its window;
    /// `path` is empty and `external` names it. Never stored.
    External,
    /// One of Hide's cards; `path` is empty and `card` names it (PRD
    /// lane-desk-pair-view D-13).
    Card,
}

impl DisplayKind {
    /// Whether the display shows a document the editor holds a tab for.
    pub const fn is_document(self) -> bool {
        matches!(self, Self::File | Self::Diff)
    }
}

/// What a View shows, which is all that makes two Views the same one: a
/// file by its path, a diff by its path and Changes group, a page by its
/// address and an outside file by its grant, since it carries no path. A
/// page that names no address yet is the same as no other View, so it is
/// named by its own id. Every list that counts a View once compares this.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shown<'a> {
    File(&'a str),
    Diff(&'a str, Option<bool>),
    Page(&'a str),
    External(&'a str),
    Card(&'a crate::model::DetailItem),
    Unnamed(&'a str),
}

impl<'a> Shown<'a> {
    pub fn of(
        id: &'a str,
        kind: DisplayKind,
        path: &'a str,
        committed: Option<bool>,
        url: Option<&'a str>,
        external: Option<&'a ExternalFile>,
        card: Option<&'a crate::model::DetailItem>,
    ) -> Self {
        match kind {
            DisplayKind::File => Self::File(path),
            DisplayKind::Diff => Self::Diff(path, committed),
            DisplayKind::Browser => url.map_or(Self::Unnamed(id), Self::Page),
            DisplayKind::External => {
                external.map_or(Self::Unnamed(id), |file| Self::External(&file.grant))
            }
            DisplayKind::Card => card.map_or(Self::Unnamed(id), Self::Card),
        }
    }
}

/// Whether a browser display may hold `url`: the web, a local file, or the
/// blank page, spelled on one line within the cap. The desktop host loads
/// only these too.
pub fn browser_address(url: &str) -> bool {
    if url.is_empty()
        || url.len() > MAX_BROWSER_URL_BYTES
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return false;
    }
    if url == BLANK_PAGE {
        return true;
    }
    let Some((scheme, rest)) = url.split_once(':') else {
        return false;
    };
    matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "file"
    ) && rest.starts_with("//")
        && rest.len() > 2
}

/// How a checkout's file opens, the one answer every open reads (operator
/// decision 2026-12-04): an HTML file as its page, at its `file:` address,
/// wherever it is opened, unless the open asks for its source; any other
/// file as its document (`None`).
pub fn page_of_file(path: &str, source: bool) -> Option<String> {
    (!source && hide_platform::path::is_html_file(path))
        .then(|| hide_platform::path::to_file_url(path, ""))
}

/// The HTML file a page shows, read from its `file:` address; `None` for a
/// web page and for a file that is not HTML.
pub fn file_of_page(url: &str) -> Option<String> {
    hide_platform::path::from_file_url(url)
        .map(|(path, _)| path)
        .filter(|path| hide_platform::path::is_html_file(path))
}

/// A page title as a browser display keeps it: one line, cut at the cap.
pub fn browser_title(title: &str) -> String {
    title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_BROWSER_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

/// The grant id the desktop host mints is 128 random bits in hex; anything
/// else is not one of its grants.
pub const EXTERNAL_GRANT_LEN: usize = 32;
/// A file name past this many characters is cut; a tab shows far fewer.
pub const MAX_EXTERNAL_NAME_CHARS: usize = 255;

/// Which viewer an external file opens in, decided by the desktop host when
/// it granted the file.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExternalKind {
    Text,
    Image,
    Pdf,
    Video,
    Html,
}

/// An outside file as the core knows it: the desktop host's grant and what
/// the tab shows. The path stays in the desktop host, and in hided's memory
/// for a file an agent opened.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ExternalFile {
    pub grant: String,
    pub name: String,
    pub kind: ExternalKind,
    /// An agent's own `hide file open` or `hide browser open` put it here,
    /// by the core's opener rule (an agent whose sessions it reads,
    /// `stamp_control_opener`), not only a link pressed in a terminal or a
    /// plain shell's open. Only such a file of this machine a
    /// phone and another machine's screen of it show (`browser_route_source`,
    /// `outside_grants`); a later click
    /// on the same file keeps it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agent_opened: bool,
}

impl ExternalFile {
    /// The file as an event names it, or why it is not one: a grant id of the
    /// host's shape and a one-line name that is not a path.
    pub fn admitted(grant: &str, name: &str, kind: ExternalKind) -> Result<Self, &'static str> {
        if !external_grant(grant) {
            return Err("An outside file is named by the desktop host's grant id");
        }
        let name: String = name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(MAX_EXTERNAL_NAME_CHARS)
            .collect::<String>()
            .trim()
            .to_owned();
        if name.is_empty() || name.contains(['/', '\\']) {
            return Err("An outside file's name is its file name alone");
        }
        Ok(Self {
            grant: grant.to_owned(),
            name,
            kind,
            agent_opened: false,
        })
    }

    /// The `file:` address another machine's screen knows this file's page
    /// by: its name alone under its grant's folder, which a route serves as
    /// its root (`OUTSIDE_PAGE_ROOT`), since its path stays in the desktop
    /// host that granted it. The screen's shell spells the same address
    /// (`outsidePageAddress` in `web/src/browserViews.ts`).
    pub fn page_address(&self) -> String {
        hide_platform::path::to_file_url(&format!("{OUTSIDE_PAGE_ROOT}{}", self.name), "")
    }
}

/// The folder an outside file's page is served from in another machine's
/// screen, standing for its grant's folder (`ExternalFile::page_address`).
pub const OUTSIDE_PAGE_ROOT: &str = "/";

/// Whether `grant` has the shape of a desktop host's grant id.
pub fn external_grant(grant: &str) -> bool {
    grant.len() == EXTERNAL_GRANT_LEN
        && grant
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Display {
    pub id: String,
    pub path: String,
    pub kind: DisplayKind,
    /// The Changes group a diff compares against; absent for a file.
    #[serde(default)]
    pub committed: Option<bool>,
    #[serde(default)]
    pub preview: bool,
    #[serde(default)]
    pub last_focused_unix_ms: u64,
    /// The editor tab holding this display's document, bound at runtime and
    /// never stored: a restart mints new tab ids.
    #[serde(skip)]
    pub tab_id: Option<String>,
    /// A browser display's address: the one its page last reported, or the
    /// one the operator last asked for. Absent for a file or a diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The title its page last reported; absent until it reports one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Raised each time the operator asks a browser display to load `url`,
    /// which is how the host tells a request from the page's own
    /// navigation. Never stored: a restart loads every page once anyway.
    #[serde(skip)]
    pub load: u64,
    /// The agent that last opened this View, absent for one the operator
    /// opened (PRD view-opener-feedback D-02, D-03).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opener: Option<crate::view_feedback::Opener>,
    /// Every session that opened this View, the one that did longest ago
    /// first: the View is in each of their Files strips (PRD session-files
    /// D-10, D-26). The mark above is the last of them, unless the operator's
    /// own address took it off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub openers: Vec<crate::view_feedback::Opener>,
    /// Whether the operator opened it, from the Explorer, ⌘K, the file tree,
    /// a new tab's address field or a caller Hide could not bind to a pane:
    /// such a View is in every session's strip (D-10).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub operator: bool,
    /// The layout stamp of the last open of a session in `openers`, the same
    /// session's again included: a pane's `N views` lists its Views newest
    /// first by it. 0 for a View stored before opens were stamped.
    #[serde(default)]
    pub opened_stamp: u64,
    /// When an agent last opened it, by the wall clock (PRD Hide Bot 2
    /// B51): what a bot room's 개요 says beside the session that opened it.
    /// Absent for a View only the operator opened, and on one stored before
    /// this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_opened_unix_ms: Option<u64>,
    /// What an agent opened here that the operator has not looked at yet
    /// (PRD unseen-agent-views D-07, D-19); absent once they have, and on a
    /// View stored before this was kept (D-27).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::view_feedback::unseen_or_unreadable"
    )]
    pub unseen: Option<crate::view_feedback::Unseen>,
    /// An external display's grant, name and viewer; absent for every other
    /// kind. A stored file never carries one (`workspace_views::save`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external: Option<ExternalFile>,
    /// A card display's card; absent for every other kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<crate::model::DetailItem>,
    /// The terminal of a pane with no agent whose link the operator pressed
    /// to open this (PRD lane-desk-pair-view D-54), or, on a session's tab,
    /// of the pane it was opened beside: the View is that pane's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_terminal: Option<crate::view_feedback::LinkTerminal>,
    /// The checkout a View on Desk's desk shows a file of, or a page of
    /// loads from (PRD desk-own-desk D-10): Desk's desk holds Views of every
    /// project and device, so each names its own. Absent on a Workspace's
    /// View, whose checkout is its Workspace, on a card, and on a page Desk
    /// opened itself, which loads on the core's machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<ViewOrigin>,
}

/// The checkout a View of Desk's desk reads its file from: its machine and
/// its folder, the two that key a Workspace.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct ViewOrigin {
    pub device_id: String,
    pub path: String,
}

impl ViewOrigin {
    /// The origin as the runtime keys a Workspace: its device and folder.
    pub fn key(&self) -> (String, String) {
        (self.device_id.clone(), self.path.clone())
    }
}

impl Display {
    /// Whether this is the card an automation's run keeps first on its desk
    /// (`DetailItem::AutomationRun`): fixed there, never closed, moved off
    /// the desk, shelved or stored.
    pub fn is_run_summary(&self) -> bool {
        matches!(
            self.card,
            Some(crate::model::DetailItem::AutomationRun { .. })
        )
    }

    /// Whether this is a card that lives only as long as what it stands
    /// beside, so it is never written to the stored file and leaves with its
    /// desk: a run's summary, which the core places again, and a session's
    /// tab, which one press opens again and which stands beside a pane a
    /// restart may not bring back.
    pub fn is_passing_card(&self) -> bool {
        self.is_run_summary() || matches!(self.card, Some(crate::model::DetailItem::Session { .. }))
    }

    /// A shell-owned new-tab page; no native page exists until navigation.
    pub fn is_new_tab(&self) -> bool {
        self.kind == DisplayKind::Browser && self.url.is_none()
    }

    /// Records `opener` as the session that opened this View last, at the
    /// layout's `stamp`: its mark, and one of the sessions whose strip shows
    /// it (D-26).
    pub fn opened_by(&mut self, opener: crate::view_feedback::Opener, stamp: u64) {
        self.opened_stamp = stamp;
        // One session once: its terminal, or its native session found again
        // in another pane (D-10).
        self.openers.retain(|known| {
            !(known.device_id == opener.device_id
                && (known.terminal_id == opener.terminal_id
                    || (known.session.is_some() && known.session == opener.session)))
        });
        if self.openers.len() >= MAX_VIEW_OPENERS {
            self.openers.remove(0);
        }
        self.openers.push(opener.clone());
        self.opener = Some(opener);
        // The last open names the owner: an agent's takes it from a pane's
        // link (D-54).
        self.link_terminal = None;
    }

    /// The View shows something else now, opened by whoever opens it.
    pub fn forget_openers(&mut self) {
        self.opener = None;
        self.openers.clear();
        self.operator = false;
        self.unseen = None;
        self.link_terminal = None;
    }

    /// Records who opened this View now, at the layout's `stamp`: an agent
    /// as `opened_by` does; the operator's own open, which leaves any
    /// agent's mark (session-files D-10); or a pane's link, which is the
    /// operator's open too and makes the View that pane's newest: the last
    /// open names the owner, so it takes the View from the agent that opened
    /// it before, whose session still counts it among its own (`openers`,
    /// D-54). Whether anything changed.
    pub fn opened_as(&mut self, by: crate::view_feedback::OpenedBy, stamp: u64) -> bool {
        use crate::view_feedback::OpenedBy;
        match by {
            OpenedBy::Agent(opener) => {
                self.opened_by(*opener, stamp);
                true
            }
            OpenedBy::Operator => !std::mem::replace(&mut self.operator, true),
            OpenedBy::Terminal(terminal) => {
                // The operator opened it, so it is no longer theirs to look at.
                self.opener = None;
                self.unseen = None;
                self.operator = true;
                self.opened_stamp = stamp;
                self.link_terminal = Some(terminal);
                true
            }
        }
    }

    /// What this display shows, as every list that counts it once compares.
    pub fn shown(&self) -> Shown<'_> {
        Shown::of(
            &self.id,
            self.kind,
            &self.path,
            self.committed,
            self.url.as_deref(),
            self.external.as_ref(),
            self.card.as_ref(),
        )
    }

    /// Whether this display shows the document named by `path`, `kind` and,
    /// for a diff, its Changes group. A browser display shows no document.
    pub fn shows(&self, path: &str, kind: DisplayKind, committed: Option<bool>) -> bool {
        self.kind.is_document()
            && self.path == path
            && self.kind == kind
            && (kind == DisplayKind::File || self.committed == committed)
    }

    /// `shows` for a View of the checkout `origin` names: a View of Desk's
    /// desk shows a file of its own checkout only, and `None` asks of a
    /// Workspace's View, which has no origin of its own.
    pub fn shows_from(
        &self,
        origin: Option<&ViewOrigin>,
        path: &str,
        kind: DisplayKind,
        committed: Option<bool>,
    ) -> bool {
        self.origin.as_ref() == origin && self.shows(path, kind, committed)
    }
}

/// The longest page or file name a [`KeptView`] keeps; a row shows far fewer.
pub const KEPT_LABEL_LIMIT: usize = 256;

/// What a View was when something linked it, so a row keeps it after the
/// View closes and opens it again from here: a decision's link on a mission
/// (`missions::ViewLink::kept`) and a result of an automation's run
/// (`automations::RunResult`) are the same record, its kind, name and
/// address. The address limit is the owner's: what it is willing to keep.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
pub struct KeptView {
    pub kind: DisplayKind,
    pub label: String,
    /// A file's or a diff's path, or a page's address.
    pub address: String,
    /// The Changes group a diff compares against.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub committed: bool,
    /// The agent that had it open when it was linked, which the View opened
    /// again is stamped with, so it is listed in that agent's 볼 것 as
    /// before; none for the operator's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opener: Option<crate::view_feedback::Opener>,
}

/// A short stable name for `text`: the first eight bytes of its SHA-256 in
/// hex, which a row asks for its View by (a mission's link, a run's result).
pub fn short_token(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

impl KeptView {
    /// Whether `other` kept the same View: the same kind and address, and
    /// for a diff the same Changes group.
    pub fn same_view(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.address == other.address
            && self.committed == other.committed
    }

    /// The name a row asks for this View by, stable while its list moves.
    pub fn token(&self) -> String {
        short_token(&format!(
            "{:?}\0{}\0{}",
            self.kind, self.address, self.committed
        ))
    }

    /// What `display`, titled `label`, can be opened again from; none for
    /// an outside file, which no address names, a card, or an address past
    /// `address_limit` bytes.
    pub fn of(display: &Display, label: String, address_limit: usize) -> Option<Self> {
        let address = match display.kind {
            DisplayKind::File | DisplayKind::Diff => display.path.clone(),
            DisplayKind::Browser => display.url.clone()?,
            // A card names no View to open again: its owner's own screen does.
            DisplayKind::External | DisplayKind::Card => return None,
        };
        if address.is_empty() || address.len() > address_limit {
            return None;
        }
        Some(Self {
            kind: display.kind,
            label: label.chars().take(KEPT_LABEL_LIMIT).collect(),
            address,
            committed: display.committed.unwrap_or(false),
            opener: display.opener.clone(),
        })
    }

    /// Whether `display` shows what this kept: the same document, or the
    /// same page address.
    pub fn shown_by(&self, display: &Display) -> bool {
        match self.kind {
            DisplayKind::Browser => {
                display.kind == DisplayKind::Browser
                    && display.url.as_deref() == Some(self.address.as_str())
            }
            DisplayKind::File | DisplayKind::Diff => {
                display.shows(&self.address, self.kind, Some(self.committed))
            }
            DisplayKind::External | DisplayKind::Card => false,
        }
    }
}

impl AreaItem for Display {
    const LIMITS: TreeLimits = TreeLimits {
        areas: MAX_VIEW_AREAS,
        depth: MAX_SPLIT_DEPTH,
        items: MAX_VIEW_DISPLAYS,
    };
    const MINTED_IDENTITY: bool = true;
    fn id(&self) -> &str {
        &self.id
    }
    fn id_mut(&mut self) -> &mut String {
        &mut self.id
    }
    fn focus_stamp(&self) -> u64 {
        self.last_focused_unix_ms
    }
    fn set_focus_stamp(&mut self, stamp: u64) {
        self.last_focused_unix_ms = stamp;
    }
    fn keep_open(&mut self) {
        self.preview = false;
    }
    fn same_content(&self, other: &Self) -> bool {
        self.shows(&other.path, other.kind, other.committed)
    }
    fn pinned(&self) -> bool {
        self.is_run_summary()
    }
    fn repair_area(items: &mut [Self], active: Option<&str>, notes: &mut Vec<String>) {
        let mut groups = 0;
        let mut addresses = 0;
        let mut unreadable = 0;
        for display in items.iter_mut() {
            // A seen record that does not read is unseen, never seen
            // (PRD unseen-agent-views D-12, B18).
            if let Some(unseen) = display.unseen.as_mut().filter(|unseen| unseen.unreadable) {
                unseen.unreadable = false;
                unreadable += 1;
            }
            // A View stored before Views belonged to sessions goes to the
            // session its mark names, else to the operator (PRD
            // session-files D-29). Expected once per View, so no note.
            if display.openers.is_empty() && !display.operator {
                match display.opener.clone() {
                    Some(opener) => display.openers.push(opener),
                    None => display.operator = true,
                }
            }
            // A diff shows one Changes group, the working one unless
            // stored otherwise, and a file none: a diff stored
            // without its group would never find its tab again.
            let group = match display.kind {
                DisplayKind::Diff => Some(display.committed.unwrap_or(false)),
                DisplayKind::File
                | DisplayKind::Browser
                | DisplayKind::External
                | DisplayKind::Card => None,
            };
            if display.committed != group {
                display.committed = group;
                groups += 1;
            }
            // A page has an address it may load and no path; a
            // document has neither address nor title.
            if display.kind == DisplayKind::Browser {
                let valid = display.url.as_deref().is_none_or(browser_address);
                let title = display
                    .title
                    .as_deref()
                    .map(browser_title)
                    .filter(|title| !title.is_empty());
                if !valid || !display.path.is_empty() || display.preview || title != display.title {
                    if !valid {
                        display.url = Some(BLANK_PAGE.to_owned());
                    }
                    display.path.clear();
                    display.preview = false;
                    display.title = title;
                    addresses += 1;
                }
            } else if display.url.is_some() || display.title.is_some() {
                display.url = None;
                display.title = None;
                addresses += 1;
            }
            // Only an external display names a grant, and it names nothing
            // else; the runtime drops one whose grant is gone.
            if (display.kind == DisplayKind::External) != display.external.is_some()
                || (display.kind == DisplayKind::External
                    && (!display.path.is_empty() || display.preview))
            {
                if display.kind != DisplayKind::External {
                    display.external = None;
                }
                display.path.clear();
                display.preview = false;
                addresses += 1;
            }
            // Only a card display names a card, and it names nothing else;
            // the load drops one with no card (`workspace_views::settle`).
            if display.kind != DisplayKind::Card {
                if display.card.take().is_some() {
                    addresses += 1;
                }
            } else if display.card.is_none() || !display.path.is_empty() || display.preview {
                display.path.clear();
                display.preview = false;
                addresses += 1;
            }
        }
        if groups > 0 {
            notes.push(format!(
                "{groups} views had a Changes group that did not fit their kind"
            ));
        }
        if addresses > 0 {
            notes.push(format!(
                "{addresses} views had an address or path that did not fit their kind"
            ));
        }
        if unreadable > 0 {
            notes.push(format!(
                "{unreadable} views had a seen record that did not read and are unseen"
            ));
        }
        let keep = items
            .iter()
            .find(|item| item.preview && active == Some(item.id.as_str()))
            .or_else(|| items.iter().find(|item| item.preview))
            .map(|item| item.id.clone());
        let mut previews = 0;
        for item in items {
            if item.preview && Some(&item.id) != keep.as_ref() {
                item.preview = false;
                previews += 1;
            }
        }
        if previews > 0 {
            notes.push(format!("{previews} extra preview views were kept open"));
        }
    }
}

impl LayoutError {
    /// The stable error kind the shell matches a refusal by.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::UnknownDisplay(_) => "view_layout.unknown_display",
            Self::UnknownArea(_) => "view_layout.unknown_area",
            Self::UnknownSplit(_) => "view_layout.unknown_split",
            Self::AreaLimit | Self::DepthLimit => "view_layout.limit",
            Self::DisplayLimit => "view_layout.display_limit",
            Self::NothingToSplit => "view_layout.nothing_to_split",
            Self::InvalidRatio => "view_layout.invalid_ratio",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::UnknownDisplay(id) => format!("View {id} is not open in this Workspace"),
            Self::UnknownArea(id) => format!("View area {id} is not in this Workspace"),
            Self::UnknownSplit(id) => format!("Divider {id} is not in this Workspace"),
            Self::AreaLimit => format!(
                "This Workspace already has {MAX_VIEW_AREAS} view areas. Close a view to split again."
            ),
            Self::DepthLimit => format!(
                "This view area is already split {MAX_SPLIT_DEPTH} levels deep. Split another area instead."
            ),
            Self::DisplayLimit => format!(
                "This Workspace has {MAX_VIEW_DISPLAYS} views open. Close a view to open another."
            ),
            Self::NothingToSplit => {
                "This view is the only one in its area, so splitting it there would change nothing"
                    .to_owned()
            }
            Self::InvalidRatio => "A view area's share must be a number".to_owned(),
        }
    }
}

impl Layout {
    /// A new display with a fresh id, not yet in any area.
    pub fn new_display(
        &mut self,
        path: &str,
        kind: DisplayKind,
        committed: Option<bool>,
        preview: bool,
    ) -> Display {
        Display {
            id: self.mint('d'),
            path: path.to_owned(),
            kind,
            committed: (kind == DisplayKind::Diff).then_some(committed.unwrap_or(false)),
            preview,
            last_focused_unix_ms: 0,
            tab_id: None,
            url: None,
            title: None,
            load: 0,
            opener: None,
            openers: Vec::new(),
            operator: false,
            opened_stamp: 0,
            agent_opened_unix_ms: None,
            unseen: None,
            external: None,
            card: None,
            link_terminal: None,
            origin: None,
        }
    }

    /// A new browser display for `url` with a fresh id, not yet in any area.
    /// It is never a preview: a page is opened on purpose.
    pub fn new_browser_display(&mut self, url: &str, load: u64) -> Display {
        Display {
            url: (!url.is_empty()).then(|| url.to_owned()),
            load,
            ..self.new_display("", DisplayKind::Browser, None, false)
        }
    }

    /// A new external display for `file` with a fresh id, not yet in any
    /// area. Like a page, it is opened on purpose and never a preview.
    pub fn new_external_display(&mut self, file: ExternalFile, load: u64) -> Display {
        Display {
            external: Some(file),
            load,
            ..self.new_display("", DisplayKind::External, None, false)
        }
    }

    /// A new card display for `card` with a fresh id, not yet in any area.
    /// A card is opened by a press, never a preview, and is the operator's.
    pub fn new_card_display(&mut self, card: crate::model::DetailItem) -> Display {
        Display {
            card: Some(card),
            operator: true,
            ..self.new_display("", DisplayKind::Card, None, false)
        }
    }

    /// Takes every passing card out (`Display::is_passing_card`), as the
    /// stored file wants the tree. Returns how many went.
    pub fn remove_passing_cards(&mut self) -> usize {
        let gone: Vec<String> = self
            .displays()
            .filter(|display| display.is_passing_card())
            .map(|display| display.id.clone())
            .collect();
        for id in &gone {
            self.remove(id);
        }
        gone.len()
    }

    /// Whether the desk holds a View other than a run's summary card.
    pub fn holds_views_beyond_run_summary(&self) -> bool {
        self.displays().any(|display| !display.is_run_summary())
    }

    /// Takes every external display out, as the stored file and a host that
    /// lost its grants want the tree. Returns how many went.
    pub fn remove_external(&mut self, keep: impl Fn(&ExternalFile) -> bool) -> usize {
        let gone: Vec<String> = self
            .displays()
            .filter(|display| {
                display.kind == DisplayKind::External
                    && !display.external.as_ref().is_some_and(&keep)
            })
            .map(|display| display.id.clone())
            .collect();
        for id in &gone {
            self.remove(id);
        }
        gone.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A layout whose root area holds `names`, in order.
    fn with_files(names: &[&str]) -> Layout {
        let mut layout = Layout::default();
        for name in names {
            let display =
                layout.new_display(&format!("/repo/{name}"), DisplayKind::File, None, false);
            layout.insert("a1", display, 0).unwrap();
        }
        layout
    }

    fn id(layout: &Layout, name: &str) -> String {
        layout
            .displays()
            .find(|display| display.path == format!("/repo/{name}"))
            .unwrap()
            .id
            .clone()
    }

    fn area_of(layout: &Layout, name: &str) -> String {
        layout.area_of(&id(layout, name)).unwrap().id.clone()
    }

    fn names(layout: &Layout) -> Vec<Vec<String>> {
        layout
            .areas()
            .iter()
            .map(|area| {
                area.displays
                    .iter()
                    .map(|display| display.path.trim_start_matches("/repo/").to_owned())
                    .collect()
            })
            .collect()
    }

    fn split(layout: &mut Layout, name: &str, target: &str, edge: Edge) -> String {
        let display = id(layout, name);
        layout.split(&display, target, edge, 1).unwrap()
    }

    /// A bookmark restore shows a display in its area and leaves the area in
    /// use where it was.
    #[test]
    fn showing_a_display_fronts_it_without_moving_the_area_in_use() {
        let mut layout = with_files(&["a", "b", "c"]);
        let right = split(&mut layout, "c", "a1", Edge::Right);
        assert_eq!(layout.active_area, right);
        let a = id(&layout, "a");
        let b = id(&layout, "b");
        assert_eq!(
            layout.area("a1").unwrap().active.as_deref(),
            Some(b.as_str())
        );

        assert_eq!(layout.show(&a, 9), Ok(true));
        assert_eq!(
            layout.area("a1").unwrap().active.as_deref(),
            Some(a.as_str())
        );
        assert_eq!(layout.active_area, right, "the keyboard's area stays");
        assert_eq!(layout.show(&a, 10), Ok(false));
        assert_eq!(
            layout.show("nope", 11),
            Err(LayoutError::UnknownDisplay("nope".to_owned()))
        );
    }

    #[test]
    fn a_split_past_the_area_cap_is_refused_and_changes_nothing() {
        let mut layout = with_files(&["a", "b", "c", "d", "e", "f", "g"]);
        let b = split(&mut layout, "b", "a1", Edge::Right);
        split(&mut layout, "c", "a1", Edge::Down);
        split(&mut layout, "d", &b, Edge::Down);
        split(&mut layout, "e", "a1", Edge::Right);
        split(&mut layout, "f", &b, Edge::Right);
        assert_eq!(layout.area_count(), MAX_VIEW_AREAS);
        assert_eq!(layout.depth(), MAX_SPLIT_DEPTH);

        let before = layout.clone();
        let shallow = area_of(&layout, "c");
        assert_eq!(
            layout.split(&id(&layout, "g"), &shallow, Edge::Right, 2),
            Err(LayoutError::AreaLimit)
        );
        assert_eq!(layout, before);
    }

    /// B19: the 33rd display fits, and every way of adding one more is
    /// refused and changes nothing, whichever path asked.
    #[test]
    fn every_way_of_adding_a_display_past_the_cap_is_refused() {
        let names: Vec<String> = (1..MAX_VIEW_DISPLAYS).map(|n| format!("f{n}")).collect();
        let mut layout = with_files(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let last = layout.new_display("/repo/last", DisplayKind::File, None, false);
        layout.insert("a1", last, 1).unwrap();
        assert_eq!(layout.display_count(), MAX_VIEW_DISPLAYS);

        let before = layout.clone();
        let mut scratch = layout.clone();
        let mut extra = || scratch.new_display("/repo/x", DisplayKind::File, None, false);
        assert_eq!(
            layout.insert("a1", extra(), 2),
            Err(LayoutError::DisplayLimit)
        );
        assert_eq!(layout.append("a1", extra()), Err(LayoutError::DisplayLimit));
        assert_eq!(
            layout.split_new("a1", Edge::Right, extra(), 2),
            Err(LayoutError::DisplayLimit)
        );
        assert_eq!(layout, before);
    }

    #[test]
    fn a_split_past_the_depth_cap_is_refused_and_changes_nothing() {
        // `a` stays behind in the root area, so no area collapses below.
        let mut layout = with_files(&["a", "b", "c", "d", "e"]);
        let b = split(&mut layout, "b", "a1", Edge::Right);
        let c = split(&mut layout, "c", &b, Edge::Down);
        let d = split(&mut layout, "d", &c, Edge::Right);
        assert_eq!(layout.depth(), MAX_SPLIT_DEPTH, "the cap itself fits");
        assert!(layout.area_count() < MAX_VIEW_AREAS);

        let before = layout.clone();
        assert_eq!(
            layout.split(&id(&layout, "e"), &d, Edge::Down, 2),
            Err(LayoutError::DepthLimit)
        );
        assert_eq!(layout, before);
    }

    #[test]
    fn splitting_an_areas_only_display_into_that_area_is_refused() {
        let mut layout = with_files(&["a"]);
        let before = layout.clone();
        assert_eq!(
            layout.split(&id(&layout, "a"), "a1", Edge::Right, 1),
            Err(LayoutError::NothingToSplit)
        );
        assert_eq!(layout, before);
    }

    #[test]
    fn moving_an_areas_last_display_away_collapses_it_and_the_neighbour_takes_the_space() {
        let mut layout = with_files(&["a", "b"]);
        let fresh = split(&mut layout, "b", "a1", Edge::Right);
        assert_eq!(names(&layout), vec![vec!["a"], vec!["b"]]);
        assert_eq!(layout.active_area, fresh);

        let b = id(&layout, "b");
        assert!(layout.move_display(&b, "a1", 0, 2).unwrap());
        assert_eq!(names(&layout), vec![vec!["b", "a"]]);
        assert!(matches!(layout.root, Node::Area(ref area) if area.id == "a1"));
        assert_eq!(layout.active_area, "a1");
        assert_eq!(layout.area("a1").unwrap().active, Some(b.clone()));
        assert!(
            !layout.move_display(&b, "a1", 0, 3).unwrap(),
            "the same move again is the state already reached"
        );
    }

    #[test]
    fn a_view_moved_onto_its_twin_lands_at_the_index_and_the_same_move_again_changes_nothing() {
        // [left of the twin, right of the twin, the twin first in its area]
        for (files, index, expected) in [
            (["x", "a", "y"], 1, 1),
            (["x", "y", "a"], 0, 0),
            (["a", "x", "y"], 1, 1),
        ] {
            let mut layout = with_files(&files);
            let kept = id(&layout, "a");
            let second = layout.new_display("/repo/a", DisplayKind::File, None, false);
            let moved = second.id.clone();
            layout.split_new("a1", Edge::Right, second, 1).unwrap();

            assert!(layout.move_display(&moved, "a1", index, 2).unwrap());
            let area = layout.area("a1").unwrap();
            let ids: Vec<&str> = area
                .displays
                .iter()
                .map(|display| display.id.as_str())
                .collect();
            assert_eq!(ids.len(), 3, "{files:?}: the twin gives way");
            assert_eq!(ids[expected], moved, "{files:?}: the view lands at {index}");
            assert!(!ids.contains(&kept.as_str()), "{files:?}");
            let after = layout.clone();
            assert!(
                !layout.move_display(&moved, "a1", index, 3).unwrap(),
                "{files:?}: the same move again is the state already reached"
            );
            assert_eq!(layout, after, "{files:?}");
        }
    }

    #[test]
    fn the_root_area_stays_when_its_last_display_closes() {
        let mut layout = with_files(&["a"]);
        layout.remove(&id(&layout, "a")).unwrap();
        assert_eq!(layout.area_count(), 1);
        let root = layout.area("a1").expect("the root area stays");
        assert!(root.displays.is_empty());
        assert_eq!(root.active, None);
        assert_eq!(layout.active_area, "a1");
    }

    #[test]
    fn a_ratio_is_clamped_into_bounds_and_a_non_number_is_refused() {
        let mut layout = with_files(&["a", "b"]);
        split(&mut layout, "b", "a1", Edge::Down);
        let Node::Split(root) = &layout.root else {
            panic!("a split root")
        };
        let split_id = root.id.clone();
        let ratio = |layout: &Layout| match &layout.root {
            Node::Split(split) => split.ratio,
            Node::Area(_) => panic!("a split root"),
        };
        assert!(layout.resize(&split_id, 0.01).unwrap());
        assert_eq!(ratio(&layout), MIN_SPLIT_RATIO);
        assert!(
            !layout.resize(&split_id, 0.0).unwrap(),
            "same clamped value"
        );
        layout.resize(&split_id, 0.99).unwrap();
        assert_eq!(ratio(&layout), MAX_SPLIT_RATIO);
        assert_eq!(
            layout.resize(&split_id, f32::NAN),
            Err(LayoutError::InvalidRatio)
        );
        assert_eq!(ratio(&layout), MAX_SPLIT_RATIO);
        assert_eq!(
            layout.resize("s404", 0.5),
            Err(LayoutError::UnknownSplit("s404".to_owned()))
        );
    }

    #[test]
    fn a_neighbour_is_found_across_the_nearest_split_along_each_direction() {
        // a | (b over (c | d)): a left, b top right, c and d bottom right.
        let mut layout = with_files(&["a", "b", "c", "d"]);
        let b = split(&mut layout, "b", "a1", Edge::Right);
        let c = split(&mut layout, "c", &b, Edge::Down);
        let d = split(&mut layout, "d", &c, Edge::Right);
        assert_eq!(
            names(&layout),
            vec![vec!["a"], vec!["b"], vec!["c"], vec!["d"]]
        );
        assert_eq!(layout.neighbour("a1", Edge::Right), Some(b.clone()));
        assert_eq!(layout.neighbour("a1", Edge::Left), None);
        assert_eq!(layout.neighbour(&c, Edge::Left), Some("a1".to_owned()));
        assert_eq!(layout.neighbour(&c, Edge::Right), Some(d.clone()));
        assert_eq!(layout.neighbour(&b, Edge::Down), Some(c.clone()));
        assert_eq!(layout.neighbour(&d, Edge::Up), Some(b.clone()));
        assert_eq!(layout.neighbour(&b, Edge::Up), None);
    }

    /// A crafted file can hold ids and focus stamps at the top of their
    /// numbers, where minting the next one overflows: loading renumbers
    /// them and keeps what the area shows and which view was focused last.
    #[test]
    fn a_tree_at_the_top_of_its_numbers_is_renumbered_on_load() {
        let mut layout = with_files(&["a", "b"]);
        let b = id(&layout, "b");
        for display in layout.displays_mut() {
            let last = display.id == b;
            display.last_focused_unix_ms = if last { u64::MAX } else { u64::MAX - 1 };
            if last {
                display.id = format!("d{}", u64::MAX);
            }
        }
        layout.area_mut("a1").unwrap().active = Some(format!("d{}", u64::MAX));
        layout.next_id = u64::MAX;

        let notes = layout.repair();

        assert_eq!(notes.len(), 2, "{notes:?}");
        assert_eq!(names(&layout), vec![vec!["a", "b"]]);
        let area = layout.active_area();
        assert_eq!(area.active, Some(id(&layout, "b")));
        let shown = successor(&area.displays, 0).unwrap();
        assert_eq!(shown, id(&layout, "b"), "b stays the one focused last");
        let area_id = area.id.clone();
        let fresh = layout.new_display("/repo/c", DisplayKind::File, None, false);
        assert!(layout.displays().all(|display| display.id != fresh.id));
        let stamp = layout.next_stamp(1_700_000_000_000);
        layout.insert(&area_id, fresh, stamp).unwrap();
        assert_eq!(names(&layout), vec![vec!["a", "b", "c"]]);
        assert!(
            layout.clone().repair().is_empty(),
            "a repaired tree is stable"
        );
    }

    /// A crafted file can hold thousands of empty areas: loading drops them
    /// in one pass over the tree and says so in one line.
    #[test]
    fn thousands_of_empty_areas_are_dropped_with_one_note() {
        fn empties(depth: u32, next: &mut u64) -> Node {
            *next += 1;
            if depth == 0 {
                return Node::Area(Area::empty(format!("a{next}")));
            }
            let id = format!("s{next}");
            Node::Split(Split {
                id,
                axis: SplitAxis::Row,
                ratio: 0.5,
                first: Box::new(empties(depth - 1, next)),
                second: Box::new(empties(depth - 1, next)),
            })
        }
        let mut layout = with_files(&["a"]);
        let mut next = layout.next_id;
        let second = empties(12, &mut next);
        layout.root = Node::Split(Split {
            id: format!("s{}", next + 1),
            axis: SplitAxis::Row,
            ratio: 0.5,
            first: Box::new(layout.root.clone()),
            second: Box::new(second),
        });
        layout.next_id = next + 2;

        let notes = layout.repair();

        assert_eq!(names(&layout), vec![vec!["a"]]);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("4096"), "{notes:?}");
    }

    #[test]
    fn repair_restores_the_invariants_of_a_damaged_tree() {
        let mut layout = with_files(&["a", "b", "c"]);
        let fresh = split(&mut layout, "c", "a1", Edge::Right);
        for display in layout.displays_mut() {
            display.preview = true;
        }
        layout.area_mut("a1").unwrap().active = Some("d404".to_owned());
        layout.area_mut(&fresh).unwrap().displays.clear();
        layout.active_area = "a404".to_owned();
        layout.next_id = 1;

        let notes = layout.repair();

        assert!(!notes.is_empty());
        assert_eq!(names(&layout), vec![vec!["a", "b"]]);
        let root = layout.area("a1").unwrap();
        assert!(root.active.is_some());
        assert_eq!(
            root.displays
                .iter()
                .filter(|display| display.preview)
                .count(),
            1
        );
        assert_eq!(layout.active_area, "a1");
        let minted = layout
            .new_display("/repo/e", DisplayKind::File, None, false)
            .id;
        assert!(
            layout.displays().all(|display| display.id != minted),
            "an id already stored is never minted again"
        );
        assert!(
            layout.clone().repair().is_empty(),
            "a repaired tree is stable"
        );
    }

    /// A page is not a document: a browser display never stands for a file
    /// or another page, so a move never takes one out as a twin, and a
    /// stored one keeps its address and title but no load stamp.
    #[test]
    fn a_browser_display_is_named_by_its_address_and_never_a_twin() {
        let mut layout = with_files(&["a"]);
        let first = layout.new_browser_display("https://a.test/", 7);
        let first_id = first.id.clone();
        layout.insert("a1", first, 1).unwrap();
        let second = layout.new_browser_display("https://a.test/", 8);
        let fresh = layout.split_new("a1", Edge::Right, second, 2).unwrap();
        assert!(
            !layout
                .display(&first_id)
                .unwrap()
                .shows("", DisplayKind::Browser, None)
        );
        assert!(layout.move_display(&first_id, &fresh, 0, 3).unwrap());
        assert_eq!(
            layout.area(&fresh).unwrap().displays.len(),
            2,
            "both pages stay"
        );

        let mut stored = layout.clone();
        stored.display_mut(&first_id).unwrap().title = Some("A page".to_owned());
        let text = serde_json::to_string(&stored).unwrap();
        let back: Layout = serde_json::from_str(&text).unwrap();
        let page = back.display(&first_id).unwrap();
        assert_eq!(
            (
                page.kind,
                page.url.as_deref(),
                page.title.as_deref(),
                page.load
            ),
            (
                DisplayKind::Browser,
                Some("https://a.test/"),
                Some("A page"),
                0
            )
        );
        assert!(
            !text.contains("\"url\":null"),
            "a document stores no address: {text}"
        );
    }

    #[test]
    fn a_browser_display_holds_only_an_address_a_page_may_load() {
        for url in [
            "https://a.test/x?y#z",
            "http://localhost:3000",
            "file:///Users/example/a.html",
            "about:blank",
        ] {
            assert!(browser_address(url), "{url}");
        }
        let long = format!("https://a.test/{}", "x".repeat(MAX_BROWSER_URL_BYTES));
        for url in [
            "",
            "javascript:alert(1)",
            "data:text/html,x",
            "about:config",
            "https://",
            "https://a b",
            "https://a\nb",
            "a.test",
            long.as_str(),
        ] {
            assert!(!browser_address(url), "{url}");
        }
        assert_eq!(browser_title(" A\ttab\n "), "A tab");
        assert_eq!(
            browser_title(&"가".repeat(600)).chars().count(),
            MAX_BROWSER_TITLE_CHARS
        );
    }

    /// A stored page with an address it may not load shows the blank page;
    /// a document that carries an address, or a page a path, loses it.
    #[test]
    fn repair_keeps_addresses_to_pages() {
        let mut layout = with_files(&["a"]);
        let mut page = layout.new_browser_display("https://a.test/", 0);
        page.url = Some("javascript:alert(1)".to_owned());
        page.path = "/repo/x".to_owned();
        page.preview = true;
        let page_id = page.id.clone();
        layout.insert("a1", page, 1).unwrap();
        let file = id(&layout, "a");
        layout.display_mut(&file).unwrap().url = Some("https://a.test/".to_owned());

        let notes = layout.repair();
        assert!(
            notes
                .iter()
                .any(|note| note.starts_with("2 views had an address")),
            "{notes:?}"
        );
        let page = layout.display(&page_id).unwrap();
        assert_eq!(
            (page.url.as_deref(), page.path.as_str(), page.preview),
            (Some(BLANK_PAGE), "", false)
        );
        assert_eq!(layout.display(&file).unwrap().url, None);
        assert!(layout.repair().is_empty(), "a repaired tree needs nothing");
    }

    /// PRD unseen-agent-views B18, B33: a stored seen record that does not
    /// read leaves its View unseen and the repair says so; a View stored
    /// before the record was kept reads as seen.
    #[test]
    fn a_seen_record_that_does_not_read_is_unseen_and_a_missing_one_is_seen() {
        let mut layout = with_files(&["broken", "kept", "older"]);
        layout.display_mut(&id(&layout, "kept")).unwrap().unseen =
            Some(crate::view_feedback::Unseen::opened(7, None));
        let broken = id(&layout, "broken");
        layout.display_mut(&broken).unwrap().unseen =
            Some(crate::view_feedback::Unseen::opened(5, None));
        let stored = serde_json::to_string(&layout)
            .unwrap()
            .replace(r#"{"opened_unix_ms":5}"#, r#""not a record""#);
        let mut read: Layout = serde_json::from_str(&stored).unwrap();

        let notes = read.repair();
        assert_eq!(
            notes,
            ["1 views had a seen record that did not read and are unseen"]
        );
        assert!(read.display(&broken).unwrap().unseen.is_some());
        assert_eq!(
            read.display(&id(&read, "kept")).unwrap().unseen,
            Some(crate::view_feedback::Unseen::opened(7, None))
        );
        assert_eq!(read.display(&id(&read, "older")).unwrap().unseen, None);
        assert!(read.repair().is_empty(), "a repaired tree needs nothing");
    }

    /// PRD session-files D-29: a View stored before Views belonged to
    /// sessions goes to the session its mark names, else to the operator,
    /// silently and once.
    #[test]
    fn a_view_stored_before_sessions_goes_to_its_mark_or_the_operator() {
        let mut layout = with_files(&["marked", "plain"]);
        let marked = id(&layout, "marked");
        let opener = crate::view_feedback::Opener {
            device_id: "local".into(),
            terminal_id: "t1".into(),
            session: Some("s1".into()),
            resume: None,
            resume_path: None,
            provider: "codex".into(),
            name: "Agent".into(),
            profile: None,
            thread: None,
            proved_terminal: None,
        };
        layout.display_mut(&marked).unwrap().opener = Some(opener.clone());
        assert!(layout.repair().is_empty(), "the move says nothing");
        let marked = layout.display(&marked).unwrap();
        assert_eq!(
            (marked.openers.as_slice(), marked.operator),
            (std::slice::from_ref(&opener), false)
        );
        let plain = layout.display(&id(&layout, "plain")).unwrap();
        assert!(plain.operator && plain.openers.is_empty());
    }

    fn summary_of(layout: &mut Layout) -> Display {
        layout.new_card_display(crate::model::DetailItem::AutomationRun {
            automation: "a1".into(),
            run: 1,
        })
    }

    /// Operator choice 2026-11-24: a run's summary card is first in its area
    /// and in front only on an empty desk, stays where it was placed whatever
    /// is moved or split around it, and is never stored with the desk.
    #[test]
    fn a_run_summary_card_leads_its_area_and_stays_where_it_was_placed() {
        let mut layout = with_files(&["a", "b"]);
        let summary = summary_of(&mut layout);
        let summary_id = summary.id.clone();
        let a = id(&layout, "a");
        layout.prepend("a1", summary).unwrap();
        assert_eq!(
            names(&layout),
            vec![vec!["".to_owned(), "a".to_owned(), "b".to_owned()]]
        );
        assert_ne!(
            layout.area("a1").unwrap().active.as_deref(),
            Some(summary_id.as_str()),
            "a desk with a View in front keeps it in front"
        );
        assert!(layout.holds_views_beyond_run_summary());

        assert_eq!(layout.move_display(&summary_id, "a1", 2, 5), Ok(false));
        assert_eq!(
            layout.split(&summary_id, "a1", Edge::Right, 6),
            Err(LayoutError::NothingToSplit)
        );
        layout.split(&a, "a1", Edge::Right, 7).unwrap();
        assert_eq!(layout.area_of(&summary_id).unwrap().id, "a1");

        let mut empty = Layout::default();
        let only = summary_of(&mut empty);
        let only_id = only.id.clone();
        empty.prepend("a1", only).unwrap();
        assert_eq!(
            empty.area("a1").unwrap().active.as_deref(),
            Some(only_id.as_str())
        );
        assert!(!empty.holds_views_beyond_run_summary());

        assert_eq!(layout.remove_passing_cards(), 1);
        assert!(layout.display(&summary_id).is_none());
        assert_eq!(layout.display_count(), 2);
    }

    /// What a link or a result keeps of a View is its address, cut where its
    /// owner says: a longer address, an outside file and a card keep nothing.
    #[test]
    fn a_kept_view_keeps_an_address_within_the_owners_limit_only() {
        let mut layout = Layout::default();
        let file = layout.new_display("/repo/notes.md", DisplayKind::File, None, false);
        let page = layout.new_browser_display("https://example.test/report", 0);
        let card = summary_of(&mut layout);
        let kept = KeptView::of(&file, "notes.md".into(), 64).unwrap();
        assert_eq!(
            (kept.kind, kept.address.as_str()),
            (DisplayKind::File, "/repo/notes.md")
        );
        assert!(kept.shown_by(&file) && !kept.shown_by(&page));
        assert!(KeptView::of(&file, "notes.md".into(), 8).is_none());
        let page_kept = KeptView::of(&page, "report".into(), 64).unwrap();
        assert!(page_kept.shown_by(&page));
        assert!(KeptView::of(&card, String::new(), 64).is_none());
        let long = KeptView::of(&file, "n".repeat(KEPT_LABEL_LIMIT + 10), 64).unwrap();
        assert_eq!(long.label.chars().count(), KEPT_LABEL_LIMIT);
    }
}
