//! Native Browser View routes into a connected device. A route belongs to
//! one core-owned View and load stamp; it never falls back to this Mac. A
//! device's page and files ride the device's node link, whichever link the
//! device has (`screen_net`'s proxy over its node link).
//!
//! A route is for one owner: a desktop process of this machine, or another
//! machine's view of this one (`remote_screen`), whose window draws this
//! machine's displays and reaches a route through this machine's proxy
//! (`screen_net`). A view's routes also serve this machine's own files,
//! which its window cannot read, and live only while the view does.
//!
//! The same registry serves a node whose core runs on another machine
//! (`node_pages`): there the View's source comes from the core over the
//! link, and a page of the core's machine reaches its loopback through the
//! node's connection to its core. [`PageSources`] is what each side
//! supplies.
//!
//! An outside file an agent of this machine opened is named by its grant,
//! and only this machine knows where it lies (`outside_files.rs`): a view's
//! route serves an HTML file's page and the files it declares by that grant
//! ([`PageSources::outside_read`]), never through a path, and an image, a PDF
//! or a text file is read whole for the view's own viewers
//! ([`BrowserRoutes::read_outside_for_screen`]) by the same decision.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use hide_core::node_access::{self, NodeLink};
use hide_core::workspace_control::{BrowserRouteSource, ExternalKind};
use hide_node::ssh::RemoteHost;
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::{Mutex, Semaphore, oneshot, watch};

use crate::browser_assets::{self, Asset};
use crate::browser_control::{MAX_EXTERNAL_READ_BYTES, OutsideBytes};
use crate::core::CoreHandle;
use crate::outside_files::OutsideFiles;
use crate::page_forward::{PageForward, PageLink};
use crate::state_file::new_token;
use hide_node::pane_proof::process_start;
use hide_peer::mux::Mux;
use hide_peer::protocol::PeerKey;

const MAX_ROUTES: usize = 12;
const MAX_ROUTE_BUILDS: usize = 4;
/// The routes one guest's view holds at once, apart from the desktop's
/// `MAX_ROUTES`, so a guest never takes this machine's own window's places.
const MAX_SCREEN_ROUTES: usize = 8;
/// The routes guests' views build at once, apart from the desktop's.
const MAX_SCREEN_ROUTE_BUILDS: usize = 4;
/// Distinct devices with live web displays, across desktop processes and
/// screen seats. Displays of one device share its endpoint. Ended routes
/// go before admission; with eight live devices only the ninth is refused
/// `browser_device_limit`, never an existing display.
const MAX_DEVICE_ENDPOINTS: usize = 8;
const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_FILE_REQUESTS: usize = 8;
/// What one read of a page's video or sound asks its node for. A player reads
/// on only as it plays, so this much is held and no more; a slow link brings
/// the first of it within a second.
const MEDIA_READ_BYTES: u64 = 512 * 1024;
/// Outside-file reads every view's routes ask for at once; a further one
/// waits for one of them. Eight run at once on this machine, and its window
/// answers as many requests (`browser_control`) for a file only it may read,
/// so four stay free for the phone and `hide browser`'s page commands.
const MAX_OUTSIDE_READS: usize = 4;
/// What a routed file page may run and load, as a local page may: its own
/// scripts, inline ones and `eval` included, and the styles, scripts, fonts,
/// images and frames of its route and of the web. A script's own request
/// goes only to an `https` or `wss` address, so no script reads a file of
/// its route, as a local page's reads no file; forms, plugins and a `<base>`
/// stay off. The window that loads it refuses every address of a machine
/// or a private network (`routedPageRequest`, desktop/src/main/browserSync.ts).
const FILE_PAGE_POLICY: &str = "default-src 'self' http: https: data: blob:; script-src 'self' 'unsafe-inline' 'unsafe-eval' http: https: data: blob:; style-src 'self' 'unsafe-inline' http: https: data:; connect-src https: wss:; form-action 'none'; base-uri 'none'; object-src 'none'";

/// Where a registry's pages come from, on the machine it runs on. Both
/// calls block, so the registry makes them off the async runtime.
pub trait PageSources: Send + Sync + 'static {
    /// The machine whose pages the desktop loads as they are.
    fn own_node(&self) -> &str;
    /// The page a core-owned View shows at `load`, or `None` when that View
    /// or load is no longer current.
    fn source(
        &self,
        device: &str,
        checkout: &str,
        view: &str,
        load: u64,
    ) -> Result<Option<BrowserRouteSource>, &'static str>;
    /// The way to `device`'s network and files.
    fn way(&self, device: &str) -> Result<Way, &'static str>;
    /// An outside file's page (`file` absent) or one file in its folder that
    /// the page names, read now on this machine, up to `limit` bytes, and
    /// the file's whole size: `grant`'s, while an agent's View of it is open.
    fn outside_read(
        &self,
        grant: &str,
        file: Option<&str>,
        limit: u64,
    ) -> Result<OutsideBytes, &'static str>;
}

/// How a page of another machine is reached from this one.
pub enum Way {
    /// A connected device: its network and its files through its node
    /// link, whichever link that is.
    Device(RemoteHost),
    /// The core's machine, from a node whose core runs there: its loopback
    /// through the node's connection to its core. Its files are not read
    /// from here, so its `file:` pages are refused.
    Core(Arc<Mux>),
    /// This machine's own node: its files, for a view of another machine,
    /// which cannot read them.
    Own(Arc<dyn NodeLink>),
}

/// Who a route is for.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub enum Owner {
    /// A desktop process of this machine: its pid and when it started, so a
    /// later process given the same pid owns none of its routes.
    Process { pid: i32, started: u64 },
    /// Another machine's view of this one: the guest's key and the seat its
    /// view was admitted to (`remote_screen`), one per admitted view's
    /// lifetime and never reused, so an ended view's routes never live
    /// again whatever a later view is named.
    Screen { guest: PeerKey, seat: u64 },
}

/// The views other machines hold of this one now (`remote_screen`).
pub trait ScreenViews: Send + Sync + 'static {
    /// Whether `guest` still holds seat `seat`.
    fn live(&self, guest: &PeerKey, seat: u64) -> bool;
}

/// Whether a route's owner is still the one it was made for: the process,
/// started when it was, or the view, still seated.
fn owner_alive(screens: Option<&dyn ScreenViews>, owner: &Owner) -> bool {
    match owner {
        Owner::Process { pid, started } => process_start(*pid) == Some(*started),
        Owner::Screen { guest, seat } => screens.is_some_and(|screens| screens.live(guest, *seat)),
    }
}

/// This machine's pages, where its core runs: the core's Views, and the
/// outside files its agents opened.
pub struct MachinePages {
    pub core: Arc<CoreHandle>,
    pub outside: Arc<OutsideFiles>,
}

impl PageSources for MachinePages {
    fn own_node(&self) -> &str {
        self.core.node().as_str()
    }

    fn source(
        &self,
        device: &str,
        checkout: &str,
        view: &str,
        load: u64,
    ) -> Result<Option<BrowserRouteSource>, &'static str> {
        self.core
            .browser_route_source(device, checkout, view, load)
            .map_err(|_| "core_unavailable")
    }

    fn way(&self, device: &str) -> Result<Way, &'static str> {
        if device == self.core.node().as_str() {
            return self
                .core
                .node_link(device)
                .map(Way::Own)
                .map_err(|_| "core_unavailable");
        }
        let route = self
            .core
            .workspace_remote_routes()
            .map_err(|_| "core_unavailable")?
            .into_iter()
            .find(|route| route.device_id == device)
            .ok_or("host_unavailable")?;
        // Every device link this daemon builds is a `RemoteHost`; one it
        // cannot carry a stream over is not a way to the device's pages.
        let link = route
            .channel
            .as_any()
            .and_then(|link| link.downcast_ref::<RemoteHost>())
            .ok_or("host_unavailable")?;
        Ok(Way::Device(link.clone()))
    }

    fn outside_read(
        &self,
        grant: &str,
        file: Option<&str>,
        limit: u64,
    ) -> Result<OutsideBytes, &'static str> {
        // The core names a screen no grant but an agent's own open's
        // (`browser_route_source`).
        self.outside
            .read(grant, true, file, limit)
            .map_err(|reason| {
                hide_core::diagnostic!(serde_json::json!({
                    "component": "browser_routes", "kind": "outside_read.refused",
                    "grant": grant, "reason": reason,
                }));
                match reason.as_str() {
                    "browser_control_busy" => "browser_control_busy",
                    _ => "file_unavailable",
                }
            })
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
struct Key {
    owner: Owner,
    device: String,
    checkout: String,
    view: String,
}

enum RouteKind {
    /// Core-only loopback forward: a node's window whose core runs away.
    Page(PageForward),
    /// The existing device page forward, now an authenticated proxy pipe
    /// shared by this device's live displays instead of one numeric port.
    Device {
        port: u16,
        link: RemoteHost,
        _task: crate::owned_task::AbortOnDrop,
    },
    File {
        _stop: oneshot::Sender<()>,
    },
}

struct Route {
    source: BrowserRouteSource,
    url: String,
    kind: Arc<RouteKind>,
    secret: Option<String>,
    places: Option<Arc<crate::screen_net::Places>>,
}

type RouteResult = Result<Resolved, &'static str>;

enum RouteEntry {
    Pending {
        source: BrowserRouteSource,
        result: watch::Sender<Option<RouteResult>>,
        endpoint: Option<Arc<RouteKind>>,
        secret: Option<String>,
        places: Option<Arc<crate::screen_net::Places>>,
    },
    Ready(Route),
}

impl RouteEntry {
    fn places(&self) -> Option<&Arc<crate::screen_net::Places>> {
        match self {
            Self::Pending { places, .. } => places.as_ref(),
            Self::Ready(route) => route.places.as_ref(),
        }
    }
    fn web_proxy(&self) -> bool {
        self.endpoint()
            .is_some_and(|kind| matches!(kind.as_ref(), RouteKind::Device { .. }))
    }

    fn endpoint(&self) -> Option<&Arc<RouteKind>> {
        match self {
            Self::Pending { endpoint, .. } => endpoint.as_ref(),
            Self::Ready(route) => Some(&route.kind),
        }
    }

    fn secret(&self) -> Option<&str> {
        match self {
            Self::Pending { secret, .. } => secret.as_deref(),
            Self::Ready(route) => route.secret.as_deref(),
        }
    }
    fn source(&self) -> &BrowserRouteSource {
        match self {
            Self::Pending { source, .. } => source,
            Self::Ready(route) => &route.source,
        }
    }

    /// Whether the route still reaches its page: one over a node link that
    /// has ended reaches nothing.
    fn live(&self) -> bool {
        match self {
            Self::Pending { .. } => true,
            Self::Ready(route) => match route.kind.as_ref() {
                RouteKind::Page(forward) => forward.live(),
                RouteKind::Device { link, .. } => link.closed_reason().is_none(),
                RouteKind::File { .. } => true,
            },
        }
    }

    fn close(self) {
        match self {
            Self::Pending { result, .. } => {
                result.send_replace(Some(Err("view_unavailable")));
            }
            Self::Ready(route) => route.close(),
        }
    }
}

/// A route belongs to a display/load, not its mutable address. Device
/// proxies retain web authority, file routes retain their checkout, and a
/// reverse-Core forward keeps its fixed destination through public-site
/// visits and Back, as it did before device proxying.
fn same_source(held: &BrowserRouteSource, current: &BrowserRouteSource, web_proxy: bool) -> bool {
    if held.device_id != current.device_id
        || held.checkout_path != current.checkout_path
        || held.load != current.load
        || held.grant != current.grant
    {
        return false;
    }
    if web_proxy {
        return current
            .url
            .split('#')
            .next()
            .unwrap_or(&current.url)
            .parse::<Uri>()
            .is_ok_and(|uri| {
                matches!(uri.scheme_str(), Some("http" | "https")) && uri.host().is_some()
            });
    }
    if hide_platform::path::is_file_url(&held.url) {
        return hide_platform::path::from_file_url(&current.url)
            .and_then(|(path, _)| {
                hide_platform::path::wire_relative(&held.checkout_path, &path).ok()
            })
            .is_some_and(|relative| !relative.is_root());
    }
    true
}

impl Route {
    fn close(self) {
        // The last device display owns the endpoint. A file sender's Drop
        // also ends its server, and PageForward ends its Core-only forward.
        drop(self);
    }

    fn resolved(&self) -> Resolved {
        let mut resolved = Resolved::of(&self.source, self.url.clone());
        if let RouteKind::Device { port, .. } = self.kind.as_ref() {
            resolved.proxy_port = Some(*port);
            resolved.proxy_secret.clone_from(&self.secret);
        }
        resolved
    }
}

#[derive(Clone, Serialize)]
pub struct Resolved {
    pub url: String,
    pub source_url: String,
    pub load: u64,
    /// A `file:` page's folder of its own files: the root of the checkout
    /// that holds it (`BrowserRouteSource::checkout_path`), which the desktop
    /// host confines a local page's requests to and reads a route's
    /// addresses against.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// A device web page keeps its source address. Its session's proxy is
    /// this endpoint, authenticated for this owner and device. A screen
    /// reaches this port on its host, through its existing pair stream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_port: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_secret: Option<String>,
    /// The machine whose page it is (`BrowserRouteSource::device_id`): a
    /// view of this machine another one holds keeps each device's pages in
    /// storage of their own (`remote_screen`, `/page-route`).
    pub device: String,
}

impl Resolved {
    /// The answer for `source` loaded from `url`, this machine's own address
    /// or a route's.
    fn of(source: &BrowserRouteSource, url: String) -> Self {
        Self {
            url,
            source_url: source.url.clone(),
            load: source.load,
            root: hide_platform::path::is_file_url(&source.url)
                .then(|| source.checkout_path.clone()),
            device: source.device_id.clone(),
            proxy_port: None,
            proxy_secret: None,
        }
    }
}

pub struct BrowserRoutes {
    pages: Arc<dyn PageSources>,
    /// Other machines' views of this one, which own their own routes; none
    /// on a node whose core runs elsewhere.
    screens: Option<Arc<dyn ScreenViews>>,
    routes: Mutex<HashMap<Key, RouteEntry>>,
    build_slots: Arc<Semaphore>,
    screen_build_slots: Arc<Semaphore>,
    outside_reads: Arc<Semaphore>,
}

impl BrowserRoutes {
    pub fn new(pages: Arc<dyn PageSources>, screens: Option<Arc<dyn ScreenViews>>) -> Arc<Self> {
        Arc::new(Self {
            pages,
            screens,
            routes: Mutex::new(HashMap::new()),
            build_slots: Arc::new(Semaphore::new(MAX_ROUTE_BUILDS)),
            screen_build_slots: Arc::new(Semaphore::new(MAX_SCREEN_ROUTE_BUILDS)),
            outside_reads: Arc::new(Semaphore::new(MAX_OUTSIDE_READS)),
        })
    }

    fn alive(&self, owner: &Owner) -> bool {
        owner_alive(self.screens.as_deref(), owner)
    }

    pub async fn resolve(
        self: &Arc<Self>,
        device: String,
        checkout: String,
        view: String,
        load: u64,
        owner_pid: i32,
    ) -> Result<Resolved, &'static str> {
        let started = process_start(owner_pid).ok_or("browser_owner_unavailable")?;
        let key = Key {
            owner: Owner::Process {
                pid: owner_pid,
                started,
            },
            device,
            checkout,
            view,
        };
        self.resolve_as(key, load)
            .await
            .map(|(resolved, _)| resolved)
    }

    /// Where display `display` loads from in a view of this machine another
    /// machine holds (`owner`, an `Owner::Screen`: `remote_screen`,
    /// `/page-route`), and whether it is this
    /// machine's own page, whose network it may reach. A web page of this
    /// machine loads its address through the screen's host proxy; one
    /// of this machine's files, which that machine cannot read, loads from a
    /// route of this machine's loopback the view owns; a device's web page
    /// uses its authenticated proxy and a file its route, as in this
    /// machine's window. The view keeps both
    /// in storage of its own per device
    /// (with-hide/hide#3086).
    pub async fn resolve_for_screen(
        self: &Arc<Self>,
        device: String,
        checkout: String,
        display: String,
        load: u64,
        owner: Owner,
    ) -> Result<(Resolved, bool), &'static str> {
        if !matches!(owner, Owner::Screen { .. }) || !self.alive(&owner) {
            return Err("view_unavailable");
        }
        let key = Key {
            owner,
            device,
            checkout,
            view: display,
        };
        self.resolve_as(key, load).await
    }

    /// An image, a PDF or a text file outside every checkout that an agent
    /// of this machine opened, for another machine's view of this one: the
    /// granted file itself and nothing beside it, whole, read now
    /// (`PageSources::outside_read`). It
    /// waits for the same `MAX_OUTSIDE_READS` as a route's read, and, as a
    /// route's read does (`serve_file`), decides only once its turn came, in
    /// the same blocking task as the read: the view still seated and the
    /// display, its load and the agent's open still current
    /// (`browser_route_source`), so a tab that closed or moved to another
    /// load while the read waited reads nothing, whatever other tab keeps
    /// the grant alive. An HTML file is routed instead. Past
    /// `MAX_EXTERNAL_READ_BYTES` it is `too_large`.
    pub async fn read_outside_for_screen(
        &self,
        device: String,
        checkout: String,
        display: String,
        load: u64,
        owner: Owner,
    ) -> Result<OutsideBytes, &'static str> {
        // A view that already ended takes no turn.
        if !matches!(owner, Owner::Screen { .. }) || !self.alive(&owner) {
            return Err("view_unavailable");
        }
        let turn = Arc::clone(&self.outside_reads)
            .acquire_owned()
            .await
            .map_err(|_| "read_failed")?;
        let pages = Arc::clone(&self.pages);
        let screens = self.screens.clone();
        let read = tokio::task::spawn_blocking(move || {
            let _turn = turn;
            if !owner_alive(screens.as_deref(), &owner) {
                return Err("view_unavailable");
            }
            let source = pages
                .source(&device, &checkout, &display, load)?
                .ok_or("view_unavailable")?;
            let grant = match (source.grant, source.outside_kind) {
                (
                    Some(grant),
                    Some(ExternalKind::Image | ExternalKind::Pdf | ExternalKind::Text),
                ) => grant,
                _ => return Err("view_unavailable"),
            };
            pages.outside_read(&grant, None, MAX_EXTERNAL_READ_BYTES)
        })
        .await
        .map_err(|_| "read_failed")??;
        if read.total > MAX_EXTERNAL_READ_BYTES {
            return Err("too_large");
        }
        // A file that grew or shrank under the read is not shown half.
        if read.bytes.len() as u64 != read.total {
            return Err("read_failed");
        }
        Ok(read)
    }

    async fn resolve_as(
        self: &Arc<Self>,
        key: Key,
        load: u64,
    ) -> Result<(Resolved, bool), &'static str> {
        let pages = Arc::clone(&self.pages);
        let query = key.clone();
        let source = tokio::task::spawn_blocking(move || {
            pages.source(&query.device, &query.checkout, &query.view, load)
        })
        .await
        .map_err(|_| "core_unavailable")??
        .ok_or("view_unavailable")?;
        // The page loads on the machine its source names, which for a page
        // of Desk's desk is the session's that opened it, not the desk's.
        let own = self.pages.own_node() == source.device_id;
        let screen = matches!(key.owner, Owner::Screen { .. });
        // The window that granted an outside file loads it itself; only
        // another machine's view of this one needs its route.
        if source.grant.is_some() && !screen {
            return Err("view_unavailable");
        }
        if screen {
            // A view's web page loads its address through this machine's
            // proxy; a file, this machine's or a device's, and a device's
            // web page need a route here, as for this machine's window.
            if !hide_platform::path::is_file_url(&source.url) && own {
                return Ok((Resolved::of(&source, source.url.clone()), own));
            }
        } else if own {
            return Ok((Resolved::of(&source, source.url.clone()), true));
        }
        self.prune_finished().await;
        let mut routes = self.routes.lock().await;
        if let Some(entry) = routes.get_mut(&key)
            && (entry.source() == &source
                || (entry.web_proxy() && same_source(entry.source(), &source, true)))
            && entry.live()
        {
            match entry {
                RouteEntry::Ready(route) => {
                    if matches!(route.kind.as_ref(), RouteKind::Device { .. }) {
                        route.source = source.clone();
                        route.url = source.url.clone();
                    }
                    return Ok((route.resolved(), own));
                }
                RouteEntry::Pending { result, .. } => {
                    let waiting = result.subscribe();
                    drop(routes);
                    return wait_for_route(waiting)
                        .await
                        .map(|resolved| (resolved, own));
                }
            }
        }
        // A guest holds one view at a time: its routes of an earlier seat
        // reach nothing it can load any more.
        let ended: Vec<RouteEntry> = if let Owner::Screen { guest, .. } = &key.owner {
            let earlier: Vec<Key> = routes
                .keys()
                .filter(|held| {
                    matches!(&held.owner, Owner::Screen { guest: of, .. } if of == guest)
                        && held.owner != key.owner
                })
                .cloned()
                .collect();
            earlier
                .iter()
                .filter_map(|held| routes.remove(held))
                .collect()
        } else {
            Vec::new()
        };
        for entry in ended {
            entry.close();
        }
        if !routes.contains_key(&key) && full(&routes, &key.owner) {
            return Err("browser_route_limit");
        }
        let slots = if screen {
            &self.screen_build_slots
        } else {
            &self.build_slots
        };
        let build_permit = Arc::clone(slots)
            .try_acquire_owned()
            .map_err(|_| "browser_route_build_limit")?;
        let old = routes.remove(&key);
        let (result, waiting) = watch::channel(None);
        routes.insert(
            key.clone(),
            RouteEntry::Pending {
                source: source.clone(),
                result: result.clone(),
                endpoint: None,
                secret: None,
                places: None,
            },
        );
        drop(routes);
        if let Some(old) = old {
            old.close();
        }
        let routes = Arc::clone(self);
        tokio::spawn(async move {
            let _build_permit = build_permit;
            let built = routes.build_route(&key, &source).await;
            routes.finish_route(key, source, result, built).await;
        });
        wait_for_route(waiting)
            .await
            .map(|resolved| (resolved, own))
    }

    async fn build_route(
        self: &Arc<Self>,
        key: &Key,
        source: &BrowserRouteSource,
    ) -> Result<Option<Route>, &'static str> {
        if source.url == "about:blank" {
            return Ok(None);
        }
        let pages = Arc::clone(&self.pages);
        let device = source.device_id.clone();
        let way = tokio::task::spawn_blocking(move || pages.way(&device))
            .await
            .map_err(|_| "core_unavailable")??;
        if matches!(&way, Way::Device(link) if link.closed_reason().is_some()) {
            return Err("host_unavailable");
        }
        if !hide_platform::path::is_file_url(&source.url)
            && let Way::Device(link) = &way
        {
            let uri: Uri = source
                .url
                .split('#')
                .next()
                .unwrap_or(&source.url)
                .parse()
                .map_err(|_| "route_invalid")?;
            if !matches!(uri.scheme_str(), Some("http" | "https"))
                || uri.host().is_none()
                || uri
                    .authority()
                    .is_some_and(|authority| authority.as_str().contains('@'))
                || uri.port_u16() == Some(0)
            {
                return Err("route_invalid");
            }
            return self.device_route(key, source, link.clone()).await.map(Some);
        }
        let (url, kind) = if hide_platform::path::is_file_url(&source.url) {
            let reader = match (&source.grant, &way) {
                // An image, a PDF or a text file outside every checkout is
                // read whole by the screen's own viewers
                // (`read_outside_for_screen`) and never loaded as a page.
                (Some(_), _) if source.outside_kind != Some(ExternalKind::Html) => {
                    return Err("file_page_unavailable");
                }
                (Some(grant), Way::Own(_)) => FileReader::Outside {
                    grant: grant.clone(),
                    reads: Arc::clone(&self.outside_reads),
                },
                (Some(_), _) | (None, Way::Core(_)) => return Err("file_page_unavailable"),
                (None, Way::Device(link)) => FileReader::Node(Arc::new(link.clone())),
                (None, Way::Own(link)) => FileReader::Node(Arc::clone(link)),
            };
            let (path, suffix) =
                hide_platform::path::from_file_url(&source.url).ok_or("invalid_file_url")?;
            // The device's paths in the wire spelling, related by names
            // alone whatever system the device runs.
            let relative = hide_platform::path::wire_relative(&source.checkout_path, &path)
                .ok()
                .filter(|relative| !relative.is_root())
                .ok_or("outside_checkout")?
                .into_string();
            let listener = TcpListener::bind(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0))
                .await
                .map_err(|_| "route_bind_failed")?;
            let port = listener
                .local_addr()
                .map_err(|_| "route_bind_failed")?
                .port();
            let secret = new_token();
            let state = FileRoute {
                pages: Arc::clone(&self.pages),
                screens: self.screens.clone(),
                key: key.clone(),
                source: source.clone(),
                reader,
                secret: secret.clone(),
                entry: relative.clone(),
                allowed: Arc::new(Mutex::new(HashMap::new())),
                requests: Arc::new(Semaphore::new(MAX_FILE_REQUESTS)),
            };
            let app = Router::new().fallback(get(serve_file)).with_state(state);
            let (stop, done) = oneshot::channel();
            tokio::spawn(async move {
                let result = axum::serve(listener, app)
                    .with_graceful_shutdown(async {
                        let _ = done.await;
                    })
                    .await;
                if let Err(error) = result {
                    hide_core::diagnostic!(
                        serde_json::json!({"component":"browser_routes","kind":"file_server.failed","reason":error.to_string()})
                    );
                }
            });
            let escaped = relative
                .split('/')
                .map(|part| utf8_percent_encode(part, NON_ALPHANUMERIC).to_string())
                .collect::<Vec<_>>()
                .join("/");
            (
                format!("http://127.0.0.1:{port}/{secret}/{escaped}{suffix}"),
                RouteKind::File { _stop: stop },
            )
        } else if let Some((scheme, remote_port, host, tail)) = loopback_target(&source.url) {
            let remote_ip = crate::browser_cli::loopback_ip(&host).ok_or("invalid_loopback")?;
            let remote = SocketAddr::new(remote_ip, remote_port);
            let alternate = (host == "localhost").then_some(SocketAddr::new(
                IpAddr::V6(Ipv6Addr::LOCALHOST),
                remote_port,
            ));
            let preserve_numeric_host =
                scheme == "https" && host != "localhost" && host != "0.0.0.0";
            let link = match way {
                // Device web pages already took their proxy above.
                Way::Device(_) => return Err("route_invalid"),
                Way::Core(mux) => PageLink::Core(mux),
                // This machine's own loopback page loads its address.
                Way::Own(_) => return Ok(None),
            };
            let forwarded = PageForward::start(link, remote, alternate, preserve_numeric_host)
                .await
                .map(|forward| (forward.local_addr(), RouteKind::Page(forward)))
                .map_err(|error| error.to_string());
            let (local_addr, kind) = forwarded.map_err(|reason| {
                hide_core::diagnostic!(serde_json::json!({"component":"browser_routes","kind":"forward.failed","reason":reason}));
                "route_failed"
            })?;
            let url = forwarded_url(&scheme, &host, local_addr, &tail);
            (url, kind)
        } else {
            return Ok(None);
        };
        Ok(Some(Route {
            source: source.clone(),
            url,
            kind: Arc::new(kind),
            secret: None,
            places: None,
        }))
    }

    async fn device_route(
        self: &Arc<Self>,
        key: &Key,
        source: &BrowserRouteSource,
        link: RemoteHost,
    ) -> Result<Route, &'static str> {
        let mut routes = self.routes.lock().await;
        if !matches!(routes.get(key), Some(RouteEntry::Pending { source: held, .. }) if held == source)
        {
            return Err("view_unavailable");
        }
        let secret = routes
            .iter()
            .filter(|(held, entry)| {
                held.owner == key.owner && entry.source().device_id == source.device_id
            })
            .find_map(|(_, entry)| entry.secret().map(str::to_owned))
            .unwrap_or_else(new_token);
        let places = routes
            .iter()
            .filter(|(held, _)| held.owner == key.owner)
            .find_map(|(_, entry)| entry.places().cloned())
            .unwrap_or_default();
        let existing = routes
            .values()
            .filter(|entry| entry.source().device_id == source.device_id && entry.live())
            .filter_map(RouteEntry::endpoint)
            .find(|kind| matches!(kind.as_ref(), RouteKind::Device { .. }))
            .cloned();
        let kind = if let Some(existing) = existing {
            existing
        } else {
            let devices: std::collections::HashSet<_> = routes
                .values()
                .filter(|entry| {
                    entry
                        .endpoint()
                        .is_some_and(|kind| matches!(kind.as_ref(), RouteKind::Device { .. }))
                })
                .map(|entry| &entry.source().device_id)
                .collect();
            if devices.len() >= MAX_DEVICE_ENDPOINTS {
                return Err("browser_device_limit");
            }
            let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .await
                .map_err(|_| "route_bind_failed")?;
            let port = socket.local_addr().map_err(|_| "route_bind_failed")?.port();
            let registry = Arc::downgrade(self);
            let device = source.device_id.clone();
            let task = tokio::spawn(crate::screen_net::listen_device(
                socket,
                link.clone(),
                move |head| {
                    let registry = registry.clone();
                    let device = device.clone();
                    async move {
                        match registry.upgrade() {
                            Some(routes) => routes.proxy_authorized(&device, &head).await,
                            None => None,
                        }
                    }
                },
            ));
            Arc::new(RouteKind::Device {
                port,
                link,
                _task: crate::owned_task::AbortOnDrop(task.abort_handle()),
            })
        };
        if let Some(RouteEntry::Pending {
            endpoint,
            secret: held,
            places: held_places,
            ..
        }) = routes.get_mut(key)
        {
            *endpoint = Some(Arc::clone(&kind));
            *held = Some(secret.clone());
            *held_places = Some(Arc::clone(&places));
        }
        Ok(Route {
            source: source.clone(),
            url: source.url.clone(),
            kind,
            secret: Some(secret),
            places: Some(places),
        })
    }

    /// The existing listener's live-owner check, extended to the display
    /// records that own a device endpoint. The credential names one owner
    /// (process or admitted pair seat) and device, never the whole endpoint.
    async fn proxy_authorized(
        &self,
        device: &str,
        head: &[u8],
    ) -> Option<Arc<crate::screen_net::Places>> {
        let candidates: Vec<_> = self
            .routes
            .lock()
            .await
            .iter()
            .filter(|(_, entry)| {
                entry.source().device_id == device
                    && entry.live()
                    && entry
                        .secret()
                        .is_some_and(|secret| crate::screen_net::authorized(head, secret))
            })
            .filter_map(|(key, entry)| {
                Some((
                    key.clone(),
                    entry.source().clone(),
                    Arc::clone(entry.places()?),
                ))
            })
            .collect();
        for (key, source, places) in candidates {
            if self.current(&key, &source, true, true).await {
                return Some(places);
            }
        }
        None
    }

    /// The one lifetime boundary for collection and device authentication;
    /// resolving a non-proxy address still requires an exact source match.
    async fn current(
        &self,
        key: &Key,
        source: &BrowserRouteSource,
        live: bool,
        web_proxy: bool,
    ) -> bool {
        if !live || !self.alive(&key.owner) {
            return false;
        }
        let pages = Arc::clone(&self.pages);
        let key = key.clone();
        let source = source.clone();
        tokio::task::spawn_blocking(move || {
            pages
                .source(&key.device, &key.checkout, &key.view, source.load)
                .ok()
                .flatten()
                .is_some_and(|current| same_source(&source, &current, web_proxy))
        })
        .await
        .unwrap_or(false)
    }

    /// Every finished reservation goes before a cap is judged. Reclaiming
    /// all finished entries also drops the oldest, without evicting a live
    /// display because another owner finished more recently.
    async fn prune_finished(&self) {
        let candidates: Vec<_> = self
            .routes
            .lock()
            .await
            .iter()
            .map(|(key, entry)| {
                (
                    key.clone(),
                    entry.source().clone(),
                    entry.live(),
                    entry.web_proxy(),
                )
            })
            .collect();
        for (key, source, live, web_proxy) in candidates {
            let load = source.load;
            let stale = !self.current(&key, &source, live, web_proxy).await;
            if stale {
                self.release_key(&key, load).await;
            }
        }
    }

    async fn finish_route(
        &self,
        key: Key,
        source: BrowserRouteSource,
        result: watch::Sender<Option<RouteResult>>,
        built: Result<Option<Route>, &'static str>,
    ) {
        let current = if built.is_ok() && self.alive(&key.owner) {
            let pages = Arc::clone(&self.pages);
            let query = key.clone();
            let load = source.load;
            tokio::task::spawn_blocking(move || {
                pages
                    .source(&query.device, &query.checkout, &query.view, load)
                    .ok()
                    .flatten()
            })
            .await
            .ok()
            .flatten()
            .as_ref()
                == Some(&source)
        } else {
            false
        };
        let mut routes = self.routes.lock().await;
        let reserved = matches!(routes.get(&key), Some(RouteEntry::Pending { result: pending, .. }) if pending.same_channel(&result));
        if !reserved {
            drop(routes);
            if let Ok(Some(route)) = built {
                route.close();
            }
            hide_core::diagnostic!(
                serde_json::json!({"component":"browser_routes","kind":"route.discarded","reason":"reservation_superseded","device_id":source.device_id,"load":source.load})
            );
            return;
        }
        let outcome = match (current, built) {
            (true, Ok(Some(route))) => {
                let resolved = route.resolved();
                routes.insert(key, RouteEntry::Ready(route));
                hide_core::diagnostic!(
                    serde_json::json!({"component":"browser_routes","kind":"route.ready","device_id":source.device_id,"load":source.load})
                );
                Ok(resolved)
            }
            (true, Ok(None)) => {
                routes.remove(&key);
                Ok(Resolved::of(&source, source.url.clone()))
            }
            (false, Ok(Some(route))) => {
                routes.remove(&key);
                drop(routes);
                route.close();
                result.send_replace(Some(Err("view_unavailable")));
                return;
            }
            (_, Err(reason)) => {
                routes.remove(&key);
                Err(reason)
            }
            (false, Ok(None)) => {
                routes.remove(&key);
                Err("view_unavailable")
            }
        };
        drop(routes);
        result.send_replace(Some(outcome));
    }

    pub async fn release(
        &self,
        device: &str,
        checkout: &str,
        view: &str,
        load: u64,
        owner_pid: i32,
    ) {
        // A process that is gone has its routes closed by the reaper.
        let Some(started) = process_start(owner_pid) else {
            return;
        };
        let key = Key {
            owner: Owner::Process {
                pid: owner_pid,
                started,
            },
            device: device.to_owned(),
            checkout: checkout.to_owned(),
            view: view.to_owned(),
        };
        self.release_key(&key, load).await;
    }

    /// Lets go of the route a view (`owner`, an `Owner::Screen`) holds for
    /// display `display` at `load`: its page in that view closed.
    pub async fn release_for_screen(
        &self,
        device: &str,
        checkout: &str,
        display: &str,
        load: u64,
        owner: Owner,
    ) {
        let key = Key {
            owner,
            device: device.to_owned(),
            checkout: checkout.to_owned(),
            view: display.to_owned(),
        };
        self.release_key(&key, load).await;
    }

    async fn release_key(&self, key: &Key, load: u64) {
        let mut routes = self.routes.lock().await;
        let removed = if routes
            .get(key)
            .is_some_and(|entry| entry.source().load == load)
        {
            routes.remove(key)
        } else {
            None
        };
        drop(routes);
        if let Some(entry) = removed {
            entry.close();
        }
    }

    /// Closes every route whose owner, View, desktop or node link is gone,
    /// every 2 s until `shutdown`; the caller may also end it by aborting
    /// the task. A view's routes need no desktop of this machine: they end
    /// with the view.
    pub fn spawn_reaper(
        self: &Arc<Self>,
        desktop_renderers: Arc<AtomicUsize>,
        shutdown: crate::ending::Ending,
    ) -> tokio::task::JoinHandle<()> {
        let routes = Arc::clone(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(2));
            loop {
                tokio::select! { () = shutdown.ended() => break, _ = tick.tick() => {} }
                let candidates: Vec<_> = routes
                    .routes
                    .lock()
                    .await
                    .iter()
                    .map(|(key, entry)| {
                        (
                            key.clone(),
                            entry.source().clone(),
                            entry.live(),
                            entry.web_proxy(),
                        )
                    })
                    .collect();
                for (key, source, live, web_proxy) in candidates {
                    let load = source.load;
                    let desktop_gone = matches!(key.owner, Owner::Process { .. })
                        && desktop_renderers.load(Ordering::SeqCst) == 0;
                    let stale =
                        desktop_gone || !routes.current(&key, &source, live, web_proxy).await;
                    if stale {
                        routes.release_key(&key, load).await;
                    }
                }
            }
            let remaining: Vec<_> = routes
                .routes
                .lock()
                .await
                .drain()
                .map(|(_, entry)| entry)
                .collect();
            for entry in remaining {
                entry.close();
            }
        })
    }
}

/// Whether `path` names a place a page of a View can stand: a checkout's
/// absolute path, or one of Desk's own desks, the View trees no checkout
/// holds: the room's, keyed by Desk's caller name, and each Hide Bot
/// thread's (PRD desk-own-desk D-01; operator decision 2026-12-04).
pub(crate) fn is_page_checkout(path: &str) -> bool {
    hide_platform::path::is_wire_absolute(path)
        || hide_core::desk::DeskSlot::of_path(path).is_some()
}

/// What the desktop host sends to resolve or release a View's route.
#[derive(Deserialize)]
pub(crate) struct RouteRequest {
    device_id: String,
    checkout_path: String,
    id: String,
    load: u64,
    owner_pid: i32,
}

impl RouteRequest {
    fn valid(&self) -> bool {
        !self.device_id.is_empty()
            && self.device_id.len() <= 256
            && is_page_checkout(&self.checkout_path)
            && self.checkout_path.len() <= 8192
            && !self.id.is_empty()
            && self.id.len() <= 256
            && self.owner_pid > 0
    }
}

/// The answer to an authorized `POST /browser-route`.
pub(crate) async fn resolve_answer(routes: &Arc<BrowserRoutes>, request: RouteRequest) -> Response {
    if !request.valid() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match routes
        .resolve(
            request.device_id,
            request.checkout_path,
            request.id,
            request.load,
            request.owner_pid,
        )
        .await
    {
        Ok(route) => axum::Json(route).into_response(),
        Err(reason) => {
            hide_core::diagnostic!(
                serde_json::json!({"component":"browser_routes","kind":"resolve.refused","reason":reason})
            );
            (
                StatusCode::CONFLICT,
                axum::Json(serde_json::json!({"reason":reason})),
            )
                .into_response()
        }
    }
}

/// The answer to an authorized `DELETE /browser-route`.
pub(crate) async fn release_answer(routes: &BrowserRoutes, request: RouteRequest) -> Response {
    if !request.valid() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    routes
        .release(
            &request.device_id,
            &request.checkout_path,
            &request.id,
            request.load,
            request.owner_pid,
        )
        .await;
    StatusCode::NO_CONTENT.into_response()
}

/// Whether `owner` holds as many routes as it may: this machine's desktops
/// `MAX_ROUTES` together, and each guest's view `MAX_SCREEN_ROUTES` of its
/// own.
fn full(routes: &HashMap<Key, RouteEntry>, owner: &Owner) -> bool {
    match owner {
        Owner::Process { .. } => {
            routes
                .keys()
                .filter(|held| matches!(held.owner, Owner::Process { .. }))
                .count()
                >= MAX_ROUTES
        }
        Owner::Screen { guest, .. } => {
            routes
                .keys()
                .filter(
                    |held| matches!(&held.owner, Owner::Screen { guest: of, .. } if of == guest),
                )
                .count()
                >= MAX_SCREEN_ROUTES
        }
    }
}

async fn wait_for_route(mut result: watch::Receiver<Option<RouteResult>>) -> RouteResult {
    loop {
        if let Some(outcome) = result.borrow_and_update().clone() {
            return outcome;
        }
        result.changed().await.map_err(|_| "route_failed")?;
    }
}

fn loopback_target(raw: &str) -> Option<(String, u16, String, String)> {
    let (without_fragment, fragment) = raw
        .split_once('#')
        .map_or((raw, ""), |(head, tail)| (head, tail));
    let uri: Uri = without_fragment.parse().ok()?;
    let scheme = uri.scheme_str()?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = uri.authority()?;
    let host = authority.host().to_ascii_lowercase();
    crate::browser_cli::loopback_ip(&host)?;
    let port = authority
        .port_u16()
        .unwrap_or(if scheme == "https" { 443 } else { 80 });
    let local_host = match host.as_str() {
        "0.0.0.0" | "[::ffff:0.0.0.0]" | "[::ffff:0:0]" => "127.0.0.1",
        "::" | "[::]" => "[::1]",
        "localhost." => "localhost",
        "::1" => "[::1]",
        _ => &host,
    };
    let tail = uri.path_and_query().map_or("/", |value| value.as_str());
    let tail = if fragment.is_empty() {
        tail.to_owned()
    } else {
        format!("{tail}#{fragment}")
    };
    Some((scheme.to_owned(), port, local_host.to_owned(), tail))
}

fn forwarded_url(scheme: &str, host: &str, local_addr: SocketAddr, tail: &str) -> String {
    // HTTPS validates the URL host, so keep the source name or numeric IP.
    // The forward binds that numeric loopback IP, and reserves both families
    // when localhost may resolve to either one.
    let address = if scheme == "https" && host != "0.0.0.0" {
        format!("{host}:{}", local_addr.port())
    } else {
        local_addr.to_string()
    };
    format!("{scheme}://{address}{tail}")
}

/// Where a file route reads its files: the node that holds the checkout, or,
/// for an outside file's page, this machine by the page's grant, at most
/// `MAX_OUTSIDE_READS` at once across every route.
#[derive(Clone)]
enum FileReader {
    Node(Arc<dyn NodeLink>),
    Outside {
        grant: String,
        reads: Arc<Semaphore>,
    },
}

#[derive(Clone)]
struct FileRoute {
    pages: Arc<dyn PageSources>,
    screens: Option<Arc<dyn ScreenViews>>,
    key: Key,
    source: BrowserRouteSource,
    reader: FileReader,
    secret: String,
    entry: String,
    allowed: Arc<Mutex<HashMap<String, Asset>>>,
    requests: Arc<Semaphore>,
}

impl FileRoute {
    /// Whether the route still serves: its owner is alive and its View still
    /// shows the page at the load the route was made for. Blocks.
    fn still_shown(&self) -> Result<(), &'static str> {
        if !owner_alive(self.screens.as_deref(), &self.key.owner) {
            // A view that ended has nothing more of this machine's.
            return Err(match self.key.owner {
                Owner::Process { .. } => "browser_owner_unavailable",
                Owner::Screen { .. } => "view_unavailable",
            });
        }
        if self
            .pages
            .source(
                &self.key.device,
                &self.key.checkout,
                &self.key.view,
                self.source.load,
            )
            .ok()
            .flatten()
            .is_none_or(|current| !same_source(&self.source, &current, false))
        {
            return Err("view_unavailable");
        }
        Ok(())
    }
}

/// The answer to a file the route did not read, and its line in the log.
fn file_refused(reason: &'static str) -> Response {
    hide_core::diagnostic!(
        serde_json::json!({"component":"browser_routes","kind":"file.refused","reason":reason})
    );
    match reason {
        "view_unavailable" => StatusCode::GONE,
        "file_too_large" => StatusCode::PAYLOAD_TOO_LARGE,
        "file_changed" => StatusCode::CONFLICT,
        // The window here is answering other requests; the page's Reload
        // asks again.
        "browser_control_busy" => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::FORBIDDEN,
    }
    .into_response()
}

/// The head of every file a route answers.
fn file_answer(status: StatusCode, path: &str) -> axum::http::response::Builder {
    Response::builder()
        .status(status)
        .header(
            header::CONTENT_TYPE,
            crate::server::mime_for(Path::new(path)),
        )
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CONTENT_SECURITY_POLICY, FILE_PAGE_POLICY)
}

async fn serve_file(State(route): State<FileRoute>, uri: Uri, headers: HeaderMap) -> Response {
    let Some(path) = uri.path().strip_prefix(&format!("/{}/", route.secret)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if path.len() > 8192 {
        return StatusCode::URI_TOO_LONG.into_response();
    }
    let Ok(decoded) = percent_decode_str(path).decode_utf8() else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if hide_platform::path::RelPath::parse(&decoded).is_err() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let is_entry = decoded == route.entry;
    let asset = if is_entry {
        None
    } else {
        route.allowed.lock().await.get(decoded.as_ref()).copied()
    };
    if !is_entry && asset.is_none() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let decoded = decoded.into_owned();
    if asset == Some(Asset::Media)
        && let FileReader::Node(channel) = &route.reader
    {
        let channel = Arc::clone(channel);
        return serve_media(route, channel, decoded, &headers).await;
    }
    let Ok(permit) = route.requests.clone().try_acquire_owned() else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    // An outside file's read waits its turn here.
    let outside_turn = match &route.reader {
        FileReader::Outside { reads, .. } => match Arc::clone(reads).acquire_owned().await {
            Ok(turn) => Some(turn),
            Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        FileReader::Node(_) => None,
    };
    let reading = route.clone();
    let path = decoded.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        reading.still_shown()?;
        let bytes = match &reading.reader {
            // The page's own checkout, which holds its file even when
            // another checkout's Workspace shows it.
            FileReader::Node(channel) => {
                read_checkout_file(channel.as_ref(), &reading.source.checkout_path, &path)?
            }
            // The granted file itself, or one in its folder by the same
            // path the route serves it at, its folder standing for the root.
            FileReader::Outside { grant, .. } => {
                let _turn = outside_turn;
                let read = reading.pages.outside_read(
                    grant,
                    (!is_entry).then_some(path.as_str()),
                    MAX_EXTERNAL_READ_BYTES,
                )?;
                if read.total > MAX_EXTERNAL_READ_BYTES {
                    return Err("file_too_large");
                }
                read.bytes
            }
        };
        let additions = if is_entry {
            browser_assets::html_assets(&path, &bytes)
        } else if asset == Some(Asset::Css) {
            browser_assets::css_assets(&path, &bytes)
        } else {
            HashMap::new()
        };
        Ok::<_, &'static str>((bytes, additions))
    })
    .await;
    match result {
        Ok(Ok((bytes, additions))) => {
            let mut allowed = route.allowed.lock().await;
            if !is_entry
                && allowed.len()
                    + additions
                        .keys()
                        .filter(|path| !allowed.contains_key(*path))
                        .count()
                    > browser_assets::MAX_ASSETS
            {
                return StatusCode::TOO_MANY_REQUESTS.into_response();
            }
            if is_entry {
                if additions.len() > browser_assets::MAX_ASSETS {
                    return StatusCode::TOO_MANY_REQUESTS.into_response();
                }
                *allowed = additions;
            } else {
                allowed.extend(additions);
            }
            drop(allowed);
            let total = bytes.len() as u64;
            if asset == Some(Asset::Media) {
                let Some((status, part)) = media_part(&headers, total) else {
                    return past_the_end(total);
                };
                let bytes = bytes[part.start as usize..part.end as usize].to_vec();
                return media_answer(status, &decoded, &part, total, Body::from(bytes));
            }
            file_answer(StatusCode::OK, &decoded)
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        Ok(Err(reason)) => file_refused(reason),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// The part of a media file of `total` bytes a request asks for, and the
/// status that says so: the whole of it with no `Range`, or with one this
/// route does not read (several ranges, another unit), as HTTP lets a server
/// answer. `None` for a range that starts past the end.
fn media_part(headers: &HeaderMap, total: u64) -> Option<(StatusCode, std::ops::Range<u64>)> {
    let whole = Some((StatusCode::OK, 0..total));
    let Some((first, last)) = headers
        .get(header::RANGE)
        .and_then(|range| range.to_str().ok())
        .and_then(|range| range.trim().strip_prefix("bytes="))
        .filter(|range| !range.contains(','))
        .and_then(|range| range.split_once('-'))
    else {
        return whole;
    };
    let part = match (first.trim().parse::<u64>(), last.trim()) {
        (Ok(first), "") => first..total,
        (Ok(first), last) => match last.parse::<u64>() {
            Ok(last) if last >= first => first..last.saturating_add(1).min(total),
            _ => return whole,
        },
        // The last so many bytes.
        (Err(_), last) if first.trim().is_empty() => match last.parse::<u64>() {
            Ok(0) => return None,
            Ok(length) => total.saturating_sub(length)..total,
            Err(_) => return whole,
        },
        _ => return whole,
    };
    (part.start < total).then_some((StatusCode::PARTIAL_CONTENT, part))
}

fn past_the_end(total: u64) -> Response {
    (
        StatusCode::RANGE_NOT_SATISFIABLE,
        [(header::CONTENT_RANGE, format!("bytes */{total}"))],
    )
        .into_response()
}

fn media_answer(
    status: StatusCode,
    path: &str,
    part: &std::ops::Range<u64>,
    total: u64,
    body: Body,
) -> Response {
    let mut answer = file_answer(status, path)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, part.end - part.start);
    if status == StatusCode::PARTIAL_CONTENT {
        answer = answer.header(
            header::CONTENT_RANGE,
            format!("bytes {}-{}/{total}", part.start, part.end - 1),
        );
    }
    answer
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// A video or a sound of a checkout's page on its way to a player.
struct MediaRead {
    route: FileRoute,
    channel: Arc<dyn NodeLink>,
    path: String,
    /// The file the answer began with; another at its path ends the answer.
    file: hide_node_link::bytes::FileStamp,
    at: u64,
    end: u64,
}

/// One read of a page's media file, up to `length` bytes from `offset`, once
/// one of the route's reads is free.
async fn read_media(
    route: &FileRoute,
    channel: &Arc<dyn NodeLink>,
    path: &str,
    offset: u64,
    length: u64,
) -> Result<hide_node_link::bytes::Range, &'static str> {
    let permit = Arc::clone(&route.requests)
        .acquire_owned()
        .await
        .map_err(|_| "file_unavailable")?;
    let (route, channel, path) = (route.clone(), Arc::clone(channel), path.to_owned());
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        route.still_shown()?;
        node_access::read_bytes(
            channel.as_ref(),
            &route.source.checkout_path,
            &path,
            offset,
            length,
        )
        .map_err(|_| "file_unavailable")
    })
    .await
    .map_err(|_| "file_unavailable")?
}

/// Answers a video or a sound the page declares, any part of it, a read at a
/// time as the player takes it: up to the size a video's own View reads
/// (`boundary::MAX_FILE_BYTES`), with one read of it held. The View, its owner
/// and the file are looked at again before each read, so a page that closed
/// reads nothing more.
async fn serve_media(
    route: FileRoute,
    channel: Arc<dyn NodeLink>,
    path: String,
    headers: &HeaderMap,
) -> Response {
    let found = match read_media(&route, &channel, &path, 0, 0).await {
        Ok(found) if found.total > crate::boundary::MAX_FILE_BYTES => {
            return file_refused("file_too_large");
        }
        Ok(found) => found,
        Err(reason) => return file_refused(reason),
    };
    let total = found.total;
    let Some((status, part)) = media_part(headers, total) else {
        return past_the_end(total);
    };
    let read = MediaRead {
        route,
        channel,
        path: path.clone(),
        file: found.file,
        at: part.start,
        end: part.end,
    };
    let body = Body::from_stream(futures_util::stream::try_unfold(
        read,
        |mut read| async move {
            if read.at >= read.end {
                return Ok(None);
            }
            match next_media(&read).await {
                Ok(bytes) => {
                    read.at += bytes.len() as u64;
                    Ok(Some((bytes, read)))
                }
                // The answer has begun, so a cut body is what says it: the
                // player asks again from there and hears the reason's status.
                Err(reason) => {
                    hide_core::diagnostic!(
                        serde_json::json!({"component":"browser_routes","kind":"media.cut","reason":reason})
                    );
                    Err(std::io::Error::other(reason))
                }
            }
        },
    ));
    media_answer(status, &path, &part, total, body)
}

async fn next_media(read: &MediaRead) -> Result<Vec<u8>, &'static str> {
    let wanted = (read.end - read.at).min(MEDIA_READ_BYTES);
    let range = read_media(&read.route, &read.channel, &read.path, read.at, wanted).await?;
    if range.file != read.file {
        return Err("file_changed");
    }
    let bytes = range.bytes().map_err(|_| "file_unavailable")?;
    if range.offset != read.at || bytes.is_empty() || bytes.len() as u64 > wanted {
        return Err("file_unavailable");
    }
    Ok(bytes)
}

/// A checkout file a route serves, whole, read through the node that holds
/// the checkout: refused past `MAX_FILE_BYTES` and when it changes between
/// two of its ranges.
fn read_checkout_file(
    channel: &dyn NodeLink,
    root: &str,
    path: &str,
) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::new();
    let mut stamp = None;
    loop {
        let range = node_access::read_bytes(
            channel,
            root,
            path,
            bytes.len() as u64,
            hide_host::bytes::MAX_RANGE,
        )
        .map_err(|_| "file_unavailable")?;
        if range.total > MAX_FILE_BYTES {
            return Err("file_too_large");
        }
        if stamp.as_ref().is_some_and(|old| old != &range.file) {
            return Err("file_changed");
        }
        stamp = Some(range.file.clone());
        let chunk = range.bytes().map_err(|_| "file_unavailable")?;
        if chunk.is_empty() && (bytes.len() as u64) < range.total {
            return Err("file_unavailable");
        }
        bytes.extend_from_slice(&chunk);
        if bytes.len() as u64 >= range.total {
            return Ok(bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real node request loop and its proxy, over the same local-stream
    /// transport used for an inbound link. No terminals, hooks or kit calls
    /// run, and the page sources below belong to this fixture alone.
    struct DevicePages {
        link: RemoteHost,
        worker: std::sync::Mutex<Option<std::thread::JoinHandle<()>>>,
        displays: std::sync::Mutex<HashMap<String, BrowserRouteSource>>,
    }

    impl Drop for DevicePages {
        fn drop(&mut self) {
            self.link.close("fixture ended");
            if let Some(worker) = self.worker.get_mut().unwrap().take() {
                let _ = worker.join();
            }
        }
    }

    impl PageSources for DevicePages {
        fn own_node(&self) -> &str {
            "host"
        }
        fn source(
            &self,
            device: &str,
            checkout: &str,
            view: &str,
            load: u64,
        ) -> Result<Option<BrowserRouteSource>, &'static str> {
            Ok(self
                .displays
                .lock()
                .unwrap()
                .get(view)
                .filter(|source| {
                    source.device_id == device
                        && source.checkout_path == checkout
                        && source.load == load
                })
                .cloned())
        }
        fn way(&self, _device: &str) -> Result<Way, &'static str> {
            Ok(Way::Device(self.link.clone()))
        }

        fn outside_read(
            &self,
            _grant: &str,
            _file: Option<&str>,
            _limit: u64,
        ) -> Result<OutsideBytes, &'static str> {
            Err("file_page_unavailable")
        }
    }

    fn device_pages() -> Arc<DevicePages> {
        let (near, far) = hide_platform::ipc::LocalStream::pair().unwrap();
        let worker = std::thread::spawn(move || {
            let input = far.duplicate();
            let end = far.shutdown_handle();
            let carrier_end = far.shutdown_handle();
            crate::node_streams::serve(
                input,
                far,
                move || carrier_end.shutdown(),
                None,
                |input, output| {
                    let services = hide_host::serve::Services::none(
                        hide_host::serve::LinkEnd::Shut(Box::new(move || end.shutdown())),
                    );
                    hide_host::serve::serve_with(input, output, services)
                },
            )
            .unwrap();
        });
        let link = hide_node::ssh::host::over_local_stream(
            "device-pages-test",
            near,
            None,
            Box::new(|_| {}),
        )
        .unwrap();
        // A device's link is greeted before any page is opened on it, on a
        // thread of its own as a link's calls are (they block).
        let greeting = link.clone();
        std::thread::spawn(move || {
            hide_node_link::call_as::<hide_node_link::protocol::Hello>(
                &greeting,
                hide_node_link::protocol::Call::Hello,
                Duration::from_secs(30),
            )
        })
        .join()
        .unwrap()
        .expect("the fixture's node greets");
        Arc::new(DevicePages {
            link,
            worker: std::sync::Mutex::new(Some(worker)),
            displays: std::sync::Mutex::default(),
        })
    }

    async fn proxy_request(route: &Resolved, credential: Option<&str>, address: &str) -> Vec<u8> {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut connection =
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, route.proxy_port.unwrap()))
                .await
                .unwrap();
        let auth = credential
            .map(|secret| {
                format!(
                    "Proxy-Authorization: Basic {}\r\n",
                    base64::engine::general_purpose::STANDARD.encode(format!("hide:{secret}"))
                )
            })
            .unwrap_or_default();
        connection
            .write_all(
                format!(
                    "GET {address} HTTP/1.1\r\nHost: fixture\r\n{auth}Connection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut answer = Vec::new();
        tokio::time::timeout(Duration::from_secs(30), connection.read_to_end(&mut answer))
            .await
            .unwrap()
            .unwrap();
        answer
    }

    // The approved reach rows all have one answer, for both entrances:
    // preserve the address, use the owning device's endpoint and storage.
    // No showing-computer DNS lookup or local/public classification occurs.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn device_web_addresses_have_one_egress_in_the_window_and_screen() {
        let pages = device_pages();
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().insert(1);
        let routes = BrowserRoutes::new(pages.clone(), Some(views.clone()));
        let pid = std::process::id() as i32;
        let mut endpoint = None;
        for (n, address) in [
            "http://localhost:3000/",
            "http://10.1.2.3/",
            "http://100.64.0.1/",
            "http://169.254.169.254/",
            "http://[fe80::1]/",
            "http://printer.local/",
            "http://printer/",
            "https://public.example/",
            "http://public-resolves-private.example/",
            "http://0.0.0.0:3000/",
            "http://[::]:3000/",
        ]
        .into_iter()
        .enumerate()
        {
            let source = display("device-a", "/repo", address, n as u64);
            pages.displays.lock().unwrap().insert("d1".into(), source);
            let window = routes
                .resolve(
                    "device-a".into(),
                    "/repo".into(),
                    "d1".into(),
                    n as u64,
                    pid,
                )
                .await
                .unwrap();
            let (screen, own) = routes
                .resolve_for_screen(
                    "device-a".into(),
                    "/repo".into(),
                    "d1".into(),
                    n as u64,
                    screen(1, 1),
                )
                .await
                .unwrap();
            assert!(!own);
            assert_eq!(window.url, address);
            assert_eq!(screen.url, address);
            assert_eq!(window.device, "device-a");
            assert!(window.proxy_port.is_some());
            assert_eq!(window.proxy_port, screen.proxy_port);
            assert_ne!(
                window.proxy_secret, screen.proxy_secret,
                "the two owners have separate credentials"
            );
            if n == 0 {
                endpoint = window.proxy_port;
            }
        }
        assert!(endpoint.is_some());
        pages.link.close("test complete");
    }

    // A fabricated device, checkout, display or load cannot choose a route.
    // A local process with no secret, another device, another guest, and an
    // ended display/seat cannot borrow a live owner's authenticated endpoint.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_endpoint_dials_only_for_its_live_device_and_owner() {
        let pages = device_pages();
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().extend([1, 2]);
        let routes = BrowserRoutes::new(pages.clone(), Some(views.clone()));
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = format!("http://{}/lan", server.local_addr().unwrap());
        for (id, device) in [("d1", "device-a"), ("d2", "device-b")] {
            pages
                .displays
                .lock()
                .unwrap()
                .insert(id.into(), display(device, "/repo", &address, 1));
        }
        let ask = |device: &str, id: &str, owner| {
            routes.resolve_for_screen(device.into(), "/repo".into(), id.into(), 1, owner)
        };
        let (first, _) = ask("device-a", "d1", screen(1, 1)).await.unwrap();
        let (other_owner, _) = ask("device-a", "d1", screen(2, 2)).await.unwrap();
        let (other_device, _) = ask("device-b", "d2", screen(1, 1)).await.unwrap();
        assert_eq!(first.proxy_port, other_owner.proxy_port);
        assert_ne!(first.proxy_port, other_device.proxy_port);
        assert_eq!(
            ask("device-b", "d1", screen(1, 1)).await.err(),
            Some("view_unavailable")
        );
        assert_eq!(
            ask("device-a", "missing", screen(1, 1)).await.err(),
            Some("view_unavailable")
        );
        assert_eq!(
            routes
                .resolve_for_screen(
                    "device-a".into(),
                    "/elsewhere".into(),
                    "d1".into(),
                    1,
                    screen(1, 1)
                )
                .await
                .err(),
            Some("view_unavailable")
        );
        assert_eq!(
            routes
                .resolve_for_screen(
                    "device-a".into(),
                    "/repo".into(),
                    "d1".into(),
                    2,
                    screen(1, 1)
                )
                .await
                .err(),
            Some("view_unavailable")
        );
        for secret in [None, other_device.proxy_secret.as_deref()] {
            assert!(
                proxy_request(&first, secret, &address)
                    .await
                    .starts_with(b"HTTP/1.1 407")
            );
        }
        // Exactly one dial is admitted, through the node's real HTTP proxy.
        let serving = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut socket, _) = server.accept().await.unwrap();
            let mut head = [0; 4096];
            let read = socket.read(&mut head).await.unwrap();
            assert!(head[..read].starts_with(b"GET /lan HTTP/1.1"));
            socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nDEVICE",
                )
                .await
                .unwrap();
            server
        });
        let response = proxy_request(&first, first.proxy_secret.as_deref(), &address).await;
        assert!(
            response.ends_with(b"DEVICE"),
            "{}",
            String::from_utf8_lossy(&response)
        );
        let server = serving.await.unwrap();
        routes
            .release_for_screen("device-a", "/repo", "d1", 1, screen(1, 1))
            .await;
        assert!(
            proxy_request(&first, first.proxy_secret.as_deref(), &address)
                .await
                .starts_with(b"HTTP/1.1 407")
        );
        views.0.lock().unwrap().remove(&2);
        assert!(
            proxy_request(&other_owner, other_owner.proxy_secret.as_deref(), &address)
                .await
                .starts_with(b"HTTP/1.1 407")
        );
        // Nonblocking observation: refused connections queued no dial at all.
        let mut ready = Box::pin(server.accept());
        assert!(futures_util::poll!(&mut ready).is_pending());
        pages.link.close("test complete");
    }

    /// Redirects, links and history changes keep the display's load. Its
    /// live HTTP(S) route survives them, including another route's prune;
    /// changing the load or leaving the web ends its authority.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_route_survives_its_pages_same_load_web_moves() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let pages = device_pages();
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().insert(1);
        let routes = BrowserRoutes::new(pages.clone(), Some(views));
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = format!("http://{}/lan", server.local_addr().unwrap());
        pages
            .displays
            .lock()
            .unwrap()
            .insert("anchor".into(), display("device-b", "/repo", &address, 1));
        let pid = std::process::id() as i32;
        let anchor = routes
            .resolve("device-b".into(), "/repo".into(), "anchor".into(), 1, pid)
            .await
            .unwrap();
        let serving = tokio::spawn(async move {
            for _ in 0..12 {
                let (mut socket, _) = server.accept().await.unwrap();
                let mut head = [0; 4096];
                assert!(socket.read(&mut head).await.unwrap() > 0);
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
                    )
                    .await
                    .unwrap();
            }
        });
        for screen_owner in [false, true] {
            pages
                .displays
                .lock()
                .unwrap()
                .insert("d1".into(), display("device-a", "/repo", &address, 1));
            let route = if screen_owner {
                routes
                    .resolve_for_screen(
                        "device-a".into(),
                        "/repo".into(),
                        "d1".into(),
                        1,
                        screen(1, 1),
                    )
                    .await
                    .unwrap()
                    .0
            } else {
                routes
                    .resolve("device-a".into(), "/repo".into(), "d1".into(), 1, pid)
                    .await
                    .unwrap()
            };
            for moved in [
                "http://localhost:3000/app#fragment",
                "http://device.local/redirect",
                "https://other.example/link",
                "http://192.168.1.9/query?v=2",
                "https://other.example/history",
                "http://localhost:3000/app#back",
            ] {
                pages.displays.lock().unwrap().get_mut("d1").unwrap().url = moved.into();
                routes
                    .resolve("device-b".into(), "/repo".into(), "anchor".into(), 1, pid)
                    .await
                    .unwrap();
                let refreshed = if screen_owner {
                    routes
                        .resolve_for_screen(
                            "device-a".into(),
                            "/repo".into(),
                            "d1".into(),
                            1,
                            screen(1, 1),
                        )
                        .await
                        .unwrap()
                        .0
                } else {
                    routes
                        .resolve("device-a".into(), "/repo".into(), "d1".into(), 1, pid)
                        .await
                        .unwrap()
                };
                assert_eq!(refreshed.source_url, moved);
                assert_eq!(refreshed.proxy_port, route.proxy_port);
                assert_eq!(refreshed.proxy_secret, route.proxy_secret);
                let answer = proxy_request(&route, route.proxy_secret.as_deref(), &address).await;
                assert!(
                    answer.ends_with(b"OK"),
                    "same-load move to {moved}: {}",
                    String::from_utf8_lossy(&answer)
                );
            }
            for refused in ["file:///repo/index.html", "about:blank"] {
                pages.displays.lock().unwrap().get_mut("d1").unwrap().url = refused.into();
                assert!(
                    proxy_request(&route, route.proxy_secret.as_deref(), &address)
                        .await
                        .starts_with(b"HTTP/1.1 407"),
                    "{refused}"
                );
            }
            {
                let mut changed = pages.displays.lock().unwrap();
                let source = changed.get_mut("d1").unwrap();
                source.url = address.clone();
                source.load = 2;
            }
            assert!(
                proxy_request(&route, route.proxy_secret.as_deref(), &address)
                    .await
                    .starts_with(b"HTTP/1.1 407")
            );
        }
        assert!(anchor.proxy_port.is_some());
        tokio::time::timeout(Duration::from_secs(30), serving)
            .await
            .unwrap()
            .unwrap();
        pages.link.close("test complete");
    }

    /// The existing tunnel bound is the owner's, across its devices. A
    /// busy owner cannot take another owner's places, and a closed tunnel
    /// makes room without replacing any of its still-live peers.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn device_tunnels_share_the_owners_cap_and_recover_after_a_close() {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        async fn tunnel(route: &Resolved, port: u16) -> (tokio::net::TcpStream, String) {
            let mut socket =
                tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, route.proxy_port.unwrap()))
                    .await
                    .unwrap();
            let auth = base64::engine::general_purpose::STANDARD
                .encode(format!("hide:{}", route.proxy_secret.as_ref().unwrap()));
            socket.write_all(format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\nHost: fixture\r\nProxy-Authorization: Basic {auth}\r\n\r\n").as_bytes()).await.unwrap();
            let mut head = Vec::new();
            tokio::time::timeout(Duration::from_secs(45), async {
                while !head.ends_with(b"\r\n\r\n") {
                    head.push(socket.read_u8().await.unwrap());
                }
            })
            .await
            .unwrap();
            (socket, String::from_utf8(head).unwrap())
        }
        let pages = device_pages();
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().insert(1);
        let routes = BrowserRoutes::new(pages.clone(), Some(views));
        for (view, device) in [("a", "device-a"), ("b", "device-b")] {
            pages.displays.lock().unwrap().insert(
                view.into(),
                display(device, "/repo", "http://printer.local/", 1),
            );
        }
        let pid = std::process::id() as i32;
        let a = routes
            .resolve("device-a".into(), "/repo".into(), "a".into(), 1, pid)
            .await
            .unwrap();
        let b = routes
            .resolve("device-b".into(), "/repo".into(), "b".into(), 1, pid)
            .await
            .unwrap();
        let guest = routes
            .resolve_for_screen(
                "device-a".into(),
                "/repo".into(),
                "a".into(),
                1,
                screen(1, 1),
            )
            .await
            .unwrap()
            .0;
        let origin = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = origin.local_addr().unwrap().port();
        let mut sockets = Vec::new();
        let mut origins = Vec::new();
        for _ in 0..16 {
            let (socket, head) = tunnel(&a, port).await;
            assert!(head.starts_with("HTTP/1.1 200"), "{head}");
            sockets.push(socket);
            origins.push(origin.accept().await.unwrap().0);
        }
        let (other, head) = tunnel(&guest, port).await;
        assert!(head.starts_with("HTTP/1.1 200"), "another owner: {head}");
        origins.push(origin.accept().await.unwrap().0);
        let (_, head) = tunnel(&b, port).await;
        assert!(
            head.starts_with("HTTP/1.1 503") && head.contains("busy"),
            "{head}"
        );
        let mut unexpected = Box::pin(origin.accept());
        assert!(
            futures_util::poll!(&mut unexpected).is_pending(),
            "the refused tunnel dialed"
        );
        drop(unexpected);
        // Every existing tunnel is still alive after the refusal.
        for (n, socket) in sockets.iter_mut().enumerate() {
            socket.write_u8(n as u8).await.unwrap();
            assert_eq!(origins[n].read_u8().await.unwrap(), n as u8);
        }
        // The window closes a tunnel: its origin reads the end through the
        // device and closes its own side, as a server does, which ends the
        // tunnel and frees its place. A direction is a link stream's own,
        // so the window's end alone leaves the origin's answer its way back.
        drop(sockets.pop());
        let mut ended = origins.remove(sockets.len());
        assert_eq!(
            ended.read(&mut [0_u8; 1]).await.unwrap(),
            0,
            "the window's close did not reach its origin"
        );
        drop(ended);
        let (recovered, head) = tunnel(&b, port).await;
        assert!(head.starts_with("HTTP/1.1 200"), "after a close: {head}");
        origins.push(origin.accept().await.unwrap().0);
        drop((sockets, other, recovered, origins));
        pages.link.close("test complete");
    }

    /// The endpoint credential ends at the host, and a binary request body
    /// reaches the origin unchanged even when it looks like HTTP headers.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_post_preserves_its_binary_body_and_hides_its_proxy_credential() {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        const BODY: &[u8] = b"Proxy-Authorization: untouched\r\n\r\n\xff\0last";
        let pages = device_pages();
        let routes = BrowserRoutes::new(pages.clone(), None);
        let origin = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = format!("http://{}/post", origin.local_addr().unwrap());
        pages
            .displays
            .lock()
            .unwrap()
            .insert("d1".into(), display("device-a", "/repo", &address, 1));
        let route = routes
            .resolve(
                "device-a".into(),
                "/repo".into(),
                "d1".into(),
                1,
                std::process::id() as i32,
            )
            .await
            .unwrap();
        let serving = tokio::spawn(async move {
            let (mut socket, _) = origin.accept().await.unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(socket.read_u8().await.unwrap());
            }
            let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
            assert!(head.starts_with("post /post http/1.1"));
            assert!(!head.contains("proxy-authorization"));
            let mut body = vec![0; BODY.len()];
            socket.read_exact(&mut body).await.unwrap();
            assert_eq!(body, BODY);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK")
                .await
                .unwrap();
        });
        let mut socket =
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, route.proxy_port.unwrap()))
                .await
                .unwrap();
        let auth = base64::engine::general_purpose::STANDARD
            .encode(format!("hide:{}", route.proxy_secret.unwrap()));
        let mut request = format!("POST {address} HTTP/1.1\r\nHost: fixture\r\nProxy-Authorization: Basic {auth}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", BODY.len()).into_bytes();
        request.extend_from_slice(BODY);
        socket.write_all(&request).await.unwrap();
        let mut answer = Vec::new();
        tokio::time::timeout(Duration::from_secs(30), socket.read_to_end(&mut answer))
            .await
            .unwrap()
            .unwrap();
        assert!(answer.ends_with(b"OK"));
        serving.await.unwrap();
        pages.link.close("test complete");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_route_refuses_non_web_schemes_and_invalid_authorities() {
        let pages = device_pages();
        let routes = BrowserRoutes::new(pages.clone(), None);
        for (load, address) in [
            "ftp://device/file",
            "ws://device/socket",
            "data:text/html,hello",
            "http://user:secret@device/",
            "http://device:0/",
            "http:///missing-host",
        ]
        .into_iter()
        .enumerate()
        {
            pages.displays.lock().unwrap().insert(
                "d1".into(),
                display("device-a", "/repo", address, load as u64),
            );
            assert_eq!(
                routes
                    .resolve(
                        "device-a".into(),
                        "/repo".into(),
                        "d1".into(),
                        load as u64,
                        std::process::id() as i32
                    )
                    .await
                    .err(),
                Some("route_invalid"),
                "{address}"
            );
        }
        assert!(
            routes.routes.lock().await.is_empty(),
            "a refusal reserved no endpoint"
        );
        pages.link.close("test complete");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn eight_live_device_endpoints_refuse_a_ninth_and_reclaim_finished_displays_first() {
        let pages = device_pages();
        let routes = BrowserRoutes::new(pages.clone(), None);
        let pid = std::process::id() as i32;
        for n in 0..9 {
            pages.displays.lock().unwrap().insert(
                format!("d{n}"),
                display(&format!("device-{n}"), "/repo", "http://printer.local/", 1),
            );
        }
        let ask = |n| {
            routes.resolve(
                format!("device-{n}"),
                "/repo".into(),
                format!("d{n}"),
                1,
                pid,
            )
        };
        let mut first = None;
        for n in 0..8 {
            let resolved = ask(n).await.unwrap();
            if n == 0 {
                first = Some(resolved.proxy_port);
            }
        }
        assert_eq!(ask(8).await.err(), Some("browser_device_limit"));
        assert_eq!(ask(0).await.unwrap().proxy_port, first.unwrap());
        pages.displays.lock().unwrap().remove("d1");
        assert!(
            ask(8).await.is_ok(),
            "finished display reclaimed before the cap"
        );
        assert_eq!(
            ask(0).await.unwrap().proxy_port,
            first.unwrap(),
            "the still-used endpoint survives"
        );
        pages.link.close("test complete");
    }

    // A response larger than anything the link holds, to a window that
    // reads slower than its origin writes: the origin waits for the window,
    // so every byte arrives and the body ends where its origin ended it,
    // with a length or without one. Before the link's streams waited for
    // their reader, this window was cut about 3 MiB behind.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_slow_window_gets_all_of_a_large_device_response_for_both_http_lengths() {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        const BYTES: usize = 50 * 1024 * 1024;
        for length in [false, true] {
            let pages = device_pages();
            let routes = BrowserRoutes::new(pages.clone(), None);
            let origin = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let address = origin.local_addr().unwrap();
            let source = format!("https://{address}/response");
            pages
                .displays
                .lock()
                .unwrap()
                .insert("d1".into(), display("device-a", "/repo", &source, 1));
            let route = routes
                .resolve(
                    "device-a".into(),
                    "/repo".into(),
                    "d1".into(),
                    1,
                    std::process::id() as i32,
                )
                .await
                .unwrap();
            let sending = tokio::spawn(async move {
                let (mut socket, _) = origin.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(socket.read_u8().await.unwrap());
                }
                let head = if length {
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {BYTES}\r\n\r\n")
                } else {
                    "HTTP/1.0 200 OK\r\n\r\n".into()
                };
                socket.write_all(head.as_bytes()).await.unwrap();
                let chunk = [0x5a; 32 * 1024];
                for _ in 0..BYTES / chunk.len() {
                    socket
                        .write_all(&chunk)
                        .await
                        .expect("the window's connection was cut");
                }
                socket.shutdown().await.unwrap();
            });
            let mut browser =
                tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, route.proxy_port.unwrap()))
                    .await
                    .unwrap();
            let credential = base64::engine::general_purpose::STANDARD
                .encode(format!("hide:{}", route.proxy_secret.unwrap()));
            browser.write_all(format!("CONNECT {address} HTTP/1.1\r\nHost: {address}\r\nProxy-Authorization: Basic {credential}\r\n\r\n").as_bytes()).await.unwrap();
            let mut connected = Vec::new();
            while !connected.ends_with(b"\r\n\r\n") {
                connected.push(browser.read_u8().await.unwrap());
            }
            assert!(connected.starts_with(b"HTTP/1.1 200"));
            browser
                .write_all(b"GET /response HTTP/1.1\r\nHost: fixture\r\n\r\n")
                .await
                .unwrap();
            let mut head = Vec::new();
            while !head.ends_with(b"\r\n\r\n") {
                head.push(browser.read_u8().await.unwrap());
            }
            let mut received = 0;
            let mut chunk = vec![0_u8; 64 * 1024];
            let whole = tokio::time::timeout(Duration::from_secs(300), async {
                loop {
                    let read = browser.read(&mut chunk).await.unwrap_or_else(|error| {
                        panic!("Content-Length={length}: cut after {received} bytes: {error}")
                    });
                    if read == 0 {
                        break;
                    }
                    assert!(chunk[..read].iter().all(|byte| *byte == 0x5a));
                    received += read;
                    tokio::time::sleep(Duration::from_millis(5)).await; // wait-ok: the workload, a window limited to one read each 5 ms
                }
            })
            .await;
            assert!(whole.is_ok(), "Content-Length={length}: the response hung");
            assert_eq!(received, BYTES, "Content-Length={length}");
            sending.await.unwrap();
            pages.link.close("test complete");
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_ended_device_link_is_refused_by_cause_in_the_window_and_screen() {
        let pages = device_pages();
        pages.displays.lock().unwrap().insert(
            "d1".into(),
            display("device-a", "/repo", "http://127.0.0.1:3000/", 1),
        );
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().insert(1);
        let routes = BrowserRoutes::new(pages.clone(), Some(views));
        let pid = std::process::id() as i32;
        routes
            .resolve("device-a".into(), "/repo".into(), "d1".into(), 1, pid)
            .await
            .unwrap();
        routes
            .resolve_for_screen(
                "device-a".into(),
                "/repo".into(),
                "d1".into(),
                1,
                screen(1, 1),
            )
            .await
            .unwrap();
        pages.link.close("the device disconnected");
        assert_eq!(
            routes
                .resolve("device-a".into(), "/repo".into(), "d1".into(), 1, pid)
                .await
                .err(),
            Some("host_unavailable")
        );
        assert_eq!(
            routes
                .resolve_for_screen(
                    "device-a".into(),
                    "/repo".into(),
                    "d1".into(),
                    1,
                    screen(1, 1)
                )
                .await
                .err(),
            Some("host_unavailable")
        );
    }

    /// What ends a device's response in the middle of its body.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Cut {
        /// The device's link ends.
        Link,
        /// The page's origin resets its connection.
        Origin,
    }

    /// A device page's HTTPS response (bytes inside `CONNECT`, which no
    /// hop frames) that `cut` ends after its first part: how the window's
    /// read of it ended, and how many body bytes it read.
    async fn cut_response(cut: Cut, length: bool) -> (std::io::Result<()>, usize) {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        const PART: usize = 256 * 1024;
        let pages = device_pages();
        let routes = BrowserRoutes::new(pages.clone(), None);
        let origin = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = origin.local_addr().unwrap();
        let source = format!("https://{address}/response");
        pages
            .displays
            .lock()
            .unwrap()
            .insert("d1".into(), display("device-a", "/repo", &source, 1));
        let route = routes
            .resolve(
                "device-a".into(),
                "/repo".into(),
                "d1".into(),
                1,
                std::process::id() as i32,
            )
            .await
            .unwrap();
        let (arrived, part_arrived) = tokio::sync::oneshot::channel::<()>();
        let sending = tokio::spawn(async move {
            let (mut socket, _) = origin.accept().await.unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                request.push(socket.read_u8().await.unwrap());
            }
            let head = if length {
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", 4 * PART)
            } else {
                "HTTP/1.0 200 OK\r\n\r\n".into()
            };
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(&vec![0x5a; PART]).await.unwrap();
            // The window read the part before anything ends the response.
            let _ = part_arrived.await;
            if cut == Cut::Origin {
                socket.set_zero_linger().unwrap();
                drop(socket);
            } else {
                // Held open: the link ends under it.
                let _ = socket.read_u8().await;
            }
        });
        let mut browser =
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, route.proxy_port.unwrap()))
                .await
                .unwrap();
        let credential = base64::engine::general_purpose::STANDARD
            .encode(format!("hide:{}", route.proxy_secret.unwrap()));
        browser.write_all(format!("CONNECT {address} HTTP/1.1\r\nHost: {address}\r\nProxy-Authorization: Basic {credential}\r\n\r\n").as_bytes()).await.unwrap();
        let mut connected = Vec::new();
        while !connected.ends_with(b"\r\n\r\n") {
            connected.push(browser.read_u8().await.unwrap());
        }
        assert!(connected.starts_with(b"HTTP/1.1 200"));
        browser
            .write_all(b"GET /response HTTP/1.1\r\nHost: fixture\r\n\r\n")
            .await
            .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(browser.read_u8().await.unwrap());
        }
        let mut part = vec![0_u8; PART];
        browser.read_exact(&mut part).await.unwrap();
        let mut read = PART;
        arrived.send(()).unwrap();
        if cut == Cut::Link {
            pages.link.close("the device disconnected");
        }
        let mut rest = Vec::new();
        let ended = tokio::time::timeout(Duration::from_secs(60), browser.read_to_end(&mut rest))
            .await
            .expect("the cut response never ended");
        read += rest.len();
        sending.abort();
        pages.link.close("test complete");
        (ended.map(|_| ()), read)
    }

    // A link that ends under a response is a failure the window sees: its
    // socket is reset, so a body with no length is never read as complete.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_link_that_ends_mid_response_resets_the_windows_socket() {
        for length in [false, true] {
            let (ended, read) = cut_response(Cut::Link, length).await;
            assert_eq!(
                ended.unwrap_err().kind(),
                std::io::ErrorKind::ConnectionReset,
                "Content-Length={length}, bytes={read}"
            );
        }
    }

    // An origin that resets inside `CONNECT` ends the window's connection
    // without a failure, as it always did: the device's proxy joins the two
    // connections and has only an end to pass on. A body with a length is
    // short of it; one with no length reads as complete
    // (docs/install/systems.md).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_origins_reset_inside_connect_ends_the_windows_connection_without_a_failure() {
        for length in [false, true] {
            let (ended, read) = cut_response(Cut::Origin, length).await;
            assert!(ended.is_ok(), "Content-Length={length}: {ended:?}");
            assert!(read < 4 * 256 * 1024, "Content-Length={length}");
        }
    }

    fn route_request(checkout_path: &str) -> RouteRequest {
        RouteRequest {
            device_id: "node-1".to_owned(),
            checkout_path: checkout_path.to_owned(),
            id: "view-1".to_owned(),
            load: 1,
            owner_pid: 42,
        }
    }

    #[test]
    fn a_page_of_desks_own_desk_is_a_route_the_host_may_ask_for() {
        assert!(is_page_checkout("hide:desk"));
        assert!(is_page_checkout("hide:desk/thread/12"));
        assert!(!is_page_checkout("hide:desk:12"));
        assert!(route_request("hide:desk").valid());
        assert!(route_request("/work/repo").valid());
        assert!(!route_request("hide:other").valid());
        assert!(!route_request("relative/repo").valid());
    }

    #[test]
    fn every_admitted_loopback_address_has_a_loopback_target() {
        for address in [
            "http://localhost:5173/",
            "http://localhost.:5173/",
            "http://127.0.0.1:5173/",
            "http://127.0.0.2:5173/",
            "http://[::1]:5173/",
            "http://[0:0:0:0:0:0:0:1]:5173/",
            "http://[::ffff:127.0.0.1]:5173/",
        ] {
            let (_, port, host, _) = loopback_target(address).expect(address);
            assert_eq!(port, 5173);
            assert!(crate::browser_cli::loopback_ip(&host).is_some());
        }
        assert_eq!(
            crate::browser_cli::loopback_ip("[::ffff:127.0.0.1]"),
            Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
        );
    }

    #[test]
    fn forwarded_https_retains_localhost_certificate_name_and_scheme() {
        let (scheme, _, host, tail) =
            loopback_target("HTTPS://localhost:8443/secure?q=1").expect("admitted loopback URL");
        assert_eq!(
            forwarded_url(&scheme, &host, "127.0.0.1:49152".parse().unwrap(), &tail),
            "https://localhost:49152/secure?q=1"
        );
        assert_eq!(
            forwarded_url(
                "https",
                "127.0.0.2",
                "127.0.0.2:49152".parse().unwrap(),
                "/"
            ),
            "https://127.0.0.2:49152/"
        );
    }

    /// A machine whose own node is `host`, whose display `source` names
    /// is `source`, read off disk through this process's own node; every
    /// other display is `others`' by its id. Device `device-c`'s files are
    /// read the same way, standing in for its node link.
    struct OneDisplay {
        core: Option<Arc<Mux>>,
        observed: watch::Sender<u64>,
        source: std::sync::Mutex<Option<BrowserRouteSource>>,
        others: std::sync::Mutex<HashMap<String, BrowserRouteSource>>,
        /// The outside files the window here holds, by grant: each file,
        /// whose folder its page's other files are read from.
        granted: std::sync::Mutex<HashMap<String, std::path::PathBuf>>,
    }

    impl PageSources for OneDisplay {
        fn own_node(&self) -> &str {
            "host"
        }

        fn source(
            &self,
            _device: &str,
            _checkout: &str,
            view: &str,
            load: u64,
        ) -> Result<Option<BrowserRouteSource>, &'static str> {
            let source = self
                .others
                .lock()
                .unwrap()
                .get(view)
                .cloned()
                .or_else(|| self.source.lock().unwrap().clone());
            self.observed.send_modify(|count| *count += 1);
            Ok(source.filter(|source| source.load == load))
        }

        fn way(&self, device: &str) -> Result<Way, &'static str> {
            if let Some(core) = &self.core {
                return Ok(Way::Core(core.clone()));
            }
            if device == "host" || device == "device-c" {
                Ok(Way::Own(Arc::new(hide_node::Local::of_process())))
            } else {
                Err("host_unavailable")
            }
        }

        /// Stands in for `OutsideFiles::read`, which itself keeps a read
        /// inside the grant's folder.
        fn outside_read(
            &self,
            grant: &str,
            file: Option<&str>,
            limit: u64,
        ) -> Result<OutsideBytes, &'static str> {
            let held = self.granted.lock().unwrap().get(grant).cloned();
            let held = held.ok_or("file_unavailable")?;
            let target = match file {
                None => held,
                Some(file) => held.parent().unwrap().join(file),
            };
            let bytes = std::fs::read(target).map_err(|_| "file_unavailable")?;
            let total = bytes.len() as u64;
            Ok(OutsideBytes {
                bytes: bytes.into_iter().take(limit as usize).collect(),
                total,
            })
        }
    }

    /// The seats held now.
    #[derive(Default)]
    struct Views(std::sync::Mutex<std::collections::HashSet<u64>>);

    impl ScreenViews for Views {
        fn live(&self, _guest: &PeerKey, seat: u64) -> bool {
            self.0.lock().unwrap().contains(&seat)
        }
    }

    fn guest(byte: u8) -> PeerKey {
        PeerKey::from_bytes([byte; 32])
    }

    /// Guest `byte`'s view seated at `seat`.
    fn screen(byte: u8, seat: u64) -> Owner {
        Owner::Screen {
            guest: guest(byte),
            seat,
        }
    }

    fn display(device: &str, checkout: &str, url: &str, load: u64) -> BrowserRouteSource {
        BrowserRouteSource {
            device_id: device.to_owned(),
            checkout_path: checkout.to_owned(),
            url: url.to_owned(),
            load,
            grant: None,
            outside_kind: None,
        }
    }

    /// A registry over `source`, with the seats `open` held.
    fn registry(
        source: BrowserRouteSource,
        open: &[u64],
    ) -> (Arc<BrowserRoutes>, Arc<OneDisplay>, Arc<Views>) {
        let pages = Arc::new(OneDisplay {
            core: None,
            observed: watch::channel(0).0,
            source: std::sync::Mutex::new(Some(source)),
            others: std::sync::Mutex::default(),
            granted: std::sync::Mutex::default(),
        });
        let views = Arc::new(Views::default());
        views.0.lock().unwrap().extend(open.iter().copied());
        let routes = BrowserRoutes::new(
            Arc::clone(&pages) as Arc<dyn PageSources>,
            Some(Arc::clone(&views) as Arc<dyn ScreenViews>),
        );
        (routes, pages, views)
    }

    /// A GET of `url`'s `path` (the route's own prefix and on), asking for
    /// `range` where one is given, with its answer still to be read.
    async fn asked(url: &str, path: &str, range: Option<&str>) -> tokio::net::TcpStream {
        use tokio::io::AsyncWriteExt;
        let address = url
            .strip_prefix("http://")
            .and_then(|rest| rest.split('/').next())
            .expect("an http route");
        let range = range.map_or(String::new(), |range| format!("Range: {range}\r\n"));
        let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
        stream
            .write_all(
                format!(
                    "GET {path} HTTP/1.1\r\nHost: {address}\r\n{range}Connection: close\r\n\r\n"
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        stream
    }

    /// The status a part of a media file answers with, its `Content-Range`
    /// and the body.
    async fn part(url: &str, path: &str, range: Option<&str>) -> (u16, Option<String>, Vec<u8>) {
        use tokio::io::AsyncReadExt;
        let mut answer = Vec::new();
        asked(url, path, range)
            .await
            .read_to_end(&mut answer)
            .await
            .unwrap();
        let end = answer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a head");
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        let of = head
            .lines()
            .find_map(|line| line.strip_prefix("content-range: "))
            .map(str::to_owned);
        (status, of, answer[end + 4..].to_vec())
    }

    /// The status a GET of `url`'s `path` (the route's own prefix and on)
    /// answers, with the body and its policy header.
    async fn fetch(url: &str, path: &str) -> (u16, Vec<u8>, Option<String>) {
        use tokio::io::AsyncReadExt;
        let mut answer = Vec::new();
        asked(url, path, None)
            .await
            .read_to_end(&mut answer)
            .await
            .unwrap();
        let end = answer
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("a head");
        let head = String::from_utf8_lossy(&answer[..end]).into_owned();
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap();
        let policy = head
            .lines()
            .find_map(|line| line.strip_prefix("content-security-policy: "))
            .map(str::to_owned);
        (status, answer[end + 4..].to_vec(), policy)
    }

    /// The route's own prefix, `/<secret>/`.
    fn prefix(url: &str) -> String {
        let path = url.split_once("://").unwrap().1;
        let secret = path.split('/').nth(1).unwrap();
        format!("/{secret}/")
    }

    // The core reports the page's current address without replacing its
    // load. The collector must keep the page's existing endpoint, including
    // when the report of a move arrives after the file request.
    /// Waits until nothing listens at `address`. A route's server ends when
    /// it sees its route dropped, on a task of its own, so the address may
    /// still take a connection right after the reaper returned.
    async fn closed(address: &str) {
        tokio::time::timeout(Duration::from_secs(30), async {
            while tokio::net::TcpStream::connect(address).await.is_ok() {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("a route still listens at {address}"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_file_route_survives_its_pages_same_load_moves() {
        for (device, in_screen) in [("host", true), ("device-c", false), ("device-c", true)] {
            let place = tempfile::tempdir().unwrap();
            std::fs::write(
                place.path().join("a.html"),
                "<link rel='stylesheet' href='style.css'>",
            )
            .unwrap();
            std::fs::write(place.path().join("style.css"), "body {}").unwrap();
            std::fs::write(place.path().join("sibling.html"), "sibling").unwrap();
            let root = hide_platform::path::to_wire_lossy(place.path());
            let page = hide_platform::path::to_file_url(&format!("{root}/a.html"), "");
            let (routes, pages, _views) = registry(display(device, &root, &page, 3), &[1]);
            let pid = std::process::id() as i32;
            let resolved = if in_screen {
                routes
                    .resolve_for_screen(device.into(), root.clone(), "d1".into(), 3, screen(1, 1))
                    .await
                    .unwrap()
                    .0
            } else {
                routes
                    .resolve(device.into(), root.clone(), "d1".into(), 3, pid)
                    .await
                    .unwrap()
            };
            let at = prefix(&resolved.url);
            assert_eq!(fetch(&resolved.url, &format!("{at}a.html")).await.0, 200);
            // A sibling's address may be reported by history, but declaring
            // it as the current URL grants no additional file read.
            for target in [
                format!("{page}#section"),
                format!("{page}?v=2"),
                hide_platform::path::to_file_url(&format!("{root}/sibling.html"), "#next"),
            ] {
                // Request before core report: retained source still works.
                assert_eq!(fetch(&resolved.url, &format!("{at}style.css")).await.0, 200);
                pages.source.lock().unwrap().as_mut().unwrap().url = target;
                routes.prune_finished().await;
                assert_eq!(fetch(&resolved.url, &format!("{at}a.html")).await.0, 200);
                assert_eq!(fetch(&resolved.url, &format!("{at}style.css")).await.0, 200);
                assert_eq!(
                    fetch(&resolved.url, &format!("{at}sibling.html")).await.0,
                    403
                );
            }
            // Observe two real collector ticks, not a fixed sleep. No file
            // request or route resolution contributes to this observation.
            let mut seen = pages.observed.subscribe();
            let baseline = *seen.borrow();
            let end = crate::ending::Ending::new();
            let reaper = routes.spawn_reaper(Arc::new(AtomicUsize::new(1)), end.clone());
            let _abort = crate::owned_task::AbortOnDrop(reaper.abort_handle());
            tokio::time::timeout(
                Duration::from_secs(10),
                seen.wait_for(|count| *count >= baseline + 2),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(fetch(&resolved.url, &format!("{at}style.css")).await.0, 200);
            // A kind change is refused immediately, before collection.
            pages.source.lock().unwrap().as_mut().unwrap().url = "https://example.test/".into();
            assert_eq!(fetch(&resolved.url, &format!("{at}a.html")).await.0, 410);
            routes.prune_finished().await;
            end.end();
            reaper.await.unwrap();
            let address = resolved
                .url
                .strip_prefix("http://")
                .unwrap()
                .split('/')
                .next()
                .unwrap();
            closed(address).await;
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_core_route_survives_its_pages_same_load_moves_and_back() {
        use hide_platform::ipc::LocalStream;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let (node_end, core_end) = LocalStream::pair().unwrap();
        let (_served, _core_link) = hide_peer::mux::serve(core_end).unwrap();
        let (mux, _node_link) = Mux::start(node_end, Vec::new()).unwrap();
        let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = format!("http://{}", server.local_addr().unwrap());
        let original = format!("{address}/page");
        let pages = Arc::new(OneDisplay {
            core: Some(Arc::new(mux)),
            observed: watch::channel(0).0,
            source: std::sync::Mutex::new(Some(display("core", "/repo", &original, 1))),
            others: std::sync::Mutex::default(),
            granted: std::sync::Mutex::default(),
        });
        let routes = BrowserRoutes::new(pages.clone(), None);
        let pid = std::process::id() as i32;
        let resolved = routes
            .resolve("core".into(), "/repo".into(), "d1".into(), 1, pid)
            .await
            .unwrap();
        let serving = tokio::spawn(async move {
            loop {
                let (mut socket, _) = server.accept().await.unwrap();
                let mut head = [0; 4096];
                assert!(socket.read(&mut head).await.unwrap() > 0);
                socket
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\nCORE",
                    )
                    .await
                    .unwrap();
            }
        });
        let _server_abort = crate::owned_task::AbortOnDrop(serving.abort_handle());
        for moved in [
            format!("{original}#fragment"),
            format!("{address}/sibling?q=1"),
            "https://public.example/away".into(),
            original.clone(),
        ] {
            pages.source.lock().unwrap().as_mut().unwrap().url = moved;
            routes.prune_finished().await;
            assert_eq!(fetch(&resolved.url, "/page").await.1, b"CORE");
        }
        // Collection while the public page is current must not retire the
        // fixed forward that browser history will return to.
        pages.source.lock().unwrap().as_mut().unwrap().url = "https://public.example/away".into();
        let mut seen = pages.observed.subscribe();
        let baseline = *seen.borrow();
        let end = crate::ending::Ending::new();
        let reaper = routes.spawn_reaper(Arc::new(AtomicUsize::new(1)), end.clone());
        let _abort = crate::owned_task::AbortOnDrop(reaper.abort_handle());
        tokio::time::timeout(
            Duration::from_secs(10),
            seen.wait_for(|count| *count >= baseline + 2),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(fetch(&resolved.url, "/page").await.1, b"CORE");
        pages.source.lock().unwrap().as_mut().unwrap().url = original;
        assert_eq!(fetch(&resolved.url, "/page").await.1, b"CORE");
        // A new load ends the retained endpoint; public-away and Back did not.
        pages.source.lock().unwrap().as_mut().unwrap().load = 2;
        routes.prune_finished().await;
        end.end();
        reaper.await.unwrap();
        let address = resolved
            .url
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        closed(address).await;
    }

    #[test]
    fn route_lifetimes_follow_their_owner_and_address_boundary() {
        for (root, file, sibling, outside) in [
            (
                "/repo",
                "file:///repo/a.html",
                "file:///repo/sub/b.html?q=1#next",
                "file:///other/a.html",
            ),
            (
                "C:/repo",
                "file:///C:/repo/a.html",
                "file:///C:/repo/b.html?q=1#next",
                "file:///D:/repo/a.html",
            ),
            (
                "//server/share/repo",
                "file:////server/share/repo/a.html",
                "file:////server/share/repo/b.html#next",
                "file:////server/other/a.html",
            ),
        ] {
            let held = display("device", root, file, 1);
            for target in [file.to_owned(), format!("{file}#fragment"), sibling.into()] {
                assert!(
                    same_source(&held, &display("device", root, &target, 1), false),
                    "{target}"
                );
            }
            for target in [
                outside,
                "https://public.example/",
                "file:///repo/%2e%2e/secret",
            ] {
                assert!(
                    !same_source(&held, &display("device", root, target, 1), false),
                    "{target}"
                );
            }
            for changed in [
                display("other", root, file, 1),
                display("device", "/other", file, 1),
                display("device", root, file, 2),
            ] {
                assert!(!same_source(&held, &changed, false));
            }
        }
        let held = display("device", "/repo", "http://localhost:3000/a", 1);
        for target in [
            "http://localhost:3000/a#fragment",
            "http://192.168.1.2/path",
            "https://public.example/",
            "http://localhost:3000/a",
        ] {
            assert!(same_source(
                &held,
                &display("device", "/repo", target, 1),
                true
            ));
            assert!(same_source(
                &held,
                &display("device", "/repo", target, 1),
                false
            ));
        }
        assert!(!same_source(
            &held,
            &display("device", "/repo", "file:///repo/a.html", 1),
            true
        ));
    }

    // docs/BROWSER_DISPLAYS.md, Its checkout files: a file page of this
    // machine that another machine's view draws loads from a route on this
    // machine's loopback the view owns, read through this machine's own node
    // from the checkout that holds it: the page and the files its HTML and
    // CSS declare, under the same policy as a device's file page. A file the
    // page does not declare (`.env` beside it), a path out of the checkout,
    // and a declared file that is a link out of it are refused; once the
    // view ends the route answers nothing more (TF5).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_s_file_route_serves_its_page_and_declared_files_alone() {
        let place = tempfile::tempdir().unwrap();
        let checkout = place.path().join("repo");
        std::fs::create_dir_all(checkout.join("img")).unwrap();
        std::fs::write(
            checkout.join("report.html"),
            r#"<link rel="stylesheet" href="style.css"><img src="img/chart.png"><img src="leak.png">"#,
        )
        .unwrap();
        std::fs::write(
            checkout.join("style.css"),
            "body { background: url(img/bg.png) }",
        )
        .unwrap();
        std::fs::write(checkout.join("img/chart.png"), b"png").unwrap();
        std::fs::write(checkout.join("img/bg.png"), b"bg").unwrap();
        std::fs::write(checkout.join(".env"), "SECRET=1").unwrap();
        std::fs::write(place.path().join("outside.txt"), "outside").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(place.path().join("outside.txt"), checkout.join("leak.png"))
            .unwrap();
        let root = hide_platform::path::to_wire_lossy(&checkout);
        let page = hide_platform::path::to_file_url(&format!("{root}/report.html"), "");
        let (routes, pages, views) = registry(display("host", &root, &page, 3), &[1]);

        let (resolved, own) = routes
            .resolve_for_screen("host".into(), root.clone(), "d1".into(), 3, screen(1, 1))
            .await
            .expect("a route for the view");
        assert!(own, "this machine's own file page");
        assert!(
            resolved.url.starts_with("http://127.0.0.1:"),
            "{}",
            resolved.url
        );
        assert!(resolved.url.ends_with("/report%2Ehtml"), "{}", resolved.url);
        assert_eq!(resolved.source_url, page);
        assert_eq!(resolved.root.as_deref(), Some(root.as_str()));
        let at = prefix(&resolved.url);

        let (status, body, policy) = fetch(&resolved.url, &format!("{at}report.html")).await;
        assert_eq!(status, 200);
        assert!(body.starts_with(b"<link"));
        // A page drawn by its own script runs it, and no script reads a file of its route.
        let policy = policy.expect("a policy");
        assert!(
            policy.contains("script-src 'self' 'unsafe-inline'"),
            "{policy}"
        );
        assert!(policy.contains("connect-src https: wss:;"), "{policy}");
        assert_eq!(fetch(&resolved.url, &format!("{at}style.css")).await.0, 200);
        assert_eq!(
            fetch(&resolved.url, &format!("{at}img/chart.png")).await.0,
            200
        );
        // Declared by the stylesheet, once it was read.
        assert_eq!(
            fetch(&resolved.url, &format!("{at}img/bg.png")).await.0,
            200
        );
        assert_eq!(fetch(&resolved.url, &format!("{at}.env")).await.0, 403);
        assert_eq!(
            fetch(&resolved.url, &format!("{at}../outside.txt")).await.0,
            403
        );
        assert_eq!(
            fetch(&resolved.url, &format!("{at}%2e%2e/outside.txt"))
                .await
                .0,
            403
        );
        assert_eq!(
            fetch(&resolved.url, "/report.html").await.0,
            404,
            "no secret, no page"
        );
        #[cfg(unix)]
        assert_eq!(
            fetch(&resolved.url, &format!("{at}leak.png")).await.0,
            403,
            "a declared link out of the checkout"
        );

        // The View's next load: the route answers nothing of the last.
        pages.source.lock().unwrap().as_mut().unwrap().load = 4;
        assert_eq!(
            fetch(&resolved.url, &format!("{at}report.html")).await.0,
            410
        );
        pages.source.lock().unwrap().as_mut().unwrap().load = 3;
        assert_eq!(
            fetch(&resolved.url, &format!("{at}report.html")).await.0,
            200
        );
        // The view ends (its tile hid): nothing more, and no new route.
        views.0.lock().unwrap().clear();
        assert_eq!(
            fetch(&resolved.url, &format!("{at}report.html")).await.0,
            410
        );
        assert_eq!(
            routes
                .resolve_for_screen("host".into(), root, "d1".into(), 3, screen(1, 1))
                .await
                .err(),
            Some("view_unavailable")
        );
    }

    // docs/browser-displays/file-boundary.md, The file boundary: a video or a
    // sound a page declares plays through its route, whole or from any point,
    // past the size an image may have; another file beside it stays refused,
    // and once the View shows another load an answer under way ends short.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_page_s_video_plays_from_any_point_until_its_view_ends() {
        use tokio::io::AsyncReadExt;
        const LONG: u64 = 64 * 1024 * 1024;
        let place = tempfile::tempdir().unwrap();
        let checkout = place.path().join("repo");
        std::fs::create_dir_all(&checkout).unwrap();
        std::fs::write(
            checkout.join("compare.html"),
            r#"<video src="./clip.mp4" controls></video>
               <video><source src="long.mp4"></video><a href="other.mp4">other</a>"#,
        )
        .unwrap();
        // More than one read of it, and no two reads alike.
        let clip: Vec<u8> = (0..MEDIA_READ_BYTES as u32 / 4 * 5 / 2)
            .flat_map(u32::to_be_bytes)
            .collect();
        std::fs::write(checkout.join("clip.mp4"), &clip).unwrap();
        std::fs::write(checkout.join("other.mp4"), b"other").unwrap();
        let long = std::fs::File::create(checkout.join("long.mp4")).unwrap();
        long.set_len(LONG).unwrap();
        let root = hide_platform::path::to_wire_lossy(&checkout);
        let page = hide_platform::path::to_file_url(&format!("{root}/compare.html"), "");
        let (routes, pages, _views) = registry(display("host", &root, &page, 3), &[1]);
        let (resolved, _) = routes
            .resolve_for_screen("host".into(), root, "d1".into(), 3, screen(1, 1))
            .await
            .expect("a route for the view");
        let at = prefix(&resolved.url);
        let (clip_at, long_at) = (format!("{at}clip.mp4"), format!("{at}long.mp4"));
        assert_eq!(
            fetch(&resolved.url, &format!("{at}compare.html")).await.0,
            200
        );

        let total = clip.len();
        assert_eq!(
            part(&resolved.url, &clip_at, None).await,
            (200, None, clip.clone())
        );
        assert_eq!(
            part(&resolved.url, &clip_at, Some("bytes=0-")).await,
            (
                206,
                Some(format!("bytes 0-{}/{total}", total - 1)),
                clip.clone()
            )
        );
        assert_eq!(
            part(&resolved.url, &clip_at, Some("bytes=1000-1999")).await,
            (
                206,
                Some(format!("bytes 1000-1999/{total}")),
                clip[1000..2000].to_vec()
            )
        );
        assert_eq!(
            part(&resolved.url, &clip_at, Some("bytes=-8")).await,
            (
                206,
                Some(format!("bytes {}-{}/{total}", total - 8, total - 1)),
                clip[total - 8..].to_vec()
            )
        );
        assert_eq!(
            part(&resolved.url, &clip_at, Some(&format!("bytes={total}-"))).await,
            (416, Some(format!("bytes */{total}")), Vec::new())
        );
        assert_eq!(
            part(&resolved.url, &long_at, Some("bytes=-4")).await,
            (
                206,
                Some(format!("bytes {}-{}/{LONG}", LONG - 4, LONG - 1)),
                vec![0; 4]
            )
        );
        assert_eq!(
            fetch(&resolved.url, &format!("{at}other.mp4")).await.0,
            403,
            "a video the page only links to"
        );

        let mut playing = asked(&resolved.url, &long_at, Some("bytes=0-")).await;
        let mut first = [0; 1024];
        playing.read_exact(&mut first).await.unwrap();
        assert!(first.starts_with(b"HTTP/1.1 206 "));
        pages.source.lock().unwrap().as_mut().unwrap().load = 4;
        let mut rest = Vec::new();
        let _ = playing.read_to_end(&mut rest).await;
        assert!(
            (rest.len() as u64) < LONG / 2,
            "read on after its page went: {}",
            rest.len()
        );
    }

    // docs/BROWSER_DISPLAYS.md, Its outside files: an outside HTML file an
    // agent of this machine opened loads in another machine's view from a
    // route the view owns, each file read on this machine by its grant and
    // never a path: the page and the files it
    // declares in its folder, under the policy of a checkout's file page,
    // and nothing else of the folder. This machine's own window, which
    // loads the grant itself, gets no route; a grant no longer held
    // reads nothing, and the View's next load ends the route.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_s_outside_page_is_read_by_its_grant() {
        let place = tempfile::tempdir().unwrap();
        let folder = place.path().join("scratchpad");
        std::fs::create_dir_all(folder.join("img")).unwrap();
        let file = folder.join("mock.html");
        std::fs::write(&file, r#"<img src="img/chart.png">"#).unwrap();
        std::fs::write(folder.join("img/chart.png"), b"png").unwrap();
        std::fs::write(folder.join(".env"), "SECRET=1").unwrap();
        let grant = "d4".repeat(16);
        let source = BrowserRouteSource {
            device_id: "host".into(),
            checkout_path: "/".into(),
            url: "file:///mock.html".into(),
            load: 3,
            grant: Some(grant.clone()),
            outside_kind: Some(ExternalKind::Html),
        };
        let (routes, pages, _views) = registry(source, &[1]);
        pages
            .granted
            .lock()
            .unwrap()
            .insert(grant.clone(), file.clone());

        let (resolved, own) = routes
            .resolve_for_screen("host".into(), "/repo".into(), "d1".into(), 3, screen(1, 1))
            .await
            .expect("a route for the view");
        assert!(own);
        assert!(
            resolved.url.starts_with("http://127.0.0.1:"),
            "{}",
            resolved.url
        );
        assert!(resolved.url.ends_with("/mock%2Ehtml"), "{}", resolved.url);
        assert_eq!(resolved.source_url, "file:///mock.html");
        let at = prefix(&resolved.url);
        let (status, body, policy) = fetch(&resolved.url, &format!("{at}mock.html")).await;
        assert_eq!(
            (status, body.as_slice()),
            (200, &br#"<img src="img/chart.png">"#[..])
        );
        let policy = policy.expect("a policy");
        assert!(
            policy.contains("script-src 'self' 'unsafe-inline'"),
            "{policy}"
        );
        assert!(policy.contains("connect-src https: wss:;"), "{policy}");
        assert_eq!(
            fetch(&resolved.url, &format!("{at}img/chart.png")).await.0,
            200
        );
        assert_eq!(fetch(&resolved.url, &format!("{at}.env")).await.0, 403);
        assert_eq!(
            fetch(&resolved.url, &format!("{at}../mock.html")).await.0,
            403
        );

        let window = std::process::id() as i32;
        assert_eq!(
            routes
                .resolve("host".into(), "/repo".into(), "d1".into(), 3, window)
                .await
                .err(),
            Some("view_unavailable"),
            "the window that holds the grant loads it itself"
        );

        pages.granted.lock().unwrap().clear();
        assert_eq!(fetch(&resolved.url, &format!("{at}mock.html")).await.0, 403);
        pages.source.lock().unwrap().as_mut().unwrap().load = 4;
        assert_eq!(fetch(&resolved.url, &format!("{at}mock.html")).await.0, 410);
    }

    // docs/BROWSER_DISPLAYS.md, Its outside files: an image, a PDF or a text
    // file outside every checkout that an agent of this machine opened is
    // read whole for another machine's view, on this machine, by the View
    // and never a path or a grant: the granted file
    // and nothing beside it in its folder, which no page route serves. A
    // View the core does not name to a screen (a closed tab, a file the
    // operator clicked, a video), an old load, an HTML page (which is
    // routed), this machine's own window and an ended view read nothing; a
    // grant no longer held reads nothing; past the cap of one read the file
    // is too large.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_reads_an_outside_file_whole_and_nothing_beside_it() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("shot.png");
        std::fs::write(&file, b"\x89PNG picture").unwrap();
        std::fs::write(place.path().join("secret.txt"), "SECRET=1").unwrap();
        let grant = "e5".repeat(16);
        let outside = |kind| BrowserRouteSource {
            device_id: "host".into(),
            checkout_path: "/".into(),
            url: "file:///shot.png".into(),
            load: 2,
            grant: Some(grant.clone()),
            outside_kind: Some(kind),
        };
        let (routes, pages, views) = registry(outside(ExternalKind::Image), &[1]);
        pages
            .granted
            .lock()
            .unwrap()
            .insert(grant.clone(), file.clone());
        let read = |load: u64, owner: Owner| {
            routes.read_outside_for_screen("host".into(), "/repo".into(), "d1".into(), load, owner)
        };

        for kind in [ExternalKind::Image, ExternalKind::Pdf, ExternalKind::Text] {
            *pages.source.lock().unwrap() = Some(outside(kind));
            let got = read(2, screen(1, 1)).await.expect("the granted file");
            assert_eq!(
                (got.bytes.as_slice(), got.total),
                (&b"\x89PNG picture"[..], 12),
                "{kind:?}"
            );
            assert_eq!(
                routes
                    .resolve_for_screen("host".into(), "/repo".into(), "d1".into(), 2, screen(1, 1))
                    .await
                    .err(),
                Some("file_page_unavailable"),
                "{kind:?} is never a page, so no file of its folder is served"
            );
        }

        assert_eq!(read(3, screen(1, 1)).await.err(), Some("view_unavailable"));
        let window = Owner::Process {
            pid: std::process::id() as i32,
            started: process_start(std::process::id() as i32).unwrap(),
        };
        assert_eq!(read(2, window).await.err(), Some("view_unavailable"));
        assert_eq!(read(2, screen(1, 2)).await.err(), Some("view_unavailable"));
        *pages.source.lock().unwrap() = Some(outside(ExternalKind::Html));
        assert_eq!(read(2, screen(1, 1)).await.err(), Some("view_unavailable"));
        // What the core names to no screen: a closed tab, a clicked file.
        *pages.source.lock().unwrap() = None;
        assert_eq!(read(2, screen(1, 1)).await.err(), Some("view_unavailable"));

        *pages.source.lock().unwrap() = Some(outside(ExternalKind::Image));
        std::fs::write(&file, vec![0u8; MAX_EXTERNAL_READ_BYTES as usize + 1]).unwrap();
        assert_eq!(read(2, screen(1, 1)).await.err(), Some("too_large"));
        pages.granted.lock().unwrap().clear();
        assert_eq!(read(2, screen(1, 1)).await.err(), Some("file_unavailable"));
        views.0.lock().unwrap().clear();
        pages
            .granted
            .lock()
            .unwrap()
            .insert(grant.clone(), file.clone());
        assert_eq!(read(2, screen(1, 1)).await.err(), Some("view_unavailable"));
    }

    // A screen's read that waited for a turn among the outside reads is
    // decided when its turn comes, not when it was asked: the tab that
    // authorized it closed meanwhile, so it reads nothing, even though the
    // grant is still held (another tab of the same file keeps it).
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_screen_read_waiting_its_turn_reads_nothing_once_its_tab_closed() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("notes.txt");
        std::fs::write(&file, b"first").unwrap();
        let grant = "f6".repeat(16);
        let source = BrowserRouteSource {
            device_id: "host".into(),
            checkout_path: "/".into(),
            url: "file:///notes.txt".into(),
            load: 2,
            grant: Some(grant.clone()),
            outside_kind: Some(ExternalKind::Text),
        };
        let (routes, pages, _views) = registry(source, &[1]);
        pages
            .granted
            .lock()
            .unwrap()
            .insert(grant.clone(), file.clone());
        let held = Arc::clone(&routes.outside_reads)
            .acquire_many_owned(MAX_OUTSIDE_READS as u32)
            .await
            .unwrap();
        // Every question the read asks the core from here on.
        let mut asked = pages.observed.subscribe();
        asked.mark_unchanged();
        let waiting = {
            let routes = Arc::clone(&routes);
            tokio::spawn(async move {
                routes
                    .read_outside_for_screen(
                        "host".into(),
                        "/repo".into(),
                        "d1".into(),
                        2,
                        screen(1, 1),
                    )
                    .await
            })
        };
        // The read asks the core only once its turn came: its answer before
        // then would be stale. Nothing is asked while it waits (a second is
        // far longer than the read takes to reach the wait).
        assert!(
            tokio::time::timeout(Duration::from_secs(1), asked.changed())
                .await
                .is_err(),
            "decided before its turn"
        );
        *pages.source.lock().unwrap() = None;
        std::fs::write(&file, b"changed after the close").unwrap();
        drop(held);
        assert_eq!(waiting.await.unwrap().err(), Some("view_unavailable"));
    }

    // A view's pages: this machine's web pages load their address as its
    // own; a device's loopback page is routed as this machine's window
    // routes it; a file outside the checkout
    // that names it gets no route. A guest's next view takes its earlier
    // view's routes with it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_s_pages_load_from_this_machine_or_are_refused() {
        let place = tempfile::tempdir().unwrap();
        let root = hide_platform::path::to_wire_lossy(place.path());
        let (routes, pages, _views) =
            registry(display("host", &root, "http://localhost:5173/", 1), &[1, 2]);
        let ask = |load: u64, view: u64| {
            routes.resolve_for_screen(
                "host".into(),
                root.clone(),
                "d1".into(),
                load,
                screen(1, view),
            )
        };
        let (resolved, own) = ask(1, 1).await.unwrap();
        assert_eq!(
            (resolved.url.as_str(), own),
            ("http://localhost:5173/", true)
        );

        // Every spelling that reaches a device's own loopback, the
        // unspecified addresses included, is routed as this machine's
        // window routes it (`build_route`), with the device it is on, never
        // refused for being in a view (with-hide/hide#3086). This fixture's
        // device reads through this process's own node, so its route is its
        // address; a real device's is a forward over its link.
        let window = std::process::id() as i32;
        for (at, url) in [
            "http://127.0.0.1:3000/",
            "http://localhost:5173/",
            "http://0.0.0.0:8080/",
            "http://[::]:8080/",
            "http://[::1]:8080/",
        ]
        .into_iter()
        .enumerate()
        {
            let load = 100 + at as u64;
            *pages.source.lock().unwrap() = Some(display("device-c", &root, url, load));
            let (in_view, own) = ask(load, 1)
                .await
                .unwrap_or_else(|reason| panic!("{url}: {reason}"));
            let in_window = routes
                .resolve("device-c".into(), root.clone(), "d1".into(), load, window)
                .await
                .unwrap();
            assert_eq!(
                (in_view.url.as_str(), in_view.device.as_str(), own),
                (in_window.url.as_str(), "device-c", false),
                "{url}"
            );
        }
        *pages.source.lock().unwrap() = Some(display("device-c", &root, "https://example.com/", 3));
        let (resolved, own) = ask(3, 1).await.unwrap();
        assert_eq!(
            (resolved.url.as_str(), own),
            ("https://example.com/", false)
        );

        let outside = hide_platform::path::to_file_url("/etc/hosts", "");
        *pages.source.lock().unwrap() = Some(display("host", &root, &outside, 4));
        assert_eq!(ask(4, 1).await.err(), Some("outside_checkout"));

        std::fs::write(place.path().join("a.html"), "a").unwrap();
        let page = hide_platform::path::to_file_url(&format!("{root}/a.html"), "");
        *pages.source.lock().unwrap() = Some(display("host", &root, &page, 5));
        let (first, _) = ask(5, 1).await.unwrap();
        assert_eq!(
            fetch(&first.url, &format!("{}a.html", prefix(&first.url)))
                .await
                .0,
            200
        );
        let (second, _) = ask(5, 2).await.unwrap();
        assert_ne!(first.url, second.url);
        assert_eq!(
            fetch(&second.url, &format!("{}a.html", prefix(&second.url)))
                .await
                .0,
            200
        );
        assert_eq!(
            routes.routes.lock().await.len(),
            1,
            "the guest's earlier view's route went when its next view asked"
        );
    }

    /// A registry over the file displays `d0`..`d{count}` of device
    /// `device-c`, each its own HTML file in a new checkout, with the seats
    /// `open` held.
    fn many(count: usize, open: &[u64]) -> (Arc<BrowserRoutes>, String, tempfile::TempDir) {
        let place = tempfile::tempdir().unwrap();
        let root = hide_platform::path::to_wire_lossy(place.path());
        let (routes, pages, _) = registry(display("device-c", &root, "about:blank", 0), open);
        for n in 0..count {
            std::fs::write(place.path().join(format!("f{n}.html")), "page").unwrap();
            let page = hide_platform::path::to_file_url(&format!("{root}/f{n}.html"), "");
            pages
                .others
                .lock()
                .unwrap()
                .insert(format!("d{n}"), display("device-c", &root, &page, 1));
        }
        (routes, root, place)
    }

    // TF4, through the registry's own admission: this machine's desktops
    // hold twelve routes and a thirteenth is refused, while a guest's view
    // still gets eight of its own and a ninth is refused, and another
    // guest's view eight more; neither takes the other's places.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_holds_eight_routes_and_this_machine_s_desktops_twelve_apart() {
        let (routes, root, _place) = many(30, &[1, 2]);
        let pid = i32::try_from(std::process::id()).unwrap();
        let desktop =
            |n: usize| routes.resolve("device-c".into(), root.clone(), format!("d{n}"), 1, pid);
        let view = |byte: u8, n: usize| {
            routes.resolve_for_screen(
                "device-c".into(),
                root.clone(),
                format!("d{n}"),
                1,
                screen(byte, u64::from(byte)),
            )
        };
        for n in 0..12 {
            let resolved = desktop(n).await.expect("a desktop's route");
            assert_ne!(resolved.url, resolved.source_url, "a routed device file");
        }
        assert_eq!(desktop(12).await.err(), Some("browser_route_limit"));
        for n in 12..20 {
            let (resolved, own) = view(1, n).await.expect("a view's route");
            assert!(!own && resolved.url.starts_with("http://127.0.0.1:"));
        }
        assert_eq!(view(1, 20).await.err(), Some("browser_route_limit"));
        // Another guest's view has places of its own.
        assert!(view(2, 21).await.is_ok());
        assert_eq!(desktop(22).await.err(), Some("browser_route_limit"));
    }

    // A guest's view builds its routes with slots of its own: with this
    // machine's desktops' four builds all running, a view's route is still
    // built, and the reverse.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_s_builds_leave_the_desktop_s_slots_free() {
        let (routes, root, _place) = many(4, &[1]);
        let pid = i32::try_from(std::process::id()).unwrap();
        let held = Arc::clone(&routes.build_slots)
            .acquire_many_owned(4)
            .await
            .unwrap();
        assert_eq!(
            routes
                .resolve("device-c".into(), root.clone(), "d0".into(), 1, pid)
                .await
                .err(),
            Some("browser_route_build_limit")
        );
        assert!(
            routes
                .resolve_for_screen(
                    "device-c".into(),
                    root.clone(),
                    "d1".into(),
                    1,
                    screen(1, 1)
                )
                .await
                .is_ok()
        );
        drop(held);
        let held = Arc::clone(&routes.screen_build_slots)
            .acquire_many_owned(4)
            .await
            .unwrap();
        assert_eq!(
            routes
                .resolve_for_screen(
                    "device-c".into(),
                    root.clone(),
                    "d2".into(),
                    1,
                    screen(1, 1)
                )
                .await
                .err(),
            Some("browser_route_build_limit")
        );
        assert!(
            routes
                .resolve("device-c".into(), root, "d3".into(), 1, pid)
                .await
                .is_ok()
        );
        drop(held);
    }

    // A page closed in the screen lets its route go (`DELETE /page-route`):
    // a release naming another load or another seat leaves it, the right one
    // closes it, and the display's next question builds a new one.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_view_s_route_goes_when_its_page_closes() {
        let (routes, root, _place) = many(1, &[1, 2]);
        let ask = || {
            routes.resolve_for_screen(
                "device-c".into(),
                root.clone(),
                "d0".into(),
                1,
                screen(1, 1),
            )
        };
        let (first, _) = ask().await.unwrap();
        let at = prefix(&first.url);
        assert_eq!(fetch(&first.url, &format!("{at}f0.html")).await.0, 200);
        routes
            .release_for_screen("device-c", &root, "d0", 2, screen(1, 1))
            .await;
        routes
            .release_for_screen("device-c", &root, "d0", 1, screen(2, 2))
            .await;
        assert_eq!(
            routes.routes.lock().await.len(),
            1,
            "another load's or seat's release"
        );
        routes
            .release_for_screen("device-c", &root, "d0", 1, screen(1, 1))
            .await;
        assert!(routes.routes.lock().await.is_empty());
        let (again, _) = ask().await.unwrap();
        assert_ne!(again.url, first.url, "a new route for the next question");
    }

    // TF5 with this machine's real views (`RemoteScreens`): a route is owned
    // by the seat the guest's view was admitted to. With no seat (a bulk
    // stream alone) there is none; the same view named under another
    // generation is admitted nowhere; a fifth guest is seated nowhere; once
    // the seat ends its route answers nothing, and a later view under the
    // same name and generation gets a seat of its own, which never makes the
    // ended one's route live again.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_route_lives_with_the_seat_that_owns_it() {
        let place = tempfile::tempdir().unwrap();
        let root = hide_platform::path::to_wire_lossy(place.path());
        std::fs::write(place.path().join("a.html"), "a").unwrap();
        let page = hide_platform::path::to_file_url(&format!("{root}/a.html"), "");
        let pages = Arc::new(OneDisplay {
            core: None,
            observed: watch::channel(0).0,
            source: std::sync::Mutex::new(Some(display("host", &root, &page, 1))),
            others: std::sync::Mutex::default(),
            granted: std::sync::Mutex::default(),
        });
        let screens = crate::remote_screen::RemoteScreens::new();
        let routes = BrowserRoutes::new(
            pages as Arc<dyn PageSources>,
            Some(Arc::clone(&screens) as Arc<dyn ScreenViews>),
        );
        let viewer = |byte: u8| crate::remote_screen::Viewer {
            key: guest(byte),
            device: format!("device-{byte}"),
            grant: format!("grant-{byte}"),
            generation: 1,
            view: "v".to_owned(),
        };
        let admitted = |byte: u8, generation: u64| screens.admitted(&guest(byte), "v", generation);
        let ask = |byte: u8, seat: u64| {
            routes.resolve_for_screen(
                "host".into(),
                root.clone(),
                "d1".into(),
                1,
                screen(byte, seat),
            )
        };
        assert_eq!(
            admitted(1, 1),
            None,
            "a bulk stream alone is seated nowhere"
        );
        let first = screens.seat(viewer(1)).unwrap();
        let seat = admitted(1, 1).expect("the seated view");
        assert_eq!(
            admitted(1, 2),
            None,
            "the same view under another generation"
        );
        let (resolved, _) = ask(1, seat).await.expect("the seat's route");
        let at = prefix(&resolved.url);
        assert_eq!(fetch(&resolved.url, &format!("{at}a.html")).await.0, 200);
        let others: Vec<_> = (2..=4)
            .map(|byte| screens.seat(viewer(byte)).unwrap())
            .collect();
        assert!(screens.seat(viewer(5)).is_err(), "a fifth view");
        assert_eq!(admitted(5, 1), None);
        drop(first);
        assert_eq!(fetch(&resolved.url, &format!("{at}a.html")).await.0, 410);
        assert_eq!(ask(1, seat).await.err(), Some("view_unavailable"));
        let again = screens.seat(viewer(1)).unwrap();
        let later = admitted(1, 1).expect("the later view");
        assert_ne!(later, seat, "a seat is never reused");
        assert_eq!(
            fetch(&resolved.url, &format!("{at}a.html")).await.0,
            410,
            "the ended seat's route stays ended"
        );
        let (renewed, _) = ask(1, later).await.expect("the later seat's own route");
        assert_ne!(renewed.url, resolved.url);
        drop((again, others));
    }
}
