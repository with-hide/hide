//! Single registry for every environment key this crate reads.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use hide_platform::host;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EnvKey {
    pub key: &'static str,
    pub required: bool,
    pub format: &'static str,
    pub absent_behavior: &'static str,
}

pub const PATH: &str = "PATH";
pub const XDG_STATE_HOME: &str = "XDG_STATE_HOME";
pub const XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
pub const APPDATA: &str = "APPDATA";
pub const PATHEXT: &str = "PATHEXT";
pub const HIDE_STATE_DIR: &str = "HIDE_STATE_DIR";
pub const HIDE_KEEP_ALIVE: &str = "HIDE_KEEP_ALIVE";
pub const HIDE_VITE_ORIGIN: &str = "HIDE_VITE_ORIGIN";
pub const HIDE_PORT: &str = "HIDE_PORT";
pub const HIDE_IDLE_SECS: &str = "HIDE_IDLE_SECS";
/// Optional, public build input; never read from the operator's runtime environment.
pub const HIDE_POSTHOG_PROJECT_TOKEN: &str = "HIDE_POSTHOG_PROJECT_TOKEN";
/// `HOME`, or `USERPROFILE` on Windows.
pub const HOME: &str = host::HOME_VARIABLE;
pub const HIDE_OPEN_COMMAND: &str = "HIDE_OPEN_COMMAND";
pub const HIDE_HOST_HELPER_ROOT: &str = "HIDE_HOST_HELPER_ROOT";
pub const HIDE_HOST_CLI_DIR: &str = "HIDE_HOST_CLI_DIR";
/// The pane a process runs in, which the engine sets in every pane it runs
/// (`hide_agent_hooks::pane`).
pub const HIDE_PANE_ID: &str = hide_agent_hooks::pane::HIDE_PANE_ID;
/// The Hide installation that started the pane, and that installation's own
/// `hide` command (`hide_agent_hooks::route`).
pub const HIDE_INSTALL: &str = hide_agent_hooks::route::INSTALL_VARIABLE;
/// The conversation a command speaks for from an agent's shared background
/// process, which runs in no pane (`hide_agent_hooks::pane`).
pub const HIDE_SESSION: &str = hide_agent_hooks::pane::HIDE_SESSION;
pub const HIDE_INSTALL_CLI: &str = hide_agent_hooks::route::CLI_VARIABLE;
pub const HIDE_CAP_REF: &str = "HIDE_CAP_REF";
/// Set by Desk on a Hide Bot seat's process (optional): when its
/// `HIDE_CAP_REF` is gone, the seat ended and the command is refused
/// `desk_not_running`, never retried as a pane's bootstrap. Absent, a gone
/// reference falls back to that bootstrap as before.
pub const HIDE_DESK_SEAT: &str = hide_desk::adapter::SEAT_VARIABLE;
/// Which bot a `hide` command runs as, when its home keeps several bots'
/// keys (`access_cli`).
pub const HIDE_BOT: &str = "HIDE_BOT";
/// [`HIDE_BOT`]'s first name, read beside it for good: a bot's own start
/// script, which Hide cannot see, keeps it.
pub const HIDE_ACCESS: &str = "HIDE_ACCESS";
pub const HIDE_TAILSCALE_BIN: &str = "HIDE_TAILSCALE_BIN";
pub const HIDE_RELAY_URL: &str = "HIDE_RELAY_URL";
/// Development and tests: the phone's direct door is checked on the daemon's
/// own loopback port, not through its tailnet name (`mobile::direct`).
pub const HIDE_DIRECT_CHECK_LOOPBACK: &str = "HIDE_DIRECT_CHECK_LOOPBACK";
pub const RELAY_URL: &str = "wss://relay.withhide.dev/ws";
pub const HIDE_MACHINE_ID: &str = host::MACHINE_ID_VARIABLE;
/// Development and tests: the one address this machine's endpoint for other
/// Hides binds, with no relay and no local network search (`peer_host`).
pub const HIDE_PEER_DIRECT: &str = "HIDE_PEER_DIRECT";
/// Development and tests: the relay this machine's endpoint for other Hides
/// attaches to instead of the device relay, with no local network search
/// (`peer_host`), so a run can stop and start its own relay.
pub const HIDE_PEER_RELAY: &str = "HIDE_PEER_RELAY";
/// Development and tests: with `HIDE_PEER_RELAY`, the endpoint keeps no IP
/// transport, so every connection goes through that relay (`peer_host`).
pub const HIDE_PEER_RELAY_ONLY: &str = "HIDE_PEER_RELAY_ONLY";
/// Set on a guest's node by a daemon whose own panes answer macOS's consent
/// as the app and for themselves (`login_item::pane_identity`): the node's
/// panes then do too. A node's own word to its child, read at the node's
/// start and taken out of its environment, so no pane inherits it.
pub const HIDE_PANES_ANSWER_AS_APP: &str = "HIDE_PANES_ANSWER_AS_APP";
/// Development and tests: names only this machine's half of a remote
/// screen's page proxy answers, as `name=ip` pairs (`screen_net`), so a
/// check on one computer tells the two machines' resolvers apart.
pub const HIDE_TEST_SCREEN_NET_HOSTS: &str = "HIDE_TEST_SCREEN_NET_HOSTS";
/// Test-only: how a core is started on a machine for another one's sake.
pub const HIDE_CORE_STARTER: &str = "HIDE_CORE_STARTER";
/// Test-only: a file in a fixture HOME naming a build whose daemon exits at
/// its start, so a journey proves a core update's way back to the previous
/// build; a file, since the fixture's SSH sessions keep the environment
/// they started with.
pub const FIXTURE_FAIL_BUILD_FILE: &str = ".hide-e2e-fail-build";
/// Test-only: a file in a fixture HOME that the test owning the fixture
/// holds locked for its whole life; every `hided` under that HOME ends once
/// the lock comes free (`crate::fixture_owner`), so the cores a killed test
/// started, which no process of the test holds once a core update started
/// them, end with it. A file, as [`FIXTURE_FAIL_BUILD_FILE`] is, so it
/// reaches a core however it was started.
pub const FIXTURE_OWNER_FILE: &str = ".hide-fixture-owner";
/// Test-only: the version this build presents in a link's hello, so a
/// journey shows one build as newer or older than another.
pub const HIDE_BUILD_VERSION_OVERRIDE: &str = "HIDE_BUILD_VERSION_OVERRIDE";
/// Test-only: the build order this build presents in a link's hello.
pub const HIDE_BUILD_ORDER_OVERRIDE: &str = "HIDE_BUILD_ORDER_OVERRIDE";
/// The file that declares a HOME a test fixture's, beside every test-only
/// key's other conditions ([`fixture_home`]).
pub const FIXTURE_HOME_MARKER: &str = hide_kit::layout::FIXTURE_HOME_MARKER;
/// Development only: the home every SSH device's node runs with in place of
/// its account's, so a candidate on a shared device keeps its state, sessions
/// and pane holders apart from the account's own Hide there.
pub const HIDE_DEV_DEVICE_HOME: &str = hide_node::ssh::DEVICE_HOME_VARIABLE;
/// Test-only: a file holding the memory pressure this machine's node
/// answers in place of the system's (`hide_host::memory`).
pub const HIDE_TEST_MEMORY_PRESSURE_FILE: &str = hide_host::memory::TEST_PRESSURE_FILE;
/// Test-only: how long this core's minute lasts in ms, which its slow passes
/// keep (`hide_core::minute`), so an end-to-end test of agent sleep or a wait
/// on free memory waits for a pass and not for a real minute.
pub const HIDE_TEST_MINUTE_MS: &str = "HIDE_TEST_MINUTE_MS";
/// Test-only: a speech model file dictation runs in place of the pinned one
/// (`voice`).
pub const HIDE_TEST_VOICE_MODEL: &str = "HIDE_TEST_VOICE_MODEL";

pub const REGISTRY: &[EnvKey] = &[
    EnvKey {
        key: HIDE_POSTHOG_PROJECT_TOKEN,
        required: false,
        format: "build-time public PostHog project token: phc_ and ASCII letters, digits or underscores, 20..128 bytes; empty disables transport",
        absent_behavior: "No external product analytics transport",
    },
    EnvKey {
        key: PATH,
        required: false,
        format: "the system's executable search path (colon-separated, semicolons on Windows)",
        absent_behavior: "Programs are found on the login shell's PATH and the usual install folders alone",
    },
    EnvKey {
        key: PATHEXT,
        required: false,
        format: "Windows only: semicolon-separated extensions a program on PATH may have",
        absent_behavior: "A program on PATH is found as .COM, .EXE, .BAT or .CMD",
    },
    EnvKey {
        key: XDG_STATE_HOME,
        required: false,
        format: "absolute directory path",
        absent_behavior: "State lives under $HOME/.hide/state; a set value keeps $XDG_STATE_HOME/hide and moves nothing",
    },
    EnvKey {
        key: XDG_CONFIG_HOME,
        required: false,
        format: "absolute directory path",
        absent_behavior: "The Herdr session a move into Hide's engine reads is under ~/.config/herdr (%APPDATA%\\herdr on Windows), as Herdr itself resolves it",
    },
    EnvKey {
        key: APPDATA,
        required: false,
        format: "Windows only: absolute directory path",
        absent_behavior: "The Herdr session a move into Hide's engine reads on Windows is under %USERPROFILE%\\AppData\\Roaming\\herdr",
    },
    EnvKey {
        key: HIDE_STATE_DIR,
        required: false,
        format: "absolute directory path",
        absent_behavior: "State lives under $XDG_STATE_HOME/hide when that is set, otherwise $HOME/.hide/state, where `hide connect` moves a legacy $HOME/.local/state/hide once",
    },
    EnvKey {
        key: HIDE_KEEP_ALIVE,
        required: false,
        format: "1 or true",
        absent_behavior: "Daemon exits 10 minutes after the last WebSocket client disconnects",
    },
    EnvKey {
        key: HIDE_VITE_ORIGIN,
        required: false,
        format: "http://127.0.0.1:<port>",
        absent_behavior: "Only the daemon origin is allowed on the WebSocket",
    },
    EnvKey {
        key: HIDE_PORT,
        required: false,
        format: "TCP port 1-65535",
        absent_behavior: "Bind 127.0.0.1:0 and write the chosen port to the state file",
    },
    EnvKey {
        key: HIDE_IDLE_SECS,
        required: false,
        format: "positive integer seconds",
        absent_behavior: "Idle timeout is 600 seconds",
    },
    EnvKey {
        key: HIDE_OPEN_COMMAND,
        required: false,
        format: "absolute path of an executable CLI helper whose first argument is the file to open",
        absent_behavior: "The host OS handler opens it (macOS `open`, Windows ShellExecuteW association, Linux `xdg-open`)",
    },
    EnvKey {
        key: HIDE_HOST_HELPER_ROOT,
        required: false,
        format: "absolute path, or a path under the device's home spelled `~/...`, with no `.` or `..` segment",
        absent_behavior: "The device helper installs under ~/.hide/host-helper on each consented device (a consent for the legacy ~/.local/share/hide/host-helper is carried there without asking); a different value is a different consent scope, so every device asks again (isolated verification sets it to a temporary folder)",
    },
    EnvKey {
        key: HIDE_HOST_CLI_DIR,
        required: false,
        format: "absolute path, or a path under the device's home spelled `~/...`, with no `.` or `..` segment",
        absent_behavior: "Each consented device links `hide` in ~/.local/bin to the command installed beside its helper, when that name is free or already Hide's link; a different value is a different consent scope, so every device asks again (isolated verification sets it to a temporary folder so no test writes the account's own ~/.local/bin)",
    },
    EnvKey {
        key: HIDE_PANE_ID,
        required: false,
        format: "the pane id; the engine sets it in every pane it runs",
        absent_behavior: "Pane-scoped Workspace commands refuse because the caller cannot identify a pane",
    },
    EnvKey {
        key: HIDE_INSTALL,
        required: false,
        format: "`app` or `root:<helper root>`; a pane holder's pane names the Hide installation that started it",
        absent_behavior: "The pane is any installation's: a `hide` command asks this account's daemon first and its device bridges after",
    },
    EnvKey {
        key: HIDE_SESSION,
        required: false,
        format: "a conversation's id; Hide's plugin sets it for what an agent runs from a background process its conversations share",
        absent_behavior: "The command is its pane's by the kernel's word, or its folder's",
    },
    EnvKey {
        key: HIDE_INSTALL_CLI,
        required: false,
        format: "absolute path of the `hide` command of the installation that started the pane",
        absent_behavior: "The `hide` command found first on PATH answers the call itself",
    },
    EnvKey {
        key: HIDE_CAP_REF,
        required: false,
        format: "absolute path to a regular, owner-only pane credential reference",
        absent_behavior: "Pane callers try kernel peer bootstrap; detached agent tools require a session-scoped reference",
    },
    EnvKey {
        key: HIDE_BOT,
        required: false,
        format: "the --name a bot connected with: letters, digits, '.', '_' or '-', starting with a letter or digit, at most 64",
        absent_behavior: "HIDE_ACCESS names it; without either, a command outside Hide's panes runs as the one bot whose key is in $HOME/.hide/access, and is refused with bot_ambiguous when there are several; with no key it runs as the folder it was started in",
    },
    EnvKey {
        key: HIDE_ACCESS,
        required: false,
        format: "HIDE_BOT's first name, read when HIDE_BOT is not set; both set to different names is refused (conflict)",
        absent_behavior: "HIDE_BOT alone names the bot",
    },
    EnvKey {
        key: HIDE_TAILSCALE_BIN,
        required: false,
        format: "absolute path of the tailscale CLI Settings › Devices runs; a path that does not exist reads as Tailscale not installed",
        absent_behavior: "A core on the account's own state folder under the account's own home runs the CLI the system's Tailscale app installs (/Applications/Tailscale.app/Contents/MacOS/Tailscale on macOS, %ProgramFiles%\\Tailscale\\tailscale.exe on Windows), then `tailscale` on PATH; a core on any other folder (a test's, an isolated run's) runs no Tailscale, so none reaches the machine's serve entries",
    },
    EnvKey {
        key: HIDE_RELAY_URL,
        required: false,
        format: "WebSocket URL for development or tests; wss, or ws on loopback only; no credentials, query or fragment",
        absent_behavior: "Mobile connects to wss://relay.withhide.dev/ws",
    },
    EnvKey {
        key: HIDE_DIRECT_CHECK_LOOPBACK,
        required: false,
        format: "1 for development or tests: hided checks the phone's direct door at ws://127.0.0.1:<its port>/phone, for a run whose tailnet name does not resolve; 0 is the same as unset",
        absent_behavior: "hided checks the door through this machine's tailnet name, wss://<name>:47443/phone, before a phone is told of it",
    },
    EnvKey {
        key: HIDE_PEER_DIRECT,
        required: false,
        format: "an IP address and UDP port such as 127.0.0.1:0, for development or tests: the endpoint other Hides connect to binds that one address and uses no relay and no local network search",
        absent_behavior: "The endpoint binds every interface, attaches to the device relay and finds machines on the local network; it is opened only on a machine that is paired, or is sharing itself or adding a machine",
    },
    EnvKey {
        key: HIDE_TEST_SCREEN_NET_HOSTS,
        required: false,
        format: "comma-separated name=ip pairs for development or tests, such as only-host.test=127.0.0.1: the proxy that carries another computer's view of this one's browser pages answers each name with its address before asking the system's resolver",
        absent_behavior: "Every name a page asks for is resolved by this computer's own resolver",
    },
    EnvKey {
        key: HIDE_PEER_RELAY,
        required: false,
        format: "an iroh relay URL for development or tests: https, or http on loopback only; no credentials, query or fragment; the endpoint binds every interface as the product's does, attaches to that relay and does no local network search; not with HIDE_PEER_DIRECT",
        absent_behavior: "The endpoint attaches to the device relay (https://device-relay.withhide.dev)",
    },
    EnvKey {
        key: HIDE_PEER_RELAY_ONLY,
        required: false,
        format: "1 for development or tests, only beside HIDE_PEER_RELAY: the endpoint keeps no IP transport, so every connection to another Hide goes through that relay; 0 is the same as unset",
        absent_behavior: "The endpoint uses direct addresses beside its relay",
    },
    EnvKey {
        key: HIDE_MACHINE_ID,
        required: false,
        format: "a node id: lowercase letters, digits and '-'; only a test fixture sets it, so one host runs a node and the core it dials as two machines",
        absent_behavior: "The machine id the system reports (IOPlatformUUID on macOS, /etc/machine-id on Linux, MachineGuid on Windows) names this node",
    },
    EnvKey {
        key: HIDE_BUILD_VERSION_OVERRIDE,
        required: false,
        format: "a version such as 0.4.2; read only when HOME is a fixture HOME (in the temporary folder, carrying .hide-e2e-device-home, and not the account's own)",
        absent_behavior: "A link's hello carries the version this build was packaged with (HIDE_VERSION at build time)",
    },
    EnvKey {
        key: HIDE_BUILD_ORDER_OVERRIDE,
        required: false,
        format: "a commit count; read only when HOME is a fixture HOME (in the temporary folder, carrying .hide-e2e-device-home, and not the account's own)",
        absent_behavior: "A link's hello carries the build order this build was packaged with (HIDE_BUILD_ORDER at build time, 0 when no package numbered it)",
    },
    EnvKey {
        key: HIDE_CORE_STARTER,
        required: false,
        format: "`fixture`; read only when HOME is a fixture HOME (in the temporary folder, carrying .hide-e2e-device-home, and not the account's own)",
        absent_behavior: "A core started for another machine's sake (an update over SSH, an install over SSH) starts through the account's login item (launchd); a fixture HOME with `fixture` starts it as a detached process instead, and a fixture HOME without it is refused, so no test reaches launchd",
    },
    EnvKey {
        key: HIDE_DEV_DEVICE_HOME,
        required: false,
        format: "`~/` and a path below the device account's home, or an absolute path on the device (`C:/...` on Windows), with no empty, `.` or `..` name; development only",
        absent_behavior: "Each SSH device's node runs with its account's own home (HOME, or USERPROFILE on Windows); isolated verification sets it, beside HIDE_HOST_HELPER_ROOT, so a candidate's state, sessions and pane holders on a shared device never meet the account's own Hide there",
    },
    EnvKey {
        key: HIDE_TEST_MEMORY_PRESSURE_FILE,
        required: false,
        format: "absolute path of a file holding `normal`, `warning` or `critical` (bare or as `level=<word>`), optionally followed by `available_gb=<n>` and `total_gb=<n>`, read at each answer; test-only, set by a runtime test or an isolated candidate",
        absent_behavior: "This machine's node answers the memory pressure its operating system reports (`hide_platform::memory::pressure`), which agent sleep reads to put the longest-idle agent to sleep under pressure and a wait on free memory reads to be met",
    },
    EnvKey {
        key: HIDE_TEST_MINUTE_MS,
        required: false,
        format: "whole milliseconds above 0; read only when HOME is a fixture HOME (in the temporary folder, carrying .hide-e2e-device-home, and not the account's own); test-only, set by an end-to-end test",
        absent_behavior: "The core's slow passes keep a real minute: agent sleep decides once in it, a machine's memory is read four times in it, and one wait on free memory is let go in it on each machine",
    },
    EnvKey {
        key: HIDE_TEST_VOICE_MODEL,
        required: false,
        format: "absolute path of an existing whisper.cpp model file (ggml .bin), used as it is: no download and no checksum; read only when HOME is a fixture HOME (in the temporary folder, carrying .hide-e2e-device-home, and not the account's own); test-only, set by a runtime test or an isolated candidate",
        absent_behavior: "Dictation uses the pinned large-v3-turbo model in ~/.hide/cache/voice-models, downloaded on a window's first request and checked by its SHA-256 (docs/adr/0069-dictation-on-this-machine.md)",
    },
    EnvKey {
        key: HOME,
        required: true,
        format: "absolute home-directory path",
        absent_behavior: "Boot fails; the state directory cannot be resolved",
    },
];

#[derive(Clone, Debug)]
pub struct Env {
    /// The filesystem boundary root for the web shell's listing and
    /// registration events (`boundary.rs`); read once, never configured.
    pub home: PathBuf,
    pub state_dir: PathBuf,
    /// The folder builds before `~/.hide` kept state in, when `state_dir` is
    /// the default one: `hide connect` moves it there once (PRD
    /// hide-home-layout D-05). `None` when HIDE_STATE_DIR or XDG_STATE_HOME
    /// chose another folder, which is never moved.
    pub legacy_state_dir: Option<PathBuf>,
    /// `state_dir` is the folder this account's hide picks with no
    /// HIDE_STATE_DIR: `~/.hide/state`, or `$XDG_STATE_HOME/hide` where that
    /// is set. Only a core there writes this machine's guardrails policy.
    pub account_state_folder: bool,
    pub keep_alive: bool,
    pub vite_origin: Option<String>,
    pub bind: SocketAddr,
    pub idle_secs: u64,
    /// This daemon's build (`build_id`), set by `hided serve` from its own
    /// executable; never read from the environment. A daemon started in
    /// process (tests) has none and reports none.
    pub build: Option<String>,
    /// The program a core's starter runs, set by `hided core-login` from its
    /// own executable (PRD core-host-node-move Q13); never read from the
    /// environment. `None` for a daemon `hide connect` started.
    pub starter_program: Option<PathBuf>,
    /// Optional test/operator-selected host opener, validated before serving.
    pub open_command: Option<PathBuf>,
    /// Where the device helper is installed on each SSH device; part of the
    /// consent scope the operator agrees to (PRD S5.5 D-23).
    pub host_helper_root: Option<String>,
    /// Where each SSH device links its `hide` command; part of the same
    /// consent scope.
    pub host_cli_dir: Option<String>,
    /// The pane a Workspace CLI command runs in; the daemon verifies its
    /// live membership and never trusts a caller-supplied Workspace.
    pub pane_id: Option<String>,
    /// The Hide installation that started that pane (`HIDE_INSTALL`).
    pub install: Option<String>,
    /// The conversation the command speaks for from outside every pane
    /// (`HIDE_SESSION`); the daemon finds the pane that shows it.
    pub session: Option<String>,
    /// The bot a command runs as (`HIDE_BOT`, or `HIDE_ACCESS`).
    pub access: Option<String>,
    /// The only tailscale CLI Mobile runs, when set (`HIDE_TAILSCALE_BIN`).
    pub tailscale_bin: Option<PathBuf>,
    pub relay_url: String,
    /// Whether the phone's direct door is checked on loopback
    /// (`HIDE_DIRECT_CHECK_LOOPBACK=1`).
    pub direct_check_loopback: bool,
    /// The one address the endpoint for other Hides binds, with no relay
    /// (`HIDE_PEER_DIRECT`); `None` is the product's endpoint.
    pub peer_direct: Option<SocketAddr>,
    /// The relay the endpoint for other Hides attaches to instead of the
    /// device relay (`HIDE_PEER_RELAY`); `None` is the device relay.
    pub peer_relay: Option<String>,
    /// Whether the endpoint keeps no IP transport beside that relay
    /// (`HIDE_PEER_RELAY_ONLY=1`).
    pub peer_relay_only: bool,
    /// PATH as the daemon received it, searched for `tailscale` at each check.
    pub search_path: Option<String>,
    /// Names the page proxy answers itself (`HIDE_TEST_SCREEN_NET_HOSTS`).
    pub screen_net_hosts: std::collections::HashMap<String, std::net::IpAddr>,
    /// The model file dictation runs in place of the pinned one, with its
    /// size (`HIDE_TEST_VOICE_MODEL`).
    pub voice_test_model: Option<(PathBuf, u64)>,
}

impl Env {
    /// The credential reference the command's pane named it
    /// (`HIDE_CAP_REF`); none for a command that speaks for a conversation,
    /// whose environment is another pane's.
    pub fn cap_ref(&self) -> Option<std::ffi::OsString> {
        std::env::var_os(HIDE_CAP_REF).filter(|_| self.session.is_none())
    }

    /// The pane the command says it is asked from, which has to be the one
    /// its credential was proved for; a command that speaks for a
    /// conversation says none, since the daemon finds the pane.
    pub fn caller_pane(&self) -> Option<&str> {
        self.pane_id.as_deref().filter(|_| self.session.is_none())
    }

    /// Whether the command is one of a pane's, by what it was given: never
    /// an outside program's then.
    pub fn from_pane(&self) -> bool {
        self.pane_id.is_some() || self.session.is_some() || self.cap_ref().is_some()
    }
}

/// What [`EnvError`] says when `HIDE_BOT` and `HIDE_ACCESS` name two bots.
pub const BOT_CONFLICT: &str = "names another bot than HIDE_ACCESS";

/// What a command that answers JSON says to do about `errors`.
pub fn next_action(errors: &[EnvError]) -> &'static str {
    if errors.iter().any(|error| error.kind == BOT_CONFLICT) {
        "HIDE_BOT and HIDE_ACCESS name different bots; unset HIDE_ACCESS, or set both to the same name, and retry"
    } else {
        "Check Hide environment settings and retry"
    }
}

#[derive(Debug)]
pub struct EnvError {
    pub key: &'static str,
    pub kind: &'static str,
}

impl std::fmt::Display for EnvError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.key, self.kind)
    }
}

impl std::error::Error for EnvError {}

/// The keys that decide which state folder a command acts on: `HOME` (the
/// default folder is under it), `HIDE_STATE_DIR` and `XDG_STATE_HOME`.
/// `hide stop` and `hide status --json` read nothing else.
pub const STATE_FOLDER_KEYS: &[&str] = &[HOME, HIDE_STATE_DIR, XDG_STATE_HOME];

/// What `hide status` reads: the state folder, and `HIDE_IDLE_SECS`, which it
/// prints as the idle time when the daemon's `/health` gives none.
pub const STATUS_KEYS: &[&str] = &[HOME, HIDE_STATE_DIR, XDG_STATE_HOME, HIDE_IDLE_SECS];

/// Every key, checked: the daemon and every command that acts on its whole
/// configuration refuse on any invalid key, all reported at once.
pub fn load() -> Result<Env, Vec<EnvError>> {
    load_from(|key| std::env::var(key).ok())
}

/// Only `keys` are checked, for a command that reads nothing else (the sets
/// above). A key outside the set is not looked at, so the command must read
/// only the fields those keys fill; an invalid key inside the set refuses,
/// named, and is never replaced by its default.
pub fn load_for(keys: &[&str]) -> Result<Env, Vec<EnvError>> {
    load_for_from(keys, |key| std::env::var(key).ok())
}

pub fn load_for_from(
    keys: &[&str],
    read: impl FnMut(&str) -> Option<String>,
) -> Result<Env, Vec<EnvError>> {
    let (env, errors) = resolve(read);
    let errors: Vec<EnvError> = errors
        .into_iter()
        .filter(|error| keys.contains(&error.key))
        .collect();
    if errors.is_empty() {
        Ok(env)
    } else {
        Err(errors)
    }
}

pub fn load_from(read: impl FnMut(&str) -> Option<String>) -> Result<Env, Vec<EnvError>> {
    let (env, errors) = resolve(read);
    if errors.is_empty() {
        Ok(env)
    } else {
        Err(errors)
    }
}

/// The bot a command runs as: `HIDE_BOT`, else `HIDE_ACCESS`, its first
/// name. Both set to the same name is that name; to different names, either
/// could act as the wrong bot, so it is refused.
fn bot_name(
    bot: Option<String>,
    access: Option<String>,
    errors: &mut Vec<EnvError>,
) -> Option<String> {
    let mut valid = |key, value: Option<String>| match value {
        Some(value) if !hide_core::access::valid_name(&value) => {
            errors.push(EnvError {
                key,
                kind: "invalid",
            });
            None
        }
        other => other,
    };
    let (bot, access) = (valid(HIDE_BOT, bot), valid(HIDE_ACCESS, access));
    match (bot, access) {
        (Some(bot), Some(access)) if bot != access => {
            errors.push(EnvError {
                key: HIDE_BOT,
                kind: BOT_CONFLICT,
            });
            None
        }
        (bot, access) => bot.or(access),
    }
}

/// Reads every key once: the environment, and what was wrong with each key
/// that was invalid (whose field then holds a placeholder no caller may use).
fn resolve(mut read: impl FnMut(&str) -> Option<String>) -> (Env, Vec<EnvError>) {
    let mut errors = Vec::new();
    let home = match read(HOME) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => {
            errors.push(EnvError {
                key: HOME,
                kind: "missing",
            });
            PathBuf::new()
        }
    };
    let hide_state_dir = read(HIDE_STATE_DIR);
    if hide_state_dir.as_deref() == Some("") {
        errors.push(EnvError {
            key: HIDE_STATE_DIR,
            kind: "empty",
        });
    }
    let xdg_state_home = read(XDG_STATE_HOME);
    let state_dir =
        hide_kit::layout::state_dir(&home, hide_state_dir.as_deref(), xdg_state_home.as_deref());
    let account_state_folder =
        state_dir == hide_kit::layout::state_dir(&home, None, xdg_state_home.as_deref());
    // Judged by the folder, not by which variable named it: `hide connect`
    // hands the daemon it starts the default folder through HIDE_STATE_DIR.
    // Only a Mac ever had the old folder.
    let legacy_state_dir = (cfg!(unix) && state_dir == hide_kit::layout::default_state_dir(&home))
        .then(|| hide_kit::layout::legacy_state_dir(&home));
    let keep_alive = match read(HIDE_KEEP_ALIVE).as_deref() {
        None => false,
        Some("1" | "true" | "TRUE") => true,
        Some(_) => {
            errors.push(EnvError {
                key: HIDE_KEEP_ALIVE,
                kind: "invalid",
            });
            false
        }
    };
    let vite_origin = match read(HIDE_VITE_ORIGIN) {
        Some(value) if value.is_empty() => {
            errors.push(EnvError {
                key: HIDE_VITE_ORIGIN,
                kind: "empty",
            });
            None
        }
        Some(value)
            if !(value.starts_with("http://127.0.0.1:")
                || value.starts_with("http://localhost:")) =>
        {
            errors.push(EnvError {
                key: HIDE_VITE_ORIGIN,
                kind: "invalid",
            });
            None
        }
        other => other,
    };
    let port = match read(HIDE_PORT) {
        None => 0_u16,
        Some(value) => match value.parse::<u16>() {
            Ok(port) => port,
            Err(_) => {
                errors.push(EnvError {
                    key: HIDE_PORT,
                    kind: "invalid",
                });
                0
            }
        },
    };
    let idle_secs = match read(HIDE_IDLE_SECS) {
        None => 600,
        Some(value) => match value.parse::<u64>() {
            Ok(secs) if secs > 0 => secs,
            _ => {
                errors.push(EnvError {
                    key: HIDE_IDLE_SECS,
                    kind: "invalid",
                });
                600
            }
        },
    };
    let open_command = match read(HIDE_OPEN_COMMAND) {
        Some(value) if !valid_program_path(Path::new(&value)) => {
            errors.push(EnvError {
                key: HIDE_OPEN_COMMAND,
                kind: "invalid",
            });
            None
        }
        Some(value) => Some(PathBuf::from(value)),
        None => None,
    };
    let host_helper_root = match read(HIDE_HOST_HELPER_ROOT) {
        Some(value) if !valid_helper_root(&value) => {
            errors.push(EnvError {
                key: HIDE_HOST_HELPER_ROOT,
                kind: "invalid",
            });
            None
        }
        other => other,
    };
    if read(HIDE_DEV_DEVICE_HOME)
        .is_some_and(|value| hide_node::ssh::parse_device_home(&value).is_err())
    {
        errors.push(EnvError {
            key: HIDE_DEV_DEVICE_HOME,
            kind: "invalid",
        });
    }
    if read(HIDE_TEST_MEMORY_PRESSURE_FILE).is_some_and(|value| !Path::new(&value).is_absolute()) {
        errors.push(EnvError {
            key: HIDE_TEST_MEMORY_PRESSURE_FILE,
            kind: "invalid",
        });
    }
    // It turns off the model's SHA-256 pin, so, as the build overrides, it
    // is read only under a fixture HOME (`fixture_home`).
    let voice_test_model = match read(HIDE_TEST_VOICE_MODEL).filter(|_| fixture_home(&home)) {
        Some(value) => match std::fs::metadata(&value) {
            Ok(meta) if Path::new(&value).is_absolute() && meta.is_file() && meta.len() > 0 => {
                Some((PathBuf::from(value), meta.len()))
            }
            _ => {
                errors.push(EnvError {
                    key: HIDE_TEST_VOICE_MODEL,
                    kind: "invalid",
                });
                None
            }
        },
        None => None,
    };
    let host_cli_dir = match read(HIDE_HOST_CLI_DIR) {
        Some(value) if !valid_helper_root(&value) => {
            errors.push(EnvError {
                key: HIDE_HOST_CLI_DIR,
                kind: "invalid",
            });
            None
        }
        other => other,
    };
    let pane_id = match read(HIDE_PANE_ID) {
        Some(value) if value.is_empty() => {
            errors.push(EnvError {
                key: HIDE_PANE_ID,
                kind: "empty",
            });
            None
        }
        other => other,
    };
    // A command keeps the pane its environment names, a Claude Code
    // background session's too (`hide_agent_hooks::pane::detached`, which
    // only keeps such a session's hook reports from speaking for a pane):
    // the name is a claim the daemon proves by the caller's process, and a
    // session whose supervisor runs outside that pane is bound by its folder
    // instead (`pane_auth::attest_bootstrap`). A process that names a pane
    // is never an outside program, so it never runs as a bot's key (B19).
    // Its Workspace commands name the session beside the pane
    // (`workspace_cli::view_request`), which says whose their Views are.
    let install = read(HIDE_INSTALL).filter(|value| !value.is_empty());
    // A command that speaks for a conversation may carry the installation and
    // the credential of the pane that started its agent's shared process
    // first ([`Env::cap_ref`]), which are not its own: every installation of
    // the account is asked, and the one whose pane shows the conversation
    // answers. The pane it names is still asked for, since one that runs in
    // it is that pane's, and is no claim about who the caller is
    // ([`Env::caller_pane`]).
    let session = read(HIDE_SESSION).filter(|value| !value.is_empty());
    let install = install.filter(|_| session.is_none());
    let access = bot_name(read(HIDE_BOT), read(HIDE_ACCESS), &mut errors);
    let tailscale_bin = match read(HIDE_TAILSCALE_BIN) {
        Some(value)
            if !Path::new(&value).is_absolute() || value.bytes().any(|b| b.is_ascii_control()) =>
        {
            errors.push(EnvError {
                key: HIDE_TAILSCALE_BIN,
                kind: "invalid",
            });
            None
        }
        Some(value) => Some(PathBuf::from(value)),
        None => None,
    };
    let relay_url = match read(HIDE_RELAY_URL) {
        Some(value) if valid_relay_url(&value) => value,
        Some(_) => {
            errors.push(EnvError {
                key: HIDE_RELAY_URL,
                kind: "invalid",
            });
            String::new()
        }
        None => RELAY_URL.to_owned(),
    };
    let direct_check_loopback = match read(HIDE_DIRECT_CHECK_LOOPBACK).as_deref() {
        None | Some("0") => false,
        Some("1") => true,
        Some(_) => {
            errors.push(EnvError {
                key: HIDE_DIRECT_CHECK_LOOPBACK,
                kind: "invalid",
            });
            false
        }
    };
    let peer_direct = match read(HIDE_PEER_DIRECT) {
        None => None,
        Some(value) => match value.parse::<SocketAddr>() {
            Ok(address) => Some(address),
            Err(_) => {
                errors.push(EnvError {
                    key: HIDE_PEER_DIRECT,
                    kind: "invalid",
                });
                None
            }
        },
    };
    let peer_relay = match read(HIDE_PEER_RELAY) {
        None => None,
        Some(value) if valid_peer_relay(&value) && peer_direct.is_none() => Some(value),
        Some(_) => {
            errors.push(EnvError {
                key: HIDE_PEER_RELAY,
                kind: "invalid",
            });
            None
        }
    };
    let peer_relay_only = match read(HIDE_PEER_RELAY_ONLY).as_deref() {
        None | Some("0") => false,
        Some("1") if peer_relay.is_some() => true,
        Some(_) => {
            errors.push(EnvError {
                key: HIDE_PEER_RELAY_ONLY,
                kind: "invalid",
            });
            false
        }
    };
    let search_path = read(PATH).filter(|value| !value.is_empty());
    let screen_net_hosts = match read(HIDE_TEST_SCREEN_NET_HOSTS) {
        None => std::collections::HashMap::new(),
        Some(value) => crate::screen_net::parse_hosts(&value).unwrap_or_else(|| {
            errors.push(EnvError {
                key: HIDE_TEST_SCREEN_NET_HOSTS,
                kind: "invalid",
            });
            std::collections::HashMap::new()
        }),
    };
    let env = Env {
        home,
        state_dir,
        legacy_state_dir,
        account_state_folder,
        keep_alive,
        vite_origin,
        bind: SocketAddr::from(([127, 0, 0, 1], port)),
        idle_secs,
        build: None,
        starter_program: None,
        open_command,
        host_helper_root,
        host_cli_dir,
        pane_id,
        install,
        session,
        access,
        tailscale_bin,
        relay_url,
        direct_check_loopback,
        peer_direct,
        peer_relay,
        peer_relay_only,
        search_path,
        screen_net_hosts,
        voice_test_model,
    };
    (env, errors)
}

fn valid_relay_url(value: &str) -> bool {
    let Ok(uri) = value.parse::<axum::http::Uri>() else {
        return false;
    };
    let Some(host) = uri.host() else {
        return false;
    };
    !value.contains(['@', '#'])
        && uri.query().is_none()
        && (uri.scheme_str() == Some("wss")
            || (uri.scheme_str() == Some("ws")
                && matches!(host, "localhost" | "127.0.0.1" | "[::1]")))
}

/// An iroh relay's URL as a test or a development run names its own: https
/// anywhere, plain http only on loopback, and nothing a URL could hide in.
fn valid_peer_relay(value: &str) -> bool {
    let Ok(uri) = value.parse::<axum::http::Uri>() else {
        return false;
    };
    let Some(host) = uri.host() else {
        return false;
    };
    !value.contains(['@', '#'])
        && uri.query().is_none()
        && (uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http")
                && matches!(host, "localhost" | "127.0.0.1" | "[::1]")))
}

/// A helper root names a folder on another machine, so it is checked for
/// shape only: absolute or under that machine's home, one line, and no
/// segment that could climb out of what the operator agreed to.
fn valid_helper_root(value: &str) -> bool {
    let rest = if let Some(rest) = value.strip_prefix("~/") {
        rest
    } else if let Some(rest) = value.strip_prefix('/') {
        rest
    } else {
        return false;
    };
    !rest.is_empty()
        && !value.chars().any(char::is_control)
        && rest
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

fn valid_program_path(path: &Path) -> bool {
    if !path.is_absolute() || !path.is_file() {
        return false;
    }
    // What Windows starts as a program: an executable, or a batch file that
    // runs through `cmd.exe`.
    #[cfg(windows)]
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["exe", "com", "bat", "cmd"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
    {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if path
            .metadata()
            .map_or(true, |meta| meta.permissions().mode() & 0o111 == 0)
        {
            return false;
        }
    }
    true
}

/// Whether `home` is a test fixture's HOME, where a test-only key is read:
/// under the system's temporary folder, carrying [`FIXTURE_HOME_MARKER`],
/// and not this account's own home by the account database (`HOME` is the
/// fixture's, so it cannot tell). Anything else reads every test-only key as
/// unset.
pub fn fixture_home(home: &std::path::Path) -> bool {
    hide_kit::layout::fixture_home(home)
}

/// The version and order a fixture has this build present
/// ([`HIDE_BUILD_VERSION_OVERRIDE`], [`HIDE_BUILD_ORDER_OVERRIDE`]); each
/// is read only under a fixture HOME.
pub struct BuildOverrides {
    pub version: Option<String>,
    pub order: Option<u64>,
}

pub fn fixture_build_overrides() -> BuildOverrides {
    if !hide_platform::host::home_dir().is_ok_and(|home| fixture_home(&home)) {
        return BuildOverrides {
            version: None,
            order: None,
        };
    }
    BuildOverrides {
        version: std::env::var(HIDE_BUILD_VERSION_OVERRIDE)
            .ok()
            .filter(|version| !version.is_empty()),
        // Only a fixture sets it, and one that misspells it must not test
        // the build it did not mean.
        order: std::env::var(HIDE_BUILD_ORDER_OVERRIDE).ok().map(|order| {
            order
                .parse()
                .unwrap_or_else(|_| panic!("{HIDE_BUILD_ORDER_OVERRIDE} is not a count: {order:?}"))
        }),
    }
}

/// How long a fixture's core keeps its minute ([`HIDE_TEST_MINUTE_MS`]), read
/// only under a fixture HOME.
pub fn fixture_minute_ms() -> Option<u64> {
    let value = std::env::var(HIDE_TEST_MINUTE_MS).ok()?;
    let home = hide_platform::host::home_dir().ok()?;
    minute_of(&home, &value)
}

fn minute_of(home: &std::path::Path, value: &str) -> Option<u64> {
    // Only a fixture sets it, and one that misspells it must not test the
    // real minute it did not mean.
    fixture_home(home).then(|| {
        value
            .parse()
            .ok()
            .filter(|ms| *ms > 0)
            .unwrap_or_else(|| panic!("{HIDE_TEST_MINUTE_MS} is not milliseconds: {value:?}"))
    })
}

/// Whether a fixture HOME names `build` as one whose daemon fails at its
/// start ([`FIXTURE_FAIL_BUILD_FILE`]).
pub fn fixture_fails_build(build: &str) -> bool {
    hide_platform::host::home_dir().is_ok_and(|home| {
        fixture_home(&home)
            && std::fs::read_to_string(home.join(FIXTURE_FAIL_BUILD_FILE))
                .is_ok_and(|named| named.trim() == build)
    })
}

/// The owner file of this process's HOME ([`FIXTURE_OWNER_FILE`]), when HOME
/// is a fixture HOME that has one. Looked for first, so a daemon under the
/// account's own home pays one look and no fixture check.
pub fn fixture_owner_file() -> Option<std::path::PathBuf> {
    let home = hide_platform::host::home_dir().ok()?;
    let file = home.join(FIXTURE_OWNER_FILE);
    (file.is_file() && fixture_home(&home)).then_some(file)
}

/// The home every SSH device's node runs with ([`HIDE_DEV_DEVICE_HOME`]),
/// `None` when it is not set; a value it does not take is an error saying
/// what it takes.
pub(crate) fn device_home() -> Result<Option<String>, String> {
    match std::env::var_os(HIDE_DEV_DEVICE_HOME) {
        None => Ok(None),
        Some(value) => {
            let value = value
                .into_string()
                .map_err(|_| format!("{HIDE_DEV_DEVICE_HOME} is not Unicode"))?;
            hide_node::ssh::parse_device_home(&value).map(Some)
        }
    }
}

/// Public ingestion token embedded by build.rs; runtime cannot replace it.
pub(crate) fn product_analytics_token() -> Option<String> {
    let token = env!("HIDE_POSTHOG_PROJECT_TOKEN");
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

/// The environment a `hide` whose state folder is `directory` runs with.
#[cfg(test)]
pub(crate) fn env_at(directory: &std::path::Path) -> Env {
    Env {
        home: directory.to_path_buf(),
        state_dir: directory.to_path_buf(),
        legacy_state_dir: None,
        account_state_folder: false,
        keep_alive: true,
        vite_origin: None,
        bind: "127.0.0.1:0".parse().unwrap(),
        idle_secs: 600,
        build: None,
        starter_program: None,
        open_command: None,
        host_helper_root: None,
        host_cli_dir: None,
        pane_id: None,
        install: None,
        session: None,
        access: None,
        tailscale_bin: Some(directory.join("no-tailscale")),
        relay_url: "ws://127.0.0.1:9/ws".to_owned(),
        direct_check_loopback: false,
        peer_direct: None,
        peer_relay: None,
        peer_relay_only: false,
        search_path: None,
        screen_net_hosts: std::collections::HashMap::new(),
        voice_test_model: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn from_map(pairs: &[(&str, &str)]) -> Result<Env, Vec<EnvError>> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        load_from(move |key| map.get(key).cloned())
    }

    fn scoped(keys: &[&str], pairs: &[(&str, &str)]) -> Result<Env, Vec<EnvError>> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        load_for_from(keys, move |key| map.get(key).cloned())
    }

    /// An invalid value for every key outside the state folder.
    const UNRELATED_INVALID: &[(&str, &str)] = &[
        (HIDE_PORT, "abc"),
        (HIDE_OPEN_COMMAND, "relative-opener"),
        (HIDE_KEEP_ALIVE, "maybe"),
        (HIDE_VITE_ORIGIN, "http://example.com:1"),
        (HIDE_PANE_ID, ""),
        (HIDE_HOST_HELPER_ROOT, "relative"),
        (HIDE_TAILSCALE_BIN, "relative"),
        (HIDE_DEV_DEVICE_HOME, "relative/home"),
    ];

    /// `HIDE_BOT` names the bot, `HIDE_ACCESS` still does when it is the
    /// only one, the same name in both is that name, and two names refuse.
    #[test]
    fn hide_bot_is_read_first_and_hide_access_beside_it() {
        let bot = |pairs: &[(&str, &str)]| {
            let mut all = vec![(HOME, "/Users/example")];
            all.extend_from_slice(pairs);
            from_map(&all).map(|env| env.access).map_err(|errors| {
                errors
                    .iter()
                    .map(|error| format!("{}: {}", error.key, error.kind))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(bot(&[]), Ok(None));
        assert_eq!(bot(&[(HIDE_BOT, "b1")]), Ok(Some("b1".into())));
        assert_eq!(bot(&[(HIDE_ACCESS, "b1")]), Ok(Some("b1".into())));
        assert_eq!(
            bot(&[(HIDE_BOT, "b1"), (HIDE_ACCESS, "b1")]),
            Ok(Some("b1".into()))
        );
        assert_eq!(
            bot(&[(HIDE_BOT, "b1"), (HIDE_ACCESS, "b2")]),
            Err(vec![
                "HIDE_BOT: names another bot than HIDE_ACCESS".to_owned()
            ])
        );
        assert_eq!(
            bot(&[(HIDE_ACCESS, "-x")]),
            Err(vec!["HIDE_ACCESS: invalid".to_owned()])
        );
        assert_eq!(
            bot(&[(HIDE_BOT, "-x"), (HIDE_ACCESS, "b2")]),
            Err(vec!["HIDE_BOT: invalid".to_owned()])
        );
    }

    #[test]
    fn the_state_folder_is_all_stop_and_status_json_ask_for() {
        let mut pairs = vec![(HOME, "/Users/example"), (HIDE_IDLE_SECS, "0")];
        pairs.extend_from_slice(UNRELATED_INVALID);
        assert!(from_map(&pairs).is_err(), "the whole set is invalid");
        let env = scoped(STATE_FOLDER_KEYS, &pairs).unwrap();
        assert_eq!(env.state_dir, PathBuf::from("/Users/example/.hide/state"));
    }

    #[test]
    fn an_invalid_state_folder_key_is_refused_by_name_not_defaulted() {
        let err = scoped(
            STATE_FOLDER_KEYS,
            &[(HOME, "/Users/example"), (HIDE_STATE_DIR, "")],
        )
        .unwrap_err();
        assert_eq!(
            err.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [format!("{HIDE_STATE_DIR}: empty")]
        );
        let err = scoped(STATE_FOLDER_KEYS, UNRELATED_INVALID).unwrap_err();
        assert_eq!(
            err.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [format!("{HOME}: missing")],
            "only the key the command reads is named"
        );
    }

    #[test]
    fn status_reads_the_idle_time_as_well() {
        let mut pairs = vec![(HOME, "/Users/example")];
        pairs.extend_from_slice(UNRELATED_INVALID);
        let env = scoped(STATUS_KEYS, &pairs).unwrap();
        assert_eq!(env.idle_secs, 600);
        pairs.push((HIDE_IDLE_SECS, "0"));
        let err = scoped(STATUS_KEYS, &pairs).unwrap_err();
        assert_eq!(
            err.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [format!("{HIDE_IDLE_SECS}: invalid")]
        );
    }

    #[test]
    fn a_test_s_voice_model_is_an_existing_file_named_by_an_absolute_path_under_a_fixture_home() {
        // A fixture HOME is made in the system's temporary folder: /tmp on
        // Unix, the account's own on Windows (`hide_kit::layout::fixture_home`).
        let home = if cfg!(windows) {
            tempfile::tempdir()
        } else {
            tempfile::tempdir_in("/tmp")
        }
        .unwrap();
        std::fs::write(home.path().join(FIXTURE_HOME_MARKER), "").unwrap();
        let fixture = home.path().to_str().unwrap().to_owned();
        let model = home.path().join("tiny.bin");
        std::fs::write(&model, b"ggml").unwrap();
        let model = model.to_str().unwrap().to_owned();
        let env = from_map(&[(HOME, &fixture), (HIDE_TEST_VOICE_MODEL, &model)]).unwrap();
        assert_eq!(env.voice_test_model, Some((PathBuf::from(&model), 4)));
        let missing = home.path().join("gone.bin");
        for refused in ["tiny.bin", missing.to_str().unwrap(), &fixture] {
            let err = from_map(&[(HOME, &fixture), (HIDE_TEST_VOICE_MODEL, refused)]).unwrap_err();
            assert_eq!(
                err.iter().map(ToString::to_string).collect::<Vec<_>>(),
                [format!("{HIDE_TEST_VOICE_MODEL}: invalid")],
                "{refused}"
            );
        }
        // Under any other HOME it reads as unset, as every test-only key.
        let env = from_map(&[(HOME, "/Users/example"), (HIDE_TEST_VOICE_MODEL, &model)]).unwrap();
        assert_eq!(env.voice_test_model, None);
    }

    #[test]
    fn a_shorter_minute_is_read_only_under_a_fixture_home() {
        let home = if cfg!(windows) {
            tempfile::tempdir()
        } else {
            tempfile::tempdir_in("/tmp")
        }
        .unwrap();
        // An operator's HOME, whatever the variable says, keeps the minute.
        assert_eq!(minute_of(home.path(), "2000"), None);
        std::fs::write(home.path().join(FIXTURE_HOME_MARKER), "").unwrap();
        assert_eq!(minute_of(home.path(), "2000"), Some(2_000));
        for wrong in ["0", "2s", "-1", ""] {
            assert!(
                std::panic::catch_unwind(|| minute_of(home.path(), wrong)).is_err(),
                "{wrong:?} is refused"
            );
        }
    }

    #[test]
    fn a_command_set_names_only_registered_keys() {
        for key in STATE_FOLDER_KEYS.iter().chain(STATUS_KEYS) {
            assert!(
                REGISTRY.iter().any(|entry| entry.key == *key),
                "{key} is not in REGISTRY"
            );
        }
    }

    #[test]
    fn the_daemon_check_still_reports_every_invalid_key_at_once() {
        let mut pairs = vec![(HOME, "/Users/example")];
        pairs.extend_from_slice(UNRELATED_INVALID);
        let err = from_map(&pairs).unwrap_err();
        for (key, _) in UNRELATED_INVALID {
            assert!(
                err.iter().any(|error| error.key == *key),
                "{key} unreported"
            );
        }
    }

    #[test]
    fn missing_home_fails_boot() {
        let err = from_map(&[]).unwrap_err();
        assert_eq!(err[0].key, HOME);
        assert_eq!(err[0].kind, "missing");
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the fixture's home is HOME, and Windows' is USERPROFILE"
    )]
    fn defaults_state_dir_under_home() {
        let env = from_map(&[(HOME, "/Users/example")]).unwrap();
        assert_eq!(env.state_dir, PathBuf::from("/Users/example/.hide/state"));
        assert_eq!(
            env.legacy_state_dir.as_deref(),
            cfg!(unix).then_some(Path::new("/Users/example/.local/state/hide"))
        );
        for relocated in [
            ("HIDE_STATE_DIR", "/isolated/state"),
            ("XDG_STATE_HOME", "/xdg"),
        ] {
            let env = from_map(&[("HOME", "/Users/example"), relocated]).unwrap();
            assert_eq!(env.legacy_state_dir, None, "{relocated:?}");
        }
        // The account's own folder, named or not, writes the hooks' policy;
        // a relocated one does not.
        for (vars, own) in [
            (&[("HOME", "/Users/example")][..], true),
            (
                &[("HOME", "/Users/example"), ("XDG_STATE_HOME", "/xdg")][..],
                true,
            ),
            (
                &[
                    ("HOME", "/Users/example"),
                    ("HIDE_STATE_DIR", "/Users/example/.hide/state"),
                ][..],
                true,
            ),
            (
                &[
                    ("HOME", "/Users/example"),
                    ("XDG_STATE_HOME", "/xdg"),
                    ("HIDE_STATE_DIR", "/xdg/hide"),
                ][..],
                true,
            ),
            (
                &[
                    ("HOME", "/Users/example"),
                    ("HIDE_STATE_DIR", "/isolated/state"),
                ][..],
                false,
            ),
            (
                &[
                    ("HOME", "/Users/example"),
                    ("XDG_STATE_HOME", "/xdg"),
                    ("HIDE_STATE_DIR", "/Users/example/.hide/state"),
                ][..],
                false,
            ),
        ] {
            assert_eq!(
                from_map(vars).unwrap().account_state_folder,
                own,
                "{vars:?}"
            );
        }
        assert_eq!(
            from_map(&[("HOME", "/Users/example"), ("XDG_STATE_HOME", "/xdg")])
                .unwrap()
                .state_dir,
            PathBuf::from("/xdg/hide")
        );
        assert_eq!(env.idle_secs, 600);
        assert!(!env.keep_alive);
    }

    #[test]
    fn vite_origin_must_be_loopback() {
        let err = from_map(&[
            (HOME, "/Users/example"),
            ("HIDE_VITE_ORIGIN", "http://example.com"),
        ])
        .unwrap_err();
        assert_eq!(err[0].key, HIDE_VITE_ORIGIN);
    }

    #[test]
    fn helper_root_is_absolute_or_under_home_and_never_climbs() {
        for bad in [
            "relative/dir",
            "~",
            "~/",
            "/",
            "/a/../b",
            "~/a/./b",
            "/a//b",
            "/a\nb",
        ] {
            let err =
                from_map(&[(HOME, "/Users/example"), (HIDE_HOST_HELPER_ROOT, bad)]).unwrap_err();
            assert_eq!(err[0].key, HIDE_HOST_HELPER_ROOT, "{bad}");
        }
        for good in ["~/.cache/hide-test/helper", "/tmp/hide-verify/helper"] {
            let env = from_map(&[(HOME, "/Users/example"), (HIDE_HOST_HELPER_ROOT, good)]).unwrap();
            assert_eq!(env.host_helper_root.as_deref(), Some(good));
            let env = from_map(&[(HOME, "/Users/example"), (HIDE_HOST_CLI_DIR, good)]).unwrap();
            assert_eq!(env.host_cli_dir.as_deref(), Some(good));
        }
        let err = from_map(&[(HOME, "/Users/example"), (HIDE_HOST_CLI_DIR, "bin")]).unwrap_err();
        assert_eq!(err[0].key, HIDE_HOST_CLI_DIR);
        assert_eq!(
            from_map(&[(HOME, "/Users/example")])
                .unwrap()
                .host_helper_root,
            None
        );
    }

    #[test]
    fn the_peer_endpoint_override_is_one_address_and_port() {
        assert_eq!(
            from_map(&[(HOME, "/Users/example")]).unwrap().peer_direct,
            None
        );
        assert_eq!(
            from_map(&[(HOME, "/Users/example"), (HIDE_PEER_DIRECT, "127.0.0.1:0")])
                .unwrap()
                .peer_direct,
            Some(SocketAddr::from(([127, 0, 0, 1], 0)))
        );
        for value in ["", "127.0.0.1", "localhost:7842", "1"] {
            assert_eq!(
                from_map(&[(HOME, "/Users/example"), (HIDE_PEER_DIRECT, value)]).unwrap_err()[0]
                    .key,
                HIDE_PEER_DIRECT,
                "{value:?}"
            );
        }
    }

    #[test]
    fn the_peer_relay_override_is_a_relay_url_and_never_beside_a_direct_address() {
        let relay = |pairs: &[(&str, &str)]| {
            let mut all = vec![(HOME, "/Users/example")];
            all.extend_from_slice(pairs);
            from_map(&all).map(|env| env.peer_relay)
        };
        assert_eq!(relay(&[]).unwrap(), None);
        for value in ["http://127.0.0.1:3340", "https://relay.example.invalid"] {
            assert_eq!(
                relay(&[(HIDE_PEER_RELAY, value)]).unwrap().as_deref(),
                Some(value)
            );
        }
        for value in [
            "",
            "http://192.0.2.1:3340",
            "ws://127.0.0.1:3340",
            "https://user@relay.example.invalid",
            "https://relay.example.invalid/?a=1",
        ] {
            assert_eq!(
                relay(&[(HIDE_PEER_RELAY, value)]).unwrap_err()[0].key,
                HIDE_PEER_RELAY,
                "{value:?}"
            );
        }
        let both = relay(&[
            (HIDE_PEER_RELAY, "http://127.0.0.1:3340"),
            (HIDE_PEER_DIRECT, "127.0.0.1:0"),
        ])
        .unwrap_err();
        assert_eq!(both[0].key, HIDE_PEER_RELAY);
    }

    #[test]
    fn relay_only_needs_the_peer_relay_beside_it() {
        let only = |pairs: &[(&str, &str)]| {
            let mut all = vec![(HOME, "/Users/example")];
            all.extend_from_slice(pairs);
            from_map(&all).map(|env| env.peer_relay_only)
        };
        let relay = (HIDE_PEER_RELAY, "http://127.0.0.1:3340");
        assert!(!only(&[relay]).unwrap());
        assert!(!only(&[relay, (HIDE_PEER_RELAY_ONLY, "0")]).unwrap());
        assert!(only(&[relay, (HIDE_PEER_RELAY_ONLY, "1")]).unwrap());
        for pairs in [
            &[(HIDE_PEER_RELAY_ONLY, "1")][..],
            &[relay, (HIDE_PEER_RELAY_ONLY, "yes")][..],
        ] {
            assert_eq!(only(pairs).unwrap_err()[0].key, HIDE_PEER_RELAY_ONLY);
        }
    }

    #[test]
    fn relay_override_requires_tls_except_on_loopback() {
        for value in [
            "ws://example.test/ws",
            "https://example.test/ws",
            "wss://user@example.test/ws",
            "wss://example.test/ws?token=secret",
            "wss://example.test/#secret",
        ] {
            assert_eq!(
                from_map(&[(HOME, "/Users/example"), (HIDE_RELAY_URL, value)]).unwrap_err()[0].key,
                HIDE_RELAY_URL
            );
        }
        for value in [
            "wss://relay.example.test/ws",
            "ws://127.0.0.1:8787/ws",
            "ws://[::1]:8787/ws",
        ] {
            assert_eq!(
                from_map(&[(HOME, "/Users/example"), (HIDE_RELAY_URL, value)])
                    .unwrap()
                    .relay_url,
                value
            );
        }
        assert_eq!(
            from_map(&[(HOME, "/Users/example")]).unwrap().relay_url,
            RELAY_URL
        );
    }

    #[test]
    fn open_command_is_validated_at_boot() {
        let err = from_map(&[
            (HOME, "/Users/example"),
            (HIDE_OPEN_COMMAND, "relative-opener"),
        ])
        .unwrap_err();
        assert_eq!(err[0].key, HIDE_OPEN_COMMAND);
        let executable = std::env::current_exe().unwrap();
        let env = from_map(&[
            (HOME, "/Users/example"),
            (HIDE_OPEN_COMMAND, executable.to_str().unwrap()),
        ])
        .unwrap();
        assert_eq!(env.open_command.as_deref(), Some(executable.as_path()));
        // A file the system cannot start as a program: no execute bit on
        // Unix, no program extension on Windows.
        let directory = tempfile::tempdir().unwrap();
        let text = directory.path().join("opener.txt");
        std::fs::write(&text, "not a program").unwrap();
        let err = from_map(&[
            (HOME, "/Users/example"),
            (HIDE_OPEN_COMMAND, text.to_str().unwrap()),
        ])
        .unwrap_err();
        assert_eq!(err[0].key, HIDE_OPEN_COMMAND);
    }
}
