//! Bootstrap of short-lived Workspace credentials. This local socket does
//! kernel peer attestation and credential issuance, and the bounded hook
//! reads; other commands use `/ws`.
//!
//! A proven pane descendant is bound to the pane for its lifetime. A
//! process using the pane bootstrap without that proof can use its
//! registered checkout. An outside command instead runs as the local
//! operator or as its selected bot. A guest's folder still routes the
//! local operator through the ordinary checkout bootstrap.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hide_agent_hooks::hook_request::PANE_OPENING;
use hide_agent_hooks::hook_request::install::{self, PaneRequest};
use hide_core::address;
use hide_core::engine::EngineHandle;
use hide_core::recover::lock;
use hide_core::workspace_control::{Caller, Context, Query, checkout_caller_id};
use hide_node::pane_proof::{PaneIdentity, caller_directory, descends_from, process_start};
use hide_node::ssh::RemoteHost;
use hide_node_link::panes::StreamCaller;
use hide_node_link::protocol::Call;
use hide_platform::fs::private;
use serde_json::{Value, json};

use crate::accepting::{CloseOnDrop, accept_until_closed, park_unless_closed};
use crate::core::CoreHandle;
use crate::state_file::new_token;

/// Live capabilities this daemon holds at once: every agent pane holds one
/// for as long as it runs, so the cap sits well above the panes an operator
/// keeps open (missions run past a hundred). A capability is a small entry
/// and, for a local pane, one reference file of about a hundred bytes.
const MAX_CAPABILITIES: usize = 1024;
const CAPABILITY_LIFETIME: Duration = Duration::from_secs(8 * 60 * 60);
pub use hide_node_link::panes::{CHECKOUT_NEXT_ACTION, PANE_NEXT_ACTION};

/// What a bootstrap or credential refusal says to do: an external tool's
/// in its own words, any other as the node words it.
pub fn refusal_next_action(reason: &str) -> &'static str {
    crate::access::next_action(reason)
        .unwrap_or_else(|| hide_node_link::panes::refusal_next_action(reason))
}
const UNCLAIMED_LIFETIME: Duration = Duration::from_secs(30);
const MAX_BOOTSTRAPS: usize = 8;
const BOOTSTRAP_TIMEOUT: Duration = Duration::from_secs(5);

/// How a capability was bound to its caller, and what its validation rechecks.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Binding {
    Pane {
        terminal_id: String,
        shell_pid: i32,
        shell_started: u64,
    },
    Checkout,
    /// A Hide Bot seat's process (PRD Desk 1차, ADR 0066): valid while that
    /// process runs with this start time, whatever its age; its caller id
    /// names its grant (`hide:desk:<grant>`), which the core holds live only
    /// while the seat keeps that process. `pid` is 0 between issue and
    /// bind, which the process's start takes.
    Desk {
        pid: i32,
        started: u64,
    },
    /// An external tool's command (PRD hide-external-control): its key
    /// proved connection `connection` at bootstrap, and every command asks
    /// the core again whether that connection stands and at which level.
    Access {
        connection: String,
    },
}

/// What a Desk command refused for an ended Desk process says to do.
const DESK_NEXT_ACTION: &str = "Restart Hide Bot from its room in Hide";
/// What a seat's command hears once the reference its seat gave it is gone
/// (`workspace_cli::DESK_ENDED`): the seat ended and nothing ran.
pub(crate) const DESK_ENDED_NEXT_ACTION: &str = "This Hide Bot thread's seat ended, and the credential it gave this process with it; nothing ran. The thread's next turn runs in a new seat and can run the command again";
/// What a seat's command hears when the sandbox its agent runs commands in
/// refused the connection to Hide (`workspace_cli::sandbox_refused`): the
/// seat may still run, and the same command outside the sandbox reaches it.
const DESK_SANDBOXED_NEXT_ACTION: &str = "The sandbox this command ran in blocked its connection to Hide (Operation not permitted); nothing ran. Run the same command again outside the sandbox (with escalated permissions); Hide answers that request itself";

/// The words of a seat's `desk_not_running` the CLI gave: the seat ended,
/// or the sandbox blocked the connection (`sandboxed`).
pub(crate) fn desk_ended_next_action(sandboxed: bool) -> &'static str {
    if sandboxed {
        DESK_SANDBOXED_NEXT_ACTION
    } else {
        DESK_ENDED_NEXT_ACTION
    }
}

#[derive(Clone)]
pub struct Capability {
    /// The caller id the core resolves: a pane id, or the encoded checkout
    /// caller (`workspace_control::Caller`) for a checkout-bound capability.
    pub pane_id: String,
    /// The proved caller reference inherited by the running shell.
    caller_alias: String,
    pub context: Context,
    binding: Binding,
    pub one_shot: bool,
    holder: Option<(i32, u64)>,
    created: Instant,
    claimed: bool,
    path: PathBuf,
    remote: Option<RemoteCapability>,
    /// A connection's kind, as the core answered it for this command
    /// ([`Registry::validate`]); `None` for every other caller.
    access_mode: Option<hide_core::access::Mode>,
}

impl Capability {
    /// The kind a connection's command runs as, which the command boundary
    /// judges it by (`server::ScopedRequest::access_need`).
    pub(crate) fn access_mode(&self) -> Option<&hide_core::access::Mode> {
        self.access_mode.as_ref()
    }

    pub(crate) fn is_local(&self) -> bool {
        matches!(&self.binding, Binding::Access { connection } if hide_core::access::is_local(connection))
    }

    /// Whether this caller drives the `file:` pages of its Workspace and the
    /// outside pages it opened (`docs/BROWSER_DISPLAYS.md`, Agent page
    /// commands): an agent or shell in one of the operator's panes, which
    /// reads those files through its own shell already. A bot in any mode,
    /// Desk and a shell bound only to a checkout never do; a bot is bound to
    /// its own connection (`Binding::Access`), never to a pane, so a pane
    /// binding is the whole answer.
    pub(crate) fn drives_file_pages(&self) -> bool {
        matches!(self.binding, Binding::Pane { .. })
    }

    /// Whether this caller is a Hide Bot seat's process, whatever its grant.
    pub(crate) fn is_desk(&self) -> bool {
        matches!(self.binding, Binding::Desk { .. })
    }

    /// The caller id the Workspace command `request` runs under: the proved
    /// one, with the background session the request names
    /// (`workspace_cli::BACKGROUND_SESSION`). Desk and a connection are their
    /// own identity, which no session adds to.
    pub(crate) fn view_caller(&self, request: &Value) -> String {
        let named = request[crate::workspace_cli::BACKGROUND_SESSION].as_str();
        match (&self.binding, named) {
            (Binding::Pane { .. } | Binding::Checkout, Some(session)) => {
                hide_core::workspace_control::background_caller_id(session, &self.pane_id)
            }
            _ => self.pane_id.clone(),
        }
    }

    /// The shell a pane-bound credential was proved against; none for any
    /// other binding.
    fn pane_shell(&self) -> Option<i32> {
        match &self.binding {
            Binding::Pane { shell_pid, .. } => Some(*shell_pid),
            Binding::Checkout | Binding::Desk { .. } | Binding::Access { .. } => None,
        }
    }

    /// The pane a pane-bound credential was proved for, by the name the
    /// pane's own environment has for it (`HIDE_PANE_ID`): a device's pane
    /// knows nothing of its device's name here.
    pub(crate) fn own_pane(&self) -> Option<&str> {
        self.pane_terminal().map(|_| match &self.remote {
            Some(remote) => remote.source_pane_id.as_str(),
            None => self.pane_id.as_str(),
        })
    }

    /// Only a pane-bound credential carries an attested terminal identity.
    pub(crate) fn pane_terminal(&self) -> Option<&str> {
        match &self.binding {
            Binding::Pane { terminal_id, .. } => Some(terminal_id),
            Binding::Checkout | Binding::Desk { .. } | Binding::Access { .. } => None,
        }
    }

    /// Only the reference proved when this capability was issued can be
    /// translated; arbitrary hints still reach the core's conflict check.
    pub(crate) fn canonical_hint(&self, hint: Option<String>) -> Option<String> {
        hint.map(|hint| {
            let qualified = if self.remote.is_some() && !address::is_device_scoped(&hint) {
                address::scoped_pane_id(&self.context.device_id, &hint)
            } else {
                hint.clone()
            };
            if self.pane_terminal().is_some() && qualified == self.caller_alias {
                self.pane_id.clone()
            } else {
                hint
            }
        })
    }

    pub(crate) fn same_identity(&self, other: &Self) -> bool {
        self.context == other.context && self.binding == other.binding
    }

    /// Whether this credential was issued for a pane of `node`, vouched for
    /// over `link`; a local one never was.
    pub fn vouched_by(&self, node: &str, link: &RemoteHost) -> bool {
        self.remote
            .as_ref()
            .is_some_and(|remote| remote.node == node && remote.link.same_link(link))
    }

    /// The refusal for a command whose answer no longer matches this
    /// credential's context: a pane moved or closed, or a checkout that is
    /// no longer registered on its device.
    pub fn changed_refusal(&self) -> (&'static str, &'static str) {
        match self.binding {
            Binding::Pane { .. } => ("pane_changed", PANE_NEXT_ACTION),
            Binding::Checkout => ("checkout_not_registered", CHECKOUT_NEXT_ACTION),
            Binding::Desk { .. } => ("desk_not_running", DESK_NEXT_ACTION),
            Binding::Access { .. } => (
                hide_core::access::Ended::Revoked.reason(),
                crate::access::REVOKED_NEXT_ACTION,
            ),
        }
    }
}

/// A device pane's credential: the node that vouched for the pane and the
/// link it vouched over. It holds only while that link does (B18).
#[derive(Clone)]
struct RemoteCapability {
    node: String,
    link: RemoteHost,
    source_pane_id: String,
}

pub(crate) struct RemoteGrant {
    pub node: String,
    pub link: RemoteHost,
    pub source_pane_id: String,
    pub one_shot: bool,
}

/// How long a device's node may take to re-read a pane for a command.
const PANE_INSPECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The whole local pane proof: three engine reads of up to two seconds each.
const PANE_PROOF_TIMEOUT: Duration = Duration::from_secs(6);

/// What a device's node proved about the process that opened a command's
/// stream (`NodeEvent::StreamOpen`), with the node and link it came over.
pub struct StreamAttestation {
    pub node: String,
    pub link: RemoteHost,
    pub caller: StreamCaller,
    /// Receipt on this core's clock. A delayed handshake or executor job
    /// must not reuse the stream-open proof past a normal inspection budget.
    pub received: Instant,
}

/// The identity of a device credential's pane that a command is checked
/// against: the one its node read when the command's stream opened, when
/// that came over the link that vouched for the credential and names the
/// credential's pane; otherwise the node's answer to `Call::PaneInspect`
/// now, within `timeout`.
fn remote_identity(
    cap: &Capability,
    remote: &RemoteCapability,
    attested: Option<&StreamAttestation>,
    timeout: Duration,
) -> Result<PaneIdentity, &'static str> {
    if let Some(attested) = attested.filter(|attested| {
        cap.vouched_by(&attested.node, &attested.link)
            && attested.caller.pane_id == remote.source_pane_id
            && attested.received.elapsed() < PANE_INSPECT_TIMEOUT
    }) {
        return Ok(attested.caller.identity.clone());
    }
    hide_node_link::call_as(
        &remote.link,
        Call::PaneInspect {
            pane_id: remote.source_pane_id.clone(),
        },
        timeout,
    )
    .map_err(|_| "remote_unavailable")
}

fn pane_binding(identity: PaneIdentity) -> Binding {
    Binding::Pane {
        terminal_id: identity.terminal_id,
        shell_pid: identity.shell_pid,
        shell_started: identity.shell_started,
    }
}

/// A caller turned away because the registry is full: its hooks cannot
/// register it or record its prompts, which the operator otherwise sees only
/// as input not confirmed, so the refusal is logged.
fn note_capability_limit(pane_id: &str, live: usize) {
    hide_core::diagnostic!(json!({
        "component": "pane_auth",
        "kind": "pane_auth.capability_limit",
        "pane_id": pane_id,
        "live": live,
        "limit": MAX_CAPABILITIES,
    }));
}

fn entry_alive(entry: &Capability) -> bool {
    if let Binding::Desk { pid, started } = entry.binding {
        return entry.path.is_file()
            && if pid == 0 {
                entry.created.elapsed() < UNCLAIMED_LIFETIME
            } else {
                process_start(pid) == Some(started)
            };
    }
    if entry.created.elapsed() >= CAPABILITY_LIFETIME
        || (!entry.claimed && entry.created.elapsed() >= UNCLAIMED_LIFETIME)
    {
        return false;
    }
    if let Some(remote) = &entry.remote {
        return remote.link.closed_reason().is_none();
    }
    let shell_alive = match &entry.binding {
        Binding::Pane {
            shell_pid,
            shell_started,
            ..
        } => process_start(*shell_pid) == Some(*shell_started),
        Binding::Checkout | Binding::Desk { .. } | Binding::Access { .. } => true,
    };
    entry.path.is_file()
        && shell_alive
        && entry
            .holder
            .is_none_or(|(pid, born)| process_start(pid) == Some(born))
}

/// A persistent bootstrap from the same caller reuses its live capability. A
/// pane caller is the same pane with the same shell; a checkout caller is any
/// caller bound to the same checkout, whatever nonce its bootstrap carried.
fn same_caller(entry: &Capability, attestation: &Attestation) -> bool {
    entry.context == attestation.context && entry.binding == attestation.binding
}

fn remove_local_reference(entry: &Capability) {
    if entry.remote.is_none() {
        let _ = fs::remove_file(&entry.path);
        let _ = fs::remove_file(entry.path.with_extension("claimed"));
    }
}

pub use hide_agent_hooks::hook_request::{Reference, Route};

pub struct Registry {
    directory: PathBuf,
    entries: Mutex<HashMap<String, Capability>>,
    closed: AtomicBool,
    /// The installation this daemon is, which its own panes name and its
    /// answers confirm (`hide_host::kit::Installation`).
    install: hide_host::kit::Installation,
}

impl Registry {
    pub fn new(state_dir: &Path, install: hide_host::kit::Installation) -> Result<Self, String> {
        let directory = state_dir.join("pane-capabilities");
        if let Ok(metadata) = fs::symlink_metadata(&directory)
            && (!metadata.is_dir() || metadata.file_type().is_symlink())
        {
            return Err("pane capability directory is not a directory".to_owned());
        }
        private::create_dir_all(&directory).map_err(|error| error.to_string())?;
        private::restrict_to_owner(&directory).map_err(|error| error.to_string())?;
        // A daemon restart invalidates every earlier token. Remove the old
        // references before the new daemon accepts a caller.
        for entry in fs::read_dir(&directory).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.file_name().to_string_lossy().ends_with(".json") {
                fs::remove_file(entry.path()).map_err(|error| error.to_string())?;
            }
        }
        Ok(Self {
            directory,
            entries: Mutex::new(HashMap::new()),
            closed: AtomicBool::new(false),
            install,
        })
    }

    pub fn reference_path(&self, nonce: &str) -> Result<PathBuf, &'static str> {
        if nonce.len() != 32 || !nonce.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err("invalid_nonce");
        }
        Ok(self.directory.join(format!("{nonce}.json")))
    }

    pub fn issue(
        &self,
        attestation: &Attestation,
        nonce: &str,
        port: u16,
        holder: Option<(i32, u64)>,
    ) -> Result<(PathBuf, bool), &'static str> {
        self.issue_with_token(attestation, nonce, port, holder)
            .map(|(path, new, _)| (path, new))
    }

    fn issue_with_token(
        &self,
        attestation: &Attestation,
        nonce: &str,
        port: u16,
        holder: Option<(i32, u64)>,
    ) -> Result<(PathBuf, bool, String), &'static str> {
        let path = self.reference_path(nonce)?;
        let mut entries = lock(&self.entries);
        if self.closed.load(Ordering::SeqCst) {
            return Err("hide_unavailable");
        }
        entries.retain(|_, entry| {
            let alive = entry_alive(entry);
            if !alive {
                remove_local_reference(entry);
            }
            alive
        });
        if holder.is_none()
            && let Some((token, existing)) = entries.iter().find(|(_, entry)| {
                !entry.one_shot && entry.remote.is_none() && same_caller(entry, attestation)
            })
        {
            return Ok((existing.path.clone(), false, token.clone()));
        }
        if entries.len() >= MAX_CAPABILITIES {
            note_capability_limit(&attestation.pane_id, entries.len());
            return Err("capability_limit");
        }
        let token = new_token();
        let mut file = private::create_new_file(&path).map_err(|_| "reference_unavailable")?;
        let bytes = serde_json::to_vec(&Reference {
            token: token.clone(),
            route: Route::Daemon {
                port,
                origin_port: port,
            },
        })
        .map_err(|_| "reference_unavailable")?;
        // Not flushed to disk: the reference lives no longer than the token
        // it names, which no restart keeps, and only this machine reads it.
        if file.write_all(&bytes).is_err() {
            let _ = fs::remove_file(&path);
            return Err("reference_unavailable");
        }
        entries.insert(
            token.clone(),
            Capability {
                pane_id: attestation.pane_id.clone(),
                caller_alias: attestation.pane_id.clone(),
                context: attestation.context.clone(),
                binding: attestation.binding.clone(),
                one_shot: holder.is_some(),
                holder,
                created: Instant::now(),
                claimed: false,
                path: path.clone(),
                remote: None,
                access_mode: None,
            },
        );
        Ok((path, true, token))
    }

    pub(crate) fn issue_remote(
        &self,
        attestation: &Attestation,
        grant: RemoteGrant,
    ) -> Result<(String, bool), &'static str> {
        let mut entries = lock(&self.entries);
        if self.closed.load(Ordering::SeqCst) || grant.link.closed_reason().is_some() {
            return Err("hide_unavailable");
        }
        entries.retain(|_, entry| {
            let alive = entry_alive(entry);
            if !alive {
                remove_local_reference(entry);
            }
            alive
        });
        if !grant.one_shot
            && let Some((token, _)) = entries.iter().find(|(_, entry)| {
                !entry.one_shot
                    && same_caller(entry, attestation)
                    && entry.vouched_by(&grant.node, &grant.link)
            })
        {
            return Ok((token.clone(), false));
        }
        if entries.len() >= MAX_CAPABILITIES {
            note_capability_limit(&attestation.pane_id, entries.len());
            return Err("capability_limit");
        }
        let token = new_token();
        entries.insert(
            token.clone(),
            Capability {
                pane_id: attestation.pane_id.clone(),
                caller_alias: attestation.pane_id.clone(),
                context: attestation.context.clone(),
                binding: attestation.binding.clone(),
                one_shot: grant.one_shot,
                holder: None,
                created: Instant::now(),
                claimed: false,
                path: PathBuf::new(),
                remote: Some(RemoteCapability {
                    node: grant.node,
                    link: grant.link,
                    source_pane_id: grant.source_pane_id,
                }),
                access_mode: None,
            },
        );
        Ok((token, true))
    }

    /// Issues the capability of the seat's process that starts under
    /// `grant`, acting as `context` (Hide's `hide:desk`) with the caller id
    /// `hide:desk:<grant>`; it holds only for the start until
    /// [`Registry::bind_desk`] names the process.
    pub fn issue_desk(
        &self,
        grant: u64,
        nonce: &str,
        port: u16,
        context: Context,
    ) -> Result<PathBuf, &'static str> {
        let attestation = Attestation {
            pane_id: hide_core::workspace_control::desk_caller_id(grant),
            context,
            binding: Binding::Desk { pid: 0, started: 0 },
        };
        self.issue_with_token(&attestation, nonce, port, Some((0, 0)))
            .map(|(path, _, _)| path)
    }

    /// Binds the Desk capability at `path` to the process that started.
    pub fn bind_desk(&self, path: &Path, pid: i32, started: u64) -> Result<(), &'static str> {
        let mut entries = lock(&self.entries);
        let entry = entries
            .values_mut()
            .find(|entry| {
                entry.path == path && matches!(entry.binding, Binding::Desk { pid: 0, .. })
            })
            .ok_or("credential_expired")?;
        entry.binding = Binding::Desk { pid, started };
        // Issued as a one-shot holder so no other caller's capability is
        // reused for it; bound, it serves every command the process runs.
        entry.holder = None;
        entry.one_shot = false;
        entry.claimed = true;
        Ok(())
    }

    /// The token and reference of the Hide Bot seat a hook in `peer` runs
    /// under: `named`, the reference its seat's process was handed
    /// (`HIDE_CAP_REF`), names a live seat capability, and the kernel says
    /// `peer` is that process or descends from it, as a pane's caller
    /// descends from the pane's shell ([`caller_in_pane`]). None for any
    /// other caller, which then proves itself as before.
    pub(crate) fn seat_caller(&self, named: &str, peer: i32) -> Option<(String, PathBuf)> {
        let cap = self.get(named)?;
        let Binding::Desk { pid, .. } = cap.binding else {
            return None;
        };
        (pid != 0 && descends_from(peer, pid)).then(|| (named.to_owned(), cap.path))
    }

    /// Ends the Desk capability at `path`.
    pub fn revoke_desk(&self, path: &Path) {
        {
            let mut entries = lock(&self.entries);
            entries.retain(|_, entry| {
                let desk = entry.path == path && matches!(entry.binding, Binding::Desk { .. });
                if desk {
                    remove_local_reference(entry);
                }
                !desk
            });
        }
    }

    pub fn get(&self, token: &str) -> Option<Capability> {
        let mut entries = lock(&self.entries);
        if self.closed.load(Ordering::SeqCst) {
            return None;
        }
        let cap = entries.get(token)?.clone();
        if !entry_alive(&cap) {
            entries.remove(token);
            remove_local_reference(&cap);
            return None;
        }
        Some(cap)
    }

    pub fn revoke(&self, token: &str) {
        let mut entries = lock(&self.entries);
        if let Some(entry) = entries.remove(token) {
            remove_local_reference(&entry);
        }
    }

    /// Revokes `token` when `node` vouched for it over `link`; a node can
    /// withdraw only what it vouched for.
    /// The credential `token` names, when `node` vouched for it over `link`:
    /// a command a device's node relays runs only on a credential that same
    /// node vouched for over that same connection (PRD core-host-node B18).
    pub fn vouched(&self, token: &str, node: &str, link: &RemoteHost) -> Option<Capability> {
        self.get(token)
            .filter(|capability| capability.vouched_by(node, link))
    }

    /// A hook's named token constrains a fresh proof only while it exists.
    /// An extant token must belong to this node and this very connection.
    pub(crate) fn hook_reference(
        &self,
        token: &str,
        node: &str,
        link: &RemoteHost,
        request_id: &str,
    ) -> Result<Option<Capability>, &'static str> {
        let Some(cap) = self.get(token) else {
            hide_core::diagnostic!(json!({
                "component": "node_panes",
                "kind": "hook.reference_missing",
                "node": node,
                "request_id": request_id,
            }));
            return Ok(None);
        };
        if !cap.vouched_by(node, link) {
            return Err("credential_expired");
        }
        Ok(Some(cap))
    }

    pub fn revoke_vouched(&self, node: &str, link: &RemoteHost, token: &str) {
        let mut entries = lock(&self.entries);
        if entries
            .get(token)
            .is_some_and(|entry| entry.vouched_by(node, link))
        {
            entries.remove(token);
        }
    }

    /// Whether a command claimed `token`, while the registry holds it.
    #[cfg(test)]
    pub(crate) fn claimed(&self, token: &str) -> Option<bool> {
        lock(&self.entries).get(token).map(|entry| entry.claimed)
    }

    pub fn claim(&self, token: &str) -> Result<(), &'static str> {
        let mut entries = lock(&self.entries);
        let entry = entries.get_mut(token).ok_or("credential_expired")?;
        if !entry_alive(entry) {
            let stale = entries.remove(token).expect("entry exists");
            remove_local_reference(&stale);
            return Err("credential_expired");
        }
        entry.claimed = true;
        Ok(())
    }

    /// Checks `token` for one command. A device credential's pane is read
    /// as `attested` says when that holds for it ([`remote_identity`]).
    pub fn validate(
        &self,
        token: &str,
        engine: Option<&EngineHandle>,
        core: &CoreHandle,
        attested: Option<&StreamAttestation>,
    ) -> Result<Capability, &'static str> {
        let mut cap = self.get(token).ok_or("credential_expired")?;
        // The Desk process is proved by its pid and start time, which `get`
        // checked; the core answers whether a seat still holds its grant
        // (D-06), asked outside the registry's lock.
        if matches!(cap.binding, Binding::Desk { .. }) {
            let live = match hide_core::workspace_control::Caller::parse(&cap.pane_id) {
                hide_core::workspace_control::Caller::Desk { grant } => {
                    core.desk_grant_live(&cap.context.device_id, grant)
                }
                _ => false,
            };
            return if live {
                Ok(cap)
            } else {
                Err("desk_not_running")
            };
        }
        // A connection is asked again for each command, so a disconnect, a
        // deleted bot or Hide Bot switched off holds from the next one (PRD
        // hide-external-control B12, B13; PRD external-connections B27-B30).
        if cap.is_local() {
            return Ok(cap);
        }
        if let Binding::Access { connection } = &cap.binding {
            return match core.access(hide_core::access::Call::Check {
                id: connection.clone(),
            }) {
                Ok(answer) => {
                    cap.access_mode = serde_json::from_value(answer["mode"].clone()).ok();
                    if cap.access_mode.is_some() {
                        Ok(cap)
                    } else {
                        Err("access_unavailable")
                    }
                }
                Err(reason) => {
                    self.revoke(token);
                    crate::access::note("access.credential_refused", Some(connection), &reason);
                    Err(crate::access::static_reason(&reason))
                }
            };
        }
        if cap.binding == Binding::Checkout {
            // Only registration and connection are rechecked: the checkout
            // must still resolve, on the same device, to the same context.
            let outcome =
                match core.workspace_query(&cap.context.device_id, &cap.pane_id, Query::Info) {
                    Ok(actual) if actual.context == cap.context => return Ok(cap),
                    Ok(_) => "checkout_not_registered",
                    Err(refusal) => refusal.reason,
                };
            self.revoke(token);
            note_checkout_capability(
                "checkout_capability.refused",
                "validate",
                None,
                Some(!cap.one_shot),
                Some(&cap.context),
                Some(outcome),
                None,
            );
            return Err(outcome);
        }
        let actual = if let Some(remote) = &cap.remote {
            let binding = pane_binding(remote_identity(
                &cap,
                remote,
                attested,
                PANE_INSPECT_TIMEOUT,
            )?);
            // A pane that changed is refused before the core is asked, as
            // the question guard does.
            if binding != cap.binding {
                self.revoke(token);
                return Err("pane_changed");
            }
            let (pane_id, context) =
                match core.workspace_query(&cap.context.device_id, &cap.pane_id, Query::Info) {
                    Ok(actual) => (cap.pane_id.clone(), actual.context),
                    Err(_) => {
                        let current = core
                            .device_engine(&cap.context.device_id)
                            .map_err(|_| "remote_unavailable")?
                            .ok_or("pane_not_connected")?
                            .current_pane(
                                &remote.source_pane_id,
                                Instant::now() + PANE_INSPECT_TIMEOUT,
                            )?;
                        let pane = address::scoped_pane_id(&cap.context.device_id, &current);
                        let context = core
                            .workspace_query(&cap.context.device_id, &pane, Query::Info)
                            .map_err(|_| "pane_not_connected")?
                            .context;
                        (pane, context)
                    }
                };
            Attestation {
                pane_id,
                context,
                binding,
            }
        } else {
            let engine = engine.ok_or("pane_unavailable")?;
            inspect_pane(&cap.pane_id, engine, core).inspect_err(|_| self.revoke(token))?
        };
        if actual.context != cap.context || actual.binding != cap.binding {
            self.revoke(token);
            return Err("pane_changed");
        }
        if actual.pane_id != cap.pane_id {
            let mut entries = lock(&self.entries);
            let stored = entries.get_mut(token).ok_or("credential_expired")?;
            if !stored.same_identity(&cap) {
                return Err("pane_changed");
            }
            stored.pane_id.clone_from(&actual.pane_id);
            cap.pane_id = actual.pane_id;
        }
        Ok(cap)
    }

    /// Revokes every credential `node` vouched for over `link`, at once,
    /// when the link ends (B18).
    pub fn revoke_link(&self, node: &str, link: &RemoteHost) {
        {
            let mut entries = lock(&self.entries);
            entries.retain(|_, entry| !entry.vouched_by(node, link));
        }
    }

    pub fn revoke_all(&self) {
        {
            let mut entries = lock(&self.entries);
            self.closed.store(true, Ordering::SeqCst);
            for entry in entries.values() {
                remove_local_reference(entry);
            }
            entries.clear();
        }
    }

    /// Drops expired entries, and checkout-bound entries whose checkout no
    /// longer resolves on its device, so an unregistered project stops
    /// counting against the 64-reference cap before its lifetime ends.
    /// The core is asked with the lock released, so a bootstrap or a
    /// validation never waits behind the sweep's round trips.
    pub fn sweep(&self, core: &CoreHandle) {
        let checkouts: Vec<(String, String, String, Context)> = lock(&self.entries)
            .iter()
            .filter(|(_, entry)| entry.binding == Binding::Checkout && entry_alive(entry))
            .map(|(token, entry)| {
                (
                    token.clone(),
                    entry.context.device_id.clone(),
                    entry.pane_id.clone(),
                    entry.context.clone(),
                )
            })
            .collect();
        let gone: HashMap<String, &'static str> = checkouts
            .into_iter()
            .filter_map(|(token, device_id, caller_id, context)| {
                match core.workspace_query(&device_id, &caller_id, Query::Info) {
                    Ok(actual) if actual.context == context => None,
                    Ok(_) => Some((token, "checkout_not_registered")),
                    Err(refusal) => Some((token, refusal.reason)),
                }
            })
            .collect();
        {
            let mut entries = lock(&self.entries);
            entries.retain(|token, entry| {
                let mut alive = entry_alive(entry);
                if let (true, Some(reason)) = (alive, gone.get(token)) {
                    note_checkout_capability(
                        "checkout_capability.refused",
                        "sweep",
                        None,
                        Some(!entry.one_shot),
                        Some(&entry.context),
                        Some(reason),
                        None,
                    );
                    alive = false;
                }
                if !alive {
                    remove_local_reference(entry);
                }
                alive
            });
        }
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        self.revoke_all();
    }
}

/// Whether `peer` runs in a pane another machine's node holds on this
/// account: the device folder was this machine's own node's until the two
/// were split, and the paired machine's node took it over with its panes
/// (`hide_kit::layout::HelperGuest::panes`, PRD device-connect-iroh D-46).
/// One small read for a caller this core does not place, and the folder's
/// records only on a machine that was split.
fn guests_pane(peer: i32) -> bool {
    hide_platform::host::home_dir().is_ok_and(|home| guests_pane_in(&home, peer))
}

fn guests_pane_in(home: &Path, peer: i32) -> bool {
    let folder = hide_kit::layout::device_node_state(home);
    if hide_kit::layout::HelperGuest::read(&folder).is_none_or(|taken| taken.panes.is_none()) {
        return false;
    }
    hide_kit::panes::live_holders(&folder)
        .into_iter()
        .filter_map(|holder| i32::try_from(holder).ok())
        .any(|holder| peer == holder || hide_host::pane_peer::descends_from(peer, holder))
}

/// Whether the guest under the connection key `key` is the one whose node
/// took over this account's device folder at a split (D-46). That node
/// answers under the name of the installation the folder's panes carry,
/// this machine's own, and under no name of the guest's.
fn split_guest(key: &str) -> bool {
    hide_platform::host::home_dir().is_ok_and(|home| split_guest_in(&home, key))
}

fn split_guest_in(home: &Path, key: &str) -> bool {
    hide_kit::layout::HelperGuest::read(&hide_kit::layout::device_node_state(home))
        .is_some_and(|taken| taken.panes.is_some() && taken.key == key)
}

#[derive(Clone, Debug)]
pub struct Attestation {
    pane_id: String,
    context: Context,
    binding: Binding,
}

#[cfg(test)]
impl Attestation {
    /// What a bootstrap proves for a caller in `pane_id` whose shell is
    /// `shell_pid`, for a test that issues the credential itself.
    pub(crate) fn pane(pane_id: &str, context: Context, shell_pid: i32) -> Self {
        Self {
            pane_id: pane_id.to_owned(),
            context,
            binding: Binding::Pane {
                terminal_id: "terminal".to_owned(),
                shell_pid,
                shell_started: process_start(shell_pid).expect("a running shell"),
            },
        }
    }
}

/// The pane `peer` speaks for by the kernel's word: the one it names and
/// runs in, or, for a caller under an agent's shared background process,
/// which runs in none, the one that shows the conversation it names
/// (`hide_host::shared_process`). A pane such a caller names is not read: it
/// is of the environment the shared process started with.
fn attest_pane(
    peer: i32,
    request: &PaneRequest,
    engine: Option<&EngineHandle>,
    core: &CoreHandle,
) -> Result<Attestation, &'static str> {
    let named = if request.pane_id.is_empty() {
        Err("pane_not_connected")
    } else {
        match engine {
            Some(engine) => attest_local(peer, &request.pane_id, engine, core),
            None => Err("pane_unavailable"),
        }
    };
    hide_host::shared_process::place(
        hide_host::shared_process::Node {
            home: core.home(),
            state: Some(core.state_dir()),
            panes: || hide_kit::panes::running_panes(core.state_dir()),
            note: |_: &Attestation, shown: &hide_kit::panes::Shown| {
                hide_kit::panes::note_shown(core.state_dir(), &request.pane_id, shown)
            },
        },
        peer,
        request.session.as_deref(),
        named,
        |attestation| match &attestation.binding {
            Binding::Pane { shell_pid, .. } => Some(*shell_pid),
            _ => None,
        },
        |pane| inspect_pane(&pane, engine.ok_or("pane_unavailable")?, core),
    )
}

/// The bootstrap's attestation: a request ([`PaneRequest`]) has no authority
/// until the kernel peer PID is shown to speak for a pane ([`attest_pane`]),
/// or, failing that, to have its working directory
/// inside a registered checkout. The pane path runs unchanged first; any
/// pane failure, including an engine hided never had, hands the caller
/// to the checkout fallback, whose reason is the bootstrap's answer when it
/// fails too. Returns the pane reason alongside a checkout-bound attestation.
// Only the Unix bootstrap socket serves it (`serve`); its tests run everywhere.
#[cfg_attr(not(unix), allow(dead_code))]
fn attest_bootstrap(
    peer: i32,
    request: &PaneRequest,
    engine: Option<&EngineHandle>,
    core: &CoreHandle,
    own: Option<&str>,
    guests_pane: &dyn Fn(i32) -> bool,
) -> Result<(Attestation, Option<&'static str>), Refused> {
    // The encoded checkout and tool callers are hided's own keys for the
    // core; a request never names one, whatever the engine's pane namespace
    // holds in the future.
    if matches!(
        Caller::parse(&request.pane_id),
        Caller::Checkout { .. } | Caller::Access { .. } | Caller::Background { .. }
    ) {
        return Err("invalid_request".into());
    }
    install::refuse_other(request, own)?;
    let pane = attest_pane(peer, request, engine, core);
    // A pane of the Herdr save that is not moved yet is no pane of this
    // core's, and its caller is not handed to its checkout either: it runs
    // in Herdr, beside the engine (PRD engine-bundle-4-herdr-removal D-7,
    // B10).
    if pane.is_err()
        && hide_core::herdr_import::holds(
            &hide_kit::layout::engine_dir(core.state_dir()),
            &request.pane_id,
        )
    {
        hide_core::diagnostic!(json!({
            "component": "pane_auth",
            "kind": "pane_auth.pane_not_moved",
            "pane_id": request.pane_id,
        }));
        return Err("pane_not_moved".into());
    }
    // A caller in a pane another machine's node holds here is that node's
    // to answer, though the pane names this installation: the node took
    // over the folder this machine's own node ran in before the two were
    // split (PRD device-connect-iroh D-46). Bound by its folder here, its
    // hook reports and its `hide` would reach this core, which does not
    // run its session; refused as another installation's, the caller asks
    // the node's bridge next (`hook_request::install`).
    if pane.is_err() && guests_pane(peer) {
        return Err(install::OTHER_INSTALL.into());
    }
    match pane {
        Ok(attestation) => Ok((attestation, None)),
        // Its conversation is about to have a pane, so its folder binds it to
        // nothing: it asks again.
        Err(PANE_OPENING) => Err(PANE_OPENING.into()),
        Err(pane_reason) => {
            // A caller in no pane of this core's is proved by its folder,
            // and the folder may be a guest's: then this daemon answers
            // whose it is and binds nothing (PRD device-connect-iroh D-55).
            // The guest a split left this account's device folder to has
            // no node here that answers its own `hide`: its node answers
            // as this installation (D-46), so the call is refused as
            // another installation's and this `hide` asks that node's
            // bridge, as the folder's panes do.
            if let Some(key) = folder_guest(peer, core) {
                return Err(if split_guest(&key) {
                    install::OTHER_INSTALL.into()
                } else {
                    Refused::HandedTo(guest_install(&key))
                });
            }
            attest_checkout(peer, &request.nonce, core)
                .map(|attestation| (attestation, Some(pane_reason)))
                .inspect_err(|reason| {
                    note_checkout_capability(
                        "checkout_capability.refused",
                        "bootstrap",
                        Some(peer),
                        Some(!request.one_shot),
                        None,
                        Some(reason),
                        Some(pane_reason),
                    );
                })
                .map_err(Refused::from)
        }
    }
}

/// Why a bootstrap got no reference.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    Reason(&'static str),
    /// The caller's folder is the work of the guest whose installation this
    /// names ([`launch::install_name`]): that installation's own `hide`
    /// takes the call (D-55).
    HandedTo(String),
}

impl From<&'static str> for Refused {
    fn from(reason: &'static str) -> Self {
        Self::Reason(reason)
    }
}

impl Refused {
    /// The reason on the wire.
    fn reason(&self) -> &'static str {
        match self {
            Self::Reason(reason) => reason,
            Self::HandedTo(_) => HANDED_TO,
        }
    }
}

/// The bootstrap answer's reason when the caller's folder is a guest's; the
/// answer then carries `handed_to` with that guest's installation.
pub const HANDED_TO: &str = "handed_to";

/// The connection key of the guest that answers for the folder `peer` runs
/// in, when the core says the folder is one guest's (`Core::folder_call`).
fn folder_guest(peer: i32, core: &CoreHandle) -> Option<String> {
    let folder = caller_directory(peer).ok()?;
    match core.folder_call(&folder) {
        hide_core::guest_panes::FolderCall::Guest { key } => Some(key),
        hide_core::guest_panes::FolderCall::Host => None,
    }
}

/// The installation of the guest under the connection key `key`, by the
/// name its own `hide` is found under ([`launch::install_name`]).
fn guest_install(key: &str) -> String {
    let short: String = key
        .chars()
        .take(hide_peer::protocol::key::SHORT_KEY_CHARS)
        .collect();
    hide_peer::protocol::launch::install_name(&short)
}

/// Binds an external tool's command to the connection its key proves (PRD
/// hide-external-control B18): the core compares the key's hash and names
/// the connection, and the folder the command runs in gives its Workspace
/// commands a checkout when one is registered there (D-28). The tool names
/// that folder itself (`named`), since Windows reports no other process's
/// working folder; its word gives it nothing a `cd` would not, because the
/// key, not the folder, is what proves the tool. Without one the kernel's
/// answer is read, and a folder no checkout holds, or none at all, leaves
/// the tool its connection alone.
pub(crate) fn attest_access(
    peer: i32,
    key_sha256: Option<String>,
    named: Option<&str>,
    core: &CoreHandle,
) -> Result<Attestation, String> {
    let connection = match key_sha256 {
        Some(key_sha256) => core.access(hide_core::access::Call::Prove {
            key_sha256,
            road: hide_core::access::KeyRoad::Local,
        })?["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or("access_unavailable")?
            .to_owned(),
        None => hide_core::access::LOCAL.to_owned(),
    };
    if hide_core::access::is_local(&connection)
        && (guests_pane(peer) || folder_guest(peer, core).is_some())
    {
        // The regular bootstrap owns both a direct handoff and the
        // bridge left by a moved core. Never issue a host credential.
        return Err(install::OTHER_INSTALL.to_owned());
    }
    let node = core.node();
    let folder = match named {
        Some(named) => hide_platform::fs::identity::canonical(Path::new(named))
            .ok()
            .and_then(|folder| hide_platform::path::to_wire(&folder).ok()),
        None => caller_directory(peer).ok(),
    };
    let caller_id = hide_core::workspace_control::access_caller_id(&connection, folder.as_deref());
    let context = folder
        .and_then(|_| {
            core.workspace_query(node.as_str(), &caller_id, Query::Info)
                .ok()
                .map(|answer| answer.context)
        })
        .unwrap_or_else(|| hide_core::access::access_context(node.as_str(), &connection));
    Ok(Attestation {
        pane_id: caller_id,
        context,
        binding: Binding::Access { connection },
    })
}

/// Issues an external tool's one-shot credential for the command `holder`
/// runs: a tool keeps no reference between commands, so each command
/// proves its key again.
pub(crate) fn issue_access(
    registry: &Registry,
    attestation: &Attestation,
    nonce: &str,
    port: u16,
    holder: (i32, u64),
) -> Result<PathBuf, &'static str> {
    registry
        .issue_with_token(attestation, nonce, port, Some(holder))
        .map(|(path, _, _)| path)
}

/// Binds a local caller that is not a pane descendant to the registered,
/// connected checkout holding its working directory. The directory comes
/// from the kernel for the peer pid; the request supplies nothing but the
/// nonce, which becomes the capability's key in the core's caller id.
pub fn attest_checkout(
    peer: i32,
    nonce: &str,
    core: &CoreHandle,
) -> Result<Attestation, &'static str> {
    if nonce.len() != 32 || !nonce.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid_nonce");
    }
    let path = caller_directory(peer)?;
    let caller_id = checkout_caller_id(nonce, &path);
    let context = core
        .workspace_query(core.node().as_str(), &caller_id, Query::Info)
        .map_err(|refusal| refusal.reason)?
        .context;
    Ok(Attestation {
        pane_id: caller_id,
        context,
        binding: Binding::Checkout,
    })
}

/// One record per checkout-bound issuance or refusal, in the core's Logs
/// file. It names the device, checkout and peer pid, never the caller's
/// path, pane id, or reference bytes.
/// Whether `hook` is an agent's status report from a hook that named its
/// pane: the one hook request logged when its pane is not proved or it is
/// refused before the core, so each hook event adds at most one line.
fn status_from_pane(
    request: &PaneRequest,
    hook: &hide_agent_hooks::hook_request::HookRequest,
) -> bool {
    !request.pane_id.is_empty()
        && matches!(
            hook.command,
            hide_node_link::panes::HookCommand::Status { .. }
        )
}

fn note_checkout_capability(
    kind: &str,
    stage: &str,
    peer: Option<i32>,
    persistent: Option<bool>,
    context: Option<&Context>,
    reason: Option<&str>,
    pane_reason: Option<&str>,
) {
    hide_core::diagnostic!(json!({
        "component": "pane_auth",
        "kind": kind,
        "stage": stage,
        "peer_pid": peer,
        "persistent": persistent,
        "device_id": context.map(|context| context.device_id.as_str()),
        "checkout_id": context.map(|context| context.checkout_id.as_str()),
        "reason": reason,
        "pane_reason": pane_reason,
    }));
}

pub fn attest_remote(
    core: &CoreHandle,
    device_id: &str,
    source_pane_id: &str,
    identity: &PaneIdentity,
) -> Result<Attestation, &'static str> {
    if device_id.is_empty() || source_pane_id.is_empty() || source_pane_id.len() > 256 {
        return Err("invalid_request");
    }
    let mut pane_id = address::scoped_pane_id(device_id, source_pane_id);
    let context = match core.workspace_query(device_id, &pane_id, Query::Info) {
        Ok(actual) => actual.context,
        Err(_) => {
            let current = core
                .device_engine(device_id)
                .map_err(|_| "remote_unavailable")?
                .ok_or("pane_not_connected")?
                .current_pane(source_pane_id, Instant::now() + PANE_INSPECT_TIMEOUT)?;
            pane_id = address::scoped_pane_id(device_id, &current);
            core.workspace_query(device_id, &pane_id, Query::Info)
                .map_err(|_| "pane_not_connected")?
                .context
        }
    };
    Ok(Attestation {
        pane_id: address::scoped_pane_id(device_id, source_pane_id),
        context,
        binding: Binding::Pane {
            terminal_id: identity.terminal_id.clone(),
            shell_pid: identity.shell_pid,
            shell_started: identity.shell_started,
        },
    })
}

/// Binds a caller on the screen machine that is in no pane to the
/// registered, connected checkout of `node` holding `path`, its working
/// directory as that node's kernel read it (PRD core-host-node-remote-core
/// D-10). Only `node`'s own checkouts are looked at, so a node can never
/// vouch for a caller in another machine's checkout.
pub fn attest_remote_checkout(
    core: &CoreHandle,
    node: &str,
    nonce: &str,
    path: &str,
) -> Result<Attestation, &'static str> {
    if nonce.len() != 32 || !nonce.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid_nonce");
    }
    if node.is_empty() || !hide_platform::path::is_wire_absolute(path) || path.len() > 4096 {
        return Err("invalid_request");
    }
    let caller_id = checkout_caller_id(nonce, path);
    let context = core
        .workspace_query(node, &caller_id, Query::Info)
        .map_err(|refusal| refusal.reason)?
        .context;
    if context.device_id != node {
        return Err("checkout_not_registered");
    }
    Ok(Attestation {
        pane_id: caller_id,
        context,
        binding: Binding::Checkout,
    })
}

pub fn attest_local(
    peer: i32,
    pane_id: &str,
    engine: &EngineHandle,
    core: &CoreHandle,
) -> Result<Attestation, &'static str> {
    let mut attestation = inspect_pane(pane_id, engine, core)?;
    caller_in_pane(peer, &attestation.binding)?;
    // Preserve only the caller reference just proved, so inherited CLI
    // hints can be normalized after validation resolves its current route.
    attestation.pane_id = pane_id.to_owned();
    Ok(attestation)
}

/// Proves the pane an inherited caller reference names now: its engine says
/// whose pane it is and which shell runs there, asked without the core's
/// owner thread, and the kernel says when that shell started.
fn inspect_pane(
    pane_id: &str,
    engine: &EngineHandle,
    core: &CoreHandle,
) -> Result<Attestation, &'static str> {
    let proof = engine.pane_identity(pane_id, Instant::now() + PANE_PROOF_TIMEOUT)?;
    let binding = proved_shell(&proof)?;
    let context = core
        .workspace_query(core.node().as_str(), &proof.pane_id, Query::Info)
        .map_err(|_| "pane_not_connected")?;
    Ok(Attestation {
        pane_id: proof.pane_id,
        context: context.context,
        binding,
    })
}

/// The pane's shell as the system knows it now, bound by its start time. The
/// core's own engine names when the shell started, from the pane's record
/// (PRD engine-bundle-3-core-owns D-9): a pid the system has given another
/// process since is not that pane's shell, and is refused `pane_changed`.
fn proved_shell(proof: &hide_core::engine::PaneProof) -> Result<Binding, &'static str> {
    let shell_started = process_start(proof.shell_pid).ok_or("pane_unavailable")?;
    if proof
        .shell_started
        .is_some_and(|recorded| recorded != shell_started)
    {
        return Err("pane_changed");
    }
    Ok(Binding::Pane {
        terminal_id: proof.terminal_id.clone(),
        shell_pid: proof.shell_pid,
        shell_started,
    })
}

/// Whether the process `peer` runs in the pane `binding` proves: it is the
/// pane's shell or descends from it, however deep (an agent the shell runs,
/// and a `hide` command that agent runs), the way a Herdr pane's caller was
/// found.
fn caller_in_pane(peer: i32, binding: &Binding) -> Result<(), &'static str> {
    let Binding::Pane { shell_pid, .. } = binding else {
        return Err("pane_unavailable");
    };
    if descends_from(peer, *shell_pid) {
        Ok(())
    } else {
        Err("caller_not_in_pane")
    }
}

pub use hide_node::pane_proof::{
    BootstrapListener, bootstrap_socket_path, bootstrap_socket_record,
};

/// Binds the bootstrap socket on this machine and records it in `state_dir`.
pub fn bind(state_dir: &Path) -> Result<(BootstrapListener, PathBuf), String> {
    hide_node::pane_proof::bind(state_dir, new_token)
}

/// What the bootstrap socket answers with.
pub struct Answering {
    pub registry: Arc<Registry>,
    pub core: Arc<CoreHandle>,
    pub engine: Option<EngineHandle>,
    pub port: u16,
    /// What shows this machine's pages, which a hook's Workspace probe (`WorkspaceInfo`)
    /// is told of (`crate::server::Screens`).
    pub screens: crate::server::Screens,
    /// What `hide device` asks about pairing (`crate::pairing`).
    pub pairing: Arc<crate::pairing::Pairing>,
    /// What `hide phone` asks (`crate::mobile::command`).
    pub mobile: Arc<crate::mobile::Mobile>,
    /// What the listener's accept thread does, for `/health`.
    pub health: Arc<crate::accepting::ListenerHealth>,
}

/// Answers bootstrap requests until `shutdown`. The listener accepts on a
/// thread of its own, because an accept blocks; a failed accept is tried
/// again (`crate::accepting`), and the closer frees the thread when the
/// daemon stops.
pub async fn serve(
    listener: BootstrapListener,
    answering: Answering,
    shutdown: crate::ending::Ending,
) {
    use tokio::sync::Semaphore;
    let Answering {
        registry,
        core,
        engine,
        port,
        screens,
        pairing,
        mobile,
        health,
    } = answering;
    let mut closing = CloseOnDrop::new(listener.closer());
    let (accepted, mut arrivals) = tokio::sync::mpsc::channel(MAX_BOOTSTRAPS);
    let accepting = {
        let closed = closing.closed();
        let health = Arc::clone(&health);
        std::thread::Builder::new()
            .name("pane-bootstrap-accept".to_owned())
            .spawn(move || {
                accept_until_closed(
                    || listener.accept(),
                    &accepted,
                    &closed,
                    &health,
                    ("pane_auth", "bootstrap.accept_failed"),
                    |wait| park_unless_closed(wait, &closed),
                );
            })
    };
    match accepting {
        Ok(thread) => closing.wakes(thread.thread().clone()),
        Err(error) => {
            health.stopped();
            note_bootstrap_stopped(&error.to_string());
            return;
        }
    }
    let limit = Arc::new(Semaphore::new(MAX_BOOTSTRAPS));
    let mut sweep = tokio::time::interval(Duration::from_secs(5));
    loop {
        let arrival = tokio::select! {
            arrival = arrivals.recv() => arrival,
            _ = sweep.tick() => {
                let registry = Arc::clone(&registry);
                let core = Arc::clone(&core);
                tokio::task::spawn_blocking(move || registry.sweep(&core));
                continue;
            }
            () = shutdown.ended() => break,
        };
        let Some(stream) = arrival else {
            // The accept thread ended though the listener is open.
            health.stopped();
            note_bootstrap_stopped("the accept thread ended");
            break;
        };
        let Ok(permit) = Arc::clone(&limit).try_acquire_owned() else {
            continue;
        };
        let registry = Arc::clone(&registry);
        let core = Arc::clone(&core);
        let engine = engine.clone();
        let screens = screens.clone();
        let pairing = Arc::clone(&pairing);
        let mobile = Arc::clone(&mobile);
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            answer_bootstrap(
                stream,
                &registry,
                &core,
                engine.as_ref(),
                port,
                &screens,
                Some(Operators {
                    pairing: &pairing,
                    mobile: &mobile,
                    runtime: &runtime,
                }),
            );
        });
    }
}

/// The bootstrap listener stopped for a reason other than the daemon's own
/// stop; panes cannot get a capability until hided restarts, and `/health`
/// says so.
fn note_bootstrap_stopped(message: &str) {
    hide_core::diagnostic!(json!({
        "component": "pane_auth",
        "kind": "bootstrap.stopped",
        "message": message,
    }));
}

/// What answers `hide device` and `hide phone` on the bootstrap socket, and
/// the runtime their asks wait on.
struct Operators<'a> {
    pairing: &'a Arc<crate::pairing::Pairing>,
    mobile: &'a Arc<crate::mobile::Mobile>,
    runtime: &'a tokio::runtime::Handle,
}

/// Reads one bootstrap request from a caller, attests the caller by the pid
/// the system reports for it, and writes the answer.
fn answer_bootstrap(
    mut stream: hide_platform::ipc::LocalStream,
    registry: &Registry,
    core: &CoreHandle,
    engine: Option<&EngineHandle>,
    port: u16,
    screens: &crate::server::Screens,
    operators: Option<Operators<'_>>,
) {
    use std::io::{BufRead, BufReader};
    let Some(peer) = stream
        .peer_pid()
        .ok()
        .and_then(|pid| i32::try_from(pid).ok())
    else {
        return;
    };
    if stream.set_read_timeout(Some(BOOTSTRAP_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(BOOTSTRAP_TIMEOUT)).is_err()
    {
        return;
    }
    let mut line = String::new();
    let read = BufReader::new(&mut stream)
        .take(hide_node_link::panes::HOOK_REQUEST_LIMIT as u64 + 1)
        .read_line(&mut line)
        .map_err(|_| "invalid_request");
    let parsed = read
        .ok()
        .and_then(|_| serde_json::from_str::<PaneRequest>(&line).ok());
    // An external tool's ask is answered in this one exchange (PRD
    // hide-external-control): its join, status or leave, or the one-shot
    // credential a command of it runs on.
    if let Some(request) = &parsed
        && let Some(ask) = &request.access
        && request.device.is_none()
        && request.phone.is_none()
        && line.len() <= 4096
    {
        let relay_room = operators
            .as_ref()
            .and_then(|operators| operators.mobile.relay_room());
        let (answer, issued) = crate::access::answer_bootstrap(
            peer,
            request,
            ask,
            registry,
            (core, engine),
            (port, relay_room.as_deref()),
        );
        let mut answer = answer;
        if answer["ok"] == true {
            install::stamp(
                &mut answer,
                registry.install.answering_as(request.install.as_deref()),
            );
        }
        if writeln!(stream, "{answer}").is_err()
            && let Some(path) = issued
            && let Ok(bytes) = fs::read(path)
            && let Ok(reference) = serde_json::from_slice::<Reference>(&bytes)
        {
            registry.revoke(&reference.token);
        }
        return;
    }
    // What `hide device` asks about pairing (PRD device-connect-iroh B1,
    // B24, B52): answered in this one exchange, and what only the operator
    // may ask is refused to a caller the kernel places in a pane.
    if let Some(request) = &parsed
        && let Some(ask) = &request.device
        && line.len() <= 4096
    {
        let answer = match (
            &operators,
            serde_json::from_value::<crate::pairing::Ask>(ask.clone()),
        ) {
            // The stream itself is what is asked for: once the answer is
            // written it carries a connection to this core, and its
            // admission from then on is the peer transport's (D-27).
            (Some(operators), Ok(crate::pairing::Ask::Carry { over })) => {
                let caller = match crate::access::in_a_pane(peer, request, engine, core) {
                    Ok(true) => crate::pairing::Caller::Pane,
                    Ok(false) => crate::pairing::Caller::Operator,
                    Err(reason) => {
                        let answer = json!({
                            "ok": false, "reason": reason,
                            "next_action": refusal_next_action(reason),
                        });
                        let _ = writeln!(stream, "{answer}");
                        return;
                    }
                };
                match operators
                    .runtime
                    .block_on(operators.pairing.carrier(caller))
                {
                    Ok(peers) => {
                        // A carrier over SSH is answered with its word back:
                        // what tells `carry --ssh` this build runs here.
                        // One with none is a distribution's.
                        let (answer, path) = match over {
                            Some(crate::pairing::CarryOver::Ssh) => (
                                json!({ "ok": true, "over": "ssh" }),
                                hide_peer::protocol::PathKind::Ssh,
                            ),
                            None => (json!({ "ok": true }), hide_peer::protocol::PathKind::Local),
                        };
                        let handed = writeln!(stream, "{answer}").is_ok()
                            && stream.set_read_timeout(None).is_ok()
                            && stream.set_write_timeout(None).is_ok();
                        if handed {
                            peers.transport().pipe().arrived(stream.into(), path);
                        }
                        return;
                    }
                    Err(code) => crate::pairing::refused(code),
                }
            }
            (Some(operators), Ok(ask)) => {
                match crate::access::pairing_caller(peer, request, engine, core) {
                    Ok(caller) => operators
                        .runtime
                        .block_on(operators.pairing.ask(ask, caller)),
                    Err(refused) => refused,
                }
            }
            _ => crate::pairing::refused("invalid_request"),
        };
        let _ = writeln!(stream, "{answer}");
        return;
    }
    // What `hide phone` asks (PRD device-connect-iroh D-70): answered in
    // this one exchange, the caller judged as `hide device`'s is above (a
    // pane is refused a pairing, a bot what its mode does not grant).
    if let Some(request) = &parsed
        && let Some(ask) = &request.phone
        && line.len() <= 4096
    {
        use crate::mobile::command;
        let answer = match (
            &operators,
            serde_json::from_value::<command::Ask>(ask.clone()),
        ) {
            (Some(operators), Ok(ask)) => {
                match crate::access::pairing_caller(peer, request, engine, core) {
                    Ok(caller) => operators
                        .runtime
                        .block_on(operators.mobile.answer_cli(ask, caller)),
                    Err(refused) => refused,
                }
            }
            _ => command::refused("invalid_request"),
        };
        let _ = writeln!(stream, "{answer}");
        return;
    }
    if let Some(request) = &parsed
        && let Some(hook) = &request.hook
    {
        let result = (|| {
            if line.len() > hide_node_link::panes::HOOK_REQUEST_LIMIT {
                return Err("invalid_request");
            }
            if request.one_shot != hook.command.one_shot() || !crate::hook_request::valid(hook) {
                return Err("invalid_request");
            }
            // A hook in a Hide Bot seat names no pane and runs under the
            // seat's process, whose reference it carries: it is that seat,
            // answered as a pane's hook is (ADR 0068). Any other caller
            // proves its pane, else its checkout.
            let seat = request
                .pane_id
                .is_empty()
                .then_some(hook.token.as_deref())
                .flatten()
                .and_then(|named| registry.seat_caller(named, peer));
            let (path, issued_new, token) = match seat {
                // The reference is this daemon's own, already claimed and
                // the seat's for as long as its process runs.
                Some((token, path)) => (path, false, token),
                None => {
                    let (attestation, pane_reason) = attest_bootstrap(
                        peer,
                        request,
                        engine,
                        core,
                        registry.install.answering_as(request.install.as_deref()),
                        &guests_pane,
                    )
                    .map_err(|refused| refused.reason())?;
                    // A hook that named its pane and was bound by its folder
                    // instead reports nothing the core can take: say why the
                    // pane was not proved, once per status report.
                    if let Some(pane_reason) = pane_reason
                        && status_from_pane(request, hook)
                    {
                        hide_core::diagnostic!(json!({
                            "component": "pane_auth", "kind": "hook.pane_unproved",
                            "pane_id": request.pane_id, "peer_pid": peer,
                            "reason": pane_reason,
                        }));
                    }
                    let holder = if request.one_shot {
                        Some((peer, process_start(peer).ok_or("caller_unavailable")?))
                    } else {
                        None
                    };
                    registry.issue_with_token(&attestation, &request.nonce, port, holder)?
                }
            };
            let token = crate::hook_request::Token(registry, token, issued_new);
            let cap = registry.validate(&token.1, engine, core, None)?;
            if let Some(named) = hook.token.as_deref()
                && registry.get(named).is_some()
            {
                let prior = registry.validate(named, engine, core, None)?;
                if !cap.same_identity(&prior) {
                    return Err("pane_changed");
                }
            }
            // An executor's report is taken only from that attempt's
            // executor, as this machine's kernel names the connection's
            // process.
            let executor = match &hook.command {
                hide_node_link::panes::HookCommand::AgentExec { attempt, .. } => Some(
                    hide_agent_hooks::hook_request::executor_process(peer as u32, attempt)?,
                ),
                _ => None,
            };
            // A status report is judged by the processes between the
            // connection's process and the pane's shell
            // (`Engine::hook_session`).
            let lineage = match (&hook.command, cap.pane_shell()) {
                (hide_node_link::panes::HookCommand::Status { .. }, Some(shell)) => {
                    hide_node::pane_proof::lineage(peer, shell)
                }
                _ => None,
            };
            let mut answer =
                crate::hook_request::answer(core, &cap, hook, executor, lineage, screens);
            install::stamp(
                &mut answer,
                registry.install.answering_as(request.install.as_deref()),
            );
            if answer.to_string().len() + 1 > hide_node_link::panes::HOOK_RESPONSE_LIMIT {
                return Err("response_too_large");
            }
            if !request.one_shot && answer["ok"] == true {
                answer["reference"] = json!(
                    hide_platform::path::to_wire(&path).map_err(|_| "reference_unavailable")?
                );
                if answer.to_string().len() + 1 > hide_node_link::panes::HOOK_RESPONSE_LIMIT {
                    return Err("response_too_large");
                }
                Ok((answer, Some(token)))
            } else {
                Ok((answer, None))
            }
        })();
        let (answer, persistent) = match result {
            Ok(answer) => answer,
            Err(reason) => {
                // The hook records this on its own side; the daemon's log
                // keeps it beside the spawn that waits for the session.
                if status_from_pane(request, hook) {
                    hide_core::diagnostic!(json!({
                        "component": "pane_auth", "kind": "hook.refused",
                        "pane_id": request.pane_id, "peer_pid": peer, "reason": reason,
                    }));
                }
                (
                    json!({"ok":false,"reason":reason,"next_action":refusal_next_action(reason)}),
                    None,
                )
            }
        };
        if writeln!(stream, "{answer}").is_ok()
            && let Some(token) = persistent
            && registry.claim(&token.1).is_ok()
        {
            token.keep();
        }
        return;
    }
    let mut handed_to = None;
    let asked = parsed.as_ref().and_then(|request| request.install.clone());
    let result = read
        .and({
            if line.len() <= 4096 {
                Ok(())
            } else {
                Err("invalid_request")
            }
        })
        .and(parsed.ok_or("invalid_request"))
        .and_then(|request| {
            let (attestation, pane_reason) = match attest_bootstrap(
                peer,
                &request,
                engine,
                core,
                registry.install.answering_as(request.install.as_deref()),
                &guests_pane,
            ) {
                Ok(attested) => attested,
                Err(refused) => {
                    let reason = refused.reason();
                    if let Refused::HandedTo(install) = refused {
                        handed_to = Some(install);
                    }
                    return Err(reason);
                }
            };
            let holder = if request.one_shot {
                Some((peer, process_start(peer).ok_or("caller_unavailable")?))
            } else {
                None
            };
            let issued = registry.issue(&attestation, &request.nonce, port, holder);
            if let Some(pane_reason) = pane_reason {
                note_checkout_capability(
                    match issued {
                        Ok(_) => "checkout_capability.issued",
                        Err(_) => "checkout_capability.refused",
                    },
                    "bootstrap",
                    Some(peer),
                    Some(!request.one_shot),
                    Some(&attestation.context),
                    issued.as_ref().err().copied(),
                    Some(pane_reason),
                );
            }
            issued
        });
    // The reference crosses in the wire spelling, as the device bridge's
    // does; one without it is refused and withdrawn like an undelivered one.
    // The answer names this daemon's installation, which a caller that named
    // one requires (`workspace_cli::read_bootstrap_answer`).
    let wire = match &result {
        Ok((path, _)) => hide_platform::path::to_wire(path).ok(),
        Err(_) => None,
    };
    let answer = match (&result, &wire) {
        (Ok(_), Some(reference)) => {
            let mut answer = json!({"ok": true, "reference": reference});
            install::stamp(&mut answer, registry.install.answering_as(asked.as_deref()));
            answer
        }
        (Ok(_), None) => json!({"ok": false, "reason": "reference_unavailable"}),
        (Err(reason), _) => {
            let mut answer = json!({"ok": false, "reason": reason});
            // The host names the installation, never a path (D-55).
            if let Some(install) = handed_to
                && let Ok(Value::Object(handed)) =
                    serde_json::to_value(hide_peer::protocol::launch::HandedTo {
                        handed_to: hide_peer::protocol::launch::Installation { install },
                    })
            {
                answer.as_object_mut().expect("an object").extend(handed);
            }
            answer
        }
    };
    if (writeln!(stream, "{answer}").is_err() || wire.is_none())
        && let Ok((path, true)) = result
        && let Ok(bytes) = fs::read(path)
        && let Ok(reference) = serde_json::from_slice::<Reference>(&bytes)
    {
        registry.revoke(&reference.token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn device_attestation(node: &str) -> Attestation {
        Attestation {
            pane_id: format!("remote:{node}:pane:w1:p1"),
            context: Context {
                device_id: node.to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: "checkout".to_owned(),
                checkout_path: "/checkout".to_owned(),
            },
            binding: Binding::Pane {
                terminal_id: "t1".to_owned(),
                shell_pid: 42,
                shell_started: 9,
            },
        }
    }

    /// A pane's shell running an agent that runs `hide`: the shell's pid and
    /// the `hide` stand-in's, ended when dropped.
    #[cfg(unix)]
    struct PaneTree {
        shell: std::process::Child,
        command: i32,
    }

    #[cfg(unix)]
    impl PaneTree {
        fn start() -> Self {
            use std::io::BufRead;
            // The shell (outer `sh`) runs an agent (inner `sh`) in its
            // foreground, which runs a command (`sleep`) and says its pid.
            let mut shell = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg("/bin/sh -c 'sleep 30 & echo $!; wait'; :")
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("a shell starts");
            let mut line = String::new();
            std::io::BufReader::new(shell.stdout.take().unwrap())
                .read_line(&mut line)
                .unwrap();
            Self {
                command: line.trim().parse().expect("the command's pid"),
                shell,
            }
        }

        fn shell(&self) -> i32 {
            i32::try_from(self.shell.id()).unwrap()
        }
    }

    #[cfg(unix)]
    impl Drop for PaneTree {
        fn drop(&mut self) {
            let _ = std::process::Command::new("kill")
                .arg(self.command.to_string())
                .status();
            let _ = self.shell.kill();
            let _ = self.shell.wait();
        }
    }

    /// PRD engine-bundle-3-core-owns B28, B29: a process anywhere under the
    /// pane's shell is that pane's caller, as under a Herdr pane; a process
    /// outside it that names the pane is refused, and a shell pid the record
    /// gives another start time than the system's is a reused pid, refused.
    #[cfg(unix)]
    #[test]
    fn a_pane_s_caller_is_any_descendant_of_its_recorded_shell_and_nothing_else() {
        let tree = PaneTree::start();
        let proof = |shell_started| hide_core::engine::PaneProof {
            pane_id: "w1:p1".to_owned(),
            terminal_id: "w1:p1".to_owned(),
            shell_pid: tree.shell(),
            shell_started,
        };
        let recorded = process_start(tree.shell()).expect("the shell runs");

        let binding = proved_shell(&proof(Some(recorded))).expect("the recorded shell is proved");
        assert_eq!(caller_in_pane(tree.command, &binding), Ok(()));
        assert_eq!(caller_in_pane(tree.shell(), &binding), Ok(()));
        let outside = i32::try_from(std::process::id()).unwrap();
        assert_eq!(
            caller_in_pane(outside, &binding),
            Err("caller_not_in_pane"),
            "the shell's parent names the pane but does not run in it"
        );

        assert_eq!(
            proved_shell(&proof(Some(recorded + 1))),
            Err("pane_changed"),
            "a pid whose start the record does not name is another process"
        );
        // A proof that names only the pid: the system's start time binds it.
        assert!(proved_shell(&proof(None)).is_ok());
    }

    fn device_grant(node: &str, link: &RemoteHost) -> RemoteGrant {
        RemoteGrant {
            node: node.to_owned(),
            link: link.clone(),
            source_pane_id: "w1:p1".to_owned(),
            one_shot: false,
        }
    }

    /// B18 and letter-720: a device credential answers only on the link it
    /// was vouched for over: not on another node's link, not on its own
    /// node's next connection, and not once its link closed or was revoked.
    #[test]
    fn a_device_credential_answers_only_on_the_link_that_vouched_for_it() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let link_a = RemoteHost::detached("ssh:a");
        let link_b = RemoteHost::detached("ssh:b");
        let next_a = RemoteHost::detached("ssh:a");
        let (token, issued) = registry
            .issue_remote(
                &device_attestation("node-a"),
                device_grant("node-a", &link_a),
            )
            .unwrap();
        assert!(issued);
        assert!(registry.vouched(&token, "node-a", &link_a).is_some());
        assert!(registry.vouched(&token, "node-b", &link_b).is_none());
        assert!(registry.vouched(&token, "node-b", &link_a).is_none());
        assert!(registry.vouched(&token, "node-a", &next_a).is_none());
        registry.revoke_link("node-a", &link_a);
        assert!(registry.vouched(&token, "node-a", &link_a).is_none());
        assert!(registry.get(&token).is_none());

        // A link that ends takes its credentials with it, and issues none.
        let (token, _) = registry
            .issue_remote(
                &device_attestation("node-a"),
                device_grant("node-a", &next_a),
            )
            .unwrap();
        next_a.close("lost");
        assert!(registry.get(&token).is_none());
        assert_eq!(
            registry
                .issue_remote(
                    &device_attestation("node-a"),
                    device_grant("node-a", &next_a)
                )
                .err(),
            Some("hide_unavailable")
        );
    }

    #[test]
    fn a_hook_token_ends_on_return_and_unwind_and_cannot_be_reused() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let link = RemoteHost::detached("node-a");
        for unwind in [false, true] {
            let (token, _) = registry
                .issue_remote(
                    &device_attestation("node-a"),
                    RemoteGrant {
                        one_shot: true,
                        ..device_grant("node-a", &link)
                    },
                )
                .unwrap();
            let held = token.clone();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _request = crate::hook_request::Token(&registry, held, true);
                assert!(registry.vouched(&token, "node-a", &link).is_some());
                if unwind {
                    panic!("request unwound");
                }
            }));
            assert_eq!(result.is_err(), unwind);
            assert!(registry.vouched(&token, "node-a", &link).is_none());
            assert_eq!(registry.claim(&token), Err("credential_expired"));
        }
    }

    #[test]
    fn a_named_hook_reference_constrains_the_proved_pane_and_identity() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let link = RemoteHost::detached("node-a");
        let (token, _) = registry
            .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
            .unwrap();
        let cap = registry.get(&token).unwrap();
        let mut other = cap.clone();
        other.pane_id = "remote:node-a:pane:w1:p2".to_owned();
        // A native caller alias may acquire a new routing address; the
        // attested terminal and shell incarnation still constrain it.
        assert!(cap.same_identity(&other));
        assert_eq!(
            other.canonical_hint(Some("w1:p1".into())),
            Some(other.pane_id.clone())
        );
        assert_eq!(
            other.canonical_hint(Some("w1:p9".into())),
            Some("w1:p9".into())
        );
        other = cap.clone();
        other.binding = Binding::Pane {
            terminal_id: "replaced".to_owned(),
            shell_pid: 42,
            shell_started: 10,
        };
        assert!(!cap.same_identity(&other));
        other = cap.clone();
        other.context.device_id = "node-b".to_owned();
        assert!(!cap.same_identity(&other));
        assert!(cap.same_identity(&cap));
    }

    #[test]
    fn a_named_hook_token_from_another_node_or_link_is_refused_but_a_gone_one_is_not_authority() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let link = RemoteHost::detached("node-a");
        let other = RemoteHost::detached("node-b");
        let (token, _) = registry
            .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
            .unwrap();
        for (node, connection) in [("node-b", &other), ("node-a", &other), ("node-b", &link)] {
            assert_eq!(
                registry
                    .hook_reference(&token, node, connection, "hook-1")
                    .err(),
                Some("credential_expired")
            );
        }
        assert!(
            registry
                .hook_reference(&token, "node-a", &link, "hook-1")
                .unwrap()
                .is_some()
        );
        registry.revoke(&token);
        assert!(
            registry
                .hook_reference(&token, "node-a", &link, "hook-2")
                .unwrap()
                .is_none()
        );
        let (fresh, _) = registry
            .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
            .unwrap();
        assert!(registry.vouched(&fresh, "node-a", &link).is_some());
        assert!(registry.get(&token).is_none());
    }

    #[test]
    fn late_guidance_is_not_claimed_and_releases_only_the_new_token() {
        use hide_node_link::panes::ProofAnswer;
        use hide_node_link::protocol::{Outcome, Request, Response};
        use std::io::BufRead;
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let (core_end, node_end) = hide_platform::ipc::LocalStream::pair().unwrap();
        // The real node has already forgotten the waiting caller. Its false
        // receipt travels back over the real link to the core's claim path.
        let node = std::thread::spawn(move || {
            let panes = hide_host::panes::Panes::new();
            let mut writer = node_end.duplicate();
            for line in std::io::BufReader::new(node_end).lines() {
                let Ok(line) = line else {
                    break;
                };
                let request: Request = serde_json::from_str(&line).unwrap();
                let Call::PaneProofAnswer {
                    request: id,
                    answer,
                } = request.call
                else {
                    panic!("unexpected call");
                };
                if id == 100 {
                    break; // The link ends before the receipt can be sent.
                }
                let accepted = panes.answer_proof(id, answer).unwrap();
                assert_eq!(accepted, json!(false));
                let response = Response {
                    id: request.id,
                    outcome: Outcome::Ok(accepted),
                };
                if writeln!(writer, "{}", serde_json::to_string(&response).unwrap()).is_err() {
                    break;
                }
            }
        });
        let link =
            hide_node::ssh::host::over_local_stream("node-a", core_end, None, Box::new(|_| {}))
                .unwrap();
        for issued_new in [true, false] {
            let (token, _) = registry
                .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
                .unwrap();
            assert_eq!(registry.claimed(&token), Some(false));
            let delivered = crate::node_panes::send_proof(
                Some(&registry),
                "node-a",
                &link,
                99,
                ProofAnswer::WorkspaceInfo {
                    token: token.clone(),
                    issued_new,
                    answer: json!({"ok":true}),
                },
            );
            assert!(!delivered);
            assert_eq!(
                registry.claimed(&token),
                if issued_new { None } else { Some(false) }
            );
            if issued_new {
                assert_eq!(registry.claim(&token), Err("credential_expired"));
            }
            registry.revoke(&token);
        }
        let (lost, _) = registry
            .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
            .unwrap();
        assert!(!crate::node_panes::send_proof(
            Some(&registry),
            "node-a",
            &link,
            100,
            ProofAnswer::WorkspaceInfo {
                token: lost.clone(),
                issued_new: true,
                answer: json!({"ok":true})
            }
        ));
        assert_eq!(registry.claimed(&lost), None);
        assert_eq!(registry.claim(&lost), Err("credential_expired"));
        link.close("fixture finished");
        drop(link);
        node.join().unwrap();
    }

    /// A device's node on a local link that answers `Call::PaneInspect`
    /// with `identity`, counting how often it was asked.
    fn inspecting_node(identity: PaneIdentity) -> (RemoteHost, Arc<AtomicUsize>) {
        use hide_node_link::protocol::{Outcome, Request, Response};
        use std::io::BufRead;
        let (core_end, node_end) = hide_platform::ipc::LocalStream::pair().unwrap();
        let asked = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        std::thread::spawn(move || {
            let mut writer = node_end.duplicate();
            let mut reader = std::io::BufReader::new(node_end);
            let mut line = String::new();
            while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
                let request: Request = serde_json::from_str(&line).unwrap();
                line.clear();
                let answer = match request.call {
                    Call::PaneInspect { .. } => {
                        counted.fetch_add(1, Ordering::SeqCst);
                        serde_json::to_value(&identity).unwrap()
                    }
                    _ => serde_json::Value::Null,
                };
                let response = Response {
                    id: request.id,
                    outcome: Outcome::Ok(answer),
                };
                if writeln!(writer, "{}", serde_json::to_string(&response).unwrap()).is_err() {
                    return;
                }
            }
        });
        let link =
            hide_node::ssh::host::over_local_stream("node-a", core_end, None, Box::new(|_| {}))
                .unwrap();
        (link, asked)
    }

    /// A device credential's pane is checked against what its node proved
    /// when the command's stream opened, with no call back down the link: a
    /// matching proof asks the node nothing, a proof of another shell is
    /// refused `pane_changed` and ends the credential, and a proof the
    /// credential cannot take (none, or another link's, node's or pane's)
    /// leaves the check to `PaneInspect`, as before.
    #[test]
    fn a_node_attested_stream_is_checked_without_asking_the_node_again() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let core = CoreHandle::bare(directory.path());
        // The identity `device_attestation` binds.
        let proved = PaneIdentity {
            terminal_id: "t1".to_owned(),
            shell_pid: 42,
            shell_started: 9,
        };
        let (link, asked) = inspecting_node(proved.clone());
        let asked = || asked.load(Ordering::SeqCst);
        let issue = || {
            let grant = RemoteGrant {
                one_shot: true,
                ..device_grant("node-a", &link)
            };
            registry
                .issue_remote(&device_attestation("node-a"), grant)
                .unwrap()
                .0
        };
        let stream = |node: &str, link: &RemoteHost, pane_id: &str, identity: &PaneIdentity| {
            StreamAttestation {
                node: node.to_owned(),
                link: link.clone(),
                caller: StreamCaller {
                    pane_id: pane_id.to_owned(),
                    identity: identity.clone(),
                },
                received: Instant::now(),
            }
        };
        // This core knows no device, so a command that passed the pane check
        // stops at the context the core holds for it.
        let past_the_pane = Some("pane_not_connected");

        let token = issue();
        let same = stream("node-a", &link, "w1:p1", &proved);
        let persistent = registry
            .issue_remote(&device_attestation("node-a"), device_grant("node-a", &link))
            .unwrap()
            .0;
        assert_eq!(
            registry
                .validate(&persistent, None, &core, Some(&same))
                .err(),
            past_the_pane
        );
        assert_eq!(asked(), 0, "a persistent reference uses the same proof");
        assert_eq!(
            registry.validate(&token, None, &core, Some(&same)).err(),
            past_the_pane
        );
        assert_eq!(asked(), 0);
        let restarted = PaneIdentity {
            shell_started: 10,
            ..proved.clone()
        };
        let changed = stream("node-a", &link, "w1:p1", &restarted);
        assert_eq!(
            registry
                .validate(&persistent, None, &core, Some(&changed))
                .err(),
            Some("pane_changed")
        );
        assert!(registry.get(&persistent).is_none());
        assert_eq!(
            registry.validate(&token, None, &core, Some(&changed)).err(),
            Some("pane_changed")
        );
        assert!(registry.get(&token).is_none());
        assert_eq!(asked(), 0);

        let token = issue();
        let next = RemoteHost::detached("node-a");
        let elsewhere = [
            ("another link", stream("node-a", &next, "w1:p1", &proved)),
            ("another node", stream("node-b", &link, "w1:p1", &proved)),
            ("another pane", stream("node-a", &link, "w1:p2", &proved)),
        ];
        for (why, attested) in &elsewhere {
            let before = asked();
            assert_eq!(
                registry.validate(&token, None, &core, Some(attested)).err(),
                past_the_pane,
                "{why}"
            );
            assert_eq!(asked(), before + 1, "{why}");
        }
        assert_eq!(
            registry.validate(&token, None, &core, None).err(),
            past_the_pane
        );
        assert_eq!(asked(), 4);
        let delayed = StreamAttestation {
            received: Instant::now() - PANE_INSPECT_TIMEOUT,
            ..same
        };
        assert_eq!(
            registry.validate(&token, None, &core, Some(&delayed)).err(),
            past_the_pane
        );
        assert_eq!(asked(), 5, "a delayed stream must re-read its pane");
        core.shutdown();
        next.close("fixture finished");
        link.close("fixture finished");
    }

    #[tokio::test]
    async fn long_state_directory_keeps_a_short_private_bootstrap_socket() {
        let directory = tempfile::tempdir().unwrap();
        // Long enough to pass a Unix socket's limit of about a hundred bytes.
        // Windows has no such limit, and hide-platform's private files there
        // take paths below MAX_PATH (260), so the folder stays under it.
        let depth = if cfg!(unix) { 12 } else { 4 };
        let state_dir = (0..depth).fold(directory.path().to_path_buf(), |path, _| {
            path.join("long-state-segment")
        });
        fs::create_dir_all(state_dir.join("pane-capabilities")).unwrap();
        let (listener, socket) = bind(&state_dir).unwrap();
        assert!(!socket.starts_with(&state_dir));
        if cfg!(unix) {
            assert!(socket.as_os_str().len() < 100);
        }
        assert_eq!(socket, bootstrap_socket_path(&state_dir).unwrap());
        assert!(private::is_private(socket.parent().unwrap()).unwrap());
        // The listener takes its endpoint and its private folder with it.
        drop(listener);
        assert!(!socket.exists());
        assert!(!socket.parent().unwrap().exists());
        let (listener, next) = bind(&state_dir).unwrap();
        assert_ne!(socket, next);
        assert_eq!(next, bootstrap_socket_path(&state_dir).unwrap());
        drop(listener);
        assert!(!next.parent().unwrap().exists());
    }

    /// ADR 0068: a hook is a seat's only when it runs under the seat's
    /// process, as a pane's caller runs under the pane's shell; holding the
    /// seat's reference from anywhere else proves nothing, and neither does
    /// a reference that is not a seat's.
    #[test]
    fn a_hook_is_a_seat_only_under_the_seat_s_process() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let context = hide_core::desk::desk_context("local");
        let path = registry
            .issue_desk(4, "0123456789abcdef0123456789abcdef", 12345, context)
            .unwrap();
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let token = reference.token;
        // Issued but not bound to a process yet: no caller is the seat.
        let own = std::process::id() as i32;
        assert_eq!(registry.seat_caller(&token, own), None);
        registry
            .bind_desk(&path, own, process_start(own).unwrap())
            .unwrap();
        // This process stands for the seat's: it, and what it runs, are the
        // seat; the process above it is not.
        assert_eq!(
            registry.seat_caller(&token, own),
            Some((token.clone(), path.clone()))
        );
        let parent = hide_platform::process::parent_of(own as u32).unwrap() as i32;
        assert_eq!(registry.seat_caller(&token, parent), None);
        // A token no capability holds, or one of a pane, is no seat's.
        assert_eq!(registry.seat_caller("unknown", own), None);
        let pane = registry
            .issue(
                &Attestation::pane("w1:p1", hide_core::desk::desk_context("local"), own),
                "fedcba9876543210fedcba9876543210",
                12345,
                None,
            )
            .unwrap()
            .0;
        let pane: Reference = serde_json::from_slice(&fs::read(&pane).unwrap()).unwrap();
        assert_eq!(registry.seat_caller(&pane.token, own), None);
        // Its end ends the seat.
        registry.revoke_desk(&path);
        assert_eq!(registry.seat_caller(&token, own), None);
    }

    /// The session a command names in its request reaches the core beside the
    /// caller the daemon proved, never in its place, and adds nothing to
    /// Desk's own identity.
    #[test]
    fn a_workspace_command_runs_as_its_proved_caller_beside_the_session_it_names() {
        use crate::workspace_cli::naming_session;
        use hide_core::workspace_control::Caller;
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let context = hide_core::desk::desk_context("local");
        let own = std::process::id() as i32;
        let held = |path: &Path| {
            let reference: Reference = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            registry.get(&reference.token).unwrap()
        };
        let (pane, _) = registry
            .issue(
                &Attestation::pane("w1:p1", context.clone(), own),
                "fedcba9876543210fedcba9876543210",
                12345,
                None,
            )
            .unwrap();
        let desk = registry
            .issue_desk(3, "0123456789abcdef0123456789abcdef", 12345, context)
            .unwrap();
        registry
            .bind_desk(&desk, own, process_start(own).unwrap())
            .unwrap();
        let request = || json!({"type": "workspace_action"});
        let named = naming_session(request(), Some("793ac980-ec4c".to_owned()));
        assert_eq!(held(&pane).view_caller(&request()), "w1:p1");
        assert_eq!(
            Caller::parse(&held(&pane).view_caller(&named)),
            Caller::Background {
                session: "793ac980-ec4c",
                proved: "w1:p1"
            }
        );
        assert_eq!(held(&desk).view_caller(&named), "hide:desk:3");
    }

    #[test]
    fn a_desk_capability_holds_while_its_process_runs_and_ends_when_revoked() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let context = hide_core::desk::desk_context("local");
        let nonce = "0123456789abcdef0123456789abcdef";
        let path = registry
            .issue_desk(3, nonce, 12345, context.clone())
            .unwrap();
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let token = reference.token;
        // Bound to this process: it holds past any capability lifetime.
        let pid = std::process::id() as i32;
        registry
            .bind_desk(&path, pid, process_start(pid).unwrap())
            .unwrap();
        let capability = registry.get(&token).unwrap();
        assert_eq!(capability.pane_id, "hide:desk:3");
        assert!(capability.is_desk());
        assert_eq!(capability.context, context);
        assert!(!capability.one_shot);
        // The command boundary judges Desk as a bot of the whole Hide, with
        // no bot mode of its own (`AccessList` still needs a connection).
        assert!(!capability.is_local());
        assert_eq!(capability.access_mode(), None);
        assert_eq!(capability.changed_refusal().0, "desk_not_running");
        // A running process whose grant no seat holds (this core runs no
        // Desk) is refused for each command; its own end revokes it.
        let core = CoreHandle::bare(directory.path());
        assert_eq!(
            registry.validate(&token, None, &core, None).err(),
            Some("desk_not_running")
        );
        assert!(registry.get(&token).is_some());
        // A second bind names no unbound capability.
        assert_eq!(
            registry.bind_desk(&path, pid, 1).unwrap_err(),
            "credential_expired"
        );
        registry.revoke_desk(&path);
        assert!(!path.exists());
        assert!(registry.get(&token).is_none());

        // Bound to a start time the process does not have: refused.
        let nonce = "fedcba9876543210fedcba9876543210";
        let path = registry.issue_desk(4, nonce, 12345, context).unwrap();
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        registry.bind_desk(&path, pid, 1).unwrap();
        assert!(registry.get(&reference.token).is_none());
    }

    /// C24: a hook's own reports (`status`, `agent exec`) need an attested
    /// pane terminal, which no checkout, Desk or tool credential carries.
    #[test]
    fn only_a_pane_credential_names_a_terminal_a_hook_report_is_about() {
        let pid = std::process::id() as i32;
        let terminal = |binding: Binding| {
            Capability {
                pane_id: "w1:p1".into(),
                caller_alias: "w1:p1".into(),
                context: hide_core::desk::desk_context("local"),
                binding,
                one_shot: true,
                holder: None,
                created: Instant::now(),
                claimed: false,
                path: PathBuf::new(),
                remote: None,
                access_mode: None,
            }
            .pane_terminal()
            .map(str::to_owned)
        };
        assert_eq!(
            terminal(Binding::Pane {
                terminal_id: "terminal-1".into(),
                shell_pid: pid,
                shell_started: 1,
            }),
            Some("terminal-1".to_owned())
        );
        for binding in [
            Binding::Checkout,
            Binding::Desk { pid, started: 1 },
            Binding::Access {
                connection: "0123456789abcdef".into(),
            },
        ] {
            assert_eq!(terminal(binding), None);
        }
    }

    /// Only an operator's pane drives file pages: a connection of either
    /// kind, Desk and a checkout-bound shell keep web pages only.
    #[test]
    fn only_an_operators_pane_drives_file_pages() {
        let pid = std::process::id() as i32;
        let capability = |binding: Binding, access_mode| Capability {
            pane_id: "w1:p1".into(),
            caller_alias: "w1:p1".into(),
            context: hide_core::desk::desk_context("local"),
            binding,
            one_shot: true,
            holder: None,
            created: Instant::now(),
            claimed: false,
            path: PathBuf::new(),
            remote: None,
            access_mode,
        };
        let pane = || Binding::Pane {
            terminal_id: "terminal-1".into(),
            shell_pid: pid,
            shell_started: 1,
        };
        assert!(capability(pane(), None).drives_file_pages());
        let mode = hide_core::access::Mode::Bot {
            bot: "bot-2".into(),
        };
        assert!(
            !capability(
                Binding::Access {
                    connection: "0123456789abcdef".into(),
                },
                Some(mode),
            )
            .drives_file_pages()
        );
        for binding in [Binding::Checkout, Binding::Desk { pid, started: 1 }] {
            assert!(!capability(binding, None).drives_file_pages());
        }
    }

    #[test]
    fn registry_releases_references_and_refuses_issuance_after_shutdown() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let pid = std::process::id() as i32;
        let attestation = Attestation {
            pane_id: "pane".to_owned(),
            context: Context {
                device_id: "local".to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: "checkout".to_owned(),
                checkout_path: "/checkout".to_owned(),
            },
            binding: Binding::Pane {
                terminal_id: "terminal".to_owned(),
                shell_pid: pid,
                shell_started: process_start(pid).unwrap(),
            },
        };
        let nonce = "0123456789abcdef0123456789abcdef";
        let path = registry.issue(&attestation, nonce, 12345, None).unwrap().0;
        assert!(private::is_private(&path).unwrap());
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(registry.get(&reference.token).is_some());
        registry.revoke_all();
        assert!(!path.exists());
        assert!(registry.get(&reference.token).is_none());
        assert_eq!(
            registry
                .issue(&attestation, nonce, 12345, None)
                .unwrap_err(),
            "hide_unavailable"
        );
    }

    #[test]
    fn bootstrap_retries_do_not_fill_the_registry_when_no_client_claims() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let core = CoreHandle::bare(directory.path());
        let pid = std::process::id() as i32;
        let attestation = Attestation {
            pane_id: "pane".to_owned(),
            context: Context {
                device_id: "local".to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: "checkout".to_owned(),
                checkout_path: "/checkout".to_owned(),
            },
            binding: Binding::Pane {
                terminal_id: "terminal".to_owned(),
                shell_pid: pid,
                shell_started: process_start(pid).unwrap(),
            },
        };
        for attempt in 0..(MAX_CAPABILITIES * 2) {
            let nonce = format!("{attempt:032x}");
            let path = registry.issue(&attestation, &nonce, 12345, None).unwrap().0;
            let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            registry
                .entries
                .lock()
                .unwrap()
                .get_mut(&reference.token)
                .unwrap()
                .created = Instant::now() - UNCLAIMED_LIFETIME;
            registry.sweep(&core);
            assert!(!path.exists());
        }
        assert!(registry.entries.lock().unwrap().is_empty());
        assert_eq!(
            fs::read_dir(directory.path().join("pane-capabilities"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn repeated_claimed_bootstrap_reuses_one_pane_capability() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let pid = std::process::id() as i32;
        let attestation = Attestation {
            pane_id: "pane".to_owned(),
            context: Context {
                device_id: "local".to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: "checkout".to_owned(),
                checkout_path: "/checkout".to_owned(),
            },
            binding: Binding::Pane {
                terminal_id: "terminal".to_owned(),
                shell_pid: pid,
                shell_started: process_start(pid).unwrap(),
            },
        };
        let (path, created) = registry
            .issue(&attestation, &format!("{:032x}", 0), 12345, None)
            .unwrap();
        assert!(created);
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        registry.claim(&reference.token).unwrap();
        for attempt in 1..=MAX_CAPABILITIES + 1 {
            let (again, created) = registry
                .issue(&attestation, &format!("{attempt:032x}"), 12345, None)
                .unwrap();
            assert_eq!(again, path);
            assert!(!created);
        }
        let (one_shot, created) = registry
            .issue(
                &attestation,
                &format!("{:032x}", MAX_CAPABILITIES + 2),
                12345,
                Some((pid, process_start(pid).unwrap())),
            )
            .unwrap();
        assert!(created);
        assert_ne!(one_shot, path);
        assert_eq!(registry.entries.lock().unwrap().len(), 2);
    }

    #[test]
    fn only_the_guest_a_split_left_the_device_folder_to_is_not_handed_its_own_hide() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(hide_kit::layout::device_node_state(home.path())).unwrap();
        let key = "ab".repeat(32);
        let record = |panes: Option<hide_kit::layout::PanesInstall>| {
            std::fs::write(
                hide_kit::layout::device_node_guest(home.path()),
                serde_json::to_vec(&hide_kit::layout::HelperGuest {
                    key: key.clone(),
                    root: home.path().join("root"),
                    panes,
                })
                .unwrap(),
            )
            .unwrap();
        };
        // No machine took the folder.
        assert!(!split_guest_in(home.path(), &key));
        // A paired machine took a device helper's folder over: its node
        // answers as the helper's installation, which its own `hide` names.
        record(None);
        assert!(!split_guest_in(home.path(), &key));
        // A split left the folder to the machine: its node answers as the
        // installation the folder's panes name, this machine's own.
        record(Some(hide_kit::layout::PanesInstall {
            id: None,
            cli: None,
        }));
        assert!(split_guest_in(home.path(), &key));
        assert!(!split_guest_in(home.path(), &"cd".repeat(32)));
    }

    // Windows cannot read a process's working directory (`cwd_of`).
    #[cfg(unix)]
    #[test]
    fn bootstrap_without_an_engine_socket_still_reaches_the_checkout_fallback() {
        let directory = tempfile::tempdir().unwrap();
        let core = CoreHandle::bare(directory.path());
        let peer = std::process::id() as i32;
        let request = |pane_id: &str| PaneRequest {
            access: None,
            device: None,
            phone: None,
            pane_id: pane_id.to_owned(),
            nonce: format!("{:032x}", 7),
            one_shot: true,
            hook: None,
            install: None,
            session: None,
        };
        // A stale pane id with no engine used to answer pane_unavailable
        // before the fallback ran; the fallback's own answer is the proof it ran
        // (this test's cwd is inside no registered checkout).
        assert_eq!(
            attest_bootstrap(peer, &request("w9J:p17"), None, &core, None, &|_| false).unwrap_err(),
            Refused::Reason("checkout_not_registered")
        );
        assert_eq!(
            attest_bootstrap(peer, &request(""), None, &core, None, &|_| false).unwrap_err(),
            Refused::Reason("checkout_not_registered")
        );
        // A request cannot name the core's encoded checkout caller, or a
        // tool's, itself (C4).
        for named in ["checkout:abcd:/tmp", "access:0123456789abcdef"] {
            assert_eq!(
                attest_bootstrap(peer, &request(named), None, &core, None, &|_| false).unwrap_err(),
                Refused::Reason("invalid_request"),
                "{named}"
            );
        }
        // A caller in a pane another machine's node holds here is that
        // node's: it is never bound by its folder (D-46).
        assert_eq!(
            attest_bootstrap(peer, &request("w9J:p17"), None, &core, None, &|_| true).unwrap_err(),
            Refused::Reason(install::OTHER_INSTALL)
        );
        // An unreadable caller fails closed before any lookup.
        assert_eq!(
            attest_checkout(i32::MAX, &format!("{:032x}", 8), &core).unwrap_err(),
            "caller_unavailable"
        );
        assert_eq!(
            attest_checkout(peer, "not-a-nonce", &core).unwrap_err(),
            "invalid_nonce"
        );
        core.shutdown();
    }

    fn checkout_attestation(nonce: &str, checkout: &str) -> Attestation {
        Attestation {
            pane_id: checkout_caller_id(nonce, checkout),
            context: Context {
                device_id: "local".to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: format!("checkout{checkout}"),
                checkout_path: checkout.to_owned(),
            },
            binding: Binding::Checkout,
        }
    }

    #[test]
    fn sweep_drops_a_checkout_capability_whose_checkout_no_longer_resolves() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let core = CoreHandle::bare(directory.path());
        let pid = std::process::id() as i32;
        let gone = checkout_attestation(&format!("{:032x}", 3), "/srv/gone");
        let (path, created) = registry
            .issue(&gone, &format!("{:032x}", 3), 12345, None)
            .unwrap();
        assert!(created);
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        registry.claim(&reference.token).unwrap();
        let pane = Attestation {
            pane_id: "w1:p1".to_owned(),
            context: Context {
                device_id: "local".to_owned(),
                workspace_id: "workspace".to_owned(),
                checkout_id: "checkout".to_owned(),
                checkout_path: "/srv/pane".to_owned(),
            },
            binding: Binding::Pane {
                terminal_id: "terminal".to_owned(),
                shell_pid: pid,
                shell_started: process_start(pid).unwrap(),
            },
        };
        let (pane_path, _) = registry
            .issue(&pane, &format!("{:032x}", 4), 12345, None)
            .unwrap();
        assert_eq!(registry.entries.lock().unwrap().len(), 2);
        // The bare core registers no checkout, so the checkout-bound entry is
        // what an unregistered project looks like; the pane entry is not
        // re-resolved by the sweep and stays until its shell ends.
        registry.sweep(&core);
        assert_eq!(registry.entries.lock().unwrap().len(), 1);
        assert!(!path.exists());
        assert!(pane_path.exists());
        assert_eq!(
            registry.validate(&reference.token, None, &core, None).err(),
            Some("credential_expired")
        );
        core.shutdown();
    }

    #[test]
    fn checkout_bound_bootstraps_reuse_one_persistent_capability_across_nonces() {
        let directory = tempfile::tempdir().unwrap();
        let registry = Registry::new(directory.path(), Default::default()).unwrap();
        let first = format!("{:032x}", 1);
        let (path, created) = registry
            .issue(
                &checkout_attestation(&first, "/checkout"),
                &first,
                12345,
                None,
            )
            .unwrap();
        assert!(created);
        let reference: Reference = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        // Alive without any pane shell behind it.
        let capability = registry.get(&reference.token).unwrap();
        assert_eq!(capability.pane_id, checkout_caller_id(&first, "/checkout"));
        assert_eq!(capability.context.checkout_path, "/checkout");
    }
}
