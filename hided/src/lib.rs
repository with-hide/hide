pub mod accepting;
pub mod access;
pub mod access_cli;
mod access_screen;
pub mod agent_cli;
pub mod agent_exec;
pub mod always_on;
pub mod app_cli;
pub mod attach;
pub mod attachments;
pub mod automation_cli;
mod automation_screen;
pub mod backoff;
pub mod boundary;
mod browser_assets;
pub mod browser_cli;
pub mod browser_control;
pub mod browser_page;
pub mod browser_relay;
pub mod browser_routes;
pub mod build_id;
pub mod build_order;
pub mod cli;
pub mod cli_answer;
pub mod cli_contract;
pub mod core;
pub mod core_install;
pub mod core_update;
pub mod delivery_cli;
pub mod demand;
pub mod desk_host;
mod desk_talk;
mod desk_thread_call;
pub mod desktop_notices;
pub mod device_cli;
pub mod ending;
pub mod env;
pub mod fixture_owner;
pub mod guide;
mod herdr_transition;
pub mod holder_restart;
pub mod index;
pub mod issue_cli;
pub mod login_item;
pub mod mission_cli;
mod mission_help;
mod mission_show;
pub mod mobile;
pub mod moved_core;
pub mod node_browser;
pub mod node_cli;
pub mod node_daemon;
pub mod node_pages;
mod node_streams;
pub mod node_uploads;
pub mod notifier;
mod outside_open;
pub mod page_forward;
pub mod page_stills;
pub mod pairing;
pub mod pairing_ssh;
pub mod pairing_wsl;
pub mod pane_cli;
pub mod pane_install;
pub mod phone_cli;
pub mod plan_cli;
pub mod profile_cli;
mod project_open;
pub mod started_cores;
pub mod wait_cli;
// The stand-in `wsl.exe` and `hide` of `pairing_wsl`'s tests, ready before
// the deadlines those tests run them under.
#[cfg(all(test, unix))]
#[allow(dead_code)] // these tests place stand-ins and ready nothing else
#[path = "../../hide-platform/tests/it/stand_ins.rs"]
mod stand_ins;
pub mod store_cli;

pub mod guest_node;
pub mod guests;
mod hook_request;
pub mod node_panes;
pub mod node_role;
mod owned_task;
pub mod pane_auth;
mod pane_sizes;
pub mod peer_core;
pub mod peer_dial;
pub mod peer_host;
pub mod peer_inbox;
pub mod peer_ssh;
pub mod peer_updates;
pub mod placement;
mod product_analytics;
pub mod ps_cli;
pub mod relay;
pub mod remote_screen;
pub mod role;
pub mod screen_event;
pub mod screen_net;
pub mod screen_sign_in;
pub mod seat;
pub mod server;
pub mod session_cli;
pub mod shell_exec;
pub mod spawn;
pub mod state_file;
pub mod thread_cli;
// The old folder is this Mac's history; no Windows build ever wrote it.
#[cfg(unix)]
pub mod state_move;
mod supervisor;
pub mod terminal_hub;
pub mod watch;
mod work_names;
pub mod workspace_cli;
pub mod worktree_cli;

use std::sync::atomic::{AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use hide_core::{CoreOptions, SCHEMA_VERSION};
use tokio::sync::Notify;

use crate::attachments::Attachments;
use crate::boundary::{Boundary, Root};
use crate::core::CoreHandle;
use crate::env::Env;
use crate::index::IndexService;
use crate::server::AppState;
use crate::state_file::{DaemonState, acquire_lock, forget_daemon, new_token, write_state};

/// The release this build ships as (`HIDE_VERSION` when a package was
/// built, else the crate's own), which the shell shows as the app's version
/// (PRD auto-update D-26) rather than the crate number every build shares.
pub const VERSION: &str = env!("HIDE_BUILD_VERSION");

/// The name of the machine this daemon runs on, which Settings names as the
/// owner of every value the daemon stores (PRD S5.5 B35); `None` when the
/// system will not say, which the page shows as unavailable rather than a guess.
pub(crate) fn host_name() -> Option<String> {
    hide_platform::host::name().ok()
}

/// A name for this start of the core role, drawn fresh each time, so a page
/// that outlived it (an update, a change of the process's role) never applies a delta
/// over state another core numbered.
fn core_instance() -> String {
    let mut instance = [0_u8; 8];
    getrandom::getrandom(&mut instance).expect("getrandom");
    hex::encode(instance)
}

pub(crate) fn find_ui_dir() -> Option<std::path::PathBuf> {
    if let Ok(dir) = std::env::var("HIDED_UI_DIR") {
        let path = std::path::PathBuf::from(dir);
        if path.join("index.html").is_file() {
            return Some(path);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(std::path::Path::to_path_buf);
        for _ in 0..5 {
            let Some(current) = dir else { break };
            candidates.push(current.join("web/dist"));
            dir = current.parent().map(std::path::Path::to_path_buf);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("web/dist"));
        candidates.push(cwd.join("dist"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("web/dist"));
        }
    }
    candidates
        .into_iter()
        .find(|path| path.join("index.html").is_file())
}

pub struct RunningDaemon {
    pub port: u16,
    pub token: String,
    shutdown: ending::Ending,
    /// Ends the daemon after its screens left; aborted with the role.
    idle: tokio::task::JoinHandle<()>,
    pane_capabilities: Arc<pane_auth::Registry>,
    pane_bootstrap_socket: std::path::PathBuf,
    pane_bootstrap_record: std::path::PathBuf,
    /// Where nodes on other machines reach this core (PRD
    /// core-host-node-remote-core D-07); removed with the daemon.
    node_attach_socket: std::path::PathBuf,
    node_attach_record: std::path::PathBuf,
    pub mobile: Arc<mobile::Mobile>,
    /// This machine's endpoint for other Hides; closed by the role's end.
    pub peers: Arc<peer_host::PeerHost>,
    /// Ended on drop, before the instance lock is released: the core's last
    /// layout and state saves are on disk before another daemon can start,
    /// and before whoever owns the state folder can remove it.
    core: Arc<CoreHandle>,
    /// Told when a Herdr save's import is asked for: the supervisor starts
    /// the core role again, which imports it before the engine opens (PRD
    /// engine-bundle-4-herdr-removal D-7).
    pub(crate) import_restart: Arc<tokio::sync::Notify>,
    /// Told when the role ends, before the core stops, so the role's sockets
    /// close (`AppState::role_ended`).
    role_ended: tokio::sync::watch::Sender<bool>,
    /// The server and instance lock of a daemon started on its own
    /// (`start_daemon`); a process's supervisor keeps them otherwise.
    own: Option<OwnSeat>,
}

/// A seat and instance lock a role holds for itself, released after the
/// role ends, in this order.
struct OwnSeat {
    _seat: seat::Seat,
    state_dir: std::path::PathBuf,
    _lock: hide_platform::fs::lock::Lock,
}

impl Drop for OwnSeat {
    fn drop(&mut self) {
        forget_daemon(&self.state_dir, std::process::id());
    }
}

impl RunningDaemon {
    fn remove_bootstrap_socket(&self) {
        for (record, socket) in [
            (&self.pane_bootstrap_record, &self.pane_bootstrap_socket),
            (&self.node_attach_record, &self.node_attach_socket),
        ] {
            let _ = std::fs::remove_file(record);
            let _ = std::fs::remove_file(socket);
            if let Some(directory) = socket.parent() {
                let _ = std::fs::remove_dir(directory);
            }
        }
    }

    pub fn stop(&self) {
        self.pane_capabilities.revoke_all();
        self.remove_bootstrap_socket();
        self.shutdown.end();
    }
}

impl Drop for RunningDaemon {
    fn drop(&mut self) {
        self.role_ended.send_replace(true);
        self.shutdown.end();
        self.idle.abort();
        self.pane_capabilities.revoke_all();
        self.remove_bootstrap_socket();
        self.core.shutdown();
    }
}

/// The daemon in the node role (PRD core-host-node-remote-core D-02): this
/// machine's node, linked to a core on another machine, and its screens.
/// No core runs here.
pub struct RunningNode {
    pub port: u16,
    pub token: String,
    shutdown: ending::Ending,
    idle: tokio::task::JoinHandle<()>,
    /// Ended on drop, before the instance lock below is released (fields
    /// drop in this order): the terminals relay, the route reaper, and the
    /// link with its SSH connection and threads, which only this holds.
    pub node: node_daemon::NodeDaemon,
    own: Option<OwnSeat>,
}

impl RunningNode {
    pub fn stop(&self) {
        self.shutdown.end();
    }

    /// Turns true once this machine was split from its core: the process
    /// runs a core of its own next (`node_role::NodeRole::became_core`).
    pub fn became_core(&self) -> tokio::sync::watch::Receiver<bool> {
        self.node.became_core()
    }
}

impl Drop for RunningNode {
    fn drop(&mut self) {
        self.shutdown.end();
        self.idle.abort();
    }
}

/// The process's supervisor: it holds the seat (port, token, instance lock)
/// for the process's life and runs the role the state folder names in it.
pub async fn run_daemon(env: Env) -> Result<(), String> {
    supervisor::run(env).await
}

/// How long a daemon's process waits, once its roles ended and saved, for
/// blocking work still running (an SSH step to a peer that stalls) before
/// it exits, so `hide stop` sees the process end rather than kill it.
const EXIT_WITHIN: std::time::Duration = std::time::Duration::from_secs(1);

/// The daemon on a runtime of its own, ended within [`EXIT_WITHIN`] once its
/// roles end: the one way `hided`, `hide serve` and `hide dev` run and exit.
/// Blocks; called on the process's main thread, outside any runtime.
pub fn run_daemon_process(env: Env, thread_name: &str) -> Result<(), String> {
    let runtime = hide_node::runtime::OwnedRuntime::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .thread_name(thread_name)
            .build()
            .map_err(|error| error.to_string())?,
    );
    // The programs the daemon starts by name run on the account's search;
    // its first read starts now, so the daemon's first command seldom waits
    // for it.
    hide_platform::programs::warm_account_path();
    let ran = runtime.block_on(run_daemon(env));
    // The roles ended and saved: work left past the bound is a stop's
    // abandoned step, recorded once, not a failure of the daemon.
    if runtime.end(EXIT_WITHIN) {
        hide_core::diagnostic!(serde_json::json!({
            "component": "hided",
            "kind": "daemon.exit_bound_reached",
            "within_ms": EXIT_WITHIN.as_millis() as u64,
        }));
    }
    // The exit's records reach the Logs file under every program that runs
    // the daemon, `hide serve` and `hide dev` as much as `hided`.
    hide_core::diagnostics::drain();
    ran
}

/// A core daemon on a seat of its own, for a caller that is not a process's
/// supervisor (the integration tests); the seat and lock end with it.
pub async fn start_daemon(env: Env) -> Result<RunningDaemon, String> {
    let lock = acquire_lock(&env.state_dir).map_err(|error| error.to_string())?;
    let seat = seat::Seat::serve(
        server::bind(env.bind).await?,
        new_token(),
        ending::Ending::new(),
    )?;
    let state_dir = env.state_dir.clone();
    let mut running = start_core_role(env, seat.parts()).await?;
    // Recorded once the daemon runs, so a start that failed leaves no record
    // naming a process that is gone.
    record_daemon(&state_dir, &seat.parts())?;
    seat.end_with(running.shutdown.clone(), state_dir.clone());
    running.own = Some(OwnSeat {
        _seat: seat,
        state_dir,
        _lock: lock,
    });
    Ok(running)
}

/// Records the process holding `seat` in `state_dir` (`hided.json`), which
/// `hide connect` and the desktop host find it by, whichever role it runs.
pub(crate) fn record_daemon(
    state_dir: &std::path::Path,
    seat: &seat::SeatParts,
) -> Result<(), String> {
    let started_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_else(|_| "0".into());
    let pid = std::process::id();
    let state = DaemonState {
        pid,
        port: seat.port,
        token: seat.token.clone(),
        started_at,
        pid_started: hide_platform::process::start_time(pid).ok(),
    };
    write_state(state_dir, &state)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// The core role on `seat`, which already holds the instance lock.
pub async fn start_core_role(env: Env, seat: seat::SeatParts) -> Result<RunningDaemon, String> {
    seat.starting("core.state");
    // This machine's name in every key that names it. A machine Hide cannot
    // name refuses to start rather than guess one (PRD core-host-node D-28).
    let node = hide_core::node::NodeId::of_this_machine()?;
    // The id this machine gives a peer as its product device id.
    let peer_device = node.to_string();
    // A machine whose core runs elsewhere starts the node role instead.
    if placement::read(&env.state_dir, node.as_str())?.is_some() {
        return Err(
            "the core runs on another machine: this state folder starts the node role".to_owned(),
        );
    }
    // Where the core's kit comes from, and so the installation its panes
    // name, is decided once, before its first pane: a login item's copy of
    // the app's build is the app's, and a core that installs nothing names
    // none.
    let installation = always_on::core_installation(&env.home, &env.state_dir);
    // Stored state from before node ids is converted once, before the core
    // reads it; a store that cannot be converted stops the start and names
    // the file (PRD core-host-node B2).
    let converted =
        hide_core::node_migration::convert(&env.state_dir, &node).map_err(|refusal| {
            let record = serde_json::json!({
                "component": "hided",
                "kind": "node_migration.refused",
                "pid": std::process::id(),
                "at_unix_ms": std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as u64)
                    .unwrap_or_default(),
                "node": node.as_str(),
                "file": refusal.file.display().to_string(),
                "reason": &refusal.reason,
            });
            if let Err(error) =
                hide_core::diagnostics::record_now(&env.state_dir.join("core-state.json"), record)
            {
                hide_core::diagnostic!(serde_json::json!({
                    "kind": "diagnostics.record_failed", "record": "start_refusal", "message": error.to_string()
                }));
            }
            refusal.to_string()
        })?;
    if !converted.files.is_empty() {
        let record = serde_json::json!({
            "component": "hided",
            "kind": "node_migration.converted",
            "node": node.as_str(),
            "files": converted.files,
            "projects": converted.projects,
            "retention_rows": converted.retention_rows,
        });
        if let Err(error) =
            hide_core::diagnostics::record_now(&env.state_dir.join("core-state.json"), record)
        {
            hide_core::diagnostic!(serde_json::json!({
                "kind": "diagnostics.record_failed", "record": "node_migration_converted", "message": error.to_string()
            }));
        }
    }
    // A device an earlier build registered under its SSH alias takes its
    // machine's own id once, before the core reads the folder; a write that
    // fails stops the start like the conversion above, and a device a check
    // refuses stays under its old id, held unconnected, with why here.
    let log = |record: serde_json::Value| {
        if let Err(error) =
            hide_core::diagnostics::record_now(&env.state_dir.join("core-state.json"), record)
        {
            hide_core::diagnostic!(serde_json::json!({
                "kind": "diagnostics.record_failed", "record": "device_naming", "message": error.to_string()
            }));
        }
    };
    let named =
        hide_core::node_migration::name_devices(&env.state_dir, &node).map_err(|refusal| {
            log(serde_json::json!({
                "component": "hided",
                "kind": "node_migration.devices_refused",
                "pid": std::process::id(),
                "node": node.as_str(),
                "file": refusal.file.display().to_string(),
                "reason": &refusal.reason,
            }));
            refusal.to_string()
        })?;
    if !named.renamed.is_empty() || !named.named.is_empty() {
        log(serde_json::json!({
            "component": "hided",
            "kind": "node_migration.devices_named",
            "node": node.as_str(),
            "renamed": named.renamed,
            "named": named.named,
            "files": named.files,
        }));
    }
    if !named.held.is_empty() {
        log(serde_json::json!({
            "component": "hided",
            "kind": "node_migration.devices_held",
            "node": node.as_str(),
            "held": named.held,
        }));
    }
    // A Herdr session asked to move is moved, and what is not moved yet is
    // recorded, before the engine opens (PRD engine-bundle-4-herdr-removal
    // D-3, D-25).
    seat.starting("core.herdr_import");
    {
        let env = env.clone();
        let node = node.as_str().to_owned();
        tokio::task::spawn_blocking(move || herdr_transition::before_core(&env, &node))
            .await
            .map_err(|error| format!("the Herdr session could not be read: {error}"))?;
    }
    let host_id = state_file::host_id(&env.state_dir)
        .map_err(|error| format!("the daemon host id could not be read or written: {error}"))?;
    let token = seat.token.clone();
    let port = seat.port;
    seat.starting("core.engine");
    hide_core::diagnostic!(serde_json::json!({
        "component": "hided",
        "kind": "engine.own",
        "message": "the core runs its own engine over this node's pane holders",
    }));
    let options = CoreOptions {
        schema_version: SCHEMA_VERSION,
        // A relative HOME names no account folder; the core then reports
        // HOME invalid and turns off what needs it, as it always has.
        home: env
            .home
            .is_absolute()
            .then(|| env.home.display().to_string()),
        node_id: node.clone(),
        app_state_path: env.state_dir.join("core-state.json").display().to_string(),
        host_helper_root: env.host_helper_root.clone(),
        host_cli_dir: env.host_cli_dir.clone(),
        // The web shell draws separate Agent and View areas; each
        // Workspace's presentation lives in its own versioned file (S6 D-10).
        workspace_views_path: Some(
            env.state_dir
                .join("workspace-views.json")
                .display()
                .to_string(),
        ),
        // The removed native app's state at its release path, read once for the pane
        // chords the operator set there (desktop PRD follow-up, user decision
        // 2026-09-26). It follows HOME, so an isolated run reads its own. The
        // app only ever ran on macOS.
        shortcut_import_path: cfg!(target_os = "macos").then(|| {
            env.home
                .join("Library/Application Support/hide/state.json")
                .display()
                .to_string()
        }),
        local_issues_path: Some(
            env.state_dir
                .join("local-issues.json")
                .display()
                .to_string(),
        ),
        machine_name: host_name(),
        windows_drives: hide_host::serve::windows_drives(),
        account_state_folder: env.account_state_folder,
    };
    let boundary = Arc::new(boundary::Boundary::for_node(&env.home, node)?);
    // Each device link's pane traffic goes here from the start; answered
    // once the server's state exists, below.
    let node_panes = Arc::new(node_panes::NodePanes::new(tokio::runtime::Handle::current()));
    let pane_events: hide_node::ssh::PaneEventsSlot = Default::default();
    let _ = pane_events.set(Arc::new(node_panes::Events(Arc::clone(&node_panes))));
    // How the core opens its node on a machine it is paired with; the
    // endpoint it uses is handed in below, once it exists.
    let this_build = build_order::Release::of_this_build();
    let peer_dial = peer_dial::Dialer::new(
        tokio::runtime::Handle::current(),
        this_build.version.clone(),
        this_build
            .is_official()
            .then(|| this_build.commit.clone())
            .flatten()
            .map(|commit| hide_peer::protocol::manage::Release {
                commit,
                order: this_build.order,
            }),
        env.state_dir.clone(),
    );
    seat.starting("core.owner");
    let core = Arc::new(CoreHandle::spawn(
        options,
        Arc::clone(&pane_events),
        Some(Arc::clone(&peer_dial) as Arc<dyn hide_node::ssh::host::peer::PeerDial>),
        installation.clone(),
    )?);
    seat.starting("core.services");
    // After the core installed the diagnostic log beside its state.
    #[cfg(unix)]
    state_move::log_left_behind(env.legacy_state_dir.as_deref(), &env.state_dir);
    let pane_capabilities = Arc::new(pane_auth::Registry::new(&env.state_dir, installation)?);
    // Desk's agent runs the `hide` beside this hided, as its capability.
    if let Some(hide_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
    {
        core.set_desk(Arc::new(desk_host::DeskHost::new(
            Arc::clone(&pane_capabilities),
            port,
            core.node().as_str().to_owned(),
            &env.home,
            &env.state_dir,
            hide_dir,
        )))?;
    }
    let (pane_listener, pane_bootstrap_socket) = pane_auth::bind(&env.state_dir)?;
    let (attach_listener, node_attach_socket) = attach::bind(&env.state_dir)?;
    let relay_grants = Arc::new(attach::RelayGrants::default());
    let watch = Arc::new(watch::WatchService::new(Arc::clone(&core)));
    let index = Arc::new(IndexService::new());
    let attachments = Arc::new(Attachments::new(&env.state_dir));
    let shutdown = ending::Ending::new();
    let (role_ended, _) = tokio::sync::watch::channel(false);
    let supervisor_exe = std::env::current_exe()
        .map_err(|error| format!("cannot resolve opener supervisor executable: {error}"))?;
    let opener = hide_node::opener::OpenHandler::new(
        env.open_command.clone(),
        shutdown.subscribe(),
        supervisor_exe,
    );
    let roots = Arc::new(RootFollower::new(
        Arc::clone(&core),
        Arc::clone(&boundary),
        Arc::clone(&watch),
        Arc::clone(&index),
    ));
    // Other machines' views of this one, which own routes to this
    // machine's files and pages beside this machine's desktops.
    let remote_screens = remote_screen::RemoteScreens::new();
    // The desktop windows' gateways, shared by `hide browser`, the phone's
    // screenshot of a page and the outside files a view's routes read.
    let browser_control = Arc::new(browser_control::BrowserControl::default());
    // A screen question settled in a thread (its card, Needs You, the phone)
    // reaches the desktop host holding the request (mission-156 takeover);
    // a host call blocks, so it never runs on the core's owner thread.
    // One thread owns the deliveries, in order, and ends with the daemon (its
    // channel's sender goes with the core's callback); at most 32 wait, past
    // which an answer is logged and dropped (review O5).
    {
        let control = Arc::clone(&browser_control);
        let (deliver, answers) = std::sync::mpsc::sync_channel::<hide_core::ScreenAnswer>(32);
        let spawned = std::thread::Builder::new()
            .name("screen-answers".into())
            .spawn(move || {
                for answer in answers {
                    app_cli::tell_host_answer(&control, &answer);
                }
            });
        if spawned.is_ok() {
            core.on_screen_answer(move |answer| {
                if let Err(std::sync::mpsc::TrySendError::Full(answer)) = deliver.try_send(answer) {
                    hide_core::diagnostic!(serde_json::json!({
                        "component": "ask_act",
                        "kind": "app.screen_answer_dropped",
                        "request": answer.id,
                    }));
                }
            });
        } else {
            hide_core::diagnostic!(serde_json::json!({
                "component": "ask_act",
                "kind": "app.screen_answers_unavailable",
            }));
        }
    }
    let browser_routes = browser_routes::BrowserRoutes::new(
        Arc::new(browser_routes::MachinePages {
            core: Arc::clone(&core),
            windows: Arc::clone(&browser_control),
        }),
        Some(Arc::clone(&remote_screens) as Arc<dyn browser_routes::ScreenViews>),
    );
    let desktop_renderers = Arc::new(AtomicUsize::new(0));
    let _reaper = browser_routes.spawn_reaper(Arc::clone(&desktop_renderers), shutdown.clone());
    let renderers = Arc::new(AtomicUsize::new(0));
    let start_demand = Arc::new(demand::ObservationDemand::default());
    let desktop_notices = Arc::new(desktop_notices::DesktopNotices::new());
    // What this machine calls itself to the machines it pairs with and to
    // its phones: a Mac's computer name, read through a program, so off
    // the runtime.
    let machine_name = tokio::task::spawn_blocking(|| {
        hide_platform::host::computer_name()
            .ok()
            .as_deref()
            .and_then(hide_peer::link::clean_name)
    })
    .await
    .ok()
    .flatten();
    seat.starting("core.mobile");
    // The phone reads the kept pictures through the desktop's own reader,
    // so the folder's owner exists before either.
    let page_stills = Arc::new(page_stills::PageStills::new(&env.state_dir));
    // A phone's Hide Bot send with files runs under the windows' keys.
    let desk_calls = Arc::new(desk_thread_call::KeyedCalls::default());
    let mobile = mobile::Mobile::start(mobile::Config {
        state_dir: env.state_dir.clone(),
        home: env.home.clone(),
        port,
        relay_url: env.relay_url.clone(),
        direct_check_loopback: env.direct_check_loopback,
        cli: mobile::tailscale::CliSource::new(
            env.tailscale_bin.clone(),
            env.account_state_folder,
            &env.home,
            env.search_path.clone(),
        ),
        host_name: machine_name.clone(),
        core: Arc::clone(&core),
        input_gate: core.input_gate()?,
        start_demand: Arc::clone(&start_demand),
        network: true,
        desktop: Arc::clone(&desktop_notices),
        boundary: Arc::clone(&boundary),
        roots: Arc::clone(&roots),
        browser_control: Arc::clone(&browser_control),
        attachments: Arc::clone(&attachments),
        desk_calls: Arc::clone(&desk_calls),
        page_stills: Arc::clone(&page_stills),
    });
    seat.starting("core.peers");
    // How another account's `hide` is reached, over SSH or `wsl.exe`.
    let reach = pairing_ssh::Reach {
        home: env.home.clone(),
        command_folder: env.host_cli_dir.clone(),
        hide: None,
    };
    let peers = peer_host::PeerHost::new(
        peer_host::Settings::of(
            &env,
            &peer_device,
            machine_name.clone(),
            // This PC's WSL distributions run Hides it connects to through
            // `wsl.exe` (D-27); there is no WSL to reach on any other
            // system.
            hide_node::ssh::host::wsl::WslAccess::of_this_pc()
                .map(|access| pairing_wsl::Carriers::new(access, reach.clone())),
            // A host this machine keeps is reached over SSH when no direct
            // path opens, on every system.
            Some(peer_ssh::SshCarriers::new(reach.clone())),
        ),
        shutdown.clone(),
    );
    peer_dial.attach(Arc::clone(&peers));
    peer_dial.take_events(Arc::new(peer_inbox::Letters::new(Arc::clone(&core))));
    // Each stream kind's owner hands its handler in here, before the
    // endpoint opens. The start is not held for the endpoint: a machine
    // whose network is down still starts, and the reason is in the log.
    //
    // Other machines' work here: each guest's node runs from that guest's
    // build, and a guest of this build runs from the programs beside this
    // one.
    let guests = guests::Guests::new(
        env.state_dir.clone(),
        env.home.clone(),
        hide_node::ssh::host::HelperPackages::new(
            std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)),
            cli::RELEASE,
        ),
        Some(guests::Screens {
            core: Arc::clone(&core),
        }),
    );
    guests.serve(&peers, shutdown.clone());
    peer_core::PeerCore::serve(
        &core,
        &peers,
        &desktop_notices,
        peer_core::OwnList {
            agents: mobile.subscribe_projection(),
            bots: mobile.subscribe_bots(),
            asks: mobile.subscribe_own_asks(),
            missions: mobile.subscribe_missions(),
        },
        &guests,
        shutdown.clone(),
    );
    remote_screens.serve(&peers);
    let screen_net = screen_net::ScreenNet::new(Arc::clone(&peers), env.screen_net_hosts.clone());
    screen_net.serve(&peers);
    // A paired machine's login item follows the peer records (PRD
    // device-connect-iroh D-41).
    let always_on = always_on::Follower::new(
        env.home.clone(),
        env.state_dir.clone(),
        env.starter_program.is_some(),
    );
    let pairing = pairing::Pairing::new(
        Arc::clone(&peers),
        Arc::clone(&core),
        env.build.clone(),
        always_on.clone(),
        hide_peer::pairing::Me {
            name: machine_name.unwrap_or_else(|| peer_device.clone()),
            device: peer_device,
        },
        reach,
        shutdown.clone(),
    );
    pairing.follow_guests(Arc::clone(&guests));
    peer_dial.take_update(Arc::new(pairing::Updates(Arc::downgrade(&pairing))));
    {
        let peers = Arc::clone(&peers);
        let pairing = Arc::clone(&pairing);
        let guests = Arc::clone(&guests);
        tokio::spawn(async move {
            match peers.start().await {
                // Paired with something: dial every known host and go on
                // with what was not settled.
                Ok(Some(_)) => pairing.started().await,
                // Nothing to dial: a machine a host dropped is still listed.
                // No grant is saved either, so no machine is a guest here.
                Ok(None) => {
                    guests.granted(Vec::new());
                    pairing.rested().await;
                }
                Err(error) => hide_core::diagnostic!(serde_json::json!({
                    "component": "peer_host",
                    "kind": "peer_host.open_failed",
                    "reason": error.to_string(),
                })),
            }
        });
    }
    let listeners = Arc::new(accepting::CoreListeners::default());
    page_stills::serve(
        Arc::clone(&page_stills),
        Arc::clone(&core),
        Arc::clone(&browser_control),
        shutdown.clone(),
    );
    let app = AppState {
        core: Arc::clone(&core),
        ssh_routes: peers.ssh().cloned(),
        boundary,
        roots,
        watch: Arc::clone(&watch),
        index: Arc::clone(&index),
        attachments: Arc::clone(&attachments),
        desk_calls,
        desk_talk: Arc::default(),
        opener,
        token: Arc::new(token.clone()),
        pane_capabilities: Arc::clone(&pane_capabilities),
        browser_routes,
        browser_control,
        browser_comments: Arc::default(),
        page_stills: Arc::clone(&page_stills),
        allowed_origins: Arc::new(server::allowed_origins(port, env.vite_origin.as_deref())),
        clients: Arc::new(AtomicUsize::new(0)),
        local_seats: Arc::new(AtomicUsize::new(0)),
        renderers,
        desktop_renderers,
        page_renderers: Arc::new(AtomicUsize::new(0)),
        connections: Arc::new(AtomicU64::new(0)),
        last_client_gone: Arc::new(Mutex::new(Instant::now())),
        keep_alive: env.keep_alive,
        idle_secs: env.idle_secs,
        build: env.build.as_deref().map(Arc::from),
        starter_program: env
            .starter_program
            .as_deref()
            .map(|program| Arc::from(program.to_string_lossy().as_ref())),
        program: std::env::current_exe()
            .ok()
            .map(|program| Arc::from(program.to_string_lossy().as_ref())),
        renderer_transitions: Arc::new(Mutex::new(())),
        shutdown: shutdown.clone(),
        role_ended: role_ended.subscribe(),
        ui_dir: if server::has_embedded_ui() {
            None
        } else {
            find_ui_dir()
        },
        version: VERSION,
        seat: seat.clone(),
        demand: Arc::new(demand::ObservationDemand::default()),
        start_demand,
        request_view_demand: Arc::new(demand::ObservationDemand::default()),
        window_focus_demand: Arc::new(demand::FocusDemand::default()),
        window_screen_demand: Arc::new(demand::ScreenDemand::default()),
        window_thread_demand: Arc::new(demand::ThreadDemand::default()),
        window_box_demand: Arc::new(demand::BoxDemand::default()),
        origin_holds: Arc::new(demand::OriginHolds::default()),
        thread_holds: Arc::new(demand::ThreadHolds::default()),
        daemon_info: Arc::new(serde_json::json!({
            "version": VERSION,
            "schema_version": SCHEMA_VERSION,
            "host_id": host_id,
            "host_name": host_name(),
            "pid": std::process::id(),
            "started_at_unix": SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs().to_string())
                .unwrap_or_else(|_| "0".into()),
            "state_dir": env.state_dir.display().to_string(),
            "core_state_path": env.state_dir.join("core-state.json").display().to_string(),
            "keep_alive": env.keep_alive,
            "idle_secs": env.idle_secs,
            "core_instance": core_instance(),
        })),
        mobile: Arc::clone(&mobile),
        peers: Arc::clone(&peers),
        pairing: Arc::clone(&pairing),
        guests: Arc::clone(&guests),
        desktop_notices,
        relay_grants: Arc::clone(&relay_grants),
        remote_screens: Arc::clone(&remote_screens),
        screen_net,
        own_screens: Arc::new(Mutex::new(0)),
        pane_sizes: core.outputs.pane_sizes(),
        listeners: Arc::clone(&listeners),
        window_calls: tokio::sync::broadcast::channel(4).0,
    };
    seat.starting("core.roots");
    remote_screens.attach(app.clone());
    node_panes.serve(app.clone());
    // Seeded before the server accepts a client with the registrations the
    // core loaded in `CoreHandle::spawn`. A checkout the core learns later,
    // from the engine's first sync, reaches a client's snapshot and these roots on
    // separate reads; a refused event catches them up (`server::admit_event`).
    if let Err(error) = app.roots.catch_up() {
        roots_failed(&error);
    }
    spawn_root_refresh(Arc::clone(&app.roots), Arc::clone(&app.clients));
    // The core and the Explorer watch start out drawn; until a window says
    // otherwise, they are not.
    server::renderers_drawn(&app, false);
    tokio::spawn(pane_auth::serve(
        pane_listener,
        pane_auth::Answering {
            registry: Arc::clone(&pane_capabilities),
            core: Arc::clone(&core),
            engine: Some(core.engine().clone()),
            port,
            screens: server::Screens::of(&app),
            pairing,
            mobile: Arc::clone(&mobile),
            health: Arc::clone(&listeners.pane_bootstrap),
        },
        shutdown.clone(),
    ));
    tokio::spawn(attach::serve(
        attach_listener,
        Arc::new(attach::AttachService {
            core: Arc::clone(&core),
            build: env.build.clone(),
            port,
            panes: pane_events,
            terminals: Arc::clone(&core.terminals)
                as Arc<dyn hide_node::terminal::device::DeviceSink>,
            grants: Arc::clone(&relay_grants),
            attaching: attach::Attaching::default(),
        }),
        Arc::clone(&listeners.node_attach),
        shutdown.clone(),
    ));
    let idle = server::mount(&seat, app);
    // A paired machine's login item is put in, or an unpaired one's taken
    // out, as the peer records stand now: the pairing tells it of a change
    // only once its endpoint is open, which a machine unpaired since its
    // last start never opens.
    always_on.peers_changed();
    // The save the core offers on the screen is imported when the operator
    // asks, and the core role starts again with it (PRD
    // engine-bundle-4-herdr-removal D-7, D-8).
    let import_restart = Arc::new(tokio::sync::Notify::new());
    {
        let env = env.clone();
        let import_restart = Arc::clone(&import_restart);
        let core = Arc::clone(&core);
        tokio::task::spawn_blocking(move || {
            let machine = herdr_transition::LocalMachine::new(&env, import_restart);
            if let Err(reason) = core.set_herdr_import(Arc::new(machine)) {
                hide_core::diagnostic!(serde_json::json!({
                    "component": "herdr_transition",
                    "kind": "herdr_transition.install_failed",
                    "reason": reason,
                }));
            }
        });
    }
    Ok(RunningDaemon {
        port,
        token,
        idle,
        shutdown,
        pane_capabilities,
        pane_bootstrap_socket,
        pane_bootstrap_record: pane_auth::bootstrap_socket_record(&env.state_dir),
        node_attach_socket,
        node_attach_record: attach::attach_record(&env.state_dir),
        mobile,
        peers,
        core,
        role_ended,
        import_restart,
        own: None,
    })
}

/// The daemon in the node role: the link to the core the state folder's
/// placement record names, and this machine's screens, with no core here.
/// A node daemon on a seat of its own; see `start_daemon`.
pub async fn start_node_daemon(env: Env) -> Result<RunningNode, String> {
    let lock = acquire_lock(&env.state_dir).map_err(|error| error.to_string())?;
    let seat = seat::Seat::serve(
        server::bind(env.bind).await?,
        new_token(),
        ending::Ending::new(),
    )?;
    let state_dir = env.state_dir.clone();
    let mut running = start_node_role(env, seat.parts()).await?;
    record_daemon(&state_dir, &seat.parts())?;
    seat.end_with(running.shutdown.clone(), state_dir.clone());
    running.own = Some(OwnSeat {
        _seat: seat,
        state_dir,
        _lock: lock,
    });
    Ok(running)
}

/// The node role on `seat`, which already holds the instance lock.
pub async fn start_node_role(env: Env, seat: seat::SeatParts) -> Result<RunningNode, String> {
    seat.starting("node");
    let node = hide_core::node::NodeId::of_this_machine()?;
    let placement = placement::read(&env.state_dir, node.as_str())?
        .ok_or("no core placement record: this state folder starts a core")?;
    // Its records go where the core's would: Logs beside the state folder.
    if let Err(error) = hide_core::diagnostics::install(&env.state_dir.join("core-state.json")) {
        hide_core::diagnostic!(
            serde_json::json!({"kind": "diagnostics.open_failed", "message": error.to_string()})
        );
    }
    let build = match env.build.clone() {
        Some(build) => build,
        None => build_id::of_current_exe()?,
    };
    let token = seat.token.clone();
    let port = seat.port;
    // The browser relay listens on its own loopback port, which answers
    // nothing else: a stream the core opens to it through the link reaches
    // only a relay ticket, never this daemon's other routes.
    let relay_listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .map_err(|error| format!("the browser relay could not listen: {error}"))?;
    let browser_relay_port = relay_listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let shutdown = ending::Ending::new();
    let daemon = node_daemon::NodeDaemon::start(
        &env.home,
        placement.clone(),
        node_role::NodeIdentity {
            node: node.as_str().to_owned(),
            label: host_name().unwrap_or_else(|| node.as_str().to_owned()),
            build: build.clone(),
            release: crate::build_order::Release::of_this_build(),
            worktree_facts: Some(hide_kit::layout::worktree_facts(&env.state_dir)),
        },
        node_daemon::ServerParts {
            token: Arc::new(token.clone()),
            allowed_origins: Arc::new(server::allowed_origins(port, env.vite_origin.as_deref())),
            ui_dir: if server::has_embedded_ui() {
                None
            } else {
                find_ui_dir()
            },
            version: VERSION,
            build: Some(Arc::from(build.as_str())),
            seat: seat.clone(),
            shutdown: shutdown.clone(),
            state_dir: env.state_dir.clone(),
            browser_relay_port,
        },
        // This build's programs ship beside this binary, as the core's
        // devices' do; a daemon anywhere else carries none and updates no
        // core.
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
            .map(|packages| node_role::Updates {
                packages,
                state_dir: env.state_dir.clone(),
                // A node reaches no WSL distribution: only a core does.
                peer: peer_host::Settings::of(&env, node.as_str(), None, None, None),
            }),
    )?;
    hide_core::diagnostic!(serde_json::json!({
        "component": "node_daemon",
        "kind": "started",
        "node": node.as_str(),
        "core": placement.node,
        "alias": placement.alias,
        "port": port,
    }));
    // The node lives as the core's daemon does: while a screen is open or
    // a pane of its holders may still run, so its agents keep reaching
    // their core. Its holders keep their records in the device node's
    // folder (`NodeTerminals::start_holders`).
    let node_home = env.home.clone();
    let idle = server::watch_idle(
        server::Idle {
            idle_secs: env.idle_secs,
            keep_alive: env.keep_alive,
            clients: Arc::clone(&daemon.state.clients),
            last_client_gone: Arc::clone(&daemon.state.last_client_gone),
            shutdown: shutdown.clone(),
            live_work: Arc::new(move || {
                hide_kit::panes::Panes::open(
                    &node_home,
                    &hide_kit::layout::device_node_state(&node_home),
                    |record| hide_core::diagnostic!(record),
                )?
                .live()
            }),
        },
        || false,
    );
    let app = node_daemon::router(daemon.state.clone());
    seat.mount(app);
    let relay_app = node_daemon::relay_router(daemon.state.clone());
    let relay_stopping = shutdown.clone();
    tokio::spawn(async move {
        let served = axum::serve(relay_listener, relay_app)
            .with_graceful_shutdown(async move { relay_stopping.ended().await })
            .await;
        if let Err(error) = served {
            hide_core::diagnostic!(serde_json::json!({
                "component": "node_daemon",
                "kind": "browser_relay.exit",
                "message": error.to_string(),
            }));
        }
    });
    Ok(RunningNode {
        port,
        token,
        shutdown,
        idle,
        node: daemon,
        own: None,
    })
}

pub async fn wait_shutdown(running: &RunningDaemon) {
    running.shutdown.ended().await;
}

/// Follows the core's checkout roots into the boundary, the watch service and
/// the index: each read takes what the core changed since the last one, and
/// the checkouts in it replace the root set wholesale.
///
/// Three readers share it: the seed in `start_daemon` before the server
/// serves, the notification reader (`spawn_root_refresh`), and a client event
/// the boundary refused as outside every checkout (`server::admit_event`). One
/// cursor behind one lock means each read starts where the last one
/// ended, a reader never applies an older snapshot over a newer one, and a
/// read that waited for another to finish finds the roots that one applied.
///
/// Reading with a cursor keeps the whole rest/editor/changes payload off the
/// notify path: a delta that changed nothing of it carries no `rest`, and
/// roots and expanded folders both live in it. Nothing here runs under
/// the runtime mutex.
pub struct RootFollower {
    core: Arc<CoreHandle>,
    boundary: Arc<Boundary>,
    watch: Arc<watch::WatchService>,
    index: Arc<IndexService>,
    /// The revision the last read reached.
    cursor: Mutex<u64>,
    /// Wakes the refresh loop when a client arrives after none were
    /// connected, so the reads it skipped meanwhile catch up at once.
    resumed: Notify,
}

impl RootFollower {
    pub fn new(
        core: Arc<CoreHandle>,
        boundary: Arc<Boundary>,
        watch: Arc<watch::WatchService>,
        index: Arc<IndexService>,
    ) -> Self {
        Self {
            core,
            boundary,
            watch,
            index,
            cursor: Mutex::new(0),
            resumed: Notify::new(),
        }
    }

    /// The boundary these roots are applied to.
    pub fn boundary(&self) -> &Boundary {
        &self.boundary
    }

    /// A client arrived after none were connected.
    pub fn resume(&self) {
        self.resumed.notify_one();
    }

    /// Reads what the core changed since the last read and applies the roots
    /// in it; true when the read carried them. An error means the core's
    /// owner thread is gone.
    pub fn catch_up(&self) -> Result<bool, String> {
        let mut cursor = self
            .cursor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let reply = self.core.snapshot(*cursor)?;
        *cursor = reply.revision;
        let rest = &reply.current_rest;
        let have = reply.have_revision;
        if !roots_changed(rest, have) {
            return Ok(false);
        }
        apply_snapshot(rest, &self.core, &self.boundary, &self.watch, &self.index);
        Ok(true)
    }
}

fn roots_changed(rest: &hide_core::RestSections, have: u64) -> bool {
    rest.navigator.workspaces.revision > have
        || rest.status.remote.revision > have
        || rest.navigator.root_path.revision > have
        || rest.navigator.focused_device_id.revision > have
        || rest.navigator.devices.revision > have
        || rest.ui_state.revision > have
}

/// The one line a failed root read leaves.
pub(crate) fn roots_failed(message: &str) {
    hide_core::diagnostic!(serde_json::json!({
        "component": "hided",
        "kind": "boundary.roots_failed",
        "message": message,
    }));
}

/// Keeps the boundary's checkout roots in step with the core: one read per
/// change notification.
///
/// The notification the snapshot stream already consumes is the only trigger,
/// so the roots change exactly when a snapshot can change and nothing here runs
/// on a clock (`docs/PERFORMANCE_TESTING.md`). The reads a single burst asks for
/// beyond the first are drained before it, and the ones that do run take a
/// snapshot that already carries every change the burst announced, so a repeat
/// read converges on the same root set instead of piling up work.
///
/// With no client connected nothing reads the roots but a refused event,
/// which catches them up itself (`server::admit_event`), so the reads rest
/// until a client arrives and one read then covers everything skipped (PRD
/// labels-in-hided B29): the core changes on every label while no window is
/// open, and a snapshot per change would be the daemon's largest cost then.
fn spawn_root_refresh(roots: Arc<RootFollower>, clients: Arc<AtomicUsize>) {
    let mut changes = roots.core.notify.subscribe();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                change = changes.recv() => match change {
                    Ok(()) => {}
                    // This reader fell behind; the next read catches it up.
                    // Only a closed channel means the daemon is done.
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                },
                () = roots.resumed.notified() => {}
            }
            while changes.try_recv().is_ok() {}
            if clients.load(std::sync::atomic::Ordering::SeqCst) == 0 {
                continue;
            }
            if let Err(error) = roots.catch_up() {
                roots_failed(&error);
                return;
            }
        }
    });
}

/// One snapshot value's roots, watch folders and registered index roots.
fn apply_snapshot(
    rest: &hide_core::RestSections,
    core: &CoreHandle,
    boundary: &Boundary,
    watch: &watch::WatchService,
    index: &IndexService,
) {
    let roots = roots_from_rest(rest);
    boundary.set_roots(roots.clone());
    boundary.set_device_roots(device_roots_from_rest(rest, boundary.node().as_str()));
    if let Err(error) = core.set_file_roots(boundary.opened_roots()) {
        hide_core::diagnostic!(serde_json::json!({
            "component": "hided", "kind": "boundary.core_roots_failed", "message": error
        }));
    }
    let device_roots = device_roots_from_rest(rest, boundary.node().as_str());
    index.set_roots(
        &roots
            .iter()
            .map(|root| (boundary.node().to_string(), root.path.display().to_string()))
            .chain(
                device_roots
                    .iter()
                    .map(|root| (root.device_id.clone(), root.path.clone())),
            )
            .collect::<Vec<_>>(),
    );
    index.set_projects(projects_from_rest(rest, boundary.node().as_str()));
    let node = boundary.node().as_str();
    watch.reconcile(rest.navigator.root_path.as_ref().cloned().and_then(|root| {
        let (identity, expanded) =
            pinned_here(boundary, &root, rest.ui_state.expanded_paths.clone())?;
        Some(watch::Target::of(node, root, &expanded).pinned_by(identity))
    }));
    watch.reconcile_device(watch::device_target_from_rest(
        rest,
        boundary.node().as_str(),
    ));
    watch.reconcile_files(
        watch::files_target_from_rest(rest, node).and_then(|target| {
            if target.node != node {
                return Some(target);
            }
            let (identity, folders) = pinned_here(boundary, &target.root, target.folders.clone())?;
            (!folders.is_empty()).then(|| watch::Target { folders, ..target }.pinned_by(identity))
        }),
    );
}

/// A watch of this machine's `paths` under `root`: stamped by the identity
/// the boundary verified when the checkout was registered, and kept to the
/// paths the boundary admits, so the watch never opens a path a listing or a
/// read would refuse. None while the boundary does not hold the root.
fn pinned_here(
    boundary: &Boundary,
    root: &str,
    paths: Vec<String>,
) -> Option<(hide_node_link::RootIdentity, Vec<String>)> {
    let identity = boundary.root_identity(root)?;
    let paths = paths
        .into_iter()
        .filter(|path| boundary.resolve_target(path).is_ok())
        .collect();
    Some((identity, paths))
}

fn roots_from_rest(rest: &hide_core::RestSections) -> Vec<Root> {
    rest.navigator
        .workspaces
        .iter()
        .filter(|workspace| workspace.remote_target_id.is_none())
        .flat_map(|workspace| {
            workspace
                .checkouts
                .iter()
                .filter(|checkout| checkout.exists)
                .map(|checkout| Root {
                    workspace_id: workspace.id.clone(),
                    checkout_id: checkout.id.clone(),
                    path: std::path::PathBuf::from(&checkout.path),
                })
        })
        .collect()
}

/// One root per project, this machine's and each device's, for the search
/// across every project (PRD desk-2-ui B38): the project's primary checkout,
/// or its first when none is primary; a worktree is the same project's files
/// again. This machine's checkouts count only while their folder exists.
fn projects_from_rest(rest: &hide_core::RestSections, node: &str) -> Vec<(String, String)> {
    rest.navigator
        .workspaces
        .iter()
        .chain(
            rest.status
                .remote
                .iter()
                .filter_map(|remote| remote.session.as_ref())
                .flat_map(|session| &session.workspaces),
        )
        .filter_map(|workspace| {
            let local = workspace.device_id == node;
            if local && workspace.remote_target_id.is_some() {
                return None;
            }
            let checkouts = || {
                workspace
                    .checkouts
                    .iter()
                    .filter(move |checkout| !local || checkout.exists)
            };
            let checkout = checkouts()
                .find(|checkout| checkout.is_primary)
                .or_else(|| checkouts().next())?;
            let path = if local {
                hide_platform::path::to_wire_lossy(std::path::Path::new(&checkout.path))
            } else {
                checkout.path.clone()
            };
            Some((workspace.device_id.clone(), path))
        })
        .collect()
}

fn device_roots_from_rest(rest: &hide_core::RestSections, node: &str) -> Vec<boundary::DeviceRoot> {
    rest.navigator
        .workspaces
        .iter()
        .chain(
            rest.status
                .remote
                .iter()
                .filter_map(|remote| remote.session.as_ref())
                .flat_map(|session| &session.workspaces),
        )
        .filter(|workspace| workspace.device_id != node)
        .flat_map(|workspace| {
            workspace
                .checkouts
                .iter()
                .map(|checkout| boundary::DeviceRoot {
                    device_id: workspace.device_id.clone(),
                    path: checkout.path.clone(),
                })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::env::{HOME, REGISTRY};
    use super::*;

    #[test]
    fn env_registry_lists_home_as_required() {
        assert!(REGISTRY.iter().any(|key| key.key == HOME && key.required));
    }

    #[test]
    fn retained_typed_roots_preserve_local_device_and_confirmed_removal_boundaries() {
        let dir = tempfile::tempdir().unwrap();
        let path = hide_platform::fs::identity::canonical(dir.path())
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let options: hide_core::CoreOptions = serde_json::from_value(serde_json::json!({
            "schema_version": 2, "node_id": "test-node", "app_state_path": ""
        }))
        .unwrap();
        let mut snapshot = hide_core::Snapshot::initial(&options);
        let paths = hide_core::workspace::PathIndex::ask(
            &hide_node::Local::of_process(),
            std::collections::BTreeSet::from([path.clone()]),
        )
        .unwrap();
        snapshot.navigator.workspaces = hide_core::workspace::build_catalog(
            &hide_core::node::NodeId::parse("test-node").unwrap(),
            &[],
            &[hide_core::workspace::SessionSpace {
                checkout: None,
                id: "fixture".to_owned(),
                label: "fixture".to_owned(),
                cwds: vec![path.clone()],
                purpose: None,
                owner_mark: None,
            }],
            &Default::default(),
            &paths,
        );
        let mut device = snapshot.navigator.workspaces[0].clone();
        device.remote_target_id = Some("fixture-device".to_owned());
        device.device_id = "fixture-device".to_owned();
        device.checkouts[0].path = "/remote/fixture".to_owned();
        snapshot.navigator.workspaces.push(device);
        let initial = hide_core::RestSections::capture(&snapshot, None, 1);
        assert_eq!(roots_from_rest(&initial).len(), 1);
        assert_eq!(
            roots_from_rest(&initial)[0].path,
            std::path::PathBuf::from(&path)
        );
        assert_eq!(
            device_roots_from_rest(&initial, "test-node"),
            vec![boundary::DeviceRoot {
                device_id: "fixture-device".to_owned(),
                path: "/remote/fixture".to_owned(),
            }]
        );
        snapshot.zoomed = Some("fixture:pane".to_owned());
        let selected = hide_core::RestSections::capture(&snapshot, Some(&initial), 2);
        assert_eq!(roots_from_rest(&selected), roots_from_rest(&initial));
        assert_eq!(
            device_roots_from_rest(&selected, "test-node"),
            device_roots_from_rest(&initial, "test-node")
        );
        snapshot.navigator.workspaces[0].checkouts[0].exists = false;
        snapshot.navigator.workspaces.pop();
        let removed = hide_core::RestSections::capture(&snapshot, Some(&selected), 3);
        assert!(roots_from_rest(&removed).is_empty());
        assert!(device_roots_from_rest(&removed, "test-node").is_empty());
        assert_eq!(
            roots_from_rest(&initial).len(),
            1,
            "a slower reader's immutable projection remains intact"
        );
    }

    #[test]
    fn root_follower_detects_remote_session_changes_for_independent_and_reset_cursors() {
        let mut snapshot = watch::tests::remote_snapshot();
        let initial = hide_core::RestSections::capture(&snapshot, None, 1);
        assert_eq!(
            device_roots_from_rest(&initial, "test-node"),
            vec![boundary::DeviceRoot {
                device_id: "mac".into(),
                path: "/r".into(),
            }]
        );
        assert!(roots_changed(&initial, 0));
        assert!(!roots_changed(&initial, 1));
        snapshot.zoomed = Some("fixture:p1".into());
        let zoom = hide_core::RestSections::capture(&snapshot, Some(&initial), 2);
        assert!(
            !roots_changed(&zoom, 1),
            "another reader's zoom does not renew roots"
        );
        snapshot.status.remote[0]
            .session
            .as_mut()
            .unwrap()
            .workspaces[0]
            .checkouts[0]
            .path = "/r/new".into();
        let moved = hide_core::RestSections::capture(&snapshot, Some(&zoom), 3);
        assert!(roots_changed(&moved, 2));
        assert!(roots_changed(&moved, 1));
        assert_eq!(
            device_roots_from_rest(&moved, "test-node")[0].path,
            "/r/new"
        );
        snapshot.status.remote.clear();
        let removed = hide_core::RestSections::capture(&snapshot, Some(&moved), 4);
        assert!(roots_changed(&removed, 3));
        assert!(roots_changed(&removed, 1));
        assert!(
            roots_changed(&removed, 0),
            "normalized reset re-applies complete authority"
        );
        assert!(device_roots_from_rest(&removed, "test-node").is_empty());
        assert_eq!(device_roots_from_rest(&initial, "test-node")[0].path, "/r");
    }
}
