//! Pane-scoped, daemon-only Workspace command contract. The core remains the
//! sole owner of membership and View state; the transport proves the caller.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::changes::{self, ChangesRequest, ChannelRef};
use crate::files::{self, DocumentPlace, DocumentRoot, OpenFailure};
use crate::model::EditorDocumentSnapshot;
use crate::node_access::NodeLink;

pub use crate::view_layout::{Edge, ExternalKind};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    Info,
    ViewList,
}

/// Who is asking, as the transport proved it. hided hands the core one string
/// in the pane-id slot: a pane descendant's pane id as the engine reports it, or,
/// for a local process it could only bind to a checkout by its kernel-reported
/// cwd, the encoded form `checkout:<key>:<canonical path>`. `key` is unique per
/// issued capability so two callers in one checkout never share a retry record.
/// A desktop window's browser gateway, acting for a CDP client on a page in
/// that checkout, is `gateway:<key>:<canonical path>`, its key one per window.
/// The engine pane ids are `w..:p..` and remote ones `remote:<device>:pane:<id>`, so
/// neither prefix can collide with a pane. A process of a Hide Bot seat
/// (ADR 0066) is `hide:desk:<grant>` ([`desk_caller_id`]), its grant one per
/// process start: it has no pane and no checkout, and acts as Hide's own
/// `hide:desk` identity in delivery commands alone, while its seat holds it. An external tool (PRD
/// hide-external-control) is `access:<connection id>`, with `:<canonical
/// path>` when the folder it ran the command in is a path: it acts as its
/// connection's code-owned identity in delivery commands, and its Workspace
/// commands resolve that folder as a checkout caller's do (D-28).
/// A Workspace command a coding agent's background session ran is
/// `background:<session>:<the caller id the daemon proved>`: the proved part
/// alone says which checkout the command acts on, and `session`, which the
/// command's own environment names, only whose its Views are
/// (`Runtime::view_caller`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Caller<'a> {
    Pane(&'a str),
    Desk {
        grant: u64,
    },
    Checkout {
        key: &'a str,
        path: &'a str,
        gateway: bool,
    },
    Access {
        connection: &'a str,
        path: Option<&'a str>,
    },
    Background {
        session: &'a str,
        proved: &'a str,
    },
}

const BACKGROUND_CALLER_PREFIX: &str = "background:";
/// The longest session id a background caller names; an agent's are UUIDs.
const BACKGROUND_SESSION_BYTES: usize = 128;
const CHECKOUT_CALLER_PREFIX: &str = "checkout:";
const GATEWAY_CALLER_PREFIX: &str = "gateway:";
const ACCESS_CALLER_PREFIX: &str = "access:";

/// Hide Bot's own place: the workspace and checkout of its context
/// (`desk::desk_context`) and the key of its desk, which no pane, checkout
/// or caller id is.
pub const DESK_CALLER: &str = "hide:desk";
const DESK_CALLER_PREFIX: &str = "hide:desk:";

/// The caller id hided records for the capability of the Hide Bot process
/// that started under `grant`.
pub fn desk_caller_id(grant: u64) -> String {
    format!("{DESK_CALLER_PREFIX}{grant}")
}

impl<'a> Caller<'a> {
    pub fn parse(id: &'a str) -> Self {
        if let Some(grant) = id
            .strip_prefix(DESK_CALLER_PREFIX)
            .filter(|grant| !grant.is_empty() && grant.bytes().all(|byte| byte.is_ascii_digit()))
            .and_then(|grant| grant.parse().ok())
        {
            return Caller::Desk { grant };
        }
        if let Some((session, proved)) = id
            .strip_prefix(BACKGROUND_CALLER_PREFIX)
            .and_then(|rest| rest.split_once(':'))
            .filter(|(session, _)| background_session(session))
            && matches!(
                Caller::parse(proved),
                Caller::Pane(_) | Caller::Checkout { gateway: false, .. }
            )
        {
            return Caller::Background { session, proved };
        }
        if let Some(rest) = id.strip_prefix(ACCESS_CALLER_PREFIX) {
            let (connection, path) = match rest.split_once(':') {
                Some((connection, path)) => (connection, Some(path)),
                None => (rest, None),
            };
            if !connection.is_empty()
                && connection.len() <= 64
                && connection.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && path.is_none_or(hide_platform::path::is_wire_absolute)
            {
                return Caller::Access { connection, path };
            }
        }
        id.strip_prefix(CHECKOUT_CALLER_PREFIX)
            .map(|rest| (rest, false))
            .or_else(|| {
                id.strip_prefix(GATEWAY_CALLER_PREFIX)
                    .map(|rest| (rest, true))
            })
            .and_then(|(rest, gateway)| {
                let (key, path) = rest.split_once(':')?;
                Some((key, path, gateway))
            })
            .filter(|(key, path, _)| {
                !key.is_empty()
                    && key.bytes().all(|byte| byte.is_ascii_alphanumeric())
                    && hide_platform::path::is_wire_absolute(path)
            })
            .map_or(Caller::Pane(id), |(key, path, gateway)| Caller::Checkout {
                key,
                path,
                gateway,
            })
    }

    /// The caller the daemon proved, which a background session's command
    /// carries with its session.
    pub fn proved(self) -> Self {
        match self {
            Caller::Background { proved, .. } => Caller::parse(proved),
            caller => caller,
        }
    }
}

/// Whether `session` is spelled as a session id a caller id can carry.
fn background_session(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= BACKGROUND_SESSION_BYTES
        && session
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// The caller id of a Workspace command that background session `session`
/// ran as `proved`, a pane or a checkout caller: `proved` itself for any
/// other caller, which acts for no agent's session, and for a session no
/// caller id can carry.
pub fn background_caller_id(session: &str, proved: &str) -> String {
    if !background_session(session) {
        return proved.to_owned();
    }
    let id = format!("{BACKGROUND_CALLER_PREFIX}{session}:{proved}");
    match Caller::parse(&id) {
        Caller::Background { .. } => id,
        _ => proved.to_owned(),
    }
}

/// The caller id hided records for a checkout-bound capability.
pub fn checkout_caller_id(key: &str, canonical_path: &str) -> String {
    format!("{CHECKOUT_CALLER_PREFIX}{key}:{canonical_path}")
}

/// The caller id hided records for an external tool's command: its
/// connection, and the folder the command ran in when the kernel named one.
pub fn access_caller_id(connection: &str, canonical_path: Option<&str>) -> String {
    match canonical_path {
        Some(path) => format!("{ACCESS_CALLER_PREFIX}{connection}:{path}"),
        None => format!("{ACCESS_CALLER_PREFIX}{connection}"),
    }
}

/// The caller id a desktop window's browser gateway acts as on a checkout.
pub fn gateway_caller_id(key: &str, canonical_path: &str) -> String {
    format!("{GATEWAY_CALLER_PREFIX}{key}:{canonical_path}")
}

/// One pane request is one core transition. The transport supplies the pane
/// identity; no Workspace selector is accepted from the caller.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// `hide file open`: an HTML file opens as its page unless `source`
    /// asks for its text (`Action::opened`).
    OpenFile {
        path: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        source: bool,
    },
    OpenDiff {
        path: String,
    },
    OpenBrowser {
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        area_id: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_target: bool,
    },
    /// A caller's `hide file open` or `hide browser open` of a file outside
    /// every registered checkout, named by the desktop host's grant alone:
    /// hided asks the core machine's window for the grant and makes this
    /// action, so the path never reaches the core (PRD outside-path-in-hide
    /// D-05). No caller's wire decodes it.
    #[serde(skip_deserializing)]
    OpenExternal {
        grant: String,
        name: String,
        kind: ExternalKind,
    },
    Select {
        view_id: String,
        /// When supplied by a browser capability, the target must still be
        /// a browser display in this area at commit time.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_browser_area: Option<String>,
    },
    Split {
        view_id: String,
        area_id: String,
        edge: Edge,
    },
    Move {
        view_id: String,
        area_id: String,
        index: usize,
    },
    Close {
        view_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        expected_browser_area: Option<String>,
    },
    /// The caller read a View through the CLI (`hide view show`, `hide
    /// browser snapshot|screenshot|eval|console|network`). It changes no
    /// View; a read by an ancestor of the agent that opened it turns that
    /// View's signal off on every ancestor (PRD unseen-agent-views D-22).
    Read {
        view_id: String,
    },
}

impl Action {
    /// The action an open is once the one page-or-document answer is read
    /// (`view_layout::page_of_file`): an HTML file's open is its page's.
    pub fn opened(self) -> Self {
        match self {
            Self::OpenFile { path, source } => {
                match crate::view_layout::page_of_file(&path, source) {
                    Some(url) => Self::OpenBrowser {
                        url,
                        area_id: None,
                        new_target: false,
                    },
                    None => Self::OpenFile { path, source },
                }
            }
            other => other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ActionResult {
    pub context: Context,
    pub request_id: String,
    pub changed: bool,
    pub view_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Context {
    pub device_id: String,
    pub workspace_id: String,
    pub checkout_id: String,
    pub checkout_path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct View {
    pub area_id: String,
    pub view_id: String,
    pub kind: &'static str,
    pub target: String,
    pub selected: bool,
    pub active_area: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<BrowserPage>,
    /// The sessions that opened it, the last one last, whose Files strips
    /// show it (PRD session-files D-26, D-31); empty for the operator's own.
    pub openers: Vec<ViewOpener>,
    /// Whether the operator opened it, which puts it in every strip.
    pub operator: bool,
    /// Whether an agent opened it and the operator has not looked at it yet
    /// (PRD unseen-agent-views D-21); the last of `openers` opened it.
    pub unseen: bool,
    /// An outside HTML page's grant in the desktop window that holds its file,
    /// which hided hands that window to load the page for the agent that
    /// opened it (`hided/src/browser_control.rs`); never in an answer, since
    /// an agent reads that a View is there and nothing of the file (PRD
    /// outside-path-in-hide D-09).
    #[serde(skip)]
    pub grant: Option<String>,
}

/// A session that opened a View, as `hide view list` names it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ViewOpener {
    pub name: String,
    pub provider: String,
    /// The agent's native session id, when the engine recorded one; what
    /// `--session <id>` matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The pane the session is in now; absent while it is closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pane_id: Option<String>,
    /// Whether it is the caller's own session (`--session here`).
    pub here: bool,
    /// Whether the caller drives an outside page this session opened
    /// (`hided/src/browser_control.rs`), which a background session's own
    /// word is not enough for (`Opener::driven_by`); never in an answer.
    #[serde(skip)]
    pub drives: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct BrowserPage {
    pub load: u64,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
}

/// The current browser target an authenticated desktop host may resolve.
/// It is read from core-owned View state, never accepted from an IPC caller;
/// a node whose core runs elsewhere reads it from that core over the link.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BrowserRouteSource {
    /// The machine the page loads on: the View's own, or for a page of
    /// Desk's desk the machine of the session that opened it.
    pub device_id: String,
    /// The checkout a `file:` page reads its own files from, the one whose
    /// root holds the page's file even when another checkout's Workspace
    /// shows it; the View's own checkout for a web page; for an outside
    /// file's page, `OUTSIDE_PAGE_ROOT`, standing for its grant's folder.
    pub checkout_path: String,
    pub url: String,
    pub load: u64,
    /// An outside HTML file's page: the grant this machine reads its page
    /// and the files it declares by, since the core never holds its path; `url` is then
    /// `ExternalFile::page_address`. Only another machine's screen is
    /// answered one (`resolve_for_screen`); a node whose core runs elsewhere
    /// is not, since its window cannot read this machine's files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grant: Option<String>,
    /// The viewer an outside file opens in, beside its `grant`: an HTML
    /// file's page is routed, and an image, a PDF or a text file is read
    /// whole by the screen's own viewers and never loaded as a page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_kind: Option<ExternalKind>,
}

/// The `hide browser` page commands, as `workspace info` names them. They
/// are offered where `browser.open` is, to a caller on any machine: hided
/// relays them to the display's window and strips every `browser.`
/// capability when no desktop window is attached. `hided`'s
/// `browser_page::VERBS` is the same list without the prefix.
pub const BROWSER_PAGE_CAPABILITIES: [&str; 13] = [
    "browser.snapshot",
    "browser.click",
    "browser.fill",
    "browser.type",
    "browser.press",
    "browser.hover",
    "browser.drag",
    "browser.scroll",
    "browser.wait",
    "browser.screenshot",
    "browser.eval",
    "browser.console",
    "browser.network",
];

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct QueryResult {
    pub context: Context,
    pub capabilities: Vec<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<Vec<View>>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Refusal {
    pub reason: &'static str,
    pub next_action: &'static str,
}

/// The owner thread supplies a confined host source and releases its lock.
/// The daemon reads it on a request worker before asking the owner to commit.
pub struct ActionSource {
    root: DocumentRoot,
    /// The catalog ids (Workspace, checkout) of the checkout `root` is: the
    /// caller's own, or for a file or a page, the checkout of its device
    /// whose root holds the path (`Runtime::display_source`).
    checkout: (String, String),
    channel: Arc<dyn NodeLink>,
    path: String,
    kind: SourceKind,
    /// The file has a tab already, which shows as it is when the file
    /// cannot be read now.
    already_open: bool,
    /// Whether the checkout is on the core's machine, whose agents open a
    /// file outside every checkout by the window's grant instead.
    local: bool,
}

enum SourceKind {
    File,
    Diff,
    Browser,
}

pub struct ActionMaterial {
    pub(crate) file: Option<(EditorDocumentSnapshot, DocumentPlace)>,
    pub(crate) path: String,
    /// The checkout it was read from, whose document a file's tab is.
    pub(crate) checkout: (String, String),
}

pub enum ActionPreparation {
    Cached(Result<ActionResult, Refusal>),
    Ready,
    Read(ActionSource),
}

impl ActionSource {
    pub(crate) fn file(
        root: DocumentRoot,
        checkout: (String, String),
        channel: Arc<dyn NodeLink>,
        path: String,
        already_open: bool,
        local: bool,
    ) -> Self {
        Self {
            root,
            checkout,
            channel,
            path,
            kind: SourceKind::File,
            already_open,
            local,
        }
    }

    pub(crate) fn diff(
        root: DocumentRoot,
        checkout: (String, String),
        channel: Arc<dyn NodeLink>,
        path: String,
        local: bool,
    ) -> Self {
        Self {
            root,
            checkout,
            channel,
            path,
            kind: SourceKind::Diff,
            already_open: false,
            local,
        }
    }

    pub(crate) fn browser(
        root: DocumentRoot,
        checkout: (String, String),
        channel: Arc<dyn NodeLink>,
        path: String,
        local: bool,
    ) -> Self {
        Self {
            root,
            checkout,
            channel,
            path,
            kind: SourceKind::Browser,
            already_open: false,
            local,
        }
    }

    pub fn read(self) -> Result<ActionMaterial, Refusal> {
        let relative = files::relative_in_root(self.channel.as_ref(), &self.root.path, &self.path)
            .map_err(|_| {
                if matches!(self.kind, SourceKind::Diff) {
                    Refusal {
                        reason: "path_outside_checkout",
                        next_action: "Choose a changed file of the calling pane's checkout",
                    }
                } else if self.local {
                    // A file outside every checkout of the core's machine
                    // never comes here (hided opens it by the window's
                    // grant), and one of another checkout is read from that
                    // checkout, so this one leaves its checkout by a link.
                    Refusal {
                        reason: "path_outside_checkout",
                        next_action: "Choose a path inside the checkout that holds it",
                    }
                } else {
                    // Only the core's machine has a window to grant a file
                    // outside every checkout, and this file is not there.
                    Refusal {
                        reason: "outside_file_on_device",
                        next_action: "Copy the file into this checkout and open it there; Hide shows a file outside every checkout only for an agent on the computer it runs on",
                    }
                }
            })?;
        let path = hide_platform::path::wire_join(&self.root.path, &relative);
        if matches!(self.kind, SourceKind::Browser) {
            if !hide_platform::path::is_html_file(&path) {
                return Err(Refusal {
                    reason: "not_html",
                    next_action: "Choose a readable HTML file inside this checkout",
                });
            }
            files::open_document(self.channel.as_ref(), &self.root, &path).map_err(|_| {
                Refusal {
                    reason: "html_unavailable",
                    next_action: "Check that the HTML file is readable and retry",
                }
            })?;
            return Ok(ActionMaterial {
                file: None,
                path,
                checkout: self.checkout,
            });
        }
        if matches!(self.kind, SourceKind::File) {
            // A file with a tab is read again too, so the open shows what
            // it says now; one that cannot be read then shows its tab as is.
            let read = files::open_document(self.channel.as_ref(), &self.root, &path);
            if self.already_open && read.is_err() {
                return Ok(ActionMaterial {
                    file: None,
                    path,
                    checkout: self.checkout,
                });
            }
            let opened = read.map_err(|failure| match failure {
                OpenFailure::Missing => Refusal {
                    reason: "file_missing",
                    next_action: "Check the path and retry",
                },
                OpenFailure::Failed(_) => Refusal {
                    reason: "file_unavailable",
                    next_action: "Check checkout access and file permissions, then retry",
                },
            })?;
            return Ok(ActionMaterial {
                file: Some(opened),
                path,
                checkout: self.checkout,
            });
        }
        let (changes, _) = changes::read(&ChangesRequest {
            root_path: self.root.path.clone(),
            root: self.root,
            channel: Ok(ChannelRef(self.channel)),
            selected_path: Some(path.clone()),
            selected_committed: false,
            base_branch: None,
            diffs: Vec::new(),
        });
        if changes.unavailable_reason.is_some() {
            return Err(Refusal {
                reason: "diff_unavailable",
                next_action: "Check Git access on this device and retry",
            });
        }
        if !changes.entries.iter().any(|entry| entry.path == path) {
            return Err(Refusal {
                reason: "diff_unchanged",
                next_action: "Choose a file with a working-tree change and retry",
            });
        }
        if changes.diff.is_none() {
            return Err(Refusal {
                reason: "diff_unavailable",
                next_action: "Refresh the changed file and retry",
            });
        }
        Ok(ActionMaterial {
            file: None,
            path,
            checkout: self.checkout,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Caller, checkout_caller_id, gateway_caller_id};

    #[test]
    fn legacy_browser_open_decodes_and_serializes_without_target_options() {
        let legacy = serde_json::json!({
            "action": "open_browser",
            "url": "https://example.test/page",
        });
        let action: Action = serde_json::from_value(legacy.clone()).unwrap();
        assert_eq!(
            action,
            Action::OpenBrowser {
                url: "https://example.test/page".into(),
                area_id: None,
                new_target: false,
            }
        );
        assert_eq!(serde_json::to_value(action).unwrap(), legacy);
    }

    #[test]
    fn browser_open_target_options_round_trip() {
        let action = Action::OpenBrowser {
            url: "https://example.test/page".into(),
            area_id: Some("a1".into()),
            new_target: true,
        };
        let wire = serde_json::to_value(&action).unwrap();
        assert_eq!(wire["area_id"], "a1");
        assert_eq!(wire["new_target"], true);
        assert_eq!(serde_json::from_value::<Action>(wire).unwrap(), action);
    }

    #[test]
    fn browser_scope_is_additive_to_legacy_select_and_close_wire_actions() {
        for legacy in [
            serde_json::json!({"action": "select", "view_id": "v2"}),
            serde_json::json!({"action": "close", "view_id": "v2"}),
        ] {
            let action: Action = serde_json::from_value(legacy.clone()).unwrap();
            assert!(matches!(
                &action,
                Action::Select {
                    expected_browser_area: None,
                    ..
                } | Action::Close {
                    expected_browser_area: None,
                    ..
                }
            ));
            assert_eq!(serde_json::to_value(&action).unwrap(), legacy);
            let mut scoped = legacy;
            scoped["expected_browser_area"] = serde_json::json!("a1");
            let action: Action = serde_json::from_value(scoped.clone()).unwrap();
            assert_eq!(serde_json::to_value(action).unwrap(), scoped);
        }
    }

    #[test]
    fn caller_ids_round_trip_and_pane_ids_are_left_alone() {
        let id = checkout_caller_id("0123abcd", "/srv/project");
        assert_eq!(
            Caller::parse(&id),
            Caller::Checkout {
                key: "0123abcd",
                path: "/srv/project",
                gateway: false
            }
        );
        let colon = checkout_caller_id("k", "/mnt/a:b/c");
        assert_eq!(
            Caller::parse(&colon),
            Caller::Checkout {
                key: "k",
                path: "/mnt/a:b/c",
                gateway: false
            }
        );
        // A checkout on a Windows screen machine, in the spelling between
        // machines, is a checkout caller as the attestation that made it is.
        let windows = checkout_caller_id("k", "C:/work/app");
        assert_eq!(
            Caller::parse(&windows),
            Caller::Checkout {
                key: "k",
                path: "C:/work/app",
                gateway: false
            }
        );
        // A window's gateway is a checkout caller that says so.
        let gateway = gateway_caller_id("k", "/srv/project");
        assert_eq!(
            Caller::parse(&gateway),
            Caller::Checkout {
                key: "k",
                path: "/srv/project",
                gateway: true
            }
        );
        // A background session's command carries the caller the daemon
        // proved, whose the checkout is; only a pane or a checkout caller
        // is one, and a session no id can carry leaves the proved caller.
        for proved in ["w8P:pM", "remote:mini:pane:w1:p2", id.as_str()] {
            let background = super::background_caller_id("793ac980-ec4c", proved);
            let caller = Caller::parse(&background);
            assert_eq!(
                caller,
                Caller::Background {
                    session: "793ac980-ec4c",
                    proved
                }
            );
            assert_eq!(caller.proved(), Caller::parse(proved));
        }
        for (session, proved) in [
            ("793ac980-ec4c", super::desk_caller_id(7)),
            ("793ac980-ec4c", gateway.clone()),
            ("793ac980-ec4c", super::access_caller_id("c0ffee", None)),
            ("a:b", "w8P:pM".to_owned()),
            ("", "w8P:pM".to_owned()),
        ] {
            assert_eq!(super::background_caller_id(session, &proved), proved);
        }
        // An external tool names its connection, and the folder its
        // command ran in when the kernel named one.
        assert_eq!(
            Caller::parse(&super::access_caller_id("c0ffee", Some("C:/work/app"))),
            Caller::Access {
                connection: "c0ffee",
                path: Some("C:/work/app")
            }
        );
        assert_eq!(
            Caller::parse(&super::access_caller_id("c0ffee", None)),
            Caller::Access {
                connection: "c0ffee",
                path: None
            }
        );
        assert_eq!(
            Caller::parse("access:x:relative"),
            Caller::Pane("access:x:relative")
        );
        assert_eq!(Caller::parse("w8P:pM"), Caller::Pane("w8P:pM"));
        assert_eq!(
            Caller::parse("remote:mini:pane:w1:p2"),
            Caller::Pane("remote:mini:pane:w1:p2")
        );
        assert_eq!(Caller::parse("checkout:"), Caller::Pane("checkout:"));
        assert_eq!(
            Caller::parse("checkout:k:relative"),
            Caller::Pane("checkout:k:relative")
        );
        assert_eq!(
            Caller::parse("gateway:k:relative"),
            Caller::Pane("gateway:k:relative")
        );
        // A Hide Bot seat's process is `hide:desk:<grant>`, its grant only
        // digits; Hide Bot's place key is no caller of its own.
        assert_eq!(
            Caller::parse(&super::desk_caller_id(7)),
            Caller::Desk { grant: 7 }
        );
        for id in [
            super::DESK_CALLER,
            "hide:desk:",
            "hide:desk:x",
            "hide:desk:+1",
            "hide:desk:1:2",
            "hide:desk:18446744073709551616",
        ] {
            assert_eq!(Caller::parse(id), Caller::Pane(id), "{id}");
        }
    }
}
