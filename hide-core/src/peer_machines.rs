//! The machines this one is paired with, as hided tells the core (PRD
//! device-connect-iroh D-72).
//!
//! Pairing is hided's: the two records are its peer store's and the
//! connection its endpoint's, and the core links neither. What those say
//! reaches the core as one list in one event, replaced whole, so a screen
//! and `hide device list` read who opens this machine, whom it opens and
//! whether the two are connected from the snapshot like everything else.

#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most machines a list holds: every guest a host grants and every
/// host a guest knows (`hide_peer::limits`), so a list hided can build is
/// never refused.
pub const MAX_PEERS: usize = 96;

const KEY_CHARS: usize = 64;
const MAX_DEVICE_BYTES: usize = 128;
pub const MAX_NAME_BYTES: usize = 64;
/// The longest version a machine's row carries: a release with a local
/// build's `-main.<commit>` is far shorter.
const MAX_VERSION_BYTES: usize = 64;

/// One paired machine and both directions of the pair.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "Peer"))]
pub struct PeerMachine {
    /// Its connection id: 64 lower hex characters.
    pub key: String,
    /// Its product device id, which is its own core's node id.
    pub device_id: String,
    /// The name it is shown under: the one this machine's operator chose,
    /// else the one it gives itself.
    pub name: String,
    /// `name` is the one this machine's operator chose.
    #[serde(default)]
    pub named: bool,
    /// The system it said it runs on in its last hello, spelled as a
    /// device's `host.platform` (`windows x86_64`), kept while it is not
    /// connected; none before a hello of a build that says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// This machine opens it: runs work there and looks at its screen.
    pub opens: Option<PeerOpens>,
    /// It opens this machine.
    pub opened_by: Option<PeerOpenedBy>,
    pub connected: bool,
    /// Connected, and both builds named `settings_copy`: a machine that
    /// opens this one may copy its settings here, and this one may copy its
    /// own onto a machine it opens (mission-121). Told by the daemon from
    /// the connection's hello.
    #[serde(default)]
    pub settings_copy: bool,
    /// Connected, and both builds named `usage_days`: this machine, when
    /// it opens that one, counts the usage days it asks of it beside its
    /// own, and hands its own to a machine that opens it. Told by the
    /// daemon from the connection's hello.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub usage_days: bool,
    /// Connected, and both builds named `agent_catalog`: this machine, when
    /// it opens that one, asks it for its own agent catalog, which it keeps
    /// as a Hide of its own (with-hide/hide#3747), and answers a machine
    /// that opens it with its own. Told by the daemon from the connection's
    /// hello.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub agent_catalog: bool,
    /// Connected, and both builds named `project_kind`: this machine, when
    /// it opens that one, asks it what a path is among its own projects
    /// before it starts an agent there with no branch
    /// (with-hide/hide#3755), and answers a machine that opens it. Told by
    /// the daemon from the connection's hello.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub project_kind: bool,
    /// Connected, and both builds named `bot_talk` (PRD bot-other-device): a
    /// thread here may talk with a bot of that machine when this one opens
    /// it, and that machine's threads with a bot here when it opens this
    /// one. Told by the daemon from the connection's hello.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bot_talk: bool,
    /// Connected, and both builds named `bot_asks`: what a bot at work for a
    /// thread of the other asks a person (an approval, a question, work that
    /// went with a restart) reaches them in that thread. Told by the daemon
    /// from the connection's hello.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bot_asks: bool,
    /// How the connection's bytes travel now; `None` while not connected.
    pub path: Option<PeerPath>,
    /// Why it is not connected, when the transport can say more than that
    /// the machine did not answer.
    pub reason: Option<PeerReason>,
    /// Which of the two has to update before they connect again, or where
    /// this machine's update of the Hide there stands: the one it started
    /// there through a login, or the one it asked of that machine's app.
    pub update: Option<PeerUpdate>,
    /// Its Hide while the two are connected (with-hide/hide#3786): what
    /// its hello named and how it takes an update. Told by the daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide: Option<PeerHide>,
    /// The WSL distribution of this PC it is, when this PC reaches it
    /// through `wsl.exe`: its own Hide names itself by an id that is not
    /// the one the distribution's device has here, so this is what says
    /// the two are one machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wsl: Option<String>,
    /// The device of this computer that is this machine and still reaches
    /// it over SSH or WSL: a move paired the two and the device has not
    /// taken the connection. That device's row and tile are the machine's
    /// only ones, so the machine has none of its own in Settings, on the
    /// rail or in `hide device list`. Written by the core, which knows its
    /// devices (`name_helper_devices`); the daemon leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helper_device: Option<String>,
    /// Where this machine's SSH route to it stands, when the route is
    /// parked until the operator acts: what the relay tip
    /// says instead of its usual line. Never the alias, which is this
    /// machine's own fact, so the row is the same for every connection
    /// that reads the snapshot.
    #[serde(default)]
    pub ssh: Option<PeerSsh>,
}

/// A connected machine's Hide, as the daemon read it from the connection
/// (with-hide/hide#3786).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PeerHide {
    /// The version its hello named.
    pub version: String,
    /// Its release is older than this machine's: the version's
    /// `MAJOR.MINOR.PATCH` is lower, so two builds of one release are not.
    pub older: bool,
    pub takes: PeerTakes,
    /// It keeps itself matched to the machines that open it: it updates
    /// itself when one of them runs a newer Hide.
    pub auto_match: bool,
    /// It told how it takes an update: its build names `peer_update`, so
    /// it takes this machine's ask over the connection and its screen the
    /// asks of this build's window. A build from before tells nothing:
    /// `takes` is read from its hello and `auto_match` is off.
    pub tells: bool,
}

/// How this machine's own Hide takes an update and whether it keeps itself
/// matched to the machines that open it, as its daemon tells the core
/// (with-hide/hide#3786): what Settings › About shows on this machine's
/// window and on a paired machine's view of it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OwnUpdates {
    pub takes: PeerTakes,
    pub auto_match: bool,
}

/// How a machine's Hide takes an update, as its app told (or, from a build
/// that tells none, as its hello shows).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerTakes {
    /// An official install whose app updates itself with no one at it: a
    /// machine that opens it may update it from there.
    Auto,
    /// An official install whose update needs a person at it: an app that
    /// cannot replace itself where it stands, a restart that asks for the
    /// system password, no app open there, or a build that cannot be asked.
    Manual,
    /// Built from source: it takes no update, only an install there.
    Source,
}

/// This machine's SSH route to a paired machine, as a row shows it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PeerSsh {
    pub blocked: PeerSshBlocked,
}

/// Why an SSH route waits for the operator: what they do about it.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerSshBlocked {
    /// The login asks something, which a route nobody pressed for never
    /// answers.
    SignIn,
    /// The server's key changed: checked in a terminal.
    CheckHostKey,
    /// This Hide was updated since it started: opened again, it signs in.
    ReopenHide,
    /// The other machine's Hide is too old to carry a connection over SSH,
    /// or has no `hide` command.
    UpdateThere,
    /// It did not connect for a reason only a retry can change.
    Retry,
    /// The alias reached another Hide, and turning the route off could not
    /// be saved.
    NotSaved,
}

/// Where the direction "this machine opens it" stands.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerOpens {
    /// Saved here; the host has not confirmed yet.
    Confirming,
    Active,
    /// This machine's operator paused it.
    Paused,
    /// The host's operator paused it.
    PausedThere,
    /// Removed here; the host has not been told yet (B27).
    Removing,
    /// The host holds no grant for this machine any more: pair again (B4).
    Unpaired,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerOpenedBy {
    Active,
    /// This machine's operator paused it.
    Paused,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerPath {
    Direct,
    /// A direct path between the two machines' Tailscale addresses (D-86).
    Tailscale,
    Relay,
    /// Inside one machine: a WSL distribution and its PC.
    Local,
    /// Through the system `ssh`.
    Ssh,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerReason {
    /// This machine cannot reach the relay.
    RelayUnreachable,
    /// The relay answered with a certificate this machine does not trust.
    RelayCertificateUntrusted,
    /// The relay stopped relaying for the rest of the month (B34).
    RelayMonthlyLimit,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PeerUpdate {
    /// This machine's Hide is the older one.
    Here,
    There,
    /// This machine's Hide is the older one, and that machine, which
    /// holds an active grant here, asked it to update (PRD
    /// device-connect-iroh B22): the app here updates itself.
    HereAsked,
    /// That machine's Hide is the older one, and this machine asked it to
    /// update.
    ThereAsked,
    /// This machine is bringing the Hide it started there to its own build
    /// (PRD device-connect-iroh B23).
    Updating,
    /// That update did not happen and the Hide there runs the build it
    /// ran: this machine's login did not reach it,
    UpdateNotReached,
    /// the new build did not start there,
    UpdateRolledBack,
    /// another machine's update or a move runs there now,
    UpdateBusy,
    /// or it stopped for a reason the diagnostic log holds.
    UpdateFailed,
    /// This machine asked that machine's app to update and it did not
    /// (with-hide/hide#3786): it found no newer release,
    UpdateNoneNewer,
    /// it could not read the release list,
    UpdateCheckFailed,
    /// its download or the download's check failed,
    UpdateDownloadFailed,
    /// it said it restarts into the update and came back on the build
    /// it ran,
    UpdateNotInstalled,
    /// it said it restarts into the update and its installer failed before
    /// the app quit,
    UpdateInstallFailed,
    /// or it neither answered nor came back on another build in the time
    /// this machine waits: whether it updated is not known.
    UpdateUnconfirmed,
}

impl PeerUpdate {
    /// An update of that machine's app this machine asked for that did
    /// not happen: what the operator is told in 내 차례.
    pub fn app_failed(self) -> bool {
        matches!(
            self,
            Self::UpdateNoneNewer
                | Self::UpdateCheckFailed
                | Self::UpdateDownloadFailed
                | Self::UpdateNotInstalled
                | Self::UpdateInstallFailed
                | Self::UpdateUnconfirmed
        )
    }
}

fn shown(text: &str, most: usize) -> bool {
    !text.trim().is_empty() && text.len() <= most && !text.chars().any(char::is_control)
}

/// Whether `machines` is a list the core takes: bounded, every machine
/// named and paired in at least one direction, no key twice. hided builds
/// the list from records it validated; this keeps a list that is not such a
/// list out of the snapshot whoever sent it.
pub fn valid(machines: &[PeerMachine]) -> bool {
    let mut keys = std::collections::HashSet::new();
    machines.len() <= MAX_PEERS
        && machines.iter().all(|machine| {
            machine.key.len() == KEY_CHARS
                && machine
                    .key
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                && keys.insert(machine.key.as_str())
                && shown(&machine.device_id, MAX_DEVICE_BYTES)
                && hide_node_link::address::device_id_is_unambiguous(&machine.device_id)
                && shown(&machine.name, MAX_NAME_BYTES)
                && machine
                    .system
                    .as_deref()
                    .is_none_or(|system| shown(system, MAX_NAME_BYTES))
                && (machine.opens.is_some() || machine.opened_by.is_some())
                && (machine.connected || machine.path.is_none())
                && machine
                    .wsl
                    .as_deref()
                    .is_none_or(|distro| shown(distro, MAX_NAME_BYTES))
                && machine
                    .hide
                    .as_ref()
                    .is_none_or(|hide| machine.connected && shown(&hide.version, MAX_VERSION_BYTES))
        })
}

/// One paired machine as `hide device list` answers it.
pub fn answer(machine: &PeerMachine) -> serde_json::Value {
    serde_json::json!({
        "id": machine.device_id,
        "name": machine.name,
        "connection_id": machine.key,
        "opens": machine.opens,
        "opened_by": machine.opened_by,
        "connected": machine.connected,
        "path": machine.path,
        "reason": machine.reason,
        "update": machine.update,
        "hide": machine.hide,
        "helper_device": machine.helper_device,
        "ssh": machine.ssh,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(key: char) -> PeerMachine {
        PeerMachine {
            key: key.to_string().repeat(KEY_CHARS),
            device_id: format!("device-{key}"),
            name: "Windows PC".to_owned(),
            named: false,
            system: None,
            opens: Some(PeerOpens::Active),
            opened_by: None,
            connected: true,
            settings_copy: false,
            usage_days: false,
            agent_catalog: false,
            project_kind: false,
            bot_talk: false,
            bot_asks: false,
            path: Some(PeerPath::Direct),
            reason: None,
            update: None,
            hide: None,
            wsl: None,
            helper_device: None,
            ssh: None,
        }
    }

    #[test]
    fn a_list_that_is_not_a_list_of_paired_machines_is_refused() {
        assert!(valid(&[machine('a'), machine('b')]));
        assert!(valid(&[]));
        type Break = fn(&mut PeerMachine);
        let mut told = machine('a');
        told.hide = Some(PeerHide {
            version: "1.3.2".to_owned(),
            older: true,
            takes: PeerTakes::Auto,
            auto_match: false,
            tells: true,
        });
        assert!(valid(&[told]));
        let broken: [(&str, Break); 10] = [
            ("a key that is not a key", |m| m.key = "A".repeat(64)),
            ("a short key", |m| m.key.truncate(16)),
            ("a device id that could name a pane", |m| {
                m.device_id = "a:pane:b".into();
            }),
            ("no name", |m| m.name = "  ".into()),
            ("a name with a line break", |m| m.name = "a\nb".into()),
            ("paired in neither direction", |m| m.opens = None),
            ("a path with no connection", |m| m.connected = false),
            ("a distribution with no name", |m| {
                m.wsl = Some(String::new())
            }),
            ("a Hide told with no connection", |m| {
                m.connected = false;
                m.path = None;
                m.hide = Some(PeerHide {
                    version: "1.3.2".to_owned(),
                    older: false,
                    takes: PeerTakes::Manual,
                    auto_match: false,
                    tells: false,
                });
            }),
            ("a version past its bound", |m| {
                m.hide = Some(PeerHide {
                    version: "1".repeat(MAX_VERSION_BYTES + 1),
                    older: false,
                    takes: PeerTakes::Manual,
                    auto_match: false,
                    tells: false,
                });
            }),
        ];
        for (what, change) in broken {
            let mut one = machine('a');
            change(&mut one);
            assert!(!valid(&[one]), "{what}");
        }
        assert!(!valid(&[machine('a'), machine('a')]), "one machine twice");
        let many: Vec<_> = (0..=MAX_PEERS)
            .map(|index| PeerMachine {
                key: format!("{index:064x}"),
                ..machine('a')
            })
            .collect();
        assert!(!valid(&many));
        assert!(valid(&many[1..]));
    }
}
