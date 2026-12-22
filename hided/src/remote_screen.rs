//! Another machine's view of this core, and this machine's view of another
//! (PRD D-53, D-67, B17, B20, B63).
//!
//! On the host, a guest the operator granted opens streams of two kinds on
//! the one connection between the two machines, each carrying HTTP and
//! nothing else: no `/health`, no other route (D-67). A
//! [`StreamKind::Screen`] stream carries the view's socket (`/ws`), its
//! control and terminal frames. A [`StreamKind::ScreenBulk`] stream, behind
//! everything else, carries this daemon's page (`/`), its assets
//! (`/assets/*`) and the view's file bytes (`/ws/bulk`, written from their
//! own task), so neither a page load nor a file read holds the socket's
//! frames. The socket is a screen of the `remote` kind
//! (`event_class::Client::Remote`): it attaches with the grant's id and
//! generation in place of this machine's token, draws terminals under the
//! hub's remote limits (D-84) and sends only what the class table admits. A guest holds one view at a
//! time: a new one takes the place of the one before, and the views of all
//! guests are [`MAX_VIEWS`] at most, apart from this machine's own windows
//! (`MAX_CLIENTS`). Every stream runs under the grant and ends when it
//! changes.
//!
//! On the guest, the desktop app reaches the host through this daemon:
//! `/peer-screen/<device>/…?key=<host key>` (this machine's token) answers
//! the page and its assets from the host's bulk streams, keeping each asset
//! by the host's key and build,
//! and `/peer-screen/<device>/ws?key=<host key>` joins one socket to the
//! host's two streams. The desktop opens that socket only while the tile
//! shows. Each request names the key its page was opened for, and one whose
//! device has another host now is refused: a page one host's key loaded
//! never reaches a host that took the same device id after it.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use hide_peer::protocol::hello::GrantState;
use hide_peer::protocol::{PeerKey, StreamKind};
use hide_peer::store::KnownState;
use serde_json::json;
use tokio::sync::{Notify, mpsc};
use tokio_tungstenite::tungstenite;

use crate::peer_host::{Incoming, Link, PeerHost};
use crate::server::AppState;

/// The views of every guest at once. Each guest holds at most one.
pub const MAX_VIEWS: usize = 4;
/// The header that ties a view's bulk stream to its screen stream.
const VIEW_HEADER: &str = "x-hide-view";
/// The longest asset a guest takes from a host.
const MAX_ASSET: usize = 32 * 1024 * 1024;
/// The assets a guest keeps of hosts' builds, in bytes; past it the oldest
/// go.
const ASSET_CACHE: usize = 48 * 1024 * 1024;
/// Page and asset requests a guest has open on a host at once; the view's
/// bulk socket takes another of the kind's streams, and a second view's
/// one more while it takes the first's place.
const ASSET_STREAMS: usize = 6;
/// The file reads one view runs at once; one more is answered `busy`.
pub const VIEW_READS: usize = 4;
/// How long a guest waits for a host's answer to open a view.
const OPEN_WITHIN: std::time::Duration = std::time::Duration::from_secs(15);
/// How long one page or asset may take to arrive whole: `MAX_ASSET` at
/// about 0.5 MiB/s, so a host that sends slowly or stops holds a request's
/// place no longer than this.
const ASSET_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The guest a screen stream came from, as this host granted it: what its
/// view attaches with in place of this machine's token.
#[derive(Clone, Debug)]
pub struct Viewer {
    pub key: PeerKey,
    pub device: String,
    pub grant: String,
    pub generation: u64,
    /// The view the guest named, tying its bulk stream to its socket.
    pub view: String,
}

/// A view's place among the guests' views: it ends when a newer view of the
/// same guest takes it, and frees its place when dropped.
pub struct Seat {
    screens: Arc<RemoteScreens>,
    key: PeerKey,
    id: u64,
    pub viewer: Viewer,
    taken: Arc<Notify>,
}

impl Seat {
    /// Resolves when a newer view of the same guest took this one's place.
    pub async fn taken(&self) {
        self.taken.notified().await;
    }

    /// Who this view is to this machine's browser routes: its guest and its
    /// seat, so what it reads ends with it.
    pub fn owner(&self) -> crate::browser_routes::Owner {
        crate::browser_routes::Owner::Screen {
            guest: self.key,
            seat: self.id,
        }
    }

    /// The sender of this view's bulk stream, when the guest opened one.
    pub fn bulk(&self) -> Option<mpsc::Sender<Message>> {
        lock(&self.screens.bulks)
            .get(&(self.key, self.viewer.view.clone()))
            .cloned()
    }

    /// This view holds the keyboard drawing `keyboard`, or lets go of it
    /// with none (`window_focus` from its page). The keyboard is kept on the
    /// seat, so the core hears it as this view's and it ends with the seat:
    /// a newer view of the same guest starts with none, and a view that ends
    /// takes it along (`docs/adr/0063-a-paired-view-is-the-operator.md`). A
    /// view whose place a newer one took says nothing more.
    pub fn hold_keyboard(&self, keyboard: Option<crate::demand::FocusScreen>) {
        let mut seats = lock(&self.screens.seats);
        let Some(held) = seats.get_mut(&self.key).filter(|held| held.id == self.id) else {
            return;
        };
        if held.keyboard == keyboard {
            return;
        }
        held.keyboard = keyboard;
        hide_core::diagnostic!(json!({
            "component": "remote_screen", "kind": "view.keyboard",
            "device": self.viewer.device, "draws": keyboard.map(crate::demand::FocusScreen::as_str),
        }));
        self.screens.tell_core(&seats);
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut seats = lock(&self.screens.seats);
        if seats.get(&self.key).is_some_and(|held| held.id == self.id) {
            seats.remove(&self.key);
            // Its machine shows this one no more: a look chosen there ends.
            self.screens.tell_core(&seats);
        }
        self.screens.views.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A guest's view seated now: the one view its machine admitted, under the
/// grant's generation it attached with, and what it draws while it holds the
/// keyboard.
struct Seated {
    id: u64,
    taken: Arc<Notify>,
    view: String,
    generation: u64,
    keyboard: Option<crate::demand::FocusScreen>,
}

/// Why a view was not seated.
#[derive(Debug, Eq, PartialEq)]
pub enum SeatRefused {
    Full,
}

/// One host's asset: the host by its key, then its build and the path. The
/// build and the path are what that host says, so two hosts never share an
/// entry: one machine's file is never served as another's page, which would
/// run in that machine's origin and on its socket.
#[derive(Clone, PartialEq, Eq, Hash)]
struct AssetKey {
    host: PeerKey,
    build: String,
    path: String,
}

#[derive(Default)]
struct AssetCache {
    entries: HashMap<AssetKey, (String, Bytes)>,
    order: VecDeque<AssetKey>,
    bytes: usize,
}

/// What an entry costs beyond its body and its names: the map's and the
/// queue's places for it, so an empty answer is never free.
const ENTRY_COST: usize = 256;

impl AssetCache {
    fn get(&self, key: &AssetKey) -> Option<(String, Bytes)> {
        self.entries.get(key).cloned()
    }

    /// What `key` with `kind` and `body` holds of the cache's bound.
    fn cost(key: &AssetKey, kind: &str, body: &Bytes) -> usize {
        body.len() + key.build.len() + key.path.len() + kind.len() + ENTRY_COST
    }

    fn put(&mut self, key: AssetKey, kind: String, body: Bytes) {
        let cost = Self::cost(&key, &kind, &body);
        if cost > ASSET_CACHE || self.entries.contains_key(&key) {
            return;
        }
        self.bytes += cost;
        self.entries.insert(key.clone(), (kind, body));
        self.order.push_back(key);
        while self.bytes > ASSET_CACHE {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some((kind, body)) = self.entries.remove(&oldest) {
                self.bytes -= Self::cost(&oldest, &kind, &body);
            }
        }
    }
}

/// Both sides of other machines' views.
pub struct RemoteScreens {
    /// The view each guest holds now, by its seat's id.
    seats: Mutex<HashMap<PeerKey, Seated>>,
    /// Every view seated now.
    views: AtomicUsize,
    next: AtomicU64,
    /// Each view's bulk stream, by its guest and the view it named.
    bulks: Mutex<HashMap<(PeerKey, String), mpsc::Sender<Message>>>,
    /// The daemon's state, set once it is built; a stream that comes before
    /// is closed and the guest opens it again.
    state: OnceLock<AppState>,
    /// The guest side's assets of hosts' builds.
    assets: Mutex<AssetCache>,
    /// The guest side's page and asset requests open now, per host: a host
    /// that answers slowly or not at all holds only its own places. A host
    /// with none open is dropped from the map at the next request.
    asset_places: Mutex<HashMap<PeerKey, Arc<tokio::sync::Semaphore>>>,
    /// The guest side's view of each host open now, by device and key: the
    /// view a page's route question names, so the host answers it only
    /// while that view lives.
    open_views: Mutex<HashMap<(String, PeerKey), String>>,
}

impl RemoteScreens {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            seats: Mutex::default(),
            views: AtomicUsize::new(0),
            next: AtomicU64::new(0),
            bulks: Mutex::default(),
            state: OnceLock::new(),
            assets: Mutex::default(),
            asset_places: Mutex::default(),
            open_views: Mutex::default(),
        })
    }

    /// How many views are seated now; they do not count against this
    /// machine's windows.
    /// A place for one page or asset request on `host`, waiting at most
    /// `OPEN_WITHIN` for one of its own to free.
    async fn asset_place(&self, host: PeerKey) -> Option<tokio::sync::OwnedSemaphorePermit> {
        let places = {
            let mut places = lock(&self.asset_places);
            // A host's places are kept while a request holds one: each
            // request holds the semaphore it took from.
            places.retain(|_, held| Arc::strong_count(held) > 1);
            Arc::clone(
                places
                    .entry(host)
                    .or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(ASSET_STREAMS))),
            )
        };
        tokio::time::timeout(OPEN_WITHIN, places.acquire_owned())
            .await
            .ok()?
            .ok()
    }

    /// The seat `guest`'s view `view` holds now under the grant's
    /// `generation`: the one view this machine admitted (`seat`). A bulk
    /// stream with no seated view, an ended view, or the same view named
    /// under another generation has none.
    pub fn admitted(&self, guest: &PeerKey, view: &str, generation: u64) -> Option<u64> {
        lock(&self.seats)
            .get(guest)
            .filter(|seated| seated.view == view && seated.generation == generation)
            .map(|seated| seated.id)
    }

    pub fn seated(&self) -> usize {
        self.views.load(Ordering::SeqCst)
    }

    /// Takes the two kinds of stream a guest opens for its view. Called once,
    /// before the endpoint opens.
    pub fn serve(self: &Arc<Self>, peers: &PeerHost) {
        for kind in [StreamKind::Screen, StreamKind::ScreenBulk] {
            let screens = Arc::clone(self);
            peers.handle(kind, move |incoming| {
                let screens = Arc::clone(&screens);
                async move { screens.stream(kind, incoming).await }
            });
        }
    }

    /// The daemon's state, once built.
    pub fn attach(&self, state: AppState) {
        let _ = self.state.set(state);
    }

    /// The machines whose view is seated now, by key, sorted, and what each
    /// that holds the keyboard draws: what the core is told of them
    /// (`remote_views`).
    fn showing(seats: &HashMap<PeerKey, Seated>) -> (Vec<String>, BTreeMap<String, &'static str>) {
        let mut machines = seats.keys().map(PeerKey::to_hex).collect::<Vec<_>>();
        machines.sort();
        let keyboards = seats
            .iter()
            .filter_map(|(key, seated)| Some((key.to_hex(), seated.keyboard?.as_str())))
            .collect();
        (machines, keyboards)
    }

    /// Tells the core which machines show this one now, a look chosen in a
    /// view counting only while its machine does (`docs/status-model.md`,
    /// Hide owns the read axis), and which of them hold the keyboard, the
    /// View in front of them then seen. Called under the seats' lock, so two
    /// changes reach the core in the order they happened; before the
    /// daemon's state is built there is no view and no core to tell.
    fn tell_core(&self, seats: &HashMap<PeerKey, Seated>) {
        let Some(state) = self.state.get() else {
            return;
        };
        let (machines, keyboards) = Self::showing(seats);
        let event = json!({
            "schema_version": hide_core::SCHEMA_VERSION, "kind": "remote_views",
            "payload": {"machines": machines, "keyboards": keyboards},
        });
        if let Err(error) = state.core.dispatch(event.to_string().into_bytes()) {
            hide_core::diagnostic!(json!({
                "component": "remote_screen", "kind": "views.untold", "error": error,
            }));
        }
    }

    /// Seats a view of `viewer`'s guest, taking the place of the one it had.
    pub fn seat(self: &Arc<Self>, viewer: Viewer) -> Result<Seat, SeatRefused> {
        let mut seats = lock(&self.seats);
        let replacing = seats.remove(&viewer.key);
        let held = self.views.load(Ordering::SeqCst) - usize::from(replacing.is_some());
        if held >= MAX_VIEWS {
            if let Some(replacing) = replacing {
                seats.insert(viewer.key, replacing);
            }
            return Err(SeatRefused::Full);
        }
        // Its machine shows this one again, or the view it replaces held the
        // keyboard, which the new view does not hold yet.
        let told = replacing
            .as_ref()
            .is_none_or(|replaced| replaced.keyboard.is_some());
        if let Some(replaced) = replacing {
            replaced.taken.notify_one();
        }
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let taken = Arc::new(Notify::new());
        seats.insert(
            viewer.key,
            Seated {
                id,
                taken: Arc::clone(&taken),
                view: viewer.view.clone(),
                generation: viewer.generation,
                keyboard: None,
            },
        );
        self.views.fetch_add(1, Ordering::SeqCst);
        // Its machine shows this one again: a look chosen there counts again.
        // A view taking its own machine's earlier place changes nothing but
        // the keyboard the earlier one held.
        if told {
            self.tell_core(&seats);
        }
        Ok(Seat {
            screens: Arc::clone(self),
            key: viewer.key,
            id,
            viewer,
            taken,
        })
    }

    /// One stream a guest opened: HTTP to the view's routes, as the guest
    /// this host granted.
    async fn stream(self: Arc<Self>, kind: StreamKind, incoming: Incoming) {
        let Some(state) = self.state.get().cloned() else {
            return;
        };
        let key = incoming.link.key();
        let Some(grant) = state
            .peers
            .peers()
            .and_then(|peers| peers.grants(|grants, _| grants.current(&key).cloned()))
        else {
            return;
        };
        let viewer = Viewer {
            key,
            device: grant.device,
            grant: grant.id,
            generation: grant.generation,
            view: String::new(),
        };
        let route = ViewRoute {
            state,
            screens: Arc::clone(&self),
            viewer,
        };
        // The socket's frames on the screen kind; the page, its assets and
        // the file bytes behind them on the bulk kind (D-67).
        let router = match kind {
            StreamKind::ScreenBulk => Router::new()
                .route("/", get(view_asset))
                .route("/assets/{*path}", get(view_asset))
                .route("/ws/bulk", get(bulk_upgrade))
                .route(
                    "/page-route",
                    axum::routing::post(page_route).delete(page_route_release),
                ),
            _ => Router::new().route("/ws", get(view_upgrade)),
        }
        .fallback(|| async { StatusCode::NOT_FOUND })
        .with_state(route);
        let io = tokio::io::join(incoming.stream.recv, incoming.stream.send);
        let service = hyper_util::service::TowerToHyperService::new(router);
        let _ = hyper::server::conn::http1::Builder::new()
            .serve_connection(hyper_util::rt::TokioIo::new(io), service)
            .with_upgrades()
            .await;
    }
}

/// The routes this machine makes for a guest's view live while the guest
/// holds the seat that view was admitted to (`browser_routes::Owner::Screen`).
impl crate::browser_routes::ScreenViews for RemoteScreens {
    fn live(&self, guest: &PeerKey, seat: u64) -> bool {
        lock(&self.seats)
            .get(guest)
            .is_some_and(|seated| seated.id == seat)
    }
}

#[derive(Clone)]
struct ViewRoute {
    state: AppState,
    screens: Arc<RemoteScreens>,
    viewer: Viewer,
}

fn view_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get(VIEW_HEADER)
        .and_then(|value| value.to_str().ok())
        .filter(|view| !view.is_empty() && view.len() <= 64)
        .map(str::to_owned)
}

async fn view_asset(uri: axum::http::Uri, State(route): State<ViewRoute>) -> Response {
    crate::server::ui_asset(route.state.ui_dir.as_deref(), uri.path()).await
}

/// What a guest asks before it loads one of this machine's browser displays
/// in its view: the display by its Workspace, its id and its load.
#[derive(serde::Deserialize)]
struct PageRouteAsk {
    device: String,
    checkout: String,
    view: String,
    load: u64,
}

/// The longest field of a route question.
const MAX_ROUTE_FIELD: usize = 8192;

fn refusal(status: StatusCode, reason: &str) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        json!({"reason": reason}).to_string(),
    )
        .into_response()
}

/// `POST /page-route` on a view's bulk stream: where a browser display
/// the guest draws in its view of this machine loads from, decided by this
/// core as it decides it for its own window (`browser_route_source`), with
/// a route of this machine's loopback, which the guest reaches through this
/// machine's proxy, for a page its window cannot reach otherwise: this
/// machine's files, and a device's (`BrowserRoutes::resolve_for_screen`).
/// The answer says whether the page is this machine's own, whose loopback
/// the page may reach through this machine.
async fn page_route(headers: HeaderMap, State(route): State<ViewRoute>, body: Bytes) -> Response {
    let Some(view) = view_of(&headers) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let routes = Arc::clone(&route.state.browser_routes);
    let guest = route.viewer.key;
    let owner = route
        .screens
        .admitted(&guest, &view, route.viewer.generation)
        .map(|seat| crate::browser_routes::Owner::Screen { guest, seat });
    let device_proxy = headers
        .get("hide-device-proxy")
        .is_some_and(|value| value == "1");
    answer_page_route(owner.is_some(), &body, move |ask| async move {
        let owner = owner.ok_or("view_unavailable")?;
        let answer = routes
            .resolve_for_screen(
                ask.device.clone(),
                ask.checkout.clone(),
                ask.view.clone(),
                ask.load,
                owner.clone(),
            )
            .await?;
        if let Err(reason) = route_capability(device_proxy, &answer.0) {
            routes
                .release_for_screen(&ask.device, &ask.checkout, &ask.view, ask.load, owner)
                .await;
            return Err(reason);
        }
        Ok(answer)
    })
    .await
}

/// A guest must announce that it can apply the device proxy before the
/// host hands it an address whose direct load would use the wrong network.
fn route_capability(
    device_proxy: bool,
    route: &crate::browser_routes::Resolved,
) -> Result<(), &'static str> {
    if route.proxy_port.is_some() && !device_proxy {
        Err("remote_update_here")
    } else {
        Ok(())
    }
}

/// `DELETE /page-route`: the guest closed a page of its view, whose route
/// goes with it.
async fn page_route_release(
    headers: HeaderMap,
    State(route): State<ViewRoute>,
    body: Bytes,
) -> Response {
    let Some(view) = view_of(&headers) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(ask) = read_route_ask(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let guest = route.viewer.key;
    // A view no longer seated has no routes left to let go.
    if let Some(seat) = route
        .screens
        .admitted(&guest, &view, route.viewer.generation)
    {
        let owner = crate::browser_routes::Owner::Screen { guest, seat };
        route
            .state
            .browser_routes
            .release_for_screen(&ask.device, &ask.checkout, &ask.view, ask.load, owner)
            .await;
    }
    StatusCode::NO_CONTENT.into_response()
}

/// A route question read and bounded.
fn read_route_ask(body: &[u8]) -> Option<PageRouteAsk> {
    let ask = serde_json::from_slice::<PageRouteAsk>(body).ok()?;
    [&ask.device, &ask.checkout, &ask.view]
        .iter()
        .all(|field| !field.is_empty() && field.len() <= MAX_ROUTE_FIELD)
        .then_some(ask)
}

/// `/page-route`'s whole answer once the view the request named is judged
/// live (one of this guest's views) or not: the question read and bounded,
/// the route asked of `resolve`, and its refusal put in the words the
/// guest reads. A route that could not be made for another reason is
/// logged here and answered `route_unavailable`.
async fn answer_page_route<F, R>(view_live: bool, body: &[u8], resolve: F) -> Response
where
    F: FnOnce(PageRouteAsk) -> R,
    R: std::future::Future<Output = Result<(crate::browser_routes::Resolved, bool), &'static str>>,
{
    if !view_live {
        return refusal(StatusCode::GONE, "view_unavailable");
    }
    let Some(ask) = read_route_ask(body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match resolve(ask).await {
        Ok((resolved, own)) => {
            // `device` names whose page it is, which the guest keeps a
            // device's routed pages apart by; an older guest ignores it.
            let mut answer = json!({
                "url": resolved.url, "source_url": resolved.source_url,
                "load": resolved.load, "own": own, "device": resolved.device,
            });
            if let (Some(port), Some(secret)) = (resolved.proxy_port, resolved.proxy_secret) {
                answer["proxy_port"] = json!(port);
                answer["proxy_secret"] = json!(secret);
            }
            if let Some(root) = resolved.root {
                answer["root"] = json!(root);
            }
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                answer.to_string(),
            )
                .into_response()
        }
        Err("unsupported_there") => refusal(StatusCode::CONFLICT, "unsupported_there"),
        Err("remote_update_here") => refusal(StatusCode::CONFLICT, "remote_update_here"),
        Err("view_unavailable") => refusal(StatusCode::GONE, "view_unavailable"),
        Err("browser_route_limit") => refusal(StatusCode::TOO_MANY_REQUESTS, "browser_route_limit"),
        Err("browser_device_limit") => {
            refusal(StatusCode::TOO_MANY_REQUESTS, "browser_device_limit")
        }
        // Every guest's builds are under way: a passing state, not a full view.
        Err("browser_route_build_limit") => refusal(StatusCode::SERVICE_UNAVAILABLE, "route_busy"),
        Err("core_unavailable") => refusal(StatusCode::SERVICE_UNAVAILABLE, "core_unavailable"),
        Err("host_unavailable") => refusal(StatusCode::SERVICE_UNAVAILABLE, "host_unavailable"),
        Err(reason) => {
            hide_core::diagnostic!(json!({
                "component": "remote_screen", "kind": "page_route.refused", "reason": reason,
            }));
            refusal(StatusCode::CONFLICT, "route_unavailable")
        }
    }
}

async fn view_upgrade(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(route): State<ViewRoute>,
) -> Response {
    let Some(view) = view_of(&headers) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let ViewRoute {
        state,
        screens,
        mut viewer,
    } = route;
    viewer.view = view;
    ws.on_upgrade(move |socket| crate::server::remote_client_loop(socket, state, screens, viewer))
}

async fn bulk_upgrade(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(route): State<ViewRoute>,
) -> Response {
    let Some(view) = view_of(&headers) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let key = route.viewer.key;
    let screens = route.screens;
    ws.on_upgrade(move |socket| async move {
        let (mut sink, mut source) = socket.split();
        let (sender, mut frames) = mpsc::channel::<Message>(2);
        {
            let mut bulks = lock(&screens.bulks);
            // One bulk per guest: a newer view's takes the place of the last.
            bulks.retain(|(guest, _), _| *guest != key);
            bulks.insert((key, view.clone()), sender);
        }
        loop {
            tokio::select! {
                frame = frames.recv() => {
                    let Some(frame) = frame else { break };
                    if sink.send(frame).await.is_err() {
                        break;
                    }
                }
                incoming = source.next() => {
                    // The guest writes nothing on it; its end ends the view's
                    // bulk.
                    if !matches!(incoming, Some(Ok(_))) {
                        break;
                    }
                }
            }
        }
        lock(&screens.bulks).remove(&(key, view));
    })
}

// The guest side.

/// Why a host's view could not be opened, as the desktop app reads it.
fn unavailable(reason: &str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::CONTENT_TYPE, "application/json")],
        json!({"reason": reason}).to_string(),
    )
        .into_response()
}

/// The key a request's page was opened for, its query's one `key=<hex>`;
/// `None` when it names none, or anything else.
fn asked_key(query: Option<&str>) -> Option<PeerKey> {
    PeerKey::from_hex(query?.strip_prefix("key=")?).ok()
}

/// The link to `device` while this computer may open it under `key`, with
/// the build it says it runs. A device whose host has another key now is
/// not paired under the one asked for, so a page the earlier host loaded
/// never reaches the later one (security pre-review S1).
fn host_link(
    state: &AppState,
    device: &str,
    key: &PeerKey,
) -> Result<(Link, String), &'static str> {
    host_link_on(&state.peers, device, key)
}

/// [`host_link`] on the endpoint itself, for what runs beside the daemon's
/// state (`screen_net`).
pub(crate) fn host_link_on(
    host: &PeerHost,
    device: &str,
    key: &PeerKey,
) -> Result<(Link, String), &'static str> {
    let peers = host.peers().ok_or("not_connected")?;
    let host = peers
        .hosts()
        .into_iter()
        .find(|host| host.device == device && host.key == *key)
        .ok_or("not_paired")?;
    match host.state {
        KnownState::Active => {}
        KnownState::PausedByMe => return Err("paused"),
        KnownState::Confirming => return Err("not_connected"),
        KnownState::RevokePending | KnownState::Unpaired => return Err("no_grant"),
    }
    let link = peers.link(&host.key).ok_or("not_connected")?;
    match link.granted() {
        GrantState::Active => {}
        GrantState::Paused => return Err("paused_there"),
        _ => return Err("no_grant"),
    }
    let build = link.their_hello().build.clone();
    Ok((link, build))
}

/// A stream of a host's view: its two halves, which end with the grant.
type ViewIo = tokio::io::Join<
    hide_peer::gate::Guarded<<crate::peer_host::Conn as hide_peer::PeerConn>::Recv>,
    hide_peer::gate::Guarded<<crate::peer_host::Conn as hide_peer::PeerConn>::Send>,
>;

async fn open_stream(link: &Link, kind: StreamKind) -> Result<ViewIo, &'static str> {
    let stream = tokio::time::timeout(OPEN_WITHIN, link.open(kind))
        .await
        .map_err(|_| "not_connected")?
        .map_err(|error| match error {
            hide_peer::peers::OpenError::NoGrant(_) => "no_grant",
            hide_peer::peers::OpenError::Refused(_) => "refused",
            _ => "not_connected",
        })?;
    Ok(tokio::io::join(stream.recv, stream.send))
}

/// `GET /peer-screen/<device>/?key=<host key>`: the host's page, for the
/// desktop app's view of it.
pub async fn guest_page(
    State(state): State<AppState>,
    Path(device): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    guest_file(state, device, String::new(), query, headers).await
}

/// `GET /peer-screen/<device>/<path>?key=<host key>`: one of the host's assets.
pub async fn guest_asset(
    State(state): State<AppState>,
    Path((device, path)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    guest_file(state, device, path, query, headers).await
}

async fn guest_file(
    state: AppState,
    device: String,
    path: String,
    query: Option<String>,
    headers: HeaderMap,
) -> Response {
    if !crate::server::bearer_matches(&headers, &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let path = format!("/{path}");
    if path != "/" && path != "/index.html" && !path.starts_with("/assets/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(host) = asked_key(query.as_deref()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let (link, build) = match host_link(&state, &device, &host) {
        Ok(found) => found,
        Err(reason) => return unavailable(reason),
    };
    let screens = Arc::clone(&state.remote_screens);
    let key = AssetKey {
        host,
        build,
        path: path.clone(),
    };
    // Assets carry their content in their names; the page itself is read
    // each time, so a host's new build is drawn from its own page.
    let cached = path.starts_with("/assets/");
    if cached && let Some((kind, body)) = lock(&screens.assets).get(&key) {
        return asset_response(&kind, body);
    }
    let Some(_place) = screens.asset_place(host).await else {
        return unavailable("not_connected");
    };
    let io = match open_stream(&link, StreamKind::ScreenBulk).await {
        Ok(io) => io,
        Err(reason) => return unavailable(reason),
    };
    match fetch(io, &path).await {
        Ok((status, kind, body)) if status == StatusCode::OK => {
            if cached {
                lock(&screens.assets).put(key, kind.clone(), body.clone());
            }
            asset_response(&kind, body)
        }
        Ok((status, ..)) => status.into_response(),
        Err(()) => unavailable("not_connected"),
    }
}

/// The other machine's file under this machine's own page headers, so what its
/// page may do here never rests on what that machine, or an older Hide on it, sent.
fn asset_response(kind: &str, body: Bytes) -> Response {
    crate::server::with_shell_page_headers(
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    )
}

/// One GET over a host's screen stream.
async fn fetch<IO>(io: IO, path: &str) -> Result<(StatusCode, String, Bytes), ()>
where
    IO: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    use http_body_util::{BodyExt, Empty, Limited};
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(io))
            .await
            .map_err(drop)?;
    let driver = crate::owned_task::AbortOnDrop(
        tokio::spawn(async move {
            let _ = connection.await;
        })
        .abort_handle(),
    );
    let request = hyper::Request::get(path)
        .header(header::HOST, "hide")
        .body(Empty::<Bytes>::new())
        .map_err(drop)?;
    let response = tokio::time::timeout(OPEN_WITHIN, sender.send_request(request))
        .await
        .map_err(drop)?
        .map_err(drop)?;
    let status = response.status();
    let kind = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();
    let body = tokio::time::timeout(
        ASSET_WITHIN,
        Limited::new(response.into_body(), MAX_ASSET).collect(),
    )
    .await
    .map_err(drop)?
    .map_err(drop)?
    .to_bytes();
    drop(driver);
    Ok((status, kind, body))
}

/// `GET /peer-screen/<device>/ws?key=<host key>`: the desktop app's socket
/// to the host's view, joined from the host's two streams: the socket's
/// frames and the file bytes beside them. It ends when either does, or the
/// desktop's.
pub async fn guest_socket(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    Path(device): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    if !crate::server::bearer_matches(&headers, &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(host) = asked_key(query.as_deref()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let link = match host_link(&state, &device, &host) {
        Ok((link, _)) => link,
        Err(reason) => return unavailable(reason),
    };
    let screens = Arc::clone(&state.remote_screens);
    // The microphone is this machine's: its daemon transcribes, never the
    // host the view shows (`voice`).
    let voice = state.voice.connection();
    ws.on_upgrade(move |socket| join_view(socket, link, device, screens, voice))
}

/// The close a desktop's view socket gets when the host's view could not be
/// opened or ended: the page opens it again on its own.
fn host_gone(reason: &str) -> Message {
    Message::Close(Some(axum::extract::ws::CloseFrame {
        code: 4010,
        reason: reason.to_owned().into(),
    }))
}

async fn join_view(
    mut socket: WebSocket,
    link: Link,
    device: String,
    screens: Arc<RemoteScreens>,
    mut voice: crate::voice::Connection,
) {
    let mut view = [0_u8; 12];
    getrandom::getrandom(&mut view).expect("getrandom");
    let view = hex::encode(view);
    let named = (device.clone(), link.key());
    let opened = async {
        let bulk = open_view_socket(&link, StreamKind::ScreenBulk, "/ws/bulk", &view).await?;
        let screen = open_view_socket(&link, StreamKind::Screen, "/ws", &view).await?;
        Ok::<_, &'static str>((screen, bulk))
    }
    .await;
    let (screen, bulk) = match opened {
        Ok(opened) => opened,
        Err(reason) => {
            hide_core::diagnostic!(json!({
                "component": "remote_screen", "kind": "view.open_failed",
                "device": device, "reason": reason,
            }));
            let _ = socket.send(host_gone(reason)).await;
            return;
        }
    };
    lock(&screens.open_views).insert(named.clone(), view.clone());
    let _named = ViewNamed {
        screens: Arc::clone(&screens),
        named,
        view: view.clone(),
    };
    let (mut to_host, mut from_host) = screen.split();
    let (_bulk_sink, mut from_bulk) = bulk.split();
    let ended = loop {
        tokio::select! {
            frame = socket.recv() => match frame {
                Some(Ok(Message::Text(text))) => {
                    if let Some(replies) = crate::voice::text_here(&mut voice, &text) {
                        if !send_all(&mut socket, replies).await {
                            break "closed";
                        }
                    } else if to_host.send(tungstenite::Message::Text(text.as_str().into())).await.is_err() {
                        break "host_gone";
                    }
                }
                Some(Ok(Message::Binary(bytes))) => {
                    let voiced = crate::server::split_bytes_frame(&bytes)
                        .and_then(|(header, audio)| voice.audio(&header, audio));
                    if let Some(replies) = voiced {
                        if !send_all(&mut socket, replies).await {
                            break "closed";
                        }
                    } else if to_host.send(tungstenite::Message::Binary(bytes)).await.is_err() {
                        break "host_gone";
                    }
                }
                Some(Ok(_)) => {}
                _ => break "closed",
            },
            frame = from_host.next() => match frame.and_then(Result::ok).and_then(to_desktop) {
                Some(frame) => {
                    if socket.send(frame).await.is_err() {
                        break "closed";
                    }
                }
                None => break "host_gone",
            },
            frame = voice.next() => {
                if socket.send(Message::Text(frame.into())).await.is_err() {
                    break "closed";
                }
            }
            frame = from_bulk.next() => match frame.and_then(Result::ok).and_then(to_desktop) {
                Some(frame) => {
                    if socket.send(frame).await.is_err() {
                        break "closed";
                    }
                }
                None => break "host_gone",
            },
        }
    };
    if ended == "host_gone" {
        let _ = socket.send(host_gone("host_gone")).await;
    }
}

/// Sends each of `frames` to the desktop; false once it is gone.
async fn send_all(socket: &mut WebSocket, frames: Vec<String>) -> bool {
    for frame in frames {
        if socket.send(Message::Text(frame.into())).await.is_err() {
            return false;
        }
    }
    true
}

/// The guest's record of a view it holds open, taken out as the view ends
/// unless a later view of the same host took its place.
struct ViewNamed {
    screens: Arc<RemoteScreens>,
    named: (String, PeerKey),
    view: String,
}

impl Drop for ViewNamed {
    fn drop(&mut self) {
        let mut views = lock(&self.screens.open_views);
        if views.get(&self.named) == Some(&self.view) {
            views.remove(&self.named);
        }
    }
}

/// One value of a query `a=1&b=2`.
fn query_value<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
    query?
        .split('&')
        .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
}

/// The answer the guest's desktop reads: JSON with the status the host gave.
fn json_answer(status: StatusCode, body: Bytes) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json")], body).into_response()
}

/// `POST /peer-screen/<device>/page-route?key=<host key>`: the desktop
/// asks, before each load of a browser display it draws in that machine's
/// screen, where it loads from; the host's core answers through the view
/// open now, and nothing loads without its answer. `DELETE` tells the host
/// the page closed, so the route it made for the view's page goes; with no
/// view open there is none to let go.
pub async fn guest_page_route(
    method: axum::http::Method,
    State(state): State<AppState>,
    Path(device): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !crate::server::bearer_matches(&headers, &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Some(host) =
        query_value(query.as_deref(), "key").and_then(|key| PeerKey::from_hex(key).ok())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if body.len() > 4 * MAX_ROUTE_FIELD {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let link = match host_link(&state, &device, &host) {
        Ok((link, _)) => link,
        Err(reason) => return unavailable(reason),
    };
    let release = method == axum::http::Method::DELETE;
    let screens = Arc::clone(&state.remote_screens);
    let Some(view) = lock(&screens.open_views)
        .get(&(device.clone(), host))
        .cloned()
    else {
        return if release {
            StatusCode::NO_CONTENT.into_response()
        } else {
            unavailable("not_shown")
        };
    };
    let Some(_place) = screens.asset_place(host).await else {
        return unavailable("not_connected");
    };
    let io = match open_stream(&link, StreamKind::ScreenBulk).await {
        Ok(io) => io,
        Err(reason) => return unavailable(reason),
    };
    match ask(io, method, "/page-route", &view, body).await {
        Ok((status, answer)) if !release && status.is_success() => {
            let Ok(mut route) = serde_json::from_slice::<serde_json::Value>(&answer) else {
                return unavailable("not_connected");
            };
            if let (Some(port), Some(secret), Some(page)) = (
                route["proxy_port"]
                    .as_u64()
                    .and_then(|port| u16::try_from(port).ok())
                    .filter(|port| *port != 0),
                route["proxy_secret"].as_str(),
                route["device"].as_str(),
            ) {
                let Some(owner) = query_value(query.as_deref(), "owner")
                    .and_then(|pid| pid.parse::<i32>().ok())
                    .filter(|pid| *pid > 0)
                else {
                    return StatusCode::BAD_REQUEST.into_response();
                };
                match state
                    .screen_net
                    .ensure_page(
                        &device,
                        host,
                        owner,
                        Some((page.to_owned(), port, secret.to_owned())),
                    )
                    .await
                {
                    Ok(listener) => {
                        route["proxy_port"] = json!(listener.port);
                        route["proxy_secret"] = json!(listener.secret);
                    }
                    Err(reason) => return unavailable(reason),
                }
            } else if route["own"] == false
                && !route["source_url"]
                    .as_str()
                    .is_some_and(hide_platform::path::is_file_url)
            {
                // A host from before device proxies rewrites loopback and
                // passes LAN addresses. Neither answer authorizes a dial.
                return unavailable("unsupported_there");
            }
            json_answer(status, Bytes::from(route.to_string()))
        }
        Ok((status, answer)) => json_answer(status, answer),
        Err(()) => unavailable("not_connected"),
    }
}

/// `POST /peer-screen/<device>/net?key=<host key>&owner=<pid>`: the listener
/// the desktop process `owner` sets as the proxy of that machine's browser
/// pages (`screen_net`), with where requests through it stand; `DELETE`
/// lets it go.
pub async fn guest_net(
    method: axum::http::Method,
    State(state): State<AppState>,
    Path(device): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Response {
    if !crate::server::bearer_matches(&headers, &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let key = query_value(query.as_deref(), "key").and_then(|key| PeerKey::from_hex(key).ok());
    let owner = query_value(query.as_deref(), "owner").and_then(|owner| owner.parse::<i32>().ok());
    let (Some(key), Some(owner)) = (key, owner.filter(|owner| *owner > 0)) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if method == axum::http::Method::DELETE {
        let page = query_value(query.as_deref(), "page")
            .and_then(|page| {
                percent_encoding::percent_decode_str(page)
                    .decode_utf8()
                    .ok()
            })
            .map(|page| page.into_owned());
        let port = query_value(query.as_deref(), "port").and_then(|port| port.parse::<u16>().ok());
        state
            .screen_net
            .release_page(&device, key, owner, page, port);
        return StatusCode::NO_CONTENT.into_response();
    }
    match state.screen_net.ensure(&device, key, owner).await {
        Ok(ensured) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/json")],
            json!(ensured).to_string(),
        )
            .into_response(),
        Err("browser_owner_unavailable") => {
            refusal(StatusCode::BAD_REQUEST, "browser_owner_unavailable")
        }
        Err(reason) => unavailable(reason),
    }
}

/// One request of JSON over a host's bulk stream, naming the view it asks
/// for.
async fn ask<IO>(
    io: IO,
    method: axum::http::Method,
    path: &str,
    view: &str,
    body: Bytes,
) -> Result<(StatusCode, Bytes), ()>
where
    IO: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    use http_body_util::{BodyExt, Full, Limited};
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(io))
            .await
            .map_err(drop)?;
    let driver = crate::owned_task::AbortOnDrop(
        tokio::spawn(async move {
            let _ = connection.await;
        })
        .abort_handle(),
    );
    let request = hyper::Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "hide")
        .header(header::CONTENT_TYPE, "application/json")
        .header(VIEW_HEADER, view)
        .header("hide-device-proxy", "1")
        .body(Full::new(body))
        .map_err(drop)?;
    let response = tokio::time::timeout(OPEN_WITHIN, sender.send_request(request))
        .await
        .map_err(drop)?
        .map_err(drop)?;
    let status = response.status();
    let answer = tokio::time::timeout(
        OPEN_WITHIN,
        Limited::new(response.into_body(), 4 * MAX_ROUTE_FIELD).collect(),
    )
    .await
    .map_err(drop)?
    .map_err(drop)?
    .to_bytes();
    drop(driver);
    Ok((status, answer))
}

/// A host frame as the desktop's socket carries it; `None` at the host's
/// close.
fn to_desktop(frame: tungstenite::Message) -> Option<Message> {
    match frame {
        tungstenite::Message::Text(text) => Some(Message::Text(text.as_str().into())),
        tungstenite::Message::Binary(bytes) => Some(Message::Binary(bytes)),
        tungstenite::Message::Close(_) => None,
        _ => Some(Message::Ping(Bytes::new())),
    }
}

async fn open_view_socket(
    link: &Link,
    kind: StreamKind,
    path: &str,
    view: &str,
) -> Result<tokio_tungstenite::WebSocketStream<ViewIo>, &'static str> {
    use tungstenite::client::IntoClientRequest;
    let io = open_stream(link, kind).await?;
    let mut request = format!("ws://hide{path}")
        .into_client_request()
        .map_err(|_| "refused")?;
    request
        .headers_mut()
        .insert(VIEW_HEADER, view.parse().map_err(|_| "refused")?);
    let (socket, _) =
        tokio::time::timeout(OPEN_WITHIN, tokio_tungstenite::client_async(request, io))
            .await
            .map_err(|_| "not_connected")?
            .map_err(|_| "refused")?;
    Ok(socket)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The status and body of `/page-route`'s answer when the registry
    /// answers `outcome`.
    async fn answered(
        outcome: Result<(crate::browser_routes::Resolved, bool), &'static str>,
    ) -> (StatusCode, serde_json::Value) {
        let body =
            json!({"device": "host", "checkout": "/web", "view": "d1", "load": 7}).to_string();
        let answer = answer_page_route(true, body.as_bytes(), move |ask| async move {
            assert_eq!(
                (ask.device.as_str(), ask.view.as_str(), ask.load),
                ("host", "d1", 7)
            );
            outcome
        })
        .await;
        let status = answer.status();
        let bytes = http_body_util::BodyExt::collect(answer.into_body())
            .await
            .unwrap()
            .to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
        )
    }

    // Another machine's page runs here under this machine's own rules, which a
    // host that sent none, or other ones, has no say in.
    #[test]
    fn another_machines_page_carries_this_machines_page_policy() {
        let page = asset_response("text/html; charset=utf-8", Bytes::from_static(b"<p>"));
        assert_eq!(page.headers()["content-type"], "text/html; charset=utf-8");
        assert_eq!(page.headers()["x-content-type-options"], "nosniff");
        let policy = page.headers()["content-security-policy"].to_str().unwrap();
        assert!(policy.contains("script-src 'self' 'wasm-unsafe-eval';"), "{policy}");
    }

    // A route the registry made is answered with its folder for a file page
    // and whether the page is this machine's own; each refusal in the words
    // the guest reads, a route that could not be made for any other reason as
    // `route_unavailable`, its cause kept in this machine's log.
    #[tokio::test]
    async fn a_screen_s_page_route_answers_the_registry_s_route_or_why_not() {
        let file = crate::browser_routes::Resolved {
            url: "http://127.0.0.1:5000/secret/report.html".to_owned(),
            source_url: "file:///srv/host/report.html".to_owned(),
            load: 7,
            root: Some("/srv/host".to_owned()),
            device: "host".to_owned(),
            proxy_port: None,
            proxy_secret: None,
        };
        let (status, body) = answered(Ok((file, true))).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            body,
            json!({"url": "http://127.0.0.1:5000/secret/report.html",
                "source_url": "file:///srv/host/report.html", "load": 7, "own": true,
                "device": "host", "root": "/srv/host"})
        );
        let web = crate::browser_routes::Resolved {
            url: "https://example.com/".to_owned(),
            source_url: "https://example.com/".to_owned(),
            load: 7,
            root: None,
            device: "host".to_owned(),
            proxy_port: None,
            proxy_secret: None,
        };
        let (status, body) = answered(Ok((web, false))).await;
        assert_eq!(body["device"], "host");
        let device_page = crate::browser_routes::Resolved {
            url: "http://printer.local/".to_owned(),
            source_url: "http://printer.local/".to_owned(),
            load: 7,
            root: None,
            device: "device-c".to_owned(),
            proxy_port: Some(5001),
            proxy_secret: Some("ab".repeat(16)),
        };
        assert_eq!(
            route_capability(false, &device_page),
            Err("remote_update_here")
        );
        assert_eq!(route_capability(true, &device_page), Ok(()));
        let (_, routed) = answered(Ok((device_page, false))).await;
        assert_eq!(
            routed,
            json!({
                "url": "http://printer.local/", "source_url": "http://printer.local/",
                "load": 7, "device": "device-c", "own": false,
                "proxy_port": 5001, "proxy_secret": "ab".repeat(16),
            })
        );
        assert_eq!(
            (status, body["own"].as_bool(), body.get("root")),
            (StatusCode::OK, Some(false), None)
        );
        for (outcome, status, reason) in [
            (
                "remote_update_here",
                StatusCode::CONFLICT,
                "remote_update_here",
            ),
            (
                "unsupported_there",
                StatusCode::CONFLICT,
                "unsupported_there",
            ),
            ("view_unavailable", StatusCode::GONE, "view_unavailable"),
            (
                "browser_route_limit",
                StatusCode::TOO_MANY_REQUESTS,
                "browser_route_limit",
            ),
            (
                "browser_device_limit",
                StatusCode::TOO_MANY_REQUESTS,
                "browser_device_limit",
            ),
            (
                "browser_route_build_limit",
                StatusCode::SERVICE_UNAVAILABLE,
                "route_busy",
            ),
            (
                "core_unavailable",
                StatusCode::SERVICE_UNAVAILABLE,
                "core_unavailable",
            ),
            (
                "outside_checkout",
                StatusCode::CONFLICT,
                "route_unavailable",
            ),
            (
                "host_unavailable",
                StatusCode::SERVICE_UNAVAILABLE,
                "host_unavailable",
            ),
        ] {
            let (answer, body) = answered(Err(outcome)).await;
            assert_eq!(
                (answer, body["reason"].as_str()),
                (status, Some(reason)),
                "{outcome}"
            );
        }
    }

    // A view that is not this guest's live one is answered before any route
    // is asked for, and a question out of shape is refused.
    #[tokio::test]
    async fn a_page_route_answers_only_a_live_view_of_its_guest() {
        type Never =
            std::future::Ready<Result<(crate::browser_routes::Resolved, bool), &'static str>>;
        let never = |_: PageRouteAsk| -> Never { panic!("no route is asked for") };
        assert_eq!(
            answer_page_route(false, b"{}", never).await.status(),
            StatusCode::GONE
        );
        assert_eq!(
            answer_page_route(true, b"not json", never).await.status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            answer_page_route(
                true,
                br#"{"device":"","checkout":"/w","view":"d1","load":1}"#,
                never
            )
            .await
            .status(),
            StatusCode::BAD_REQUEST
        );
    }

    fn viewer(byte: u8) -> Viewer {
        Viewer {
            key: PeerKey::from_bytes([byte; 32]),
            device: format!("device-{byte}"),
            grant: format!("grant-{byte}"),
            generation: 1,
            view: format!("view-{byte}"),
        }
    }

    /// A guest holds one view: its next takes the place of the last, which
    /// is told so. All guests hold MAX_VIEWS at most, apart from this
    /// machine's windows (PRD D-67).
    #[tokio::test]
    async fn a_guest_holds_one_view_and_all_guests_a_few() {
        let screens = RemoteScreens::new();
        let first = screens.seat(viewer(1)).unwrap();
        let second = screens.seat(viewer(1)).unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(1), first.taken())
            .await
            .expect("the first view is told its place was taken");
        drop(first);
        assert_eq!(screens.seated(), 1);
        let others: Vec<_> = (2..=4)
            .map(|byte| screens.seat(viewer(byte)).unwrap())
            .collect();
        assert_eq!(screens.seat(viewer(9)).err(), Some(SeatRefused::Full));
        // A guest already seated takes its own place even when all are held.
        let again = screens.seat(viewer(2)).unwrap();
        drop((second, others, again));
        assert_eq!(screens.seated(), 0);
    }

    /// The machines the core is told show this one (`remote_views`) are the
    /// guests seated now: a guest's view that takes its own earlier place
    /// keeps it showing, the earlier view's end does not take it away, and
    /// its last view's end does. Each view's keyboard is told with it and
    /// is that view's alone: a newer view of the same guest starts with
    /// none, the view it replaced can no longer move it, and the seat's end
    /// takes it along (ADR 0063).
    #[tokio::test]
    async fn the_machines_showing_this_one_are_the_guests_seated_now_each_with_its_own_keyboard() {
        use crate::demand::FocusScreen::{Desk, Workspace};
        let screens = RemoteScreens::new();
        let showing = || RemoteScreens::showing(&lock(&screens.seats));
        let key = |byte: u8| PeerKey::from_bytes([byte; 32]).to_hex();
        let none = BTreeMap::new;
        assert_eq!(showing(), (vec![], none()));
        let first = screens.seat(viewer(2)).unwrap();
        let other = screens.seat(viewer(1)).unwrap();
        assert_eq!(showing(), (vec![key(1), key(2)], none()), "by key, sorted");
        first.hold_keyboard(Some(Workspace));
        other.hold_keyboard(Some(Desk));
        other.hold_keyboard(None);
        assert_eq!(
            showing(),
            (
                vec![key(1), key(2)],
                BTreeMap::from([(key(2), "workspace")])
            ),
            "each view's own keyboard"
        );
        let second = screens.seat(viewer(2)).unwrap();
        assert_eq!(
            showing(),
            (vec![key(1), key(2)], none()),
            "a newer view of the same guest holds no keyboard yet"
        );
        first.hold_keyboard(Some(Desk));
        assert_eq!(
            showing(),
            (vec![key(1), key(2)], none()),
            "the replaced view moves nothing"
        );
        drop(first);
        assert_eq!(
            showing(),
            (vec![key(1), key(2)], none()),
            "the replaced view's end"
        );
        second.hold_keyboard(Some(Desk));
        assert_eq!(
            showing(),
            (vec![key(1), key(2)], BTreeMap::from([(key(2), "desk")]))
        );
        drop(second);
        assert_eq!(
            showing(),
            (vec![key(1)], none()),
            "its last view's end takes its keyboard along"
        );
        drop(other);
        assert_eq!(showing(), (vec![], none()));
    }

    fn asset(host: u8, build: &str, path: &str) -> AssetKey {
        AssetKey {
            host: PeerKey::from_bytes([host; 32]),
            build: build.into(),
            path: path.into(),
        }
    }

    #[test]
    fn the_asset_cache_keeps_a_build_s_assets_within_its_bound() {
        let mut cache = AssetCache::default();
        let big = Bytes::from(vec![0_u8; ASSET_CACHE / 2 + 1]);
        cache.put(
            asset(1, "b1", "/assets/a.js"),
            "text/javascript".into(),
            big.clone(),
        );
        cache.put(
            asset(1, "b1", "/assets/b.js"),
            "text/javascript".into(),
            big,
        );
        assert!(cache.bytes <= ASSET_CACHE);
        assert!(cache.get(&asset(1, "b1", "/assets/a.js")).is_none());
        assert!(cache.get(&asset(1, "b1", "/assets/b.js")).is_some());
        assert!(cache.get(&asset(1, "b2", "/assets/b.js")).is_none());
    }

    // A host that holds every place it has (a stalled answer) holds none of
    // another host's: that one's page still opens at once, and the stalled
    // host's next request gives up within its bound.
    #[tokio::test(start_paused = true)]
    async fn a_host_that_holds_its_places_holds_no_other_host_s() {
        let screens = RemoteScreens::new();
        let (stalled, other) = (PeerKey::from_bytes([1; 32]), PeerKey::from_bytes([2; 32]));
        let mut held = Vec::new();
        for _ in 0..ASSET_STREAMS {
            held.push(
                screens
                    .asset_place(stalled)
                    .await
                    .expect("a place of its own"),
            );
        }
        let started = tokio::time::Instant::now();
        assert!(screens.asset_place(other).await.is_some());
        assert_eq!(started.elapsed(), std::time::Duration::ZERO);
        assert!(screens.asset_place(stalled).await.is_none());
        assert_eq!(started.elapsed(), OPEN_WITHIN);
        drop(held);
        assert!(screens.asset_place(stalled).await.is_some());
    }

    // Empty answers under ever new names fill the bound too: what each
    // entry's names and places take counts, so the oldest go.
    #[test]
    fn empty_assets_under_new_names_stay_within_the_bound() {
        let mut cache = AssetCache::default();
        let limit = ASSET_CACHE / ENTRY_COST;
        for n in 0..limit + 100 {
            cache.put(
                asset(1, "b1", &format!("/assets/{n}.js")),
                "text/javascript".into(),
                Bytes::new(),
            );
        }
        assert!(cache.bytes <= ASSET_CACHE);
        assert!(cache.entries.len() < limit);
        assert_eq!(cache.entries.len(), cache.order.len());
        assert!(cache.get(&asset(1, "b1", "/assets/0.js")).is_none());
        assert!(
            cache
                .get(&asset(1, "b1", &format!("/assets/{}.js", limit + 99)))
                .is_some()
        );
    }

    // A paired machine that names another's build and path keeps its own
    // file: the other machine's page is served the other machine's bytes.
    #[test]
    fn two_hosts_saying_the_same_build_and_path_keep_their_own_bytes() {
        let mut cache = AssetCache::default();
        cache.put(
            asset(1, "b1", "/assets/app.js"),
            "text/javascript".into(),
            Bytes::from_static(b"one"),
        );
        cache.put(
            asset(2, "b1", "/assets/app.js"),
            "text/javascript".into(),
            Bytes::from_static(b"two"),
        );
        assert_eq!(
            cache
                .get(&asset(1, "b1", "/assets/app.js"))
                .map(|(_, body)| body),
            Some(Bytes::from_static(b"one"))
        );
        assert_eq!(
            cache
                .get(&asset(2, "b1", "/assets/app.js"))
                .map(|(_, body)| body),
            Some(Bytes::from_static(b"two"))
        );
        assert!(cache.get(&asset(3, "b1", "/assets/app.js")).is_none());
    }
}
