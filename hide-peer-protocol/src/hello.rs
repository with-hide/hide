//! The first exchange of a connection (PRD D-40, D-65).
//!
//! It is fixed and does not depend on any number: each side writes
//! [`MAGIC`], a big-endian `u32` length and one JSON [`Hello`] on the
//! connection's first stream, so two builds that share no device connection
//! number can still tell each other so and ask for an update
//! ([`Hello::update`]).
//! After it the same stream carries [`HelloFrame`]s for the connection's
//! whole life.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::frame::{self, FrameError};

/// The eight bytes before a [`Hello`]. They never change.
pub const MAGIC: [u8; 8] = *b"HIDEPEER";

/// The most bytes a [`Hello`]'s JSON takes.
pub const MAX_HELLO: usize = 16 * 1024;

/// The number of the stream header and message frame layout
/// ([`crate::stream`], [`crate::frame`]).
pub const FRAMING: u32 = 1;

/// The device connection numbers this build speaks. A number rises only
/// when an older reader would break, at most once a release, and the oldest
/// is the number of the oldest release CI still connects to (D-40).
pub const OLDEST_LINK: u32 = 1;
pub const NEWEST_LINK: u32 = 1;

/// What this build can do beyond its device connection number. A sender
/// uses an act only when the peer listed its capability.
pub const CAPABILITIES: &[&str] = &[
    SSH_PATH,
    SETTINGS_COPY,
    USAGE_DAYS,
    NOTICE_LINES,
    NOTICE_STATE,
    AGENT_CATALOG,
    PROJECT_KIND,
    PEER_UPDATE,
    BOT_TALK,
    BOT_ASKS,
];

/// A connection may run over SSH: this build names each
/// connection it dials and the one a move replaces ([`Hello::dial`],
/// [`Hello::replaces`]), knows [`crate::CloseCode::Probe`], answers `hide
/// device carry --ssh`, and beats on an SSH connection
/// ([`HelloFrame::Beat`]). An SSH connection exists only between two builds
/// that both name it.
pub const SSH_PATH: &str = "ssh_path";

/// A machine's settings may be copied onto a machine it opens (mission-121):
/// this build hands its settings to a machine it holds an active grant to
/// open when that machine asks ([`crate::core::Ask::Settings`]), and asks a
/// machine that opens it for theirs. A machine never asks one that does not
/// name it, so the copy is offered only between two builds that both do.
pub const SETTINGS_COPY: &str = "settings_copy";

/// A machine's usage days may be counted on a machine that opens it: this
/// build hands its own usage days to a machine that holds an active grant
/// to open it when that machine asks ([`crate::core::Ask::Usage`]), and
/// asks a machine it opens for theirs. A machine never asks one that does
/// not name it.
pub const USAGE_DAYS: &str = "usage_days";

/// A notice handed to this build may be a line of 내 차례 no agent row
/// carries (a mission's, a Hide Bot thread's, an automation's) or a batch
/// of lines, named by [`crate::core::Notice::kind`] and
/// [`crate::core::Notice::count`] (mission-126). A machine never hands one
/// to a build that does not name it: that build is handed an agent's line
/// alone, as before.
pub const NOTICE_LINES: &str = "notice_lines";
/// Reads the sender's full set of standing notification tags.
pub const NOTICE_STATE: &str = "notice_state";

/// A machine's agent catalog may be asked by a machine that opens it: this
/// build answers `hide agent catalog --device` for itself to a machine that
/// holds an active grant to open it ([`crate::core::Ask::Catalog`]), and
/// asks a machine it opens for its own (with-hide/hide#3747). A machine
/// never asks one that does not name it: it refuses the command at once as
/// that machine's Hide being too old.
pub const AGENT_CATALOG: &str = "agent_catalog";

/// A machine's own Hide says what a path is among its projects
/// (with-hide/hide#3755): this build answers a machine that holds an active
/// grant to open it ([`crate::core::Ask::Project`]), and asks a machine it
/// opens before it starts an agent there with no branch.
pub const PROJECT_KIND: &str = "project_kind";

/// A machine that opens this one may update it while the two are connected
/// (with-hide/hide#3786): this build tells such a machine how its Hide takes
/// an update and whether it keeps itself matched ([`HelloFrame::Updates`]),
/// follows its [`HelloFrame::Update`] on a connection that lives, answers
/// it with [`HelloFrame::UpdateAnswer`], and takes its
/// [`HelloFrame::AutoMatch`]. A machine asks none of this of a build that
/// does not name it: that build honours an ask only where the two cannot
/// connect, and the asking machine says to update it on that machine.
pub const PEER_UPDATE: &str = "peer_update";

/// A thread here may talk with a bot of a machine this one opens, and a
/// bot here may work for a thread of a machine that opens it (PRD
/// bot-other-device): this build tells such a machine its bots, and reads
/// and answers every message of [`crate::bots`]. A machine sends none of
/// them to one that does not name it, whose bots it therefore lists nowhere.
pub const BOT_TALK: &str = "bot_talk";

/// What a bot at work for another machine asks a person reaches them there
/// (PRD bot-other-device): this build draws the cards and the question of a
/// [`crate::bots::SeatNow`], answers them with
/// [`crate::core::CoreMessage::BotAnswer`], and asks about the work a
/// [`crate::core::CoreMessage::BotLost`] names. A build that names only
/// [`BOT_TALK`] takes a seat's doing and shows none of it, so a machine puts
/// no card, no question and no lost work to one.
pub const BOT_ASKS: &str = "bot_asks";

/// How a machine's Hide takes an update, as its app says
/// ([`HelloFrame::Updates`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Takes {
    /// An official install whose app updates itself and restarts with no
    /// one at it: a machine that opens it may update it.
    Auto,
    /// An official install whose update needs a person there: an app that
    /// cannot replace itself where it stands, one whose restart asks for
    /// the system password, or no app to do it.
    Manual,
    /// A build that is not a release (built from source): it takes no
    /// update, only an install.
    Source,
}

/// Why a [`HelloFrame::UpdateAnswer`] says an update did not start.
pub mod not_started {
    /// The app there looked and found no newer release for its system.
    pub const NONE_NEWER: &str = "none_newer";
    /// The app there could not read the release list.
    pub const CHECK_FAILED: &str = "check_failed";
    /// The download, or its check, failed there.
    pub const DOWNLOAD_FAILED: &str = "download_failed";
    /// Its Hide takes no update from another machine ([`super::Takes`]),
    /// or its app, which would have, closed before it began.
    pub const MANUAL: &str = "manual";
    /// The app there said it restarts into the update, and its installer
    /// failed before the app quit: it runs the version it ran.
    pub const INSTALL_FAILED: &str = "install_failed";

    pub const ALL: [&str; 5] = [
        NONE_NEWER,
        CHECK_FAILED,
        DOWNLOAD_FAILED,
        MANUAL,
        INSTALL_FAILED,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRange {
    pub oldest: u32,
    pub newest: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub framing: u32,
    pub link: LinkRange,
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The sender's Hide version, to name in an update notice.
    pub build: String,
    /// The sender's product device id. It is a claim until admission pairs
    /// it with the connection's key (D-29).
    pub device: String,
    /// The hash of the sender's contract file. Only a build that is not a
    /// release sends it, and two such builds connect only when it matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contract: Option<String>,
    /// "Check the official release, install it and restart": what
    /// [`HelloFrame::Update`] says on a connection that lives, said here
    /// for one that does not, because the two builds share no number and
    /// the connection ends with this exchange. Only a side that holds an
    /// active grant on the reader is heard (D-40).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub update: bool,
    /// What the sender calls itself now (a Mac's computer name), so a
    /// machine already paired with it shows a new name from its next
    /// connection without pairing again. A paired machine's own record
    /// keeps a name its operator gave it; a sender that predates it says
    /// none and keeps the name it paired under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The system the sender runs on, spelled as a device's `host.platform`
    /// (`macos aarch64`, `windows x86_64`, `linux x86_64`), so a paired
    /// machine's row names it, kept beside [`Hello::name`] for while the
    /// two are not connected. A sender that predates it says none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<String>,
    /// The dialer's name for this connection, drawn at random for each one
    /// it dials; the accepting side sends none. Both ends read it from the
    /// dialer's hello, so both name the connection alike for its life.
    /// `0` names nothing: a build before [`SSH_PATH`] sends none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub dial: u64,
    /// The [`Hello::dial`] of the connection this one replaces, when the
    /// dialer moved a live connection to another path; `0` otherwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub replaces: u64,
    /// The names of the connections the dialer knows a move replaced
    /// lately, beside [`Hello::replaces`]: an end that never saw a link of a
    /// chain still refuses the ones before it when they arrive late. At most
    /// [`MAX_SUPERSEDES`] are read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<u64>,
}

/// The most names [`Hello::supersedes`] carries.
pub const MAX_SUPERSEDES: usize = 8;

fn is_zero(number: &u64) -> bool {
    *number == 0
}

impl Hello {
    /// This build's hello. `release` is whether the build is an official
    /// release, which is governed by the numbers alone.
    pub fn ours(build: &str, device: &str, release: bool) -> Self {
        Self {
            framing: FRAMING,
            link: LinkRange {
                oldest: OLDEST_LINK,
                newest: NEWEST_LINK,
            },
            capabilities: CAPABILITIES.iter().map(|name| (*name).to_owned()).collect(),
            build: build.to_owned(),
            device: device.to_owned(),
            contract: (!release).then(crate::contract::hash),
            update: false,
            name: None,
            system: None,
            dial: 0,
            replaces: 0,
            supersedes: Vec::new(),
        }
    }

    /// The magic, the length and the JSON, ready to write.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let body = serde_json::to_vec(self).map_err(FrameError::Json)?;
        if body.len() > MAX_HELLO {
            return Err(FrameError::TooLong {
                length: body.len(),
                max: MAX_HELLO,
            });
        }
        let mut bytes = Vec::with_capacity(PREFIX_BYTES + body.len());
        bytes.extend_from_slice(&MAGIC);
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&body);
        Ok(bytes)
    }

    pub fn decode(body: &[u8]) -> Result<Self, FrameError> {
        frame::decode(body)
    }
}

/// The magic and the length before a hello's JSON.
pub const PREFIX_BYTES: usize = MAGIC.len() + frame::LENGTH_BYTES;

/// How many bytes of JSON follow `prefix`, or `None` when the stream does
/// not start with [`MAGIC`] or names more than [`MAX_HELLO`].
pub fn body_length(prefix: [u8; PREFIX_BYTES]) -> Option<usize> {
    let (magic, length) = prefix.split_at(MAGIC.len());
    if magic != MAGIC {
        return None;
    }
    let length = u32::from_be_bytes(length.try_into().ok()?) as usize;
    (length <= MAX_HELLO).then_some(length)
}

/// What two builds agreed to speak.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    /// The newest device connection number both speak.
    pub link: u32,
    /// The capabilities both listed.
    pub capabilities: BTreeSet<String>,
}

impl Agreed {
    pub fn has(&self, capability: &str) -> bool {
        self.capabilities.contains(capability)
    }
}

/// Which side has to update before the two connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    Ours,
    Theirs,
    /// Two builds that are not releases and whose contract files differ:
    /// neither is older by a number.
    Either,
}

/// Decides what two hellos share, the same way on both sides. `Err` names
/// the side that is behind; the connection is closed
/// [`crate::CloseCode::UpdateNeeded`] and both show an update notice.
pub fn agree(ours: &Hello, theirs: &Hello) -> Result<Agreed, Behind> {
    if ours.framing != theirs.framing {
        return Err(if ours.framing < theirs.framing {
            Behind::Ours
        } else {
            Behind::Theirs
        });
    }
    if ours.link.newest < theirs.link.oldest {
        return Err(Behind::Ours);
    }
    if theirs.link.newest < ours.link.oldest {
        return Err(Behind::Theirs);
    }
    if let (Some(ours), Some(theirs)) = (&ours.contract, &theirs.contract)
        && ours != theirs
    {
        return Err(Behind::Either);
    }
    let theirs_can: BTreeSet<&str> = theirs.capabilities.iter().map(String::as_str).collect();
    Ok(Agreed {
        link: ours.link.newest.min(theirs.link.newest),
        capabilities: ours
            .capabilities
            .iter()
            .filter(|name| theirs_can.contains(name.as_str()))
            .cloned()
            .collect(),
    })
}

/// The state of the grant the sender gives the reader, as the reader may
/// know it. A machine learns nothing about another machine's grant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantState {
    /// No grant, and none that was taken away.
    None,
    /// Saved by the host, not yet confirmed by the guest: it opens nothing.
    Pending,
    Active,
    Paused,
    /// The host took it away.
    Revoked,
}

/// What travels on the hello stream after the first exchange.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum HelloFrame {
    /// The grant the sender gives the reader, sent once after the first
    /// exchange and again whenever it changes. A stream the reader opens
    /// carries `generation` (D-62, D-66).
    Grant { state: GrantState, generation: u64 },
    /// "Check the official release, install it and restart." Only a side
    /// that holds an active grant on the reader sends it (D-40).
    Update,
    /// The answer to [`HelloFrame::Update`]: the update started (the app
    /// there restarts into it), or why not ([`not_started`]). Sent also for
    /// an update the sender began because it keeps itself matched
    /// ([`HelloFrame::AutoMatch`]).
    UpdateAnswer {
        started: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// How the sender's Hide takes an update and whether it keeps itself
    /// matched to the machines that open it, to a machine that may open it
    /// and named [`PEER_UPDATE`]: sent once after the first exchange and
    /// again whenever either changes.
    Updates { takes: Takes, auto_match: bool },
    /// "Keep yourself matched to the machines that open you": once on, the
    /// reader updates itself whenever a machine that opens it runs a newer
    /// Hide. Only a side that holds an active grant on the reader sends it,
    /// and only to one that named [`PEER_UPDATE`].
    AutoMatch { on: bool },
    /// "This end still hears you": sent on an SSH connection between two
    /// builds that name [`SSH_PATH`], so a carrier that went silent is
    /// closed on both ends, where neither `sshd` nor the pipe would notice.
    Beat,
}

impl HelloFrame {
    pub const TYPES: [&'static str; 6] = [
        "grant",
        "update",
        "update_answer",
        "beat",
        "updates",
        "auto_match",
    ];

    /// `None` for a type this build does not know.
    pub fn parse(body: &[u8]) -> Result<Option<Self>, FrameError> {
        match frame::message_type(body)? {
            Some(name) if Self::TYPES.contains(&name.as_str()) => frame::decode(body).map(Some),
            _ => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(oldest: u32, newest: u32, capabilities: &[&str], contract: Option<&str>) -> Hello {
        Hello {
            framing: FRAMING,
            link: LinkRange { oldest, newest },
            capabilities: capabilities.iter().map(|name| (*name).to_owned()).collect(),
            build: "1.3.0".into(),
            device: "device".into(),
            contract: contract.map(str::to_owned),
            update: false,
            name: None,
            system: None,
            dial: 0,
            replaces: 0,
            supersedes: Vec::new(),
        }
    }

    #[test]
    fn overlapping_numbers_connect_at_the_newest_both_speak() {
        let agreed = agree(
            &hello(1, 3, &["a", "b"], None),
            &hello(2, 5, &["b", "c"], None),
        )
        .expect("the ranges overlap");
        assert_eq!(agreed.link, 3);
        assert!(agreed.has("b") && !agreed.has("a") && !agreed.has("c"));
    }

    #[test]
    fn the_side_whose_newest_is_below_the_others_oldest_is_behind() {
        assert_eq!(
            agree(&hello(1, 1, &[], None), &hello(2, 3, &[], None)),
            Err(Behind::Ours)
        );
        assert_eq!(
            agree(&hello(2, 3, &[], None), &hello(1, 1, &[], None)),
            Err(Behind::Theirs)
        );
    }

    #[test]
    fn two_development_builds_connect_only_with_the_same_contract() {
        let ours = hello(1, 1, &[], Some("aa"));
        assert_eq!(
            agree(&ours, &hello(1, 1, &[], Some("bb"))),
            Err(Behind::Either)
        );
        assert!(agree(&ours, &hello(1, 1, &[], Some("aa"))).is_ok());
        // A release is governed by its numbers alone.
        assert!(agree(&ours, &hello(1, 1, &[], None)).is_ok());
    }

    #[test]
    fn a_hello_reads_back_and_ignores_what_it_does_not_know() {
        let ours = Hello::ours("1.3.0", "device", false);
        assert!(ours.contract.is_some());
        let bytes = ours.encode().unwrap();
        let prefix: [u8; PREFIX_BYTES] = bytes[..PREFIX_BYTES].try_into().unwrap();
        let length = body_length(prefix).expect("our own prefix");
        assert_eq!(
            Hello::decode(&bytes[PREFIX_BYTES..PREFIX_BYTES + length]).unwrap(),
            ours
        );

        let later = br#"{"framing":1,"link":{"oldest":1,"newest":9,"note":"x"},"build":"9","device":"d","mood":"fine"}"#;
        let read = Hello::decode(later).expect("unknown fields are ignored");
        assert_eq!(read.link.newest, 9);
        // An update is asked for only by a hello that says so, and a hello
        // that asks for none is the hello an earlier reader knows.
        assert!(!read.update);
        // The field is left out; a capability may still name updates.
        assert!(!String::from_utf8_lossy(&bytes).contains("\"update\":"));
        assert_eq!(read.name, None, "a hello from before names says none");
        assert_eq!(read.system, None, "a hello from before systems says none");
        assert!(!String::from_utf8_lossy(&bytes).contains("system"));
        let named = Hello {
            name: Some("작업용 MacBook Pro".to_owned()),
            system: Some("windows x86_64".to_owned()),
            ..ours.clone()
        };
        let bytes = named.encode().unwrap();
        assert_eq!(Hello::decode(&bytes[PREFIX_BYTES..]).unwrap(), named);
        let asking = Hello {
            update: true,
            ..ours.clone()
        };
        let bytes = asking.encode().unwrap();
        assert!(Hello::decode(&bytes[PREFIX_BYTES..]).unwrap().update);
        assert_eq!(HelloFrame::parse(br#"{"t":"later_thing"}"#).unwrap(), None);
        assert_eq!(
            HelloFrame::parse(br#"{"t":"beat"}"#).unwrap(),
            Some(HelloFrame::Beat)
        );
        // A connection's names travel only when there are some, and read
        // back as written; a hello without them names nothing.
        assert!(!String::from_utf8_lossy(&ours.encode().unwrap()).contains("dial"));
        let moved = Hello {
            dial: 7,
            replaces: 5,
            supersedes: vec![3],
            ..ours.clone()
        };
        let bytes = moved.encode().unwrap();
        let read = Hello::decode(&bytes[PREFIX_BYTES..]).unwrap();
        assert_eq!((read.dial, read.replaces, read.supersedes), (7, 5, vec![3]));
        assert_eq!(Hello::decode(later).unwrap().dial, 0);
        assert_eq!(body_length(*b"NOTHIDE!\0\0\0\x01"), None);
    }

    /// What a machine tells of its updates and the matching it is asked
    /// for read back as written, and a reader from before them skips both
    /// as a frame of a later build (with-hide/hide#3786).
    #[test]
    fn update_facts_and_auto_match_read_back_and_an_earlier_reader_skips_them() {
        let told = HelloFrame::Updates {
            takes: Takes::Auto,
            auto_match: true,
        };
        let bytes = serde_json::to_vec(&told).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&bytes),
            r#"{"t":"updates","takes":"auto","auto_match":true}"#
        );
        assert_eq!(HelloFrame::parse(&bytes).unwrap(), Some(told));
        let asked = HelloFrame::AutoMatch { on: false };
        let bytes = serde_json::to_vec(&asked).unwrap();
        assert_eq!(HelloFrame::parse(&bytes).unwrap(), Some(asked));
        // A build before them knows four types and reads these as later ones.
        let earlier = ["grant", "update", "update_answer", "beat"];
        for frame in [
            r#"{"t":"updates","takes":"source","auto_match":false}"#,
            r#"{"t":"auto_match","on":true}"#,
        ] {
            let name = frame::message_type(frame.as_bytes()).unwrap().unwrap();
            assert!(!earlier.contains(&name.as_str()));
        }
        assert!(CAPABILITIES.contains(&PEER_UPDATE));
    }
}
