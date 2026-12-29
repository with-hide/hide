//! Where Hide keeps its own files on a machine (PRD hide-home-layout D-01).
//!
//! Everything Hide owns sits under `~/.hide`: the daemon's state folder, a
//! device's helper root, the kit's record and copies, the hook counters and
//! retirement records. Outside it stay only what another program reads at a place
//! it chose (the hook entries and the `hide` link on `PATH`). The
//! legacy spellings are kept here too, for the one-time moves that read them
//! and the kit passes that retire them; nothing else may name them.

use std::path::{Path, PathBuf};

use hide_peer_protocol::PeerKey;

/// A device's helper root unless the daemon was started with another, as a
/// consent records it; `~` is the device account's home (D-11).
pub const HELPER_ROOT: &str = "~/.hide/host-helper";

/// The helper root builds before this layout installed under. A consent for
/// it is carried to [`HELPER_ROOT`] without asking (D-12), and the kit pass
/// retires it once the helper runs from the new root (D-13).
pub const LEGACY_HELPER_ROOT: &str = "~/.local/share/hide/host-helper";

/// A disable-only switch, also written by cross-platform test fixtures.
/// Unlike `fixture_home`, this grants no test or service-control authority.
pub fn product_analytics_disabled(home: &Path) -> PathBuf {
    hide_home(home).join("product-analytics-disabled")
}

/// What a device's helper writes before it sets the old `~/hide` folder aside
/// (PRD retire-hide-home): the name it is set aside under and its identity,
/// the only claim on a folder of that name. Removed when the retirement ends.
pub fn home_retirement(home: &Path) -> PathBuf {
    hide_home(home).join("home-retiring.json")
}

/// Where the helper writes the old Home's marker whole before it renames it
/// back into a folder that lost it; only the helper writes here.
pub fn home_retirement_marker(home: &Path) -> PathBuf {
    hide_home(home).join("home-retiring-marker.json")
}

/// Pinned CLIs shared by local keyless journey runs, never operator executables.
pub fn journey_cli_cache(home: &Path) -> PathBuf {
    hide_home(home).join("cache/journey-clis")
}

/// Release-matched foreign device kits. Two platform slots, one staging
/// folder, and one download at a time; see `hide_node::ssh::host`.
pub fn device_bundle_cache(home: &Path) -> PathBuf {
    hide_home(home).join("cache/device-bundles")
}

/// The speech model dictation transcribes with (`hide_voice::model`): the
/// one pinned file once its SHA-256 matched, its download in progress beside
/// it, and the lock that keeps one download at a time across this account's
/// daemons. Downloaded on the first request only, never with the app.
pub fn voice_models(home: &Path) -> PathBuf {
    hide_home(home).join("cache/voice-models")
}

/// The model calls Hide writes down itself for an agent whose own records
/// hold no day (Hermes), one folder an agent, which the usage ledger reads
/// (`hide_session::usage::kept`). The account's, as an agent's own session
/// files are: every daemon of the account reads the same calls.
pub fn usage_calls(home: &Path, agent: hide_agent_adapter::SessionFormat) -> PathBuf {
    hide_agent_hooks::usage_calls::folder(home, agent)
}

/// Four GiB across all pins, including an in-progress installation.
/// Crossing it refuses the run; it never evicts a CLI another run may use.
pub const JOURNEY_CLI_CACHE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// The file that declares a HOME a test fixture's ([`fixture_home`]).
pub const FIXTURE_HOME_MARKER: &str = ".hide-e2e-device-home";

/// Whether `home` is a test fixture's: in the system's temporary folder
/// (`/tmp` on Unix, the account's own `AppData\Local\Temp` on Windows),
/// carrying [`FIXTURE_HOME_MARKER`], and not the account's own. Nothing run
/// for a fixture HOME may reach the account's real login items, which
/// belong to the account whatever HOME says.
pub fn fixture_home(home: &Path) -> bool {
    let Ok(home) = hide_platform::fs::identity::canonical(home) else {
        return false;
    };
    let Ok(own) = hide_platform::user_agents::account_home()
        .and_then(|own| hide_platform::fs::identity::canonical(&own))
    else {
        return false;
    };
    let temporary = temporary_roots(&own)
        .iter()
        .filter_map(|root| hide_platform::fs::identity::canonical(root).ok())
        .any(|root| home.starts_with(&root) && home != root);
    temporary && own != home && home.join(FIXTURE_HOME_MARKER).is_file()
}

/// The folders a fixture HOME may be made in, for an account whose own home
/// is `own`: read from the account, never from a variable a test sets.
fn temporary_roots(own: &Path) -> Vec<PathBuf> {
    if cfg!(windows) {
        vec![own.join("AppData").join("Local").join("Temp")]
    } else {
        let _ = own;
        vec![PathBuf::from("/tmp"), PathBuf::from("/private/tmp")]
    }
}

/// The store of the skills and MCP items the operator installs, which Hide
/// applies to every agent of the account (PRD skill-mcp-manager): its
/// record, each item's files, the undo list and what a source answered, all
/// private. It is the account's, like the kit's record beside it, so a
/// device keeps its own (`hide_kit::store`).
pub fn store_dir(home: &Path) -> PathBuf {
    hide_home(home).join(STORE_PARTS[1])
}

/// [`store_dir`] as the folders below the home, which the kit makes private
/// and checks one by one.
pub const STORE_PARTS: [&str; 2] = [HIDE_HOME, "store"];

/// The state folder builds before this layout used by default; moved once to
/// [`default_state_dir`] by `hide connect` (D-05).
pub fn legacy_state_dir(home: &Path) -> PathBuf {
    home.join(".local/state/hide")
}

// The state folder's rule is named under the kit, in the hook crate, so a
// hook finds its daemon by the same rule `hide` does.
pub use hide_agent_hooks::state_folder::{
    HIDE_HOME, StateVariable, default_state_dir, hide_home, state_dir, state_dir_choice,
};

/// [`state_dir`] from this process's environment, for a program that has no
/// environment registry of its own (the device helper).
pub fn state_dir_from_process(home: &Path) -> PathBuf {
    state_dir_choice_from_process(home).0
}

/// [`state_dir_from_process`] with the variable that chose it.
pub fn state_dir_choice_from_process(home: &Path) -> (PathBuf, Option<StateVariable>) {
    let read = |key: &str| std::env::var(key).ok();
    state_dir_choice(
        home,
        read("HIDE_STATE_DIR").as_deref(),
        read("XDG_STATE_HOME").as_deref(),
    )
}

/// Where a device's helper and the `hide` command beside it meet (D-06);
/// named beside the hook request that looks there, which the kit's crates
/// sit above.
pub use hide_agent_hooks::hook_request::workspace_bridges;

/// The letter confirmations a pane's hook could not send in time, kept for
/// the pane's node to hand the core, one record per pane, at most 64 and
/// none past a letter's deadline; named beside the hooks that keep them,
/// which the kit's crates sit above (`docs/delivery.md`, A confirmation that
/// missed its hook). `owed_confirmations` is the folder a hook writes, for
/// its own pane, and `owed_confirmations_in` the one a node reads, under the
/// records folder it already resolved from the state folder and installation
/// it serves, so the route decides that folder once and this only names what
/// sits below it.
pub use hide_agent_hooks::owed::{
    folder as owed_confirmations, folder_in as owed_confirmations_in,
};

/// The daemon's lifetime lock, shared with the account kit's route ownership check.
pub fn daemon_lock(state_dir: &Path) -> PathBuf {
    state_dir.join("hided.lock")
}

/// When the daemon last asked for its own restart because a pane's holder
/// died without saying why (`hided::holder_restart`): its modified time is
/// the only thing read, so a daemon never asks twice in a short while.
pub fn holder_restart(state_dir: &Path) -> PathBuf {
    state_dir.join("holder-restart")
}

/// Held while a restart request is checked and recorded, so concurrent
/// losses ask once (`hided::holder_restart`).
pub fn holder_restart_lock(state_dir: &Path) -> PathBuf {
    state_dir.join("holder-restart.lock")
}

/// The delivery ledger: letters, watches, agent registrations and spawns;
/// its owner is the core's delivery store (`hide_core::delivery::store`).
pub fn delivery_store(state_dir: &Path) -> PathBuf {
    state_dir.join(DELIVERY_STORE)
}

pub const DELIVERY_STORE: &str = "delivery.sqlite3";

/// The delivery ledger as builds before [`delivery_store`] kept it. The first
/// start of a build with the store imports it and no build writes it again,
/// so an older build started on the folder finds it as it left it.
pub fn delivery_ledger(state_dir: &Path) -> PathBuf {
    state_dir.join("delivery-ledger.json")
}

/// The panes the doorbell holds as an unsent draft, restored when the daemon
/// starts so a restart does not forget what the operator typed; its owner is
/// the core's composer store.
pub fn composer_marks(state_dir: &Path) -> PathBuf {
    state_dir.join("composer-marks.json")
}

/// Each agent version whose composer Hide has checked against its
/// declaration, so a version whose screen did not read empty when it was
/// known to be is never read again; its owner is the core's composer checks.
pub fn composer_checks(state_dir: &Path) -> PathBuf {
    state_dir.join("composer-checks.json")
}

/// Every Conductor's missions in one book, as builds before the mission
/// folder kept them: read once to move them into [`missions_dir`], never
/// written again, and left for a downgrade; its owner is the core's mission
/// store.
pub fn missions(state_dir: &Path) -> PathBuf {
    state_dir.join("missions.json")
}

/// The folder of each Conductor's mission, one file per mission (its plan,
/// nodes, reasons and report) beside [`mission_index`]; its owner is the
/// core's mission store.
pub const MISSIONS_DIR: &str = "missions";

pub fn missions_dir(state_dir: &Path) -> PathBuf {
    state_dir.join(MISSIONS_DIR)
}

/// The pictures of the pages mission nodes' workers opened (mission-136),
/// one JPEG per kept picture named by its 32 hex digit name; the core's
/// mission links keep the names and hided's page stills worker owns the
/// files (`hided/src/page_stills.rs`), deleting any no link keeps.
pub const PAGE_STILLS_DIR: &str = "page-stills";

pub fn page_stills_dir(state_dir: &Path) -> PathBuf {
    state_dir.join(PAGE_STILLS_DIR)
}

/// The mission folder's index: the next mission id and one line per
/// mission, written last when the folder is first filled, so a folder
/// without it is a move that did not finish.
pub fn mission_index(missions_dir: &Path) -> PathBuf {
    missions_dir.join(MISSION_INDEX)
}

pub const MISSION_INDEX: &str = "index.json";

/// One mission's file in the mission folder. A mission id is a key
/// (`hide_core::missions::valid_key`), so it names one file there.
pub fn mission_file(missions_dir: &Path, id: &str) -> PathBuf {
    missions_dir.join(format!("{id}.json"))
}

/// The schema 1 mission book as it was before its first conversion to
/// node criteria, kept once so a downgrade can be restored by hand; its
/// owner is the core's mission store.
pub fn missions_before_criteria(state_dir: &Path) -> PathBuf {
    state_dir.join("missions.v1.json")
}

/// The schema 2 mission book as it was before nodes took three states and a
/// pull request list, kept once so a downgrade can be restored by hand; its
/// owner is the core's mission store.
pub fn missions_before_simple(state_dir: &Path) -> PathBuf {
    state_dir.join("missions.v2.json")
}

/// The schema 3 mission book as it was before a node could carry a human
/// gate, kept once so a downgrade can be restored by hand; its owner is the
/// core's mission store.
pub fn missions_before_gates(state_dir: &Path) -> PathBuf {
    state_dir.join("missions.v3.json")
}

/// The legacy book's histories, retained unchanged for a downgrade after
/// migration. Only the first migration reads these files.
pub const MISSION_EVENTS: &str = "mission-events";

pub fn mission_events(state_dir: &Path) -> PathBuf {
    state_dir.join(MISSION_EVENTS)
}

/// Histories owned by the folder book, isolated from a downgraded build's
/// sweep and reused mission ids; the mission event store owns them.
pub fn mission_histories(state_dir: &Path) -> PathBuf {
    missions_dir(state_dir).join(MISSION_HISTORIES)
}

pub const MISSION_HISTORIES: &str = "events";

pub fn mission_history(missions_dir: &Path, id: &str) -> PathBuf {
    missions_dir
        .join(MISSION_HISTORIES)
        .join(format!("{id}.json"))
}

/// The last GitHub answer per project, restored when the daemon starts; its
/// owner is the core's GitHub store.
pub fn github_snapshot(state_dir: &Path) -> PathBuf {
    state_dir.join("github-snapshot.json")
}

/// What each pane's agent hook last reported about its session (runtime,
/// hook version, subagent counts), restored when the daemon starts; its
/// owner is the core's hook facts (`hide_core::agent_hooks`).
pub fn hook_facts(state_dir: &Path) -> PathBuf {
    state_dir.join("hook-facts.json")
}

/// The link record: which sessions made or worked on which pull request,
/// kept after a pane closes; its owner is the core's link worker.
pub fn links_store(state_dir: &Path) -> PathBuf {
    state_dir.join("links.sqlite3")
}

/// Hide AI's suggestion records, notebooks and their lines' stories, per
/// Project; its owner is the core's suggestion worker.
pub fn suggestions_store(state_dir: &Path) -> PathBuf {
    state_dir.join(SUGGESTIONS_STORE)
}

pub const SUGGESTIONS_STORE: &str = "suggestions.sqlite3";

/// Desk's own folder (PRD Desk 1차): the store of its conversation and
/// settings, and each Desk process's working folder, launcher and markers.
pub fn desk_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("desk")
}

/// Desk's conversation, choices and settings; its owner is the core's Desk.
pub fn desk_store(state_dir: &Path) -> PathBuf {
    desk_dir(state_dir).join("desk.json")
}

/// Hide Bot's threads (ADR 0066): one file per thread and an index, beside
/// `desk.json` and outside it, so an older Hide neither reads nor removes
/// them; its owner is the core's thread store.
pub fn desk_threads_dir(state_dir: &Path) -> PathBuf {
    desk_dir(state_dir).join("threads")
}

/// The threads' index: the next number, the move from `desk.json`'s one
/// conversation, and one line per thread, written after the thread files
/// it names.
pub fn desk_threads_index(threads_dir: &Path) -> PathBuf {
    threads_dir.join("index.json")
}

/// The conversation lines and post links older hosts must leave alone.
pub fn desk_rooms_index(threads_dir: &Path) -> PathBuf {
    threads_dir.join("rooms.json")
}

/// The post index before the first move. The post bodies stay in place.
pub fn desk_posts_backup(threads_dir: &Path) -> PathBuf {
    threads_dir.join("posts.before-rooms.json")
}

/// Room numbers share the thread protocol and are exact JavaScript integers.
/// Their files have their own prefix so a build which only knows the post
/// index cannot sweep them as orphaned posts.
pub const DESK_CONVERSATION_BASE: u64 = 1 << 52;

fn desk_thread_stem(number: u64) -> String {
    if number >= DESK_CONVERSATION_BASE {
        format!("room-{number}")
    } else {
        number.to_string()
    }
}

/// The inverse used when sweeping the folder. Only a name the writer
/// could have made belongs to this store.
pub fn desk_thread_number(stem: &str) -> Option<u64> {
    let n = stem.strip_prefix("room-").unwrap_or(stem).parse().ok()?;
    (desk_thread_stem(n) == stem).then_some(n)
}

/// One thread's file: its first post, conversation and waiting messages.
pub fn desk_thread_file(threads_dir: &Path, number: u64) -> PathBuf {
    threads_dir.join(format!("{}.json", desk_thread_stem(number)))
}

/// The numbered parts beside a thread body, for the store's checked child directory.
pub fn desk_thread_parts(number: u64) -> String {
    format!("{}.parts", desk_thread_stem(number))
}

/// Hide Bot's bots (PRD Hide Bot 2 D-06, D-09): each bot's name, face,
/// agent, default project, words and Memory switch, beside `desk.json` and
/// outside it, so an older Hide neither reads nor removes it; its owner is
/// the core's bot store.
pub fn desk_bots_store(state_dir: &Path) -> PathBuf {
    desk_dir(state_dir).join("bots.json")
}

/// The folder a made bot's threads run in and its Memory is kept for
/// (D-17), under Desk's folder `desk`; the default bot runs in Desk's own
/// working folder (`hide_desk::adapter::work_dir`), where its stored
/// sessions load. Never a Project (D-31).
pub const DESK_BOTS_FOLDER: &str = "bots";

/// `desk.json` as it was before its conversation became thread 1, written
/// once and readable by its owner alone, so a downgrade can be put back by
/// hand.
pub fn desk_store_backup(state_dir: &Path) -> PathBuf {
    desk_dir(state_dir).join("desk.json.pre-threads.bak")
}

/// Legacy command lists, read only when the agent-owned file is missing.
pub fn desk_commands(state_dir: &Path) -> PathBuf {
    desk_dir(state_dir).join("commands.json")
}

/// Each agent's saved commands, shared by every conversation input.
pub fn agent_commands(state_dir: &Path) -> PathBuf {
    state_dir.join("agent-commands.json")
}

/// The ACP adapters Desk installs from their pinned locks, one folder per
/// adapter version and lock (`<id>-<version>-<lock digest>`). Account-wide
/// like the helper root: one installed from a lock is the same for every
/// state folder.
pub fn desk_adapters(home: &Path) -> PathBuf {
    hide_home(home).join("desk-adapters")
}

/// The operator's own agent definition files (`<id>.toml`), read after the
/// built-in ones (PRD engine-bundle-3-core-owns D-17,
/// `hide_agent_adapter::definition`). Account-wide: one machine's agents are
/// the same for every state folder.
pub fn agent_definitions(home: &Path) -> PathBuf {
    hide_home(home).join("agents")
}

/// Where Settings › Agents' 빼기 puts an operator's definition file, inside
/// [`agent_definitions`] and never read as one (`crate::agent_definitions::remove`):
/// the file is kept, and put back by its 되돌리기 or by moving it back.
pub fn agent_definitions_removed(home: &Path) -> PathBuf {
    agent_definitions(home).join("removed")
}

/// The Hide global instruction every session started in a Hide pane receives
/// at its start, in every Project (PRD memory-self-improve D-23, D-29): Hide's
/// own file, which the operator may edit and the core writes for a fix the
/// operator applied; never one of an agent's own global files.
pub fn global_instruction(state_dir: &Path) -> PathBuf {
    state_dir.join(GLOBAL_INSTRUCTION)
}

/// Its name, the global instruction guard's (`hide_agent_hooks::global_guard`).
pub const GLOBAL_INSTRUCTION: &str = hide_agent_hooks::global_guard::FILE_NAME;

/// The machine's agent profiles, owned by the node that runs on it (PRD
/// agent-profiles D-04; `hide_host::profiles`).
pub fn agent_profiles(state_dir: &Path) -> PathBuf {
    state_dir.join("agent-profiles.json")
}

/// The accounts Hide made for an agent by its own sign-in, each a folder the
/// agent keeps its sign-in and conversations in and a profile names. Beside
/// the state folder rather than in it: they are the operator's, like the
/// agent's own folder in their home.
pub fn accounts(home: &Path, kind: &str) -> PathBuf {
    hide_home(home).join("accounts").join(kind)
}

/// The external tools this core has approved (PRD hide-external-control):
/// each connection's name, level and key hash, never a key. It moves with
/// the core.
pub const ACCESS_STORE: &str = "access.json";

pub fn access_store(state_dir: &Path) -> PathBuf {
    state_dir.join(ACCESS_STORE)
}

/// The automations this core runs and each one's run records (PRD
/// automations D-21). It moves with the core.
pub const AUTOMATIONS_STORE: &str = "automations.json";

pub fn automations_store(state_dir: &Path) -> PathBuf {
    state_dir.join(AUTOMATIONS_STORE)
}

/// Where an automation with no folder of its own works and leaves its
/// results, one folder per automation (PRD automations D-08): `~/hide/automations`,
/// in the account's home so the operator finds the results. The core
/// registers each such folder for its runs and no list shows it; the old
/// Home's retirement leaves this folder where it is (D-09).
pub fn automations_home(home: &Path) -> PathBuf {
    home.join(OLD_HOME_FOLDER).join(AUTOMATIONS_FOLDER)
}

/// The folder an earlier Hide kept as Home on each device (`~/hide`), whose
/// retirement `hide_host::home` owns.
pub const OLD_HOME_FOLDER: &str = "hide";
/// The automations' folder inside it.
pub const AUTOMATIONS_FOLDER: &str = "automations";

/// Where an external tool keeps its keys, one owner-only file per
/// connection name, under the tool's own home (D-18): the operator's home
/// when the tool runs as the operator with it, another when it has its own.
pub fn access_keys(home: &Path) -> PathBuf {
    hide_home(home).join("access")
}

/// Usage events and retained daily totals, owned by the core's usage worker.
pub const USAGE_STORE: &str = "usage.sqlite3";

/// Random product statistics identity, unrelated to host or account identity.
pub const PRODUCT_ANALYTICS_ID: &str = "product-analytics-id";

pub fn product_analytics_id(state_dir: &Path) -> PathBuf {
    state_dir.join(PRODUCT_ANALYTICS_ID)
}

/// The asks of 내 차례 the daemon's notifier already rang, oldest first and
/// capped, so a line never rings twice for one ask across a restart
/// (mission-126); its owner is `hided::notifier::Rung`.
pub fn notices_rung(state_dir: &Path) -> PathBuf {
    state_dir.join("notices-rung.json")
}

pub fn usage_store(state_dir: &Path) -> PathBuf {
    state_dir.join(USAGE_STORE)
}

/// Screenshots of the operator's View comments, staged by the screen's
/// node when a comment is left and read when it is sent (PRD
/// view-opener-feedback D-23); its owner is that node's
/// `hide_host::feedback`.
pub fn view_feedback_shots(state_dir: &Path) -> PathBuf {
    state_dir.join("view-feedback")
}

/// The attachments of the operator's feedback letters, one owner-only folder
/// per letter on the recipient agent's machine, removed with the letter
/// (PRD view-opener-feedback D-16); its owner is that node's
/// `hide_host::feedback`.
pub fn letter_attachments(state_dir: &Path) -> PathBuf {
    state_dir.join("letter-attachments")
}

/// Files a window's operator dropped, pasted or picked into a terminal, a
/// session's composer or Desk's composer, staged by the hided that serves
/// that window before the core takes their paths. Started empty on each run
/// and bounded by count and bytes; its owner is `hided`'s `attachments`.
pub const SCREEN_ATTACHMENTS: &str = "attachments";

pub fn screen_attachments(state_dir: &Path) -> PathBuf {
    state_dir.join(SCREEN_ATTACHMENTS)
}

/// The files of the operator's messages to Desk's agent, moved here from
/// `SCREEN_ATTACHMENTS` when the message is sent, so a stored message's
/// paths outlive a restart and the staging folder's eviction (PRD desk-2-ui
/// B41). Bounded by count and bytes, the oldest going first; its owner is
/// `hided`'s `attachments`.
pub const DESK_ATTACHMENTS: &str = "desk-attachments";

pub fn desk_attachments(state_dir: &Path) -> PathBuf {
    state_dir.join(DESK_ATTACHMENTS)
}

/// The operator's words that wait for a pane's agent to rest, by pane (PRD
/// desk-queue D-12); its owner is the core's `input_queue`.
pub const INPUT_QUEUE: &str = "input-queue.json";

pub fn input_queue(state_dir: &Path) -> PathBuf {
    state_dir.join(INPUT_QUEUE)
}

/// The files a session's input or a phone's reply attached, moved here from
/// `SCREEN_ATTACHMENTS` when they are sent, so the paths of words that wait
/// for the agent's rest outlive a restart and the staging folder's eviction
/// (PRD desk-queue D-12). Bounded by count and bytes, the oldest going
/// first but never one a waiting line still names; its owner is `hided`'s
/// `attachments`.
pub const INPUT_ATTACHMENTS: &str = "input-attachments";

pub fn input_attachments(state_dir: &Path) -> PathBuf {
    state_dir.join(INPUT_ATTACHMENTS)
}

/// Files the operator attached to a terminal of this machine's panes from a
/// window on another machine, one owner-only file each, kept 24 hours (PRD
/// wsl-device B10); its owner is that node's `hide_host::attachments`.
pub fn terminal_attachments(state_dir: &Path) -> PathBuf {
    state_dir.join("terminal-attachments")
}

/// The first input of an agent start on this machine's panes, one
/// owner-only file per start, which its start line reads and removes so the
/// text never crosses the pane's shell as typed text; its owner is that
/// node's `hide_host::prompt_files`.
pub fn prompt_files(state_dir: &Path) -> PathBuf {
    state_dir.join("prompt-files")
}

/// Where a device's terminal attachments were staged over SSH before its
/// link carried them. Its node only removes the files there that have
/// outlived their 24 hours, and the folder once it is empty.
pub fn legacy_terminal_attachments(home: &Path) -> PathBuf {
    home.join(".hide-terminal-attachments")
}

/// The Software Factory store: Factories, Tasks, questions, records and
/// events; its owner is the core's Factory engine thread.
pub fn factory_store(state_dir: &Path) -> PathBuf {
    state_dir.join("factory.sqlite3")
}

/// The Factory's private files beside its store: PRD attachments by hash and
/// verify log tails.
pub fn factory_files(state_dir: &Path) -> PathBuf {
    state_dir.join("factory-files")
}

/// The startup files Hide gives a pane's shell so it can tell when the shell
/// has finished starting (`hide_host::shell_integration`): one folder per
/// version of those files, so a newer build never rewrites a file a starting
/// shell may be reading.
pub fn shell_integration(home: &Path) -> PathBuf {
    hide_home(home).join("shell-integration")
}

/// What a node last measured of each repository's worktrees, one file a
/// repository, so a restarted node reuses the facts of a worktree whose
/// inputs did not move; its owner is the node's worktree reader
/// (`hide_host::worktrees::Measured`).
pub fn worktree_facts(state_dir: &Path) -> PathBuf {
    state_dir.join("worktree-facts")
}

/// Where this machine's core runs when it is not here: present only on a
/// machine whose core was moved to another one before 1.2.0, until the two
/// are split; its owner is the daemon's start (`hided::placement`).
pub fn core_placement(state_dir: &Path) -> PathBuf {
    state_dir.join("core-placement.json")
}

/// The record a build before 1.2.0 kept of a core move this machine drove;
/// no build writes it now, and a start reads only whether the move it names
/// finished (`hided::moved_core`).
pub fn core_move_journal(state_dir: &Path) -> PathBuf {
    state_dir.join("core-move.json")
}

/// The record a build before 1.2.0 kept of the moves this machine gave up
/// or took back while their other machine still owed a step, each removed
/// when that machine had done it; no build writes it now, and a move it
/// still names never finished there (`hided::moved_core`).
pub fn core_move_abandoned(state_dir: &Path) -> PathBuf {
    state_dir.join("core-move-abandoned.json")
}

/// The marker that the core on `state_dir` is to keep running: while it
/// exists the login item starts the core again after any exit, and without
/// it the item's start ends at once; `hide stop` removes it, and `hide
/// connect` puts it back (`hided::login_item`, PRD device-connect-iroh D-41).
pub fn keep_alive(state_dir: &Path) -> PathBuf {
    state_dir.join("keep-alive")
}

/// The note that a desktop app opened the core on `state_dir`, with the
/// package it ran from: from then on the app updates that core, and a
/// paired machine's raise leaves it alone (`crate::app`, PRD
/// device-connect-iroh B23).
pub fn app_note(state_dir: &Path) -> PathBuf {
    state_dir.join("app.json")
}

/// The install root of the builds a paired machine's login item runs its
/// core from, one version folder each (`<root>/<version>/hided`), so an app
/// update never replaces the program under a running core
/// (`hided::always_on`).
pub fn core_root(home: &Path) -> PathBuf {
    hide_home(home).join("core")
}

/// The record a build before 1.2.0 kept on a machine taking or giving the
/// core while a move ran, removed when the move finished; no build writes it
/// now, and one still there is a move that never finished
/// (`hided::moved_core`).
pub fn core_handover(state_dir: &Path) -> PathBuf {
    state_dir.join("core-handover.json")
}

/// The lock one update of the folder's core holds for its whole length
/// (`hided::core_update`), so two updates never overlap. It is named for
/// the record above, whose lock it was while a core could be moved: the
/// name stays, so an update by a build that still has the move and one by
/// a build that does not wait for each other.
pub fn core_update_lock(state_dir: &Path) -> PathBuf {
    state_dir.join("core-handover.lock")
}

/// The login item that runs the core on `state_dir` (`hided::login_item`),
/// a paired machine's or one a move before 1.2.0 placed here: one per state folder, so a
/// folder other than the account's default never takes the default's item.
pub fn core_login_item(home: &Path, state_dir: &Path) -> String {
    const LABEL: &str = "dev.withhide.core";
    if state_dir == default_state_dir(home) {
        return LABEL.to_owned();
    }
    use sha2::Digest;
    let digest = sha2::Sha256::digest(state_dir.to_string_lossy().as_bytes());
    format!("{LABEL}.{}", hex_prefix(&digest))
}

fn hex_prefix(digest: &[u8]) -> String {
    digest
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The brain state a machine held before its core moved away in a build
/// before 1.2.0: kept as that build left it, and read by nothing.
pub fn moved_out(state_dir: &Path) -> PathBuf {
    state_dir.join("moved-out")
}

/// `~/rest` of a helper root spelling under `home`; an absolute spelling as
/// it is.
pub fn expand_home(spelling: &str, home: &Path) -> PathBuf {
    match spelling.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(spelling),
    }
}

pub fn helper_root(home: &Path) -> PathBuf {
    expand_home(HELPER_ROOT, home)
}

/// The account's own install roots Hide places whole builds in, one version
/// folder each (`<root>/<16 hex>/`): a device helper's, which a core moved
/// before 1.2.0 runs from too, and a login item's core ([`core_root`]), which
/// a paired machine or a machine connected as a server runs. A core or a
/// node run from a build in one of them installs its kit from that root
/// under the root's installation name ([`install_of_root`]), the name the
/// panes it starts carry, so its hooks act in them
/// (`hide_host::kit::placed_build`, `hide_host::kit::Installation::of`).
pub fn placed_roots(home: &Path) -> [PathBuf; 2] {
    [helper_root(home), core_root(home)]
}

pub fn legacy_helper_root(home: &Path) -> PathBuf {
    expand_home(LEGACY_HELPER_ROOT, home)
}

/// The folder each Windows package build's runtime copy sits in (PRD
/// auto-update D-10): outside the install folder, whose processes the
/// installer stops and whose running files Windows cannot replace.
pub const RUNTIME_ROOT: &str = "runtime";

pub fn runtime_root(home: &Path) -> PathBuf {
    hide_home(home).join(RUNTIME_ROOT)
}

/// One build's runtime copy; `build` is `<version>-<hash prefix>`
/// (`crate::runtime::build_name`).
pub fn runtime_dir(home: &Path, build: &str) -> PathBuf {
    runtime_root(home).join(build)
}

/// The folder each pane holder build's version folder sits in (PRD
/// engine-bundle-2-pane-holder D-16): outside the app, so an update can
/// replace the app while holders run, and apart from [`RUNTIME_ROOT`], so
/// neither folder's cleanup ever reaches the other's.
pub const HOLDERS_ROOT: &str = "holders";

pub fn holders_root(home: &Path) -> PathBuf {
    hide_home(home).join(HOLDERS_ROOT)
}

/// One holder build's version folder; `name` is `v<version>-<content hash>`
/// (`crate::holders::version_name`).
pub fn holder_dir(home: &Path, name: &str) -> PathBuf {
    holders_root(home).join(name)
}

/// The folder of the core's own engine in a state folder (PRD
/// engine-bundle-3-core-owns D-6): what that engine's session is keyed by,
/// as a Herdr session was by its socket.
pub fn engine_dir(state_dir: &Path) -> PathBuf {
    state_dir.join("engine")
}

/// The saved session of the core's own engine (PRD engine-bundle-3-core-owns
/// D-6): its workspaces, tabs, pane trees and panes, read once when the
/// daemon starts and replaced whole after every change.
pub fn engine_session(state_dir: &Path) -> PathBuf {
    engine_session_in(&engine_dir(state_dir))
}

/// Where a saved session the engine could not read is kept, the newest
/// three, rather than deleted.
pub fn engine_backups(state_dir: &Path) -> PathBuf {
    engine_backups_in(&engine_dir(state_dir))
}

/// The saved session of the engine whose folder is `engine_dir`, this
/// machine's or a device's.
pub fn engine_session_in(engine_dir: &Path) -> PathBuf {
    engine_dir.join("session.json")
}

/// Where the engine whose folder is `engine_dir` keeps a saved session it
/// could not read.
pub fn engine_backups_in(engine_dir: &Path) -> PathBuf {
    engine_dir.join("backups")
}

/// The import record of the engine whose folder is `engine_dir`, this
/// machine's or a device's (PRD engine-bundle-4-herdr-removal D-25): what of
/// that machine's Herdr session is not moved into the engine yet, what was,
/// the conversations waiting to resume and whether the move was committed.
pub fn herdr_import_in(engine_dir: &Path) -> PathBuf {
    engine_dir.join("herdr-import.json")
}

/// A device's Herdr save as its node read it when a move of it was asked,
/// kept in the device's engine folder `engine_dir` until the core's next
/// start moves it (PRD engine-bundle-4-herdr-removal D-10).
pub fn herdr_save_kept_in(engine_dir: &Path) -> PathBuf {
    engine_dir.join("herdr-save.json")
}

/// The folder of the core's own engine for the device `device`, in the
/// core's state folder (PRD engine-bundle-3-core-owns D-22): the core keeps
/// each machine's session, a device's as its own, and the device keeps only
/// its panes' holders. Refused for an id that is not one folder name.
pub fn device_engine_dir(state_dir: &Path, device: &str) -> Result<PathBuf, String> {
    let plain = !device.is_empty()
        && device.len() <= 128
        && !device.starts_with('.')
        && device
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if !plain {
        return Err(format!(
            "the device id {device:?} is not one folder name, so its engine has no folder"
        ));
    }
    Ok(engine_dir(state_dir).join("devices").join(device))
}

/// Where the core's own engine makes a repository's worktree named `name`
/// (PRD engine-bundle-3-core-owns D-28): `~/.hide/worktrees/<repo>/<name>`
/// under `home`, the wire spelling of the home of the machine the worktree
/// is on, which may be another machine's. A worktree another engine made
/// elsewhere (Herdr's `~/.herdr/worktrees`) stays where it is and is opened
/// by its path.
pub fn engine_worktree(
    home: &str,
    repo: &str,
    name: &str,
) -> Result<String, hide_platform::path::PathError> {
    let relative = hide_platform::path::RelPath::parse(&format!(".hide/worktrees/{repo}/{name}"))?;
    Ok(hide_platform::path::wire_join(home, &relative))
}

/// The state folder of a device's node, where the pane holders it runs for
/// a core on another machine keep their records, sockets and logs (PRD
/// engine-bundle-3-core-owns D-22): apart from the account's own Hide state
/// folder, so a Hide running on the device itself and the node its core
/// started never reconcile each other's panes.
pub fn device_node_state(home: &Path) -> PathBuf {
    hide_home(home).join("device-node")
}

/// The record in a device helper's node folder of the paired machine that
/// took the folder over (PRD device-connect-iroh D-49, D-75): that
/// machine's whole key, and the helper root its helper ran from. Its node
/// runs on the helper's panes from then on, from that root in place of an
/// install root of its own, and every other machine's node gets a folder
/// of its own ([`guest_dir`]). One machine holds it, the first that asked.
pub fn device_node_guest(home: &Path) -> PathBuf {
    device_node_guest_in(&device_node_state(home))
}

/// [`device_node_guest`] by the node folder itself, as the node that runs
/// there reads it.
pub fn device_node_guest_in(node_dir: &Path) -> PathBuf {
    node_dir.join("guest.json")
}

/// What [`device_node_guest`] holds.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct HelperGuest {
    /// The paired machine's connection key, 64 lower hex characters.
    pub key: String,
    /// The root the node's builds are placed under, an absolute path: the
    /// device helper's root, or the guest's own install root for a folder
    /// a split handed over (`panes`).
    pub root: PathBuf,
    /// The installation the folder's panes name, when no build under
    /// `root` started them: this machine's own Hide ran its node here for
    /// a core on another machine, until the two were split (PRD
    /// device-connect-iroh D-46). The guest's node answers as that
    /// installation, so those panes' `hide` and hooks go on reaching the
    /// node that holds them. Absent for a device helper's folder, whose
    /// panes name the helper root's installation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panes: Option<PanesInstall>,
}

/// The installation a folder's panes name ([`HelperGuest::panes`]).
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct PanesInstall {
    /// Its name, as the panes carry it; none for panes that name none (a
    /// build run from outside any installation started them).
    pub id: Option<String>,
    /// Its `hide` command.
    pub cli: Option<PathBuf>,
}

impl HelperGuest {
    /// The record in the node folder `node_dir`; none when no machine took
    /// the folder, or the record is not one this build reads.
    pub fn read(node_dir: &Path) -> Option<Self> {
        std::fs::read(device_node_guest_in(node_dir))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    }

    /// The machine that took the node folder `node_dir` over, with the
    /// helper root: none unless the record names a whole key and an
    /// absolute root.
    pub fn taken(node_dir: &Path) -> Option<(PeerKey, PathBuf)> {
        let taken = Self::read(node_dir)?;
        let key = PeerKey::from_hex(&taken.key).ok()?;
        taken.root.is_absolute().then_some((key, taken.root))
    }
}

/// Where one guest's node keeps its state and runs its builds from on the
/// machine that hosts it (PRD device-connect-iroh D-49, D-75, D-77): the
/// device helper's folders when that guest took them over
/// ([`device_node_guest`]), and its own below its guest folder otherwise.
/// The one place that chooses, so the daemon that runs the node, places
/// its builds and removes them, and the `hide` a call in the guest's
/// folder is handed to (D-55), agree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuestPlace {
    /// The node's `--guest` folder.
    pub node: PathBuf,
    /// The folder its builds are placed in.
    pub install: PathBuf,
    /// The state folder the node's process runs with, where its panes'
    /// `hide` and hooks, and a call handed to it, find it: the host
    /// daemon's own on the helper's folders, which the helper's panes
    /// already name (D-49), and the node's folder otherwise.
    pub state: PathBuf,
    /// Whether they are the device helper's folders, which this guest took
    /// over, and not folders of the guest's own.
    pub helper: bool,
}

impl GuestPlace {
    /// The folders of `guest` under the host's `state_dir`, on the account
    /// whose home is `home`.
    pub fn of(state_dir: &Path, home: &Path, guest: &PeerKey) -> Self {
        Self::chosen(state_dir, home, &guest.short(), |holder| holder == guest)
    }

    /// The folders of the guest a host named by its installation
    /// (`hide_peer_protocol::launch::install_name`, D-55), which carries
    /// the first characters of its key as its folder does; `None` for a
    /// name that is not a guest's, so no other text becomes a path
    /// component.
    pub fn of_install(state_dir: &Path, home: &Path, install: &str) -> Option<Self> {
        let short = hide_peer_protocol::launch::guest_of_install(install)?;
        Some(Self::chosen(state_dir, home, short, |holder| {
            holder.short() == short
        }))
    }

    fn chosen(
        state_dir: &Path,
        home: &Path,
        short: &str,
        holds: impl Fn(&PeerKey) -> bool,
    ) -> Self {
        let helper = device_node_state(home);
        if let Some((holder, root)) = HelperGuest::taken(&helper)
            && holds(&holder)
        {
            return Self {
                node: helper,
                install: root,
                state: state_dir.to_path_buf(),
                helper: true,
            };
        }
        let guest = guests(state_dir).join(short);
        let node = guest.join(hide_peer_protocol::launch::NODE_SIDE);
        Self {
            install: guest.join(hide_peer_protocol::launch::INSTALL_SIDE),
            state: node.clone(),
            node,
            helper: false,
        }
    }

    /// The installation's own `hide`, at the path that outlives one build.
    pub fn cli(&self) -> PathBuf {
        cli_of_root(&self.install)
    }

    /// The name its panes and hook entries go by.
    pub fn install_name(&self) -> String {
        install_of_root(&self.install)
    }
}

/// The `hide` of the installation whose builds sit under `root`, a helper
/// root or a guest's install root: under its `current`, which leads to the
/// build that runs now.
pub fn cli_of_root(root: &Path) -> PathBuf {
    root.join(crate::CURRENT)
        .join(if cfg!(windows) { "hide.exe" } else { "hide" })
}

/// The folder a state folder keeps its connections to other Hide machines
/// in (PRD device-connect-iroh D-52): the machine key, the grants this
/// machine gives, the hosts it is a guest of, and its inboxes.
pub fn peers(state_dir: &Path) -> PathBuf {
    state_dir.join("peers")
}

/// The machine key: one per state folder, private, never in a keychain, so
/// an isolated state folder is another machine.
pub fn machine_key(state_dir: &Path) -> PathBuf {
    peers(state_dir).join("machine.key")
}

/// Who may run work on this machine.
pub fn peer_grants(state_dir: &Path) -> PathBuf {
    peers(state_dir).join("grants.json")
}

/// The hosts this machine is a guest of, and where to find them.
pub fn peer_known(state_dir: &Path) -> PathBuf {
    peers(state_dir).join("known.json")
}

/// The UDP port this state folder's peer endpoint binds, chosen once, so
/// the Windows firewall rule that lets same-network machines reach it holds
/// across restarts and updates (D-38; `hide_peer::port`).
pub fn peer_port(state_dir: &Path) -> PathBuf {
    peers(state_dir).join("udp-port")
}

/// The port [`peer_port`] held before another process took it and a new one
/// was chosen, kept until the firewall rule for it is replaced by the new
/// port's (`hide_peer::port::replace`).
pub fn peer_port_replaced(state_dir: &Path) -> PathBuf {
    peers(state_dir).join("udp-port-replaced")
}

/// This machine's durable record of the events of `host` (D-66), under the
/// first 16 hex characters of its key.
pub fn peer_inbox(state_dir: &Path, host: &PeerKey) -> PathBuf {
    peers(state_dir).join("inbox").join(host.short())
}

/// The folder of `guest` (D-77): `<state>/g/<the first 16 hex characters of
/// its key>/`. The names are short because every endpoint the guest's node
/// binds below it has to fit a Unix socket path; the contract
/// (`hide_peer_protocol::launch`) states the bound and owns the names. The
/// key is taken whole and shortened here, so no caller spells the folder's
/// name and no other text can become a path component.
pub fn guest_dir(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    state_dir
        .join(hide_peer_protocol::launch::GUESTS_DIR)
        .join(guest.short())
}

/// The folder every guest's folder is in.
pub fn guests(state_dir: &Path) -> PathBuf {
    state_dir.join(hide_peer_protocol::launch::GUESTS_DIR)
}

/// The host's mark that a guest was taken off this machine, with how its
/// node is to end: what is left of it goes once nothing of it runs here.
pub fn guest_removed(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_host_side(state_dir, guest).join("removed")
}

/// What the host build remembers of a guest's node between its own
/// starts: the build to run it from and the guest's device id.
pub fn guest_node_record(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_host_side(state_dir, guest).join("node.json")
}

/// The file in a guest's folder that holds its whole key.
pub fn guest_key(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_dir(state_dir, guest).join(hide_peer_protocol::launch::KEY_FILE)
}

/// What the host build alone writes for a guest.
pub fn guest_host_side(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_dir(state_dir, guest).join(hide_peer_protocol::launch::HOST_SIDE)
}

/// The guest's panes as the host last saw them, so they show after the host
/// restarts with the guest away (D-31).
pub fn guest_panes(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_host_side(state_dir, guest).join(hide_peer_protocol::panes::FILE)
}

/// The state folder of the guest's node, a process of the guest's own
/// build. The host build never reads inside it.
pub fn guest_node_side(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_dir(state_dir, guest).join(hide_peer_protocol::launch::NODE_SIDE)
}

/// The guest's install root: the builds of that guest this host keeps, each
/// in a folder named by its digest, with the `current` its hooks run and
/// the version folders its pane holders run from (D-77 (2)).
pub fn guest_install_root(state_dir: &Path, guest: &PeerKey) -> PathBuf {
    guest_dir(state_dir, guest).join(hide_peer_protocol::launch::INSTALL_SIDE)
}

/// The name of the installation whose builds sit under `root`, which its
/// hook entries carry and its panes name: a guest's own kind for a guest's
/// install root ([`guest_install_root`]), whose entries act in its own
/// panes alone, and a helper root's for every other folder.
pub fn install_of_root(root: &Path) -> String {
    if hide_peer_protocol::launch::is_install_root(root) {
        hide_agent_hooks::route::install_of_guest_root(root)
    } else {
        hide_agent_hooks::route::install_of_root(root)
    }
}

/// One build of a guest, named by the first 16 hex characters of its
/// digest.
pub fn guest_build(state_dir: &Path, guest: &PeerKey, build: &str) -> PathBuf {
    guest_install_root(state_dir, guest).join(build)
}

/// The folder a state folder's holders listen and log in, one socket and
/// one log per pane.
pub fn holder_panes(state_dir: &Path) -> PathBuf {
    state_dir.join("holders")
}

pub fn holder_socket(state_dir: &Path, pane: &str) -> PathBuf {
    holder_panes(state_dir).join(format!("{pane}.sock"))
}

pub fn holder_log(state_dir: &Path, pane: &str) -> PathBuf {
    holder_panes(state_dir).join(format!("{pane}.log"))
}

/// The folder of a state folder's pane records (`crate::panes`), the
/// holders' owner (PRD engine-bundle-2-pane-holder D-14).
pub fn pane_records(state_dir: &Path) -> PathBuf {
    holder_panes(state_dir).join("records")
}

pub fn pane_record(state_dir: &Path, pane: &str) -> PathBuf {
    pane_records(state_dir).join(format!("{pane}.json"))
}

/// What the program in front of `pane` last said the pane shows
/// (`crate::panes::Shown`), beside the panes' records and none of them.
pub fn pane_shown(state_dir: &Path, pane: &str) -> PathBuf {
    holder_panes(state_dir)
        .join("shown")
        .join(format!("{pane}.json"))
}

/// The one lock every change of a pane record is made under.
pub fn pane_records_lock(state_dir: &Path) -> PathBuf {
    pane_records(state_dir).join(".lock")
}

/// Connection ownership of node record mutations. Never remove or replace
/// this file: all processes must lock the same inode across reconnects.
pub fn pane_owner_lock(state_dir: &Path) -> PathBuf {
    pane_records(state_dir).join(".owner-lock")
}

/// The next incarnation no process has taken from the folder yet, which no
/// earlier start of the folder had.
pub fn pane_incarnations(state_dir: &Path) -> PathBuf {
    pane_records(state_dir).join("next")
}

/// The folder a state folder's bot rooms listen, log and keep their lines
/// in, beside the record each is found by (`crate::panes::rooms`). It is
/// apart from [`holder_panes`], where every record is a pane's to every
/// build, so a build from before rooms neither counts nor shows one.
pub fn bot_rooms(state_dir: &Path) -> PathBuf {
    state_dir.join("bot-rooms")
}

pub fn bot_room_record(state_dir: &Path, room: &str) -> PathBuf {
    bot_rooms(state_dir).join(format!("{room}.json"))
}

pub fn bot_room_socket(state_dir: &Path, room: &str) -> PathBuf {
    bot_rooms(state_dir).join(format!("{room}.sock"))
}

pub fn bot_room_log(state_dir: &Path, room: &str) -> PathBuf {
    bot_rooms(state_dir).join(format!("{room}.log"))
}

/// What the room's program and hided said in the turn under way: the
/// operator's words, readable by this account alone.
pub fn bot_room_lines(state_dir: &Path, room: &str) -> PathBuf {
    bot_rooms(state_dir).join(format!("{room}.lines"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thread_sweep_recognises_only_the_stores_own_file_names() {
        assert_eq!(desk_thread_number("1"), Some(1));
        assert_eq!(
            desk_thread_number("room-4503599627370497"),
            Some(DESK_CONVERSATION_BASE + 1)
        );
        for other in [
            "room-1",
            "4503599627370497",
            "01",
            "rooms",
            "posts.before-rooms",
        ] {
            assert_eq!(desk_thread_number(other), None);
        }
    }

    /// A daemon `hide connect` started always has `HIDE_STATE_DIR`, naming
    /// the folder that connect chose; only a folder other than the account's
    /// own was chosen by it.
    #[test]
    fn a_variable_naming_the_account_s_own_folder_chose_nothing() {
        let home = Path::new("/Users/example");
        let choice = |hide: Option<&str>, xdg: Option<&str>| state_dir_choice(home, hide, xdg);
        assert_eq!(
            choice(Some("/Users/example/.hide/state"), None),
            (PathBuf::from("/Users/example/.hide/state"), None)
        );
        assert_eq!(
            choice(Some("/xdg/hide"), Some("/xdg")),
            (
                PathBuf::from("/xdg/hide"),
                Some(StateVariable::XdgStateHome)
            )
        );
        assert_eq!(
            choice(Some("/Volumes/Team/hide"), None),
            (
                PathBuf::from("/Volumes/Team/hide"),
                Some(StateVariable::HideStateDir)
            )
        );
        assert_eq!(
            choice(Some("/Users/example/.hide/state"), Some("/xdg")),
            (
                PathBuf::from("/Users/example/.hide/state"),
                Some(StateVariable::HideStateDir)
            )
        );
    }

    #[test]
    fn the_state_folder_is_under_hide_unless_something_relocates_it() {
        let home = Path::new("/Users/example");
        assert_eq!(
            state_dir(home, None, None),
            PathBuf::from("/Users/example/.hide/state")
        );
        assert_eq!(
            state_dir(home, Some(""), Some("")),
            state_dir(home, None, None)
        );
        assert_eq!(
            state_dir(home, None, Some("/xdg")),
            PathBuf::from("/xdg/hide")
        );
        assert_eq!(
            state_dir(home, Some("/isolated"), Some("/xdg")),
            PathBuf::from("/isolated")
        );
    }

    #[test]
    fn a_state_folder_other_than_the_default_has_a_login_item_of_its_own() {
        let home = Path::new("/Users/alice");
        let default = core_login_item(home, &default_state_dir(home));
        let other = core_login_item(home, Path::new("/private/tmp/seat/state"));
        assert_eq!(default, "dev.withhide.core");
        assert!(
            other.starts_with("dev.withhide.core.") && other != default,
            "{other}"
        );
        assert_eq!(
            other,
            core_login_item(home, Path::new("/private/tmp/seat/state"))
        );
    }

    #[test]
    fn every_hide_default_sits_under_one_folder() {
        let home = Path::new("/home/me");
        for path in [
            default_state_dir(home),
            helper_root(home),
            crate::kit_state_dir(home),
            holders_root(home),
            usage_calls(home, hide_agent_adapter::SessionFormat::Hermes),
        ] {
            assert!(path.starts_with("/home/me/.hide"), "{}", path.display());
        }
        // Neither the runtime copies nor the holder folders are inside the
        // other, so neither's cleanup can reach the other's folders.
        assert!(!holders_root(home).starts_with(runtime_root(home)));
        assert!(!runtime_root(home).starts_with(holders_root(home)));
    }

    #[test]
    fn a_guest_s_folder_and_a_host_s_inbox_are_named_by_the_short_form_of_the_whole_key() {
        let state = Path::new("state");
        let key = PeerKey::from_bytes([0xab; 32]);
        assert_eq!(
            guest_node_side(state, &key),
            state.join("g").join("abababababababab").join("n")
        );
        assert_eq!(
            guest_panes(state, &key),
            state
                .join("g")
                .join("abababababababab")
                .join("h")
                .join(hide_peer_protocol::panes::FILE)
        );
        assert_eq!(
            peer_inbox(state, &key),
            state.join("peers").join("inbox").join("abababababababab")
        );
    }

    /// A guest's install root names a guest's installation, the kind whose
    /// entries act in its own panes alone, spelled as the peer contract
    /// spells it for the host's build that takes them out; a helper root,
    /// and a folder that only looks alike, name a helper root's.
    #[test]
    fn only_a_guest_s_install_root_names_a_guest_s_installation() {
        use hide_agent_hooks::route;
        use hide_peer_protocol::launch;
        assert_eq!(route::GUEST_INSTALL_PREFIX, launch::HOOKS_INSTALL_PREFIX);
        let state = Path::new("/home/me/state");
        let root = guest_install_root(state, &PeerKey::from_bytes([0xab; 32]));
        assert_eq!(
            install_of_root(&root),
            format!("{}{}", launch::HOOKS_INSTALL_PREFIX, root.display())
        );
        for other in [
            helper_root(Path::new("/home/me")),
            state.join("g").join("abababababababab"),
            state.join("g").join("abababababababab").join("n"),
            state.join("g").join("not-a-key").join("i"),
            state.join("x").join("abababababababab").join("i"),
            PathBuf::from("i"),
        ] {
            assert_eq!(
                install_of_root(&other),
                route::install_of_root(&other),
                "{}",
                other.display()
            );
        }
    }

    #[test]
    fn only_a_marked_home_in_the_temporary_folder_is_a_fixture_home() {
        let own = hide_platform::user_agents::account_home().unwrap();
        let temporary = &temporary_roots(&own)[0];
        let marked = tempfile::tempdir_in(temporary).unwrap();
        std::fs::write(marked.path().join(FIXTURE_HOME_MARKER), "").unwrap();
        let unmarked = tempfile::tempdir_in(temporary).unwrap();
        assert!(fixture_home(marked.path()));
        assert!(!fixture_home(unmarked.path()));
        // The temporary folder itself is never one, marked or not.
        assert!(!fixture_home(temporary));
    }

    /// A fixture HOME's kit has no login agents, so nothing it unloads or
    /// asks reaches the account's real launchd domain.
    #[cfg(unix)]
    #[test]
    fn a_fixture_home_s_kit_never_reaches_launchd() {
        use std::sync::atomic::AtomicBool;
        let marked = tempfile::tempdir_in("/tmp").unwrap();
        std::fs::write(marked.path().join(FIXTURE_HOME_MARKER), "").unwrap();
        let agents = crate::login_agents(marked.path());
        let stop = AtomicBool::new(false);
        assert!(
            !agents
                .is_loaded("dev.withhide.core", marked.path(), &stop)
                .unwrap()
        );
        assert_eq!(
            agents.login(marked.path(), &stop).unwrap_err().kind(),
            std::io::ErrorKind::Unsupported
        );
        agents
            .unload("dev.withhide.core", marked.path(), &stop)
            .unwrap();
    }
}
