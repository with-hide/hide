//! App-lifetime browser control registration. Only the authenticated desktop
//! registers a loopback gateway; a pane receives a checkout-scoped capability.
//!
//! The core also keeps the gateways a linked node's daemon announced for the
//! desktop windows on its machine (PRD core-host-node-remote-core B4, B13,
//! B15), and chooses for each caller: the window on the caller's own
//! machine, else the core's own window, else the one node window there is.
//! Several of a kind refuse as ambiguous. A node's gateway is reached only
//! through its link, and is forgotten when the link ends.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::Uri;
use hide_core::workspace_control::QueryResult;
use hide_node::pane_proof::process_start;
use hide_node::ssh::RemoteHost;
use hide_node_link::protocol::Call;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Semaphore;

const MAX_HOSTS: usize = 4;
const MAX_REQUESTS: usize = 8;
/// One relay per `hide browser` command in flight. A relay holds one of the
/// daemon's eight client connections for its whole life, so half stay free
/// for the shell and other commands, and the gateway's eight CDP clients for
/// external tools.
const MAX_RELAYS: usize = 4;
const MAX_ANSWER_BYTES: u64 = 16 * 1024;
/// The most of an outside file one `external_read` asks of the window, which
/// is what the window accepts (`contracts/outside-reads.json`, the window's
/// own reading of it in `desktop/src/main/browserCdp.ts`); no caller asks
/// more, so a read never meets the window's refusal of its size.
pub const MAX_EXTERNAL_READ_BYTES: u64 = 16 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
/// How long a node has to answer for its gateway: the gateway's own
/// request, and the link around it.
const NODE_TIMEOUT: Duration = Duration::from_secs(10);
/// Linked nodes whose windows the core keeps at once.
const MAX_NODES: usize = 16;

pub type Failure = (&'static str, &'static str);

/// Why a host call (`BrowserControl::host_call`) has no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostCallError {
    /// No desktop window is registered on this machine.
    NoWindow,
    /// The window registry could not say which window (several, or poisoned).
    Window(Failure),
    /// Every request slot to the window is taken.
    Busy,
    /// The window did not answer within the call's time.
    TimedOut,
    /// The window serves no such call (an older desktop app).
    NotServed,
    /// The window refused the request or its answer could not be read.
    Unreachable,
}

/// The answer to a caller whose window's capability URLs are on another
/// machine's loopback: its page commands reach the window through Hide.
const ELSEWHERE: Failure = (
    "browser_control_elsewhere",
    "Use hide browser page commands, which reach that window through Hide",
);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Registration {
    pub owner_pid: i32,
    pub endpoint: String,
    pub token: String,
}

#[derive(Clone)]
struct Host {
    started: u64,
    endpoint: String,
    token: String,
    caller_key: String,
}

/// The desktop windows a linked node's daemon announced, by owner pid, each
/// with the caller key its page actions run as.
struct NodeWindows {
    link: RemoteHost,
    owners: Vec<(i32, String)>,
}

pub struct BrowserControl {
    hosts: Mutex<HashMap<i32, Host>>,
    nodes: Mutex<HashMap<String, NodeWindows>>,
    slots: Arc<Semaphore>,
    relays: Arc<Semaphore>,
}

impl Default for BrowserControl {
    fn default() -> Self {
        Self {
            hosts: Mutex::new(HashMap::new()),
            nodes: Mutex::new(HashMap::new()),
            slots: Arc::new(Semaphore::new(MAX_REQUESTS)),
            relays: Arc::new(Semaphore::new(MAX_RELAYS)),
        }
    }
}

/// The window a caller's browser connection goes to.
enum Window {
    /// The window on the caller's own machine, a linked node, reached by
    /// asking that node over its link.
    Own(RemoteHost),
    /// The core's own window; a capability URL of it is the core machine's
    /// loopback, so only a caller on that machine is handed one.
    Core(Host),
    /// The one window there is, on another linked node.
    Elsewhere(RemoteHost),
}

/// What the window read of an outside file: its first bytes and the
/// file's whole size.
pub struct OutsideBytes {
    pub bytes: Vec<u8>,
    pub total: u64,
}

/// Where a `hide browser` page command's relay runs.
pub enum Relay {
    /// From the core to its own window's gateway, at this capability URL.
    Core(String),
    /// On the caller's own machine: the node's one-shot relay URL, which
    /// the caller dials itself.
    Own(String),
    /// From the core through `link` to that node's relay URL.
    Through { link: RemoteHost, relay_url: String },
}

fn unavailable() -> Failure {
    (
        "browser_control_unavailable",
        "Reconnect the Hide desktop app and retry",
    )
}

/// A `file:` page asked for by a caller that is not an operator's pane: a
/// bot in any mode, Desk, a shell bound only to a checkout.
pub(crate) const FILE_PAGE_PANE_ONLY: Failure = (
    "file_page_pane_only",
    "Only an agent or a shell in a Hide pane drives a file page; serve its folder over http and open that address to drive it from here",
);

/// An outside page this caller did not open: the operator's click, or
/// another agent's open.
pub(crate) const OUTSIDE_PAGE_NOT_OPENED: Failure = (
    "outside_page_not_opened",
    "Only the agent that opened an outside page drives it, and Hide knows that agent only when it reads the agent's sessions, never for a plain shell; serve the file's folder over http and open that address to drive it",
);

/// An outside file that is not HTML: an image, a text file, a PDF or a
/// video has a viewer, not a page.
const OUTSIDE_FILE_NOT_A_PAGE: Failure = (
    "browser_address_unsupported",
    "Only an outside HTML file is a page; read other files with hide file open",
);

/// A `file:` page asked for from another machine than the core's, or shown
/// only in a linked node's window: such a page loads through a route, not
/// from this machine's files.
pub(crate) const FILE_PAGE_ELSEWHERE: Failure = (
    "file_page_elsewhere",
    "A file page is driven only from a pane on the computer whose Hide window loads it; serve its folder over http and open that address",
);

/// The purpose a connection to a `file:` page names to the gateway, which
/// lists such a page to it alone (`desktop/src/main/browserCdp.ts`,
/// `CdpPurpose`).
const FILE_PURPOSE: &str = "file";

fn supported_address(address: &str) -> Result<(), Failure> {
    if address == "about:blank"
        || address.parse::<Uri>().is_ok_and(|uri| {
            matches!(uri.scheme_str(), Some("http" | "https")) && uri.host().is_some()
        })
    {
        return Ok(());
    }
    Err((
        "browser_address_unsupported",
        "Use an http or https browser display",
    ))
}

fn live(hosts: &mut HashMap<i32, Host>) {
    hosts.retain(|pid, host| process_start(*pid) == Some(host.started));
}

/// The windows of nodes whose link still lives. One whose link ended keeps
/// its entry, unseen, until its node announces again over a new link (so
/// each window keeps its caller key, and a retried action stays one
/// action) or room is needed for another node.
fn linked(nodes: &HashMap<String, NodeWindows>) -> impl Iterator<Item = (&String, &NodeWindows)> {
    nodes
        .iter()
        .filter(|(_, windows)| windows.link.closed_reason().is_none())
}

fn ambiguous() -> Failure {
    (
        "browser_control_ambiguous",
        "Keep one desktop window attached to this daemon and retry",
    )
}

/// A reason a node's daemon refused with, as this daemon would have: the
/// node answers one of these codes as the whole message, and anything else
/// reads as an unavailable window.
fn node_failure(message: &str) -> Failure {
    [
        unavailable(),
        ambiguous(),
        (
            "browser_control_busy",
            "Wait for an earlier browser request to finish and retry",
        ),
        (
            "browser_relay_limit",
            "Wait for another hide browser command to finish and retry",
        ),
        (
            "browser_display_missing",
            "Run hide view list and choose a browser display",
        ),
    ]
    .into_iter()
    .find(|(reason, _)| *reason == message)
    .unwrap_or_else(unavailable)
}

/// The window's machine did not answer over its link.
fn unreachable_window() -> Failure {
    (
        "browser_window_unreachable",
        "Retry once the machine that shows this page is reachable again",
    )
}

/// Numeric IPv4 loopback only, with no credentials, path, query or redirect.
/// This is the private registration URL, never a public capability URL.
fn endpoint_valid(endpoint: &str) -> bool {
    let Ok(uri) = endpoint.parse::<Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("http")
        && uri.host() == Some("127.0.0.1")
        && uri.port_u16().is_some_and(|port| port != 0)
        && uri
            .authority()
            .is_some_and(|authority| !authority.as_str().contains('@'))
        && matches!(
            uri.path_and_query().map(|value| value.as_str()),
            None | Some("/")
        )
}

impl BrowserControl {
    pub fn register(&self, registration: Registration) -> Result<(), Failure> {
        if !endpoint_valid(&registration.endpoint)
            || registration.token.len() < 32
            || registration.token.len() > 128
            || !registration
                .token
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric())
        {
            return Err((
                "invalid_browser_control",
                "Use the desktop app's loopback gateway",
            ));
        }
        let started = process_start(registration.owner_pid).ok_or_else(unavailable)?;
        let endpoint = registration.endpoint.trim_end_matches('/');
        let mut hosts = self.hosts.lock().map_err(|_| unavailable())?;
        live(&mut hosts);
        if let Some(host) = hosts.get(&registration.owner_pid) {
            if host.started == started
                && host.endpoint == endpoint
                && host.token == registration.token
            {
                return Ok(());
            }
            return Err((
                "browser_control_conflict",
                "Reconnect this desktop window before registering its gateway",
            ));
        }
        if hosts.len() >= MAX_HOSTS {
            return Err((
                "browser_control_limit",
                "Close an unused Hide desktop window and retry",
            ));
        }
        let caller_key = crate::state_file::new_token();
        hosts.insert(
            registration.owner_pid,
            Host {
                started,
                endpoint: endpoint.to_owned(),
                token: registration.token,
                caller_key,
            },
        );
        Ok(())
    }

    pub fn release(&self, registration: &Registration) -> Result<(), Failure> {
        let mut hosts = self.hosts.lock().map_err(|_| unavailable())?;
        // A stale app cannot remove a later app's registration after PID reuse.
        if hosts.get(&registration.owner_pid).is_some_and(|host| {
            host.endpoint == registration.endpoint.trim_end_matches('/')
                && crate::server::token_matches(&registration.token, &host.token)
        }) {
            hosts.remove(&registration.owner_pid);
        }
        Ok(())
    }

    pub fn caller(&self, pid: i32, checkout_path: &str) -> Result<String, Failure> {
        let mut hosts = self.hosts.lock().map_err(|_| unavailable())?;
        live(&mut hosts);
        let host = hosts.get(&pid).ok_or_else(unavailable)?;
        Ok(hide_core::workspace_control::gateway_caller_id(
            &host.caller_key,
            checkout_path,
        ))
    }

    pub fn acquire(&self) -> Result<tokio::sync::OwnedSemaphorePermit, Failure> {
        self.slots.clone().try_acquire_owned().map_err(|_| {
            (
                "browser_control_busy",
                "Wait for an earlier browser request to finish and retry",
            )
        })
    }

    /// Held for a relay's whole life, so a crossed cap refuses the next one
    /// with its reason instead of queueing it.
    pub fn acquire_relay(&self) -> Result<tokio::sync::OwnedSemaphorePermit, Failure> {
        self.relays.clone().try_acquire_owned().map_err(|_| {
            (
                "browser_relay_limit",
                "Wait for another hide browser command to finish and retry",
            )
        })
    }

    /// The owner pids of the windows registered here and still running.
    pub fn owners(&self) -> Vec<i32> {
        let Ok(mut hosts) = self.hosts.lock() else {
            return Vec::new();
        };
        live(&mut hosts);
        let mut owners: Vec<i32> = hosts.keys().copied().collect();
        owners.sort_unstable();
        owners
    }

    /// Each registered host instance that still runs, as its process id and
    /// start (`<pid>.<start>`): a host on a reused process id is another
    /// instance (mission-156 takeover, review S7).
    pub fn owner_marks(&self) -> Vec<String> {
        let Ok(mut hosts) = self.hosts.lock() else {
            return Vec::new();
        };
        live(&mut hosts);
        let mut marks: Vec<String> = hosts
            .iter()
            .map(|(pid, host)| format!("{pid}.{}", host.started))
            .collect();
        marks.sort_unstable();
        marks
    }

    /// The mark of the host instance `pid` registered (`owner_marks`).
    pub fn owner_mark(&self, pid: i32) -> Option<String> {
        let mut hosts = self.hosts.lock().ok()?;
        live(&mut hosts);
        hosts
            .get(&pid)
            .map(|host| format!("{pid}.{}", host.started))
    }

    /// Whether `pid` registered a window here that still runs.
    pub fn registered(&self, pid: i32) -> Result<(), Failure> {
        let mut hosts = self.hosts.lock().map_err(|_| unavailable())?;
        live(&mut hosts);
        hosts
            .contains_key(&pid)
            .then_some(())
            .ok_or_else(unavailable)
    }

    /// The windows a linked node's daemon has now, as it announced them
    /// over `link`; a window it announced before keeps its caller key.
    pub fn announce(&self, node: &str, link: RemoteHost, owners: Vec<i32>) -> Result<(), Failure> {
        if owners.len() > MAX_HOSTS || owners.iter().any(|pid| *pid <= 0) {
            return Err((
                "invalid_browser_control",
                "Use the desktop app's loopback gateway",
            ));
        }
        let mut nodes = self.nodes.lock().map_err(|_| unavailable())?;
        let before = nodes
            .remove(node)
            .map(|windows| windows.owners)
            .unwrap_or_default();
        if owners.is_empty() {
            return Ok(());
        }
        if nodes.len() >= MAX_NODES {
            nodes.retain(|_, windows| windows.link.closed_reason().is_none());
        }
        if nodes.len() >= MAX_NODES {
            return Err((
                "browser_control_limit",
                "Close an unused Hide desktop window and retry",
            ));
        }
        let owners = owners
            .into_iter()
            .map(|pid| {
                let key = before
                    .iter()
                    .find(|(known, _)| *known == pid)
                    .map_or_else(crate::state_file::new_token, |(_, key)| key.clone());
                (pid, key)
            })
            .collect();
        nodes.insert(node.to_owned(), NodeWindows { link, owners });
        Ok(())
    }

    /// The caller a linked node's window acts as on `checkout_path`.
    pub fn node_caller(
        &self,
        node: &str,
        pid: i32,
        checkout_path: &str,
    ) -> Result<String, Failure> {
        let nodes = self.nodes.lock().map_err(|_| unavailable())?;
        let (_, key) = linked(&nodes)
            .find(|(name, _)| *name == node)
            .and_then(|(_, windows)| windows.owners.iter().find(|(owner, _)| *owner == pid))
            .ok_or_else(unavailable)?;
        Ok(hide_core::workspace_control::gateway_caller_id(
            key,
            checkout_path,
        ))
    }

    /// The one window registered here, if any; several are ambiguous.
    fn own_host(&self) -> Result<Option<Host>, Failure> {
        let mut hosts = self.hosts.lock().map_err(|_| unavailable())?;
        live(&mut hosts);
        match hosts.len() {
            0 => Ok(None),
            1 => Ok(hosts.values().next().cloned()),
            _ => Err(ambiguous()),
        }
    }

    /// The link of `node`'s one window, if it announced any.
    fn node_window(&self, node: &str) -> Result<Option<RemoteHost>, Failure> {
        let nodes = self.nodes.lock().map_err(|_| unavailable())?;
        match linked(&nodes)
            .find(|(name, _)| *name == node)
            .map(|(_, windows)| windows)
        {
            None => Ok(None),
            Some(windows) if windows.owners.len() == 1 => Ok(Some(windows.link.clone())),
            Some(_) => Err(ambiguous()),
        }
    }

    /// The link of the one node window there is, if any.
    fn only_node_window(&self) -> Result<Option<RemoteHost>, Failure> {
        let nodes = self.nodes.lock().map_err(|_| unavailable())?;
        let mut windows = linked(&nodes).map(|(_, windows)| windows);
        match (windows.next(), windows.next()) {
            (None, _) => Ok(None),
            (Some(only), None) if only.owners.len() == 1 => Ok(Some(only.link.clone())),
            _ => Err(ambiguous()),
        }
    }

    /// The gateway capability `scope` names, from the window registered
    /// here. Its URLs stay on this machine's loopback.
    pub fn gateway_capability(&self, scope: &Value) -> Result<(String, String), Failure> {
        let host = self.own_host()?.ok_or_else(unavailable)?;
        ask_gateway(&host, scope)
    }

    /// The capability for the operator's Comment mode on `scope`'s display,
    /// which the gateway grants for a local `file:` page too, and for the
    /// comment session's own commands only. It stays in hided: no result
    /// built for a pane (`connect`, `relay`) carries it, and the scope a
    /// pane's request makes (`scope_of`) never names a purpose.
    pub fn comment_capability(&self, scope: &Value) -> Result<(String, String), Failure> {
        let host = self.own_host()?.ok_or_else(unavailable)?;
        let mut scope = scope.clone();
        scope["purpose"] = json!("comment");
        ask_gateway(&host, &scope)
    }

    /// Asks the window registered here to grant itself `path` (wire
    /// spelling), a file outside every checkout an agent on this machine
    /// asked to open, as a page when `page`: the desktop host's answer, a
    /// grant or the reason it refused (`desktop/src/main/externalFiles.ts`,
    /// `agentOpen`). Only this machine's window can read this machine's
    /// file, so a node's window is never asked.
    pub fn external_open(&self, path: &str, page: bool) -> Result<Value, Failure> {
        let _slot = self.acquire()?;
        let host = self.own_host()?.ok_or((
            "outside_file_no_window",
            "Open the Hide desktop app on this computer and retry",
        ))?;
        let body = json!({"path": path, "page": page});
        let response = post_window(&host, "/external-open", &body).map_err(|_| unavailable())?;
        json_answer(response)
    }

    /// Reads, through the window registered here, an outside file it granted
    /// that macOS keeps from this process (`outside_files.rs`)
    /// (`desktop/src/main/externalFiles.ts`, `ExternalFiles.readPart`): the
    /// granted file itself, or with `file` one inside its folder that its
    /// page names, read now and up to `limit` bytes. The core holds only
    /// `grant`, so the path never leaves the desktop host. `Ok(Err(reason))`
    /// is the host's reason it could not; a missing window is
    /// `outside_file_no_window`.
    pub fn external_read(
        &self,
        grant: &str,
        file: Option<&str>,
        limit: u64,
    ) -> Result<Result<OutsideBytes, String>, Failure> {
        const NO_WINDOW: Failure = (
            "outside_file_no_window",
            "Open the Hide desktop app on this computer and retry",
        );
        let _slot = self.acquire()?;
        let host = self.own_host()?.ok_or(NO_WINDOW)?;
        let body = json!({"grant": grant, "file": file, "limit": limit});
        let answer = window_bytes(&host, "/external-read", &body, limit, NO_WINDOW)?;
        Ok(answer.and_then(|(bytes, total)| {
            let total = total.ok_or_else(|| "no_total".to_owned())?;
            Ok(OutsideBytes { bytes, total })
        }))
    }

    /// A picture of `display_id` of `source`'s checkout, taken by the window
    /// that draws it (`BrowserViews.still` in the desktop host): what the
    /// page draws, in front or behind another tab, as a JPEG of at most
    /// `limit` bytes, or the host's reason it has none. Only this machine's
    /// own window answers; a page in a node's window is `window_elsewhere`.
    /// A still is a read of what the window drew, never a drive: its scope
    /// names the View alone, so it loads, scripts and reads nothing
    /// (`still_scope`). `file_pages` lets it picture a `file:` page, which a
    /// mission node's picture of a View the core linked to the node does
    /// (`page_stills.rs`) and the phone's page shot does not.
    pub fn display_still(
        &self,
        source: &QueryResult,
        display_id: &str,
        limit: u64,
        file_pages: bool,
    ) -> Result<Result<Vec<u8>, String>, Failure> {
        const ELSEWHERE_STILL: Failure = (
            "window_elsewhere",
            "The page is in a window on another computer",
        );
        let _slot = self.acquire()?;
        let scope = still_scope(source, display_id, file_pages)?;
        let host = match self.window(None)? {
            Window::Core(host) => host,
            Window::Own(_) | Window::Elsewhere(_) => return Err(ELSEWHERE_STILL),
        };
        Ok(
            window_bytes(&host, "/display-still", &scope, limit, unavailable())?
                .map(|(bytes, _)| bytes),
        )
    }

    /// A host call on this machine's window (`DesktopHost.setHostCall` in
    /// `desktop/src/main/host.ts`): `body` posted to `path` of its gateway
    /// with the control token, answered within `timeout` and read up to
    /// `limit` bytes. Only this machine's window is asked; what the call
    /// means is its caller's (`hide app` is `app_cli::forward`).
    pub fn host_call(
        &self,
        path: &str,
        body: &Value,
        timeout: Duration,
        limit: u64,
    ) -> Result<Value, HostCallError> {
        let _slot = self.acquire().map_err(|_| HostCallError::Busy)?;
        let host = self
            .own_host()
            .map_err(HostCallError::Window)?
            .ok_or(HostCallError::NoWindow)?;
        let response =
            post_window_with(&host, path, body, timeout).map_err(|error| match error {
                ureq::Error::Timeout(_) => HostCallError::TimedOut,
                ureq::Error::StatusCode(404) => HostCallError::NotServed,
                _ => HostCallError::Unreachable,
            })?;
        json_answer_limit(response, limit).map_err(|_| HostCallError::Unreachable)
    }

    /// Whether any desktop window is registered, here or on a linked node.
    pub fn has_window(&self) -> bool {
        matches!(self.own_host(), Ok(Some(_)) | Err(_))
            || matches!(self.only_node_window(), Ok(Some(_)) | Err(_))
    }

    /// Asks every window registered here to drop each capability it handed
    /// out, the link they were handed out over having ended: all at once,
    /// each asked again a few times before its failure is logged. The
    /// desktop host's own lease (it revokes everything when its daemon
    /// changes or goes) is the backstop for one that never answers.
    #[allow(clippy::disallowed_methods)] // a production retry wait, not test code
    pub fn revoke_all(&self) {
        let hosts: Vec<(i32, Host)> = match self.hosts.lock() {
            Ok(mut hosts) => {
                live(&mut hosts);
                hosts
                    .iter()
                    .map(|(pid, host)| (*pid, host.clone()))
                    .collect()
            }
            Err(_) => return,
        };
        std::thread::scope(|scope| {
            for (pid, host) in &hosts {
                scope.spawn(move || {
                    let mut failure = String::new();
                    for attempt in 0..REVOKE_ATTEMPTS {
                        if attempt > 0 {
                            std::thread::sleep(REVOKE_RETRY);
                        }
                        let revoked = revoke_agent()
                            .post(format!("{}/revoke", host.endpoint))
                            .header("Authorization", format!("Bearer {}", host.token))
                            .send_empty();
                        match revoked {
                            Ok(_) => return,
                            Err(error) => failure = error.to_string(),
                        }
                    }
                    hide_core::diagnostic!(json!({
                        "component": "browser_control",
                        "kind": "revoke.failed",
                        "owner_pid": pid,
                        "attempts": REVOKE_ATTEMPTS,
                        "reason": failure,
                    }));
                });
            }
        });
    }

    /// The window `caller_node`'s caller reaches: the one on its own
    /// machine, else the core's own, else the one node window there is.
    fn window(&self, caller_node: Option<&str>) -> Result<Window, Failure> {
        if let Some(link) = caller_node
            .map(|node| self.node_window(node))
            .transpose()?
            .flatten()
        {
            return Ok(Window::Own(link));
        }
        if let Some(host) = self.own_host()? {
            return Ok(Window::Core(host));
        }
        self.only_node_window()?
            .map(Window::Elsewhere)
            .ok_or_else(unavailable)
    }

    /// `hide browser connect` and `open`: the capability URLs for
    /// `display_id` (or the active area) of `source`'s checkout, for a
    /// caller that reached the core through `caller_node`'s link if it
    /// names one, and that drives file pages when `file_pages`
    /// (`Capability::drives_file_pages`).
    pub fn connect(
        &self,
        source: &QueryResult,
        display_id: Option<&str>,
        caller_node: Option<&str>,
        file_pages: bool,
    ) -> Result<Value, Failure> {
        let _slot = self.acquire()?;
        let Scope {
            area_id,
            display_id,
            body: scope,
            file,
        } = scope_of(source, display_id, file_pages)?;
        let window = self.window(caller_node)?;
        file_page_here(file, caller_node, &window)?;
        let (http, ws) = match window {
            Window::Own(link) => ask_node(&link, &scope)?,
            // A caller that came over a link is on another machine than the
            // core, so the core's own window answers it by relay only; the
            // gateway is not asked, because its URLs are the core's loopback.
            Window::Core(_) if caller_node.is_some() => return Err(ELSEWHERE),
            Window::Core(host) => ask_gateway(&host, &scope)?,
            // Its URLs are on another machine's loopback.
            Window::Elsewhere(_) => return Err(ELSEWHERE),
        };
        // Return only the bounded public contract, never a registration token
        // or arbitrary fields the desktop sent back.
        Ok(
            json!({"context":source.context,"area_id":area_id,"display_id":display_id,
            "cdp_http_url":http,"browser_ws_url":ws}),
        )
    }

    /// A `hide browser` page command's relay to `display_id` of `source`'s
    /// checkout, for a caller that drives file pages when `file_pages`.
    pub fn relay(
        &self,
        source: &QueryResult,
        display_id: &str,
        caller_node: Option<&str>,
        file_pages: bool,
    ) -> Result<Relay, Failure> {
        let _slot = self.acquire()?;
        let Scope {
            body: scope, file, ..
        } = scope_of(source, Some(display_id), file_pages)?;
        let window = self.window(caller_node)?;
        file_page_here(file, caller_node, &window)?;
        Ok(match window {
            Window::Own(link) => Relay::Own(ask_node_relay(&link, &scope)?),
            Window::Core(host) => Relay::Core(ask_gateway(&host, &scope)?.1),
            Window::Elsewhere(link) => Relay::Through {
                relay_url: ask_node_relay(&link, &scope)?,
                link,
            },
        })
    }
}

/// A connection's area and display, the body its gateway is asked with,
/// and whether it reaches a `file:` page.
struct Scope {
    area_id: String,
    display_id: Option<String>,
    body: Value,
    file: bool,
}

/// The scope of a connection to `display_id`, or to `source`'s active area;
/// a `file:` page's body names the `file` purpose.
/// What a still names: the View's checkout, area and id, and nothing that
/// loads a page (no file purpose, no grant), so the window pictures the page
/// it already holds or answers that it holds none. A web page is pictured
/// for any caller; a `file:` page, a checkout's or an outside one, only with
/// `file_pages`, else it is refused as a drive of it would be.
fn still_scope(source: &QueryResult, display_id: &str, file_pages: bool) -> Result<Value, Failure> {
    let views = source.views.as_deref().ok_or_else(unavailable)?;
    let view = views
        .iter()
        .find(|view| {
            view.view_id == display_id
                && (view.kind == "browser" || (view.kind == "external" && view.grant.is_some()))
        })
        .ok_or((
            "browser_display_missing",
            "Run hide view list and choose a browser display",
        ))?;
    let file = view.kind == "external" || hide_platform::path::is_file_url(&view.target);
    if file && !file_pages {
        return Err(FILE_PAGE_PANE_ONLY);
    }
    if !file {
        supported_address(&view.target)?;
    }
    Ok(json!({
        "workspace": format!("{}\0{}", source.context.device_id, source.context.checkout_path),
        "area_id": view.area_id,
        "display_id": view.view_id,
    }))
}

fn scope_of(
    source: &QueryResult,
    display_id: Option<&str>,
    file_pages: bool,
) -> Result<Scope, Failure> {
    let (area_id, display_id, reach) = connection_scope(source, display_id, file_pages)?;
    let workspace = format!(
        "{}\0{}",
        source.context.device_id, source.context.checkout_path
    );
    let mut scope = json!({"workspace":workspace,"area_id":area_id});
    if let Some(id) = &display_id {
        scope["display_id"] = json!(id);
    }
    let file = matches!(reach, Reach::File { .. });
    if let Reach::File { grant } = reach {
        scope["purpose"] = json!(FILE_PURPOSE);
        // The window loads an outside page by its grant when no page of it
        // is live, since no inventory row names one (`BrowserViews.cdpRevive`).
        if let Some(grant) = grant {
            scope["grant"] = json!(grant);
        }
    }
    Ok(Scope {
        area_id,
        display_id,
        body: scope,
        file,
    })
}

/// A `file:` page is a page of the core's own window loaded from this
/// machine's files, so it is driven only by a caller on this machine
/// through that window: a connected device's file page and a page in a
/// linked node's window load through a route instead, and a node's daemon
/// takes no purpose (`node_browser.rs`, `scope_valid`).
fn file_page_here(file: bool, caller_node: Option<&str>, window: &Window) -> Result<(), Failure> {
    if !file || (caller_node.is_none() && matches!(window, Window::Core(_))) {
        return Ok(());
    }
    Err(FILE_PAGE_ELSEWHERE)
}

/// A window's bytes and the `X-Hide-Total` it sent, or its reason for none.
type WindowBytes = Result<(Vec<u8>, Option<u64>), String>;

/// Asks this machine's window at `path` for bytes, with the control token:
/// its answer is the bytes (and `X-Hide-Total` when it sends one) or, as
/// JSON, the reason it has none (`Ok(Err)`). A window open with no shell
/// attached is `detached`.
fn window_bytes(
    host: &Host,
    path: &str,
    body: &Value,
    limit: u64,
    detached: Failure,
) -> Result<WindowBytes, Failure> {
    let mut response = match post_window(host, path, body) {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(503)) => return Err(detached),
        Err(_) => return Err(unavailable()),
    };
    let bytes_answer = response
        .headers()
        .get("content-type")
        .is_some_and(|kind| kind.as_bytes() == b"application/octet-stream");
    let total = response
        .headers()
        .get("x-hide-total")
        .and_then(|total| total.to_str().ok()?.parse::<u64>().ok());
    let answer = response
        .body_mut()
        .with_config()
        .limit(limit.max(MAX_ANSWER_BYTES))
        .read_to_vec()
        .map_err(|_| unavailable())?;
    if bytes_answer {
        if answer.len() as u64 > limit {
            return Err(unavailable());
        }
        return Ok(Ok((answer, total)));
    }
    let refused: Value = serde_json::from_slice(&answer).map_err(|_| unavailable())?;
    let reason = refused["failure"].as_str().ok_or_else(unavailable)?;
    Ok(Err(reason.chars().take(32).collect()))
}

/// A revoke is asked again rather than waited on.
const REVOKE_ATTEMPTS: u32 = 3;
const REVOKE_RETRY: Duration = Duration::from_millis(500);

fn revoke_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(2)))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into()
}

/// Every question hided asks this machine's window: a JSON body posted to
/// `path` of its gateway with the control token, which the window checks in
/// one place (`BrowserCdpGateway.controlled`).
fn post_window(
    host: &Host,
    path: &str,
    body: &Value,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    post_window_with(host, path, body, REQUEST_TIMEOUT)
}

fn post_window_with(
    host: &Host,
    path: &str,
    body: &Value,
    timeout: Duration,
) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    let client: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .max_redirects(0)
        .proxy(None)
        .build()
        .into();
    client
        .post(format!("{}{path}", host.endpoint))
        .header("Authorization", format!("Bearer {}", host.token))
        .header("Content-Type", "application/json")
        .send(body.to_string().as_bytes())
}

/// A window's JSON answer, read up to `MAX_ANSWER_BYTES`.
fn json_answer(response: ureq::http::Response<ureq::Body>) -> Result<Value, Failure> {
    json_answer_limit(response, MAX_ANSWER_BYTES)
}

fn json_answer_limit(
    mut response: ureq::http::Response<ureq::Body>,
    limit: u64,
) -> Result<Value, Failure> {
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| unavailable())?;
    serde_json::from_slice(&bytes).map_err(|_| unavailable())
}

/// The capability a registered gateway hands out for `scope`.
fn ask_gateway(host: &Host, scope: &Value) -> Result<(String, String), Failure> {
    let response = post_window(host, "/connect", scope).map_err(|_| unavailable())?;
    let answer = json_answer(response)?;
    let answer = answer.get("result").unwrap_or(&answer);
    let http = answer["cdp_http_url"].as_str().ok_or_else(unavailable)?;
    let ws = answer["browser_ws_url"].as_str().ok_or_else(unavailable)?;
    if !capability_url_valid(http, "http", &host.endpoint)
        || !capability_url_valid(ws, "ws", &host.endpoint)
        || http.contains(&host.token)
        || ws.contains(&host.token)
    {
        return Err(unavailable());
    }
    Ok((http.to_owned(), ws.to_owned()))
}

/// Asks a linked node's daemon about its window over `link`.
fn ask_link(link: &RemoteHost, scope: &Value, relay: bool) -> Result<Value, Failure> {
    let answer = link
        .call(
            Call::BrowserGateway {
                scope: scope.clone(),
                relay,
            },
            NODE_TIMEOUT,
        )
        .map_err(|error| {
            hide_core::diagnostic!(json!({
                "component": "browser_control",
                "kind": "node_gateway.refused",
                "node": link.target(),
                "reason": error.to_string().chars().take(160).collect::<String>(),
            }));
            match error {
                hide_node_link::LinkError::Refused(refusal) => node_failure(&refusal.message),
                _ => unreachable_window(),
            }
        })?;
    match answer {
        hide_node_link::LinkAnswer::Parsed(value) => Ok(value),
        hide_node_link::LinkAnswer::Raw(raw) => {
            serde_json::from_str(raw.get()).map_err(|_| unavailable())
        }
    }
}

/// A linked node's gateway capability, on that node's loopback.
fn ask_node(link: &RemoteHost, scope: &Value) -> Result<(String, String), Failure> {
    let answer = ask_link(link, scope, false)?;
    let http = answer["cdp_http_url"].as_str().ok_or_else(unavailable)?;
    let ws = answer["browser_ws_url"].as_str().ok_or_else(unavailable)?;
    let endpoint = loopback_origin(http).ok_or_else(unavailable)?;
    if !capability_url_valid(http, "http", &endpoint) || !capability_url_valid(ws, "ws", &endpoint)
    {
        return Err(unavailable());
    }
    Ok((http.to_owned(), ws.to_owned()))
}

/// A linked node's one-shot relay URL, on that node's loopback.
fn ask_node_relay(link: &RemoteHost, scope: &Value) -> Result<String, Failure> {
    let answer = ask_link(link, scope, true)?;
    let url = answer["relay_url"].as_str().ok_or_else(unavailable)?;
    relay_url_valid(url)
        .then(|| url.to_owned())
        .ok_or_else(unavailable)
}

/// `http://127.0.0.1:<port>` of a URL on this machine's numeric loopback.
fn loopback_origin(url: &str) -> Option<String> {
    let uri = url.parse::<Uri>().ok()?;
    (uri.host() == Some("127.0.0.1") && !uri.authority()?.as_str().contains('@'))
        .then(|| {
            uri.port_u16()
                .map(|port| format!("http://127.0.0.1:{port}"))
        })
        .flatten()
}

/// A node's relay URL: its daemon's loopback port and one ticket.
pub fn relay_url_valid(url: &str) -> bool {
    let Ok(uri) = url.parse::<Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("ws")
        && uri.host() == Some("127.0.0.1")
        && uri.port_u16().is_some_and(|port| port != 0)
        && uri
            .authority()
            .is_some_and(|authority| !authority.as_str().contains('@'))
        && uri.query().is_none()
        && uri
            .path()
            .strip_prefix("/browser-relay/")
            .is_some_and(|ticket| {
                ticket.len() >= 32
                    && ticket.len() <= 128
                    && ticket.bytes().all(|b| b.is_ascii_alphanumeric())
            })
}

fn capability_url_valid(value: &str, scheme: &str, endpoint: &str) -> bool {
    let Ok(uri) = value.parse::<Uri>() else {
        return false;
    };
    let Ok(base) = endpoint.parse::<Uri>() else {
        return false;
    };
    value.len() <= 2048
        && uri.scheme_str() == Some(scheme)
        && uri.authority() == base.authority()
        && uri.query().is_none()
        && uri.path().len() > 32
        && !uri.path().contains("..")
}

/// What a connection to a display reaches.
#[derive(Debug, PartialEq, Eq)]
enum Reach {
    /// A web page, a blank one, or the area's pages.
    Web,
    /// A `file:` page: a checkout's HTML file, or an outside page, which
    /// the window holds by its grant.
    File { grant: Option<String> },
}

/// The area and display of a connection, and what it reaches: a `file:`
/// page is a checkout's HTML file shown in the caller's Workspace, or an
/// outside page (`external`) the caller opened, either only for a caller
/// that drives file pages. An outside page the operator clicked, or another
/// agent opened, stays theirs (PRD outside-path-in-hide B18).
fn connection_scope(
    source: &QueryResult,
    display_id: Option<&str>,
    file_pages: bool,
) -> Result<(String, Option<String>, Reach), Failure> {
    let views = source.views.as_deref().ok_or_else(unavailable)?;
    if let Some(id) = display_id {
        let view = views
            .iter()
            .find(|view| view.view_id == id && (view.kind == "browser" || view.kind == "external"))
            .ok_or((
                "browser_display_missing",
                "Run hide view list and choose a browser display",
            ))?;
        let external = view.kind == "external";
        // Only an outside HTML file is a page; the core names no grant for
        // an image, a text file, a PDF or a video.
        if external && view.grant.is_none() {
            return Err(OUTSIDE_FILE_NOT_A_PAGE);
        }
        let reach = if !external && !hide_platform::path::is_file_url(&view.target) {
            supported_address(&view.target)?;
            Reach::Web
        } else if !file_pages {
            return Err(FILE_PAGE_PANE_ONLY);
        } else if external && !view.openers.iter().any(|opener| opener.drives) {
            return Err(OUTSIDE_PAGE_NOT_OPENED);
        } else {
            Reach::File {
                grant: view.grant.clone().filter(|_| external),
            }
        };
        return Ok((view.area_id.clone(), Some(view.view_id.clone()), reach));
    }
    let view = views.iter().find(|view| view.active_area).ok_or((
        "view_area_missing",
        "Open this checkout's View area and retry",
    ))?;
    Ok((view.area_id.clone(), None, Reach::Web))
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BrowserAction {
    pub owner_pid: i32,
    pub device_id: String,
    pub checkout_path: String,
    pub area_id: String,
    pub action: String,
    pub url: Option<String>,
    pub display_id: Option<String>,
    pub request_id: String,
}

impl BrowserAction {
    pub fn valid(&self) -> bool {
        self.owner_pid > 0
            && !self.device_id.is_empty()
            && self.device_id.len() <= 256
            && crate::browser_routes::is_page_checkout(&self.checkout_path)
            && self.checkout_path.len() <= 8192
            && !self.area_id.is_empty()
            && self.area_id.len() <= 256
            && crate::workspace_cli::valid_request_id(&self.request_id)
    }

    pub fn command(
        &self,
        source: &QueryResult,
    ) -> Result<hide_core::workspace_control::Action, Failure> {
        use hide_core::workspace_control::Action;
        if source.context.device_id != self.device_id
            || source.context.checkout_path != self.checkout_path
        {
            return Err((
                "workspace_changed",
                "Reconnect the browser capability and retry",
            ));
        }
        match self.action.as_str() {
            "open" if self.display_id.is_none() => {
                let url = self
                    .url
                    .clone()
                    .filter(|url| !url.is_empty())
                    .ok_or(("invalid_address", "Use an http or https address"))?;
                supported_address(&url)?;
                Ok(Action::OpenBrowser {
                    url,
                    area_id: Some(self.area_id.clone()),
                    new_target: true,
                })
            }
            "close" | "select" if self.url.is_none() => {
                let id = self.display_id.as_deref().ok_or((
                    "browser_display_missing",
                    "Choose a current browser display",
                ))?;
                Ok(if self.action == "close" {
                    Action::Close {
                        view_id: id.to_owned(),
                        expected_browser_area: Some(self.area_id.clone()),
                    }
                } else {
                    Action::Select {
                        view_id: id.to_owned(),
                        expected_browser_area: Some(self.area_id.clone()),
                    }
                })
            }
            _ => Err((
                "invalid_browser_action",
                "Use a scoped browser open, close, or select action",
            )),
        }
    }

    /// Check a fresh intent after the core has checked its retry record.
    /// A completed close can return its receipt after its page is gone.
    pub fn validate_scope(&self, source: &QueryResult) -> Result<(), Failure> {
        let views = source.views.as_deref().ok_or_else(unavailable)?;
        if !views.iter().any(|view| view.area_id == self.area_id) {
            return Err(("view_area_missing", "Reconnect from an existing View area"));
        }
        if let Some(id) = self.display_id.as_deref()
            && !views.iter().any(|view| {
                view.view_id == id && view.area_id == self.area_id && view.kind == "browser"
            })
        {
            return Err((
                "browser_display_missing",
                "Reconnect the browser capability and retry",
            ));
        }
        if let Some(id) = self.display_id.as_deref()
            && let Some(view) = views.iter().find(|view| view.view_id == id)
        {
            supported_address(&view.target)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What hided asks of a window's `/external-read` is what the window
    /// accepts: both read `contracts/outside-reads.json`, and every caller's
    /// ask stays inside it, so no read meets the window's size refusal.
    #[test]
    fn outside_reads_ask_no_more_than_the_window_accepts() {
        let contract: Value =
            serde_json::from_str(include_str!("../../contracts/outside-reads.json")).unwrap();
        assert_eq!(
            contract["max_read_bytes"].as_u64(),
            Some(MAX_EXTERNAL_READ_BYTES)
        );
        const {
            assert!(crate::mobile::looks::IMAGE_CAP <= MAX_EXTERNAL_READ_BYTES);
            assert!(crate::mobile::looks::TEXT_CAP <= MAX_EXTERNAL_READ_BYTES);
        }
    }

    fn source() -> QueryResult {
        QueryResult {
            context: hide_core::workspace_control::Context {
                device_id: "local".into(),
                workspace_id: "workspace".into(),
                checkout_id: "checkout".into(),
                checkout_path: "/checkout".into(),
            },
            capabilities: vec![],
            views: Some(vec![hide_core::workspace_control::View {
                area_id: "area-a".into(),
                view_id: "browser-a".into(),
                kind: "browser",
                target: "about:blank".into(),
                selected: true,
                active_area: true,
                page: None,
                openers: Vec::new(),
                operator: true,
                unseen: false,
                grant: None,
            }]),
        }
    }

    #[test]
    fn display_lookup_never_accepts_a_terminal_or_foreign_display() {
        let mut source = source();
        assert_eq!(
            connection_scope(&source, Some("browser-a"), true).unwrap(),
            ("area-a".into(), Some("browser-a".into()), Reach::Web)
        );
        assert!(connection_scope(&source, Some("other-checkout-browser"), true).is_err());
        source.views.as_mut().unwrap()[0].kind = "terminal";
        assert!(connection_scope(&source, Some("browser-a"), true).is_err());
        assert_eq!(
            connection_scope(&source, None, true).unwrap(),
            ("area-a".into(), None, Reach::Web)
        );
    }

    #[test]
    fn action_refuses_wrong_checkout_area_and_non_browser_display() {
        let source = source();
        let mut action = BrowserAction {
            owner_pid: std::process::id() as i32,
            device_id: "local".into(),
            checkout_path: "/checkout".into(),
            area_id: "area-a".into(),
            action: "close".into(),
            url: None,
            display_id: Some("browser-a".into()),
            request_id: "100-close".into(),
        };
        assert!(action.command(&source).is_ok());
        assert!(
            matches!(action.command(&source).unwrap(), hide_core::workspace_control::Action::Close { expected_browser_area: Some(area), .. } if area == "area-a")
        );
        assert!(action.validate_scope(&source).is_ok());
        action.checkout_path = "/foreign".into();
        assert_eq!(action.command(&source).unwrap_err().0, "workspace_changed");
        action.checkout_path = "/checkout".into();
        action.area_id = "other-area".into();
        assert_eq!(
            action.validate_scope(&source).unwrap_err().0,
            "view_area_missing"
        );
        action.area_id = "area-a".into();
        action.display_id = Some("shell-renderer".into());
        assert_eq!(
            action.validate_scope(&source).unwrap_err().0,
            "browser_display_missing"
        );
    }

    #[test]
    fn requests_have_one_shared_admission_cap() {
        let registry = BrowserControl::default();
        let slots: Vec<_> = (0..MAX_REQUESTS)
            .map(|_| registry.acquire().unwrap())
            .collect();
        assert_eq!(registry.acquire().unwrap_err().0, "browser_control_busy");
        drop(slots);
        assert!(registry.acquire().is_ok());
    }

    #[test]
    fn relays_have_their_own_cap_and_free_their_slot_when_they_end() {
        let registry = BrowserControl::default();
        let relays: Vec<_> = (0..MAX_RELAYS)
            .map(|_| registry.acquire_relay().unwrap())
            .collect();
        assert_eq!(
            registry.acquire_relay().unwrap_err().0,
            "browser_relay_limit"
        );
        // Discovery and actions keep their own admission while relays are full.
        assert!(registry.acquire().is_ok());
        drop(relays);
        assert!(registry.acquire_relay().is_ok());
    }

    /// A scripted gateway that answers `/connect` with a capability for
    /// itself and keeps each request body it was asked with.
    fn scripted_gateway() -> (String, Arc<Mutex<Vec<Value>>>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let bodies = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&bodies);
        let base = endpoint.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 1024];
                let body = loop {
                    let read = stream.read(&mut chunk).unwrap_or(0);
                    raw.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|n| n.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if body.len() >= length || read == 0 {
                            break body.to_owned();
                        }
                    }
                };
                seen.lock()
                    .unwrap()
                    .push(serde_json::from_str(&body).unwrap());
                let path = "a".repeat(40);
                let answer = json!({
                    "cdp_http_url": format!("{base}/cdp/{path}"),
                    "browser_ws_url": format!("{}/cdp/{path}/devtools/browser", base.replace("http:", "ws:")),
                })
                .to_string();
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                );
            }
        });
        (endpoint, bodies)
    }

    /// Each path a scripted window was asked at, with its body.
    type Asked = Arc<Mutex<Vec<(String, Value)>>>;

    /// A window that answers `/display-still` for `browser-a` with a JPEG's
    /// bytes and for any other display with the host's reason, keeping each
    /// path and body it was asked with.
    fn scripted_still_window() -> (String, Asked) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut raw = Vec::new();
                let mut chunk = [0_u8; 1024];
                let (path, body) = loop {
                    let read = stream.read(&mut chunk).unwrap_or(0);
                    raw.extend_from_slice(&chunk[..read]);
                    let text = String::from_utf8_lossy(&raw).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|line| {
                                line.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|n| n.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if body.len() >= length || read == 0 {
                            let path = head.split(' ').nth(1).unwrap_or_default().to_owned();
                            break (path, body.to_owned());
                        }
                    }
                };
                let body: Value = serde_json::from_str(&body).unwrap();
                let (kind, bytes) = if body["display_id"] == "browser-a" {
                    ("application/octet-stream", b"\xff\xd8\xffjpeg".to_vec())
                } else {
                    ("application/json", br#"{"failure":"not_drawn"}"#.to_vec())
                };
                seen.lock().unwrap().push((path, body));
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                );
                let _ = stream.write_all(&bytes);
            }
        });
        (endpoint, asked)
    }

    /// A phone's still is asked of this machine's own window for the
    /// display's checkout and area, and is its bytes or the host's reason.
    #[test]
    fn a_phone_still_is_the_own_windows_capture_of_the_display_or_why_not() {
        let registry = BrowserControl::default();
        let mut source = source();
        let mut other = source.views.as_ref().unwrap()[0].clone();
        other.view_id = "browser-b".into();
        other.selected = false;
        source.views.as_mut().unwrap().push(other);
        // No window registered anywhere: nothing to ask.
        assert!(
            registry
                .display_still(&source, "browser-a", 1024, false)
                .is_err()
        );

        let (endpoint, asked) = scripted_still_window();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        assert_eq!(
            registry
                .display_still(&source, "browser-a", 1024, false)
                .unwrap(),
            Ok(b"\xff\xd8\xffjpeg".to_vec())
        );
        // A page behind another tab is asked for the same way, and the host's
        // reason it has none comes back as it was given.
        assert_eq!(
            registry
                .display_still(&source, "browser-b", 1024, false)
                .unwrap(),
            Err("not_drawn".to_owned())
        );
        // More bytes than the caller's cap is no picture.
        assert!(
            registry
                .display_still(&source, "browser-a", 4, false)
                .is_err()
        );
        let asked = asked.lock().unwrap().clone();
        assert_eq!(asked[0].0, "/display-still");
        assert_eq!(asked[0].1["display_id"], "browser-a");
        assert_eq!(asked[0].1["area_id"], "area-a");
        // A display the checkout does not list is never asked about.
        assert!(
            registry
                .display_still(&source, "browser-z", 1024, false)
                .is_err()
        );
        assert_eq!(asked.len(), 3);
    }

    /// A mission node's still of a `file:` page names the View alone, with no
    /// file purpose or grant that would load it, while the phone's still and
    /// a drive of the same page by a caller that drives no file pages are
    /// refused `file_page_pane_only`.
    #[test]
    fn a_node_still_pictures_a_file_page_and_a_drive_of_it_stays_refused() {
        let registry = BrowserControl::default();
        let mut source = source();
        let view = &mut source.views.as_mut().unwrap()[0];
        view.target = "file:///web/out/index.html".into();
        let (endpoint, asked) = scripted_still_window();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        assert_eq!(
            registry
                .display_still(&source, "browser-a", 1024, true)
                .unwrap(),
            Ok(b"\xff\xd8\xffjpeg".to_vec())
        );
        let body = asked.lock().unwrap()[0].1.clone();
        let mut keys: Vec<&String> = body.as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["area_id", "display_id", "workspace"], "{body}");
        assert_eq!(
            registry
                .display_still(&source, "browser-a", 1024, false)
                .unwrap_err(),
            FILE_PAGE_PANE_ONLY
        );
        assert_eq!(
            scope_of(&source, Some("browser-a"), false).err().unwrap(),
            FILE_PAGE_PANE_ONLY
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    /// A page whose only window is a linked node's is `window_elsewhere`,
    /// answered without asking anything; once this machine has its own
    /// window, that window is asked instead.
    #[test]
    fn a_phone_still_of_a_page_in_a_nodes_window_is_window_elsewhere() {
        let registry = BrowserControl::default();
        registry
            .announce("mini", RemoteHost::detached("mini"), vec![4242])
            .unwrap();
        assert_eq!(
            registry
                .display_still(&source(), "browser-a", 1024, false)
                .unwrap_err()
                .0,
            "window_elsewhere"
        );

        let (endpoint, asked) = scripted_still_window();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        assert_eq!(
            registry
                .display_still(&source(), "browser-a", 1024, false)
                .unwrap(),
            Ok(b"\xff\xd8\xffjpeg".to_vec())
        );
        assert_eq!(asked.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_caller_on_another_machine_is_not_handed_the_cores_own_window_urls() {
        let (endpoint, bodies) = scripted_gateway();
        let registry = BrowserControl::default();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        let source = source();
        // A pane on a device reached the core over that device's link: the
        // core's window is on another machine, so discovery answers
        // `elsewhere` without asking the gateway, and the relay still works.
        assert_eq!(
            registry
                .connect(&source, Some("browser-a"), Some("device"), true)
                .unwrap_err()
                .0,
            "browser_control_elsewhere"
        );
        assert!(bodies.lock().unwrap().is_empty());
        assert!(matches!(
            registry.relay(&source, "browser-a", Some("device"), true),
            Ok(Relay::Core(_))
        ));
        // A pane on the core's own machine still gets the URLs.
        assert!(
            registry
                .connect(&source, Some("browser-a"), None, true)
                .is_ok()
        );
    }

    #[test]
    fn a_web_pages_connection_names_no_purpose_and_comment_names_its_own() {
        let (endpoint, bodies) = scripted_gateway();
        let registry = BrowserControl::default();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        let source = source();
        // A pane's discovery and its page command's relay.
        registry
            .connect(&source, Some("browser-a"), None, true)
            .unwrap();
        registry.relay(&source, "browser-a", None, true).unwrap();
        // The operator's Comment mode.
        let scope = scope_of(&source, Some("browser-a"), false).unwrap().body;
        registry.comment_capability(&scope).unwrap();

        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 3);
        for pane in &bodies[..2] {
            assert!(pane.get("purpose").is_none(), "{pane}");
        }
        assert_eq!(bodies[2]["purpose"], "comment");
        assert_eq!(bodies[2]["display_id"], "browser-a");
    }

    /// The grant an outside page's display holds in the core.
    const GRANT: &str = "0123456789abcdef0123456789abcdef";

    /// A source whose one display is a checkout's HTML file, and one whose
    /// display is an outside page opened by `opener`.
    fn file_sources(opener: Option<bool>) -> (QueryResult, QueryResult) {
        let mut checkout = source();
        checkout.views.as_mut().unwrap()[0].target = "file:///checkout/index.html".into();
        let mut outside = source();
        let view = &mut outside.views.as_mut().unwrap()[0];
        // The core leaves an outside page's target empty: its path stays in the window.
        view.kind = "external";
        view.target = String::new();
        view.grant = Some(GRANT.into());
        view.operator = opener.is_none();
        view.openers = opener
            .map(|drives| {
                vec![hide_core::workspace_control::ViewOpener {
                    name: "agent-1".into(),
                    provider: "claude".into(),
                    session: None,
                    pane_id: Some("w1:p1".into()),
                    // Shown as its own is not enough to drive it.
                    here: true,
                    drives,
                }]
            })
            .unwrap_or_default();
        (checkout, outside)
    }

    #[test]
    fn a_pane_drives_its_checkouts_file_pages_and_the_outside_pages_it_opened() {
        let (checkout, outside) = file_sources(Some(true));
        assert_eq!(
            connection_scope(&checkout, Some("browser-a"), true).unwrap(),
            (
                "area-a".into(),
                Some("browser-a".into()),
                Reach::File { grant: None }
            )
        );
        assert_eq!(
            connection_scope(&outside, Some("browser-a"), true).unwrap(),
            (
                "area-a".into(),
                Some("browser-a".into()),
                Reach::File {
                    grant: Some(GRANT.into())
                }
            )
        );
        // Its scope names the purpose the gateway lists a file page to, and
        // an outside page's grant, by which the window loads it.
        let scope = scope_of(&checkout, Some("browser-a"), true).unwrap();
        assert!(scope.file);
        let scope = scope.body;
        assert_eq!(scope["purpose"], "file");
        assert_eq!(scope["display_id"], "browser-a");
        assert!(scope.get("grant").is_none());
        let scope = scope_of(&outside, Some("browser-a"), true).unwrap().body;
        assert_eq!(scope["purpose"], "file");
        assert_eq!(scope["grant"], GRANT);
        // A web page's and an area's scope name none.
        for scope in [
            scope_of(&source(), Some("browser-a"), true).unwrap(),
            scope_of(&checkout, None, true).unwrap(),
        ] {
            assert!(!scope.file);
            assert!(scope.body.get("purpose").is_none());
        }
    }

    #[test]
    fn every_other_caller_is_refused_a_file_page_with_its_reason() {
        // A bot, Desk or a shell bound only to the checkout.
        let (checkout, outside) = file_sources(Some(true));
        for source in [&checkout, &outside] {
            assert_eq!(
                connection_scope(source, Some("browser-a"), false)
                    .unwrap_err()
                    .0,
                "file_page_pane_only"
            );
        }
        // An outside page the operator clicked, or another agent opened.
        for opener in [None, Some(false)] {
            let (_, outside) = file_sources(opener);
            assert_eq!(
                connection_scope(&outside, Some("browser-a"), true)
                    .unwrap_err()
                    .0,
                "outside_page_not_opened"
            );
        }
        // An outside image, text file, PDF or video has a viewer, not a page:
        // the core names no grant for it, even to the agent that opened it.
        let (_, mut viewer) = file_sources(Some(true));
        viewer.views.as_mut().unwrap()[0].grant = None;
        assert_eq!(
            connection_scope(&viewer, Some("browser-a"), true)
                .unwrap_err()
                .0,
            "browser_address_unsupported"
        );
        // The area capability still opens web pages beside a file page.
        assert!(connection_scope(&checkout, None, false).is_ok());
        for address in [
            "/checkout/index.html",
            "data:text/html,private",
            "javascript:alert(1)",
        ] {
            let mut other = source();
            other.views.as_mut().unwrap()[0].target = address.into();
            assert_eq!(
                connection_scope(&other, Some("browser-a"), true)
                    .unwrap_err()
                    .0,
                "browser_address_unsupported",
                "{address}"
            );
        }
        for address in [
            "http://127.0.0.1:3000/",
            "https://example.test/page",
            "about:blank",
        ] {
            assert!(supported_address(address).is_ok(), "{address}");
        }
    }

    /// A file page is the core's own window's, loaded from this machine:
    /// the gateway is asked for it with the `file` purpose, and never from
    /// another machine or through a node's window, which take no purpose.
    #[test]
    fn a_file_page_is_driven_only_from_the_cores_machine_through_its_window() {
        let (checkout, _) = file_sources(Some(true));
        let registry = BrowserControl::default();
        // Only a linked node's window: refused before the node is asked.
        registry
            .announce("mini", RemoteHost::detached("mini"), vec![4242])
            .unwrap();
        assert_eq!(
            registry
                .relay(&checkout, "browser-a", None, true)
                .err()
                .map(|f| f.0),
            Some("file_page_elsewhere")
        );

        let registry = BrowserControl::default();
        let (endpoint, bodies) = scripted_gateway();
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint,
                token: "t".repeat(40),
            })
            .unwrap();
        // A pane on a connected device reaches the core over its link.
        assert_eq!(
            registry
                .connect(&checkout, Some("browser-a"), Some("device"), true)
                .unwrap_err()
                .0,
            "file_page_elsewhere"
        );
        assert_eq!(
            registry
                .relay(&checkout, "browser-a", Some("device"), true)
                .err()
                .map(|f| f.0),
            Some("file_page_elsewhere")
        );
        assert!(bodies.lock().unwrap().is_empty());
        // A pane on the core's machine.
        registry
            .connect(&checkout, Some("browser-a"), None, true)
            .unwrap();
        assert!(matches!(
            registry.relay(&checkout, "browser-a", None, true),
            Ok(Relay::Core(_))
        ));
        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        for asked in bodies.iter() {
            assert_eq!(asked["purpose"], "file");
            assert_eq!(asked["display_id"], "browser-a");
        }
    }

    #[test]
    fn registration_cannot_turn_the_daemon_into_an_external_proxy() {
        assert!(endpoint_valid("http://127.0.0.1:9322"));
        for url in [
            "http://localhost:9322",
            "http://example.com:9322",
            "https://127.0.0.1:9322",
            "http://127.0.0.1:0",
            "http://user@127.0.0.1:9322",
            "http://127.0.0.1:9322/secret",
            "http://127.0.0.1:9322/?to=external",
        ] {
            assert!(!endpoint_valid(url), "{url}");
        }
    }

    /// A node's relay URL is its daemon's loopback and one ticket, nothing
    /// a caller could be sent elsewhere with.
    #[test]
    fn a_node_relay_url_is_only_a_loopback_ticket() {
        let ticket = "a".repeat(43);
        assert!(relay_url_valid(&format!(
            "ws://127.0.0.1:4242/browser-relay/{ticket}"
        )));
        for url in [
            format!("ws://localhost:4242/browser-relay/{ticket}"),
            format!("ws://10.0.0.2:4242/browser-relay/{ticket}"),
            format!("wss://127.0.0.1:4242/browser-relay/{ticket}"),
            format!("ws://127.0.0.1:4242/cdp/{ticket}"),
            format!("ws://127.0.0.1:4242/browser-relay/{ticket}?to=x"),
            format!("ws://user@127.0.0.1:4242/browser-relay/{ticket}"),
            "ws://127.0.0.1:4242/browser-relay/short".to_owned(),
            format!("ws://127.0.0.1:4242/browser-relay/{}", "a/".repeat(20)),
        ] {
            assert!(!relay_url_valid(&url), "{url}");
        }
        assert_eq!(
            loopback_origin("http://127.0.0.1:9322/cdp/x"),
            Some("http://127.0.0.1:9322".to_owned())
        );
        assert_eq!(loopback_origin("http://example.test:9322/cdp/x"), None);
    }

    #[test]
    fn returned_capability_stays_on_the_registered_port() {
        let base = "http://127.0.0.1:9322";
        assert!(capability_url_valid(
            "http://127.0.0.1:9322/c/012345678901234567890123456789012345",
            "http",
            base
        ));
        assert!(!capability_url_valid(
            "http://127.0.0.1:9323/c/012345678901234567890123456789012345",
            "http",
            base
        ));
        assert!(!capability_url_valid(
            "http://external:9322/c/012345678901234567890123456789012345",
            "http",
            base
        ));
    }

    #[test]
    fn registration_is_idempotent_and_stale_release_does_not_remove_it() {
        let registry = BrowserControl::default();
        let pid = std::process::id() as i32;
        let make = |token: &str| Registration {
            owner_pid: pid,
            endpoint: "http://127.0.0.1:9322".into(),
            token: token.into(),
        };
        let token = "0123456789abcdef0123456789abcdef";
        registry.register(make(token)).unwrap();
        registry.register(make(token)).unwrap();
        let mut with_slash = make(token);
        with_slash.endpoint.push('/');
        registry.register(with_slash).unwrap();
        registry
            .release(&make("ffffffffffffffffffffffffffffffff"))
            .unwrap();
        assert!(registry.caller(pid, "/checkout").is_ok());
        registry.release(&make(token)).unwrap();
        assert!(registry.caller(pid, "/checkout").is_err());
    }

    #[test]
    fn a_host_call_posts_with_the_control_token_and_names_why_it_has_no_answer() {
        let registry = BrowserControl::default();
        let body = json!({"conversationId": "thread:7", "action": {"kind": "read"}});
        let call = |registry: &BrowserControl| {
            registry.host_call("/echo", &body, Duration::from_secs(2), 1024)
        };
        assert_eq!(call(&registry).unwrap_err(), HostCallError::NoWindow);

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let token = "a".repeat(40);
        let expected_auth = format!("authorization: bearer {token}");
        let server = std::thread::spawn(move || {
            use std::io::{Read, Write};
            let answer = |status: &str, body: &str| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap();
                let text = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                assert!(text.starts_with("post /echo http/1.1"), "{text}");
                assert!(text.contains(&expected_auth), "{text}");
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            };
            answer("200 OK", r#"{"status":"ok"}"#);
            answer("404 Not Found", r#"{"error":"Not found"}"#);
            answer("200 OK", &format!(r#"{{"pad":"{}"}}"#, "x".repeat(2048)));
        });
        registry
            .register(Registration {
                owner_pid: std::process::id() as i32,
                endpoint: format!("http://127.0.0.1:{port}"),
                token,
            })
            .unwrap();
        assert_eq!(call(&registry).unwrap(), json!({"status": "ok"}));
        assert_eq!(call(&registry).unwrap_err(), HostCallError::NotServed);
        assert_eq!(call(&registry).unwrap_err(), HostCallError::Unreachable);
        server.join().unwrap();
    }
}
