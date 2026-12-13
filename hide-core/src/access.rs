//! External tools' connections to this core (PRD hide-external-control,
//! PRD external-connections).
//!
//! A program outside every Hide pane on the core's own machine (a chat
//! gateway, a cron job, a script) asks once with `hide bot request
//! --name <name> (--bot <id|name> | --full)`; the operator approves or
//! refuses it from Settings, and from then on the program runs as that
//! connection. A connection is one of two kinds ([`Mode`]): a bot
//! connection talks with one Hide Bot bot and nothing else, and a full
//! connection runs the ordinary `hide` commands as the operator does.
//!
//! The tool makes its key itself and keeps it in an owner-only file under
//! its own home; this core keeps only the key's SHA-256 (as phone pairing
//! keeps a phone's credential), so the connection list on disk proves
//! nothing to whoever reads it. A request waits in memory alone: a restart
//! drops it, and the tool asks again. Approved connections are this file
//! (`hide_kit::layout::access_store`), which moves with the core.
//!
//! The operator can also make a connection first, from a bot's overview or
//! Settings: a name and a kind that wait, as an invite, for a program to
//! join with the one-time code the screen shows (`hide bot join <code>`).
//! The invite and its code live in memory alone, like a request: a restart
//! drops them, and the operator makes the connection again.
//!
//! Every connection lives on the core's own machine (D-07): the bootstrap
//! socket that takes a key is the core's local one, so the store names no
//! machine, and a bot connection's bot is this machine's (D-25).

use std::collections::VecDeque;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Approved connections at most (D-21).
pub const MAX_CONNECTIONS: usize = 16;
/// Requests waiting for the operator at most, one per name (D-21).
pub const MAX_PENDING: usize = 4;
/// Bots the operator made that no program has joined yet, at most, apart
/// from the requests; each holds one of the sixteen seats while its code is
/// live.
pub const MAX_INVITES: usize = 4;
/// How long a made bot's code joins it, from its making or its new code.
pub const INVITE_TTL_MS: u64 = 10 * 60_000;
/// A code's length in [`CODE_ALPHABET`] characters: sixty random bits, which
/// no program of the account guesses over the private socket in ten
/// minutes, so a wrong code needs no count of its own.
pub const CODE_LEN: usize = 12;
/// Crockford's base 32: digits and capitals without I, L, O and U, so a code
/// reads the same aloud and in any font.
pub const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// How many ended requests and connections are remembered, through every
/// save and restart, so each command of a tool says why it ended until it
/// requests again; past it the oldest goes first and reads as never known.
const MAX_ENDED: usize = 64;
/// The longest name a tool may choose.
pub const NAME_LIMIT: usize = 64;
/// A connection's last use is moved, and the store saved for it, at most
/// once a minute per tool (B34).
pub const USE_INTERVAL_MS: u64 = 60_000;
/// The store's size at most: sixteen connections and [`MAX_ENDED`] short
/// records of ended ones.
pub(crate) const READ_CAP: u64 = 256 * 1024;
/// An [`Ended`] reason is part of the schema: `Stored::ended` holds the typed
/// reason, so a build that does not know one fails the whole decode and
/// starts with no connection. A new reason therefore needs a new schema
/// version, which an older build refuses by its number, not by that failure.
/// Schema 3 replaced a connection's mode, own work or the whole Hide, with
/// its kind, a bot or full (PRD external-connections D-35): an older build
/// refuses the newer schema and starts with no tool connected, so a bot
/// connection never opens there as the whole Hide. Schemas 1 and 2 are read
/// once more on load ([`decode`]).
const SCHEMA_VERSION: u32 = 3;

/// What an approved connection reaches (PRD external-connections D-10):
/// one Hide Bot bot to talk with, or every `hide` command the operator
/// runs.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mode {
    /// Talks with bot `bot`, by its id, which a rename of the bot leaves as
    /// it is (D-32): its threads, posts, replies and files, and nothing
    /// else of Hide (`Need::Talk`).
    Bot { bot: String },
    /// Every command the operator runs, but adding or removing a device
    /// (D-11).
    Full,
}

impl Mode {
    /// The kind alone, as a diagnostic record and the usage statistics name
    /// it: no bot id, which is the operator's own name for a bot.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bot { .. } => "bot",
            Self::Full => "full",
        }
    }

    /// The bot a bot connection talks with.
    pub fn bot(&self) -> Option<&str> {
        match self {
            Self::Bot { bot } => Some(bot),
            Self::Full => None,
        }
    }
}

/// A name a tool may ask under: letters, digits, `.`, `_` and `-`, starting
/// with a letter or a digit, so it reads the same in a letter's sender and
/// on the screen.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= NAME_LIMIT
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

/// A name a new bot may take: a [`valid_name`] that is a file name on every
/// system, since its key file is `<name>.key` (no `CON`, `NUL`, `COM1`, nor a
/// trailing dot). Asked only where a name is taken anew, a request or a made
/// bot, so a connection an earlier build saved keeps its name.
pub fn reservable_name(name: &str) -> bool {
    valid_name(name) && !hide_platform::path::win32_rewrites(name)
}

/// A key as a tool makes it: 32 random bytes in lowercase hex.
pub fn valid_key(key: &str) -> bool {
    key.len() == 64
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A code as a program wrote it, in its one form: capitals, without the
/// dashes and spaces it is shown with; `None` when it is not a code.
pub fn normalize_code(text: &str) -> Option<String> {
    let code: String = text
        .chars()
        .filter(|character| !matches!(character, '-' | ' '))
        .map(|character| character.to_ascii_uppercase())
        .collect();
    (code.len() == CODE_LEN && code.bytes().all(|byte| CODE_ALPHABET.contains(&byte)))
        .then_some(code)
}

/// A code as the screen and the sentence show it: groups of four.
pub fn spaced_code(code: &str) -> String {
    code.as_bytes()
        .chunks(4)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// Whether two bot names are the same name: a home keeps `<name>.key`, and
/// macOS and Windows read file names without case, so `Hermes` and `hermes`
/// are one name everywhere.
pub fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The SHA-256 of `key`, which is all this core keeps of it.
pub fn key_hash(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}

/// A request's id, which its connection keeps once approved: sixteen
/// random lowercase hex digits hided draws when it asks (`Call::Request`),
/// so nothing of the key leaves the store; a new key (a request after a
/// disconnect) is a new connection (D-40).
pub fn valid_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// `a == b` in time that depends only on their lengths.
fn same_hash(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0_u8, |differs, (x, y)| differs | (x ^ y))
            == 0
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    /// The program that asked, as the kernel named the requesting process's
    /// parent; shown, never trusted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub program: Option<String>,
    pub created_ms: u64,
    pub last_used_ms: u64,
    pub key_sha256: String,
    /// The posts and replies its bot's threads took from it (PRD
    /// external-connections B1), counted as each is taken.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub posts: u64,
}

fn is_zero(count: &u64) -> bool {
    *count == 0
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pending {
    pub id: String,
    /// The id this name's request first stood under: a newer request of the
    /// name that takes its place keeps it, so the 내 차례 line and its one
    /// notice stay the same line (PRD external-connections B22).
    pub line: String,
    pub name: String,
    /// What the tool asked for (D-13): the operator approves or refuses it
    /// as it is.
    pub mode: Mode,
    pub program: Option<String>,
    pub requested_ms: u64,
    key_sha256: String,
}

/// A connection the operator made that waits for a program to join it with
/// its code (`hide bot join`). Memory only: never in the store and never in
/// the snapshot, which carry its name, mode and time alone.
#[derive(Clone, Eq, PartialEq)]
pub struct Invite {
    /// The connection's id once a program joins.
    pub id: String,
    pub name: String,
    pub mode: Mode,
    code: String,
    /// When its code was drawn: made, or given a new code.
    pub created_ms: u64,
    /// When its code stops joining; past it the row stays, says so and
    /// holds no seat, until the operator asks a new code or cancels it.
    pub expires_ms: u64,
}

impl Invite {
    pub fn live(&self, now_ms: u64) -> bool {
        now_ms < self.expires_ms
    }

    /// The code, for the window that made the bot and nothing else.
    pub fn code(&self) -> &str {
        &self.code
    }
}

/// Leaves the code out, so no diagnostic or panic message carries it.
impl fmt::Debug for Invite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Invite")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("mode", &self.mode)
            .field("expires_ms", &self.expires_ms)
            .finish_non_exhaustive()
    }
}

/// Why a key no longer reaches a request or a connection.
/// A new reason needs a bump of `SCHEMA_VERSION`, since an older build fails
/// to read a reason it does not know.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ended {
    /// The operator refused the request (B7).
    Refused,
    /// A newer request pushed it out of the four (B9).
    Expired,
    /// The operator disconnected the tool (B13).
    Revoked,
    /// A connection of an earlier build that is no kind now: a View only
    /// one (mission-87 D4) or one of its own work (PRD external-connections
    /// D-14). It asks again as a bot connection or a full one rather than
    /// gain either unasked.
    Reapprove,
    /// The operator deleted the bot a bot connection talked with (D-22).
    BotDeleted,
}

impl Ended {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Refused => "access_refused",
            Self::Expired => "access_request_expired",
            Self::Revoked => "access_revoked",
            Self::Reapprove => "access_reapprove",
            Self::BotDeleted => "access_bot_deleted",
        }
    }
}

/// Where a key stands, as `hide bot request` and `status` answer it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Standing {
    Pending {
        id: String,
        name: String,
    },
    Connected(Connection),
    Ended(Ended),
    /// This core does not know the key: never asked, a request waiting
    /// when this core last stopped, or one ended before the newest
    /// [`MAX_ENDED`] ends.
    Unknown,
}

/// A request's refusal before it reaches the operator.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RequestRefusal {
    /// Sixteen tools are connected (B10).
    Limit,
    /// A connected tool, or a bot the operator made, already has this name
    /// (D-20).
    NameTaken,
    /// A new request named neither a bot nor the full Hide
    /// (PRD external-connections D-13).
    ModeRequired,
}

impl RequestRefusal {
    pub fn reason(self) -> &'static str {
        match self {
            Self::Limit => "access_limit",
            Self::NameTaken => "access_name_taken",
            Self::ModeRequired => MODE_REQUIRED,
        }
    }
}

/// A new request that names neither a bot nor the full Hide (D-13).
pub const MODE_REQUIRED: &str = "access_mode_required";
/// A bot connection's request, made connection or command named a bot this
/// machine has no bot of, by id or name (D-13, B28).
pub const BOT_UNKNOWN: &str = "access_bot_unknown";
/// A bot connection's request or command while Hide Bot is off (D-22,
/// B30): the connection stands and runs again once it is on.
pub const BOT_OFF: &str = "access_bot_off";
/// A bot connection ran a command that is no talk with its bot, or named
/// another bot (B6, B16).
pub const BOT_TALK_ONLY: &str = "access_bot_talk_only";
/// A connection's reply to a thread whose card waits for the operator
/// (PRD external-connections D-28, B13): only Hide answers a card that
/// allows a command or an edit.
pub const APPROVAL_OPERATOR_ONLY: &str = "access_approval_operator_only";
/// A connection's post or reply, or its wait on a thread, past
/// [`crate::model::DESK_CONNECTION_IN_FLIGHT`] going at once (D-30, B17).
pub const IN_FLIGHT: &str = "access_in_flight";

/// What one request did, for the diagnostic record and the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Requested {
    pub standing: Standing,
    /// A new request was put up, or a waiting one of the same name merged.
    pub put_up: bool,
    /// The request this one pushed out of the four, by id.
    pub expired: Option<String>,
}

/// Whether `context` is the own context of a caller over the whole Hide that
/// has no checkout: Desk's (`desk_context`) or a bot connection's
/// ([`access_context`]). A bot whose folder a registered checkout holds has
/// that checkout's context instead, and a pane's is its checkout's.
pub fn is_checkoutless_context(context: &crate::workspace_control::Context) -> bool {
    context.workspace_id == crate::workspace_control::DESK_CALLER
        || context
            .workspace_id
            .strip_prefix(&format!(
                "{}{}:",
                crate::delivery::HIDE_PREFIX,
                crate::delivery::HIDE_ACCESS_ROLE
            ))
            .is_some()
}

/// The context a tool's command carries when the folder it ran in is no
/// registered checkout: its connection on the core's machine, with no
/// checkout, as Desk's carries Desk (`crate::desk::desk_context`).
pub fn access_context(node: &str, connection: &str) -> crate::workspace_control::Context {
    let identity = format!(
        "{}{}:{connection}",
        crate::delivery::HIDE_PREFIX,
        crate::delivery::HIDE_ACCESS_ROLE
    );
    crate::workspace_control::Context {
        device_id: node.into(),
        workspace_id: identity.clone(),
        checkout_id: identity,
        checkout_path: String::new(),
    }
}

/// What hided asks the core for a tool. Each names the key by its hash
/// alone; hided hashes the key the tool sent and forgets it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Call {
    /// `hide bot request`: put up, or answer where the key stands.
    Request {
        name: String,
        key_sha256: String,
        program: Option<String>,
        /// The id a request this call puts up takes ([`valid_id`]).
        id: String,
        /// What the tool asks for, a bot by its id or name or the full
        /// Hide; a key the core does not know is refused without it
        /// ([`MODE_REQUIRED`], D-13), and a known key is answered where it
        /// stands whatever it names.
        mode: Option<Mode>,
    },
    /// `hide bot status`: where the key stands, putting nothing up.
    Status { key_sha256: String },
    /// `hide bot join <code>`: the bot the operator made with this code
    /// becomes the connection of this key, or a key already joined answers
    /// where it stands.
    Join {
        code: String,
        key_sha256: String,
        program: Option<String>,
    },
    /// The operator makes a connection (a window's call only): hided draws
    /// its id and code.
    Invite {
        id: String,
        code: String,
        name: String,
        mode: Mode,
    },
    /// A new code for a made bot, with ten minutes again.
    Renew { id: String, code: String },
    /// A made bot's code again, while it is live, for the sentence the
    /// window copies.
    Code { id: String },
    /// `hide bot leave`: the tool ends its own connection (B14).
    Leave { key_sha256: String },
    /// A tool's command: the connection its key proves, for a credential.
    Prove { key_sha256: String },
    /// A command run on that credential: the connection's kind now, which
    /// also moves its last use (B34).
    Check { id: String },
    /// `hide bot status --all`: the section as the screen reads it (B17).
    List,
}

/// The connection list as its file keeps it.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Stored {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub connections: Vec<Connection>,
    /// The requests and connections that ended, oldest first, at most
    /// [`MAX_ENDED`]: schema 1's View only connections and schema 2's
    /// own-work ones as [`Ended::Reapprove`] (mission-87 D4, PRD
    /// external-connections D-14), and every end since, so each command of
    /// the tool, after any restart, says the one reason until it requests
    /// again with a new key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<Gone>,
}

/// A schema 1 connection: a level where schema 2 has a mode.
#[derive(Deserialize)]
struct ConnectionV1 {
    id: String,
    name: String,
    level: LevelV1,
    #[serde(default)]
    program: Option<String>,
    created_ms: u64,
    last_used_ms: u64,
    key_sha256: String,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum LevelV1 {
    View,
    Act,
}

#[derive(Deserialize)]
struct StoredV1 {
    #[serde(default)]
    connections: Vec<ConnectionV1>,
}

/// A schema 2 connection: a mode, the whole Hide or its own work, where
/// schema 3 has a kind.
#[derive(Deserialize)]
struct ConnectionV2 {
    id: String,
    name: String,
    mode: ModeV2,
    #[serde(default)]
    program: Option<String>,
    created_ms: u64,
    last_used_ms: u64,
    key_sha256: String,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ModeV2 {
    All,
    Own,
}

#[derive(Deserialize)]
struct StoredV2 {
    #[serde(default)]
    connections: Vec<ConnectionV2>,
}

/// An earlier schema's connections moved: those that keep their reach as a
/// full connection, and those that ask again, ended as [`Ended::Reapprove`].
fn moved(
    connections: impl IntoIterator<Item = (bool, Connection)>,
) -> (Vec<Connection>, Vec<Gone>) {
    let (full, ended): (Vec<_>, Vec<_>) = connections.into_iter().partition(|(full, _)| *full);
    (
        full.into_iter().map(|(_, connection)| connection).collect(),
        ended
            .into_iter()
            .map(|(_, connection)| Gone {
                key_sha256: connection.key_sha256,
                id: Some(connection.id),
                ended: Ended::Reapprove,
            })
            .collect(),
    )
}

pub(crate) fn encode(stored: &Stored) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(stored).map_err(|error| error.to_string())
}

/// Reads the file. An earlier schema moves on load: what reached the whole
/// Hide (schema 1's Act, schema 2's all mode) is a full connection, and what
/// reached less (schema 1's View only, mission-87 D4; schema 2's own work,
/// PRD external-connections D-14) is left out and its key asks the operator
/// again, so no tool reaches more than the operator approved. A newer
/// schema is refused, which starts this build with no tool connected.
pub(crate) fn decode(bytes: &[u8]) -> Result<Stored, String> {
    #[derive(Deserialize)]
    struct Version {
        #[serde(default)]
        schema_version: u32,
    }
    let version: Version = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let read = |error: serde_json::Error| error.to_string();
    let earlier = |(connections, ended)| Stored {
        schema_version: SCHEMA_VERSION,
        connections,
        ended,
    };
    let mut stored = match version.schema_version {
        0 | 1 => {
            let old: StoredV1 = serde_json::from_slice(bytes).map_err(read)?;
            earlier(moved(old.connections.into_iter().map(|connection| {
                (
                    connection.level == LevelV1::Act,
                    Connection {
                        id: connection.id,
                        name: connection.name,
                        mode: Mode::Full,
                        program: connection.program,
                        created_ms: connection.created_ms,
                        last_used_ms: connection.last_used_ms,
                        key_sha256: connection.key_sha256,
                        posts: 0,
                    },
                )
            })))
        }
        2 => {
            let old: StoredV2 = serde_json::from_slice(bytes).map_err(read)?;
            earlier(moved(old.connections.into_iter().map(|connection| {
                (
                    connection.mode == ModeV2::All,
                    Connection {
                        id: connection.id,
                        name: connection.name,
                        mode: Mode::Full,
                        program: connection.program,
                        created_ms: connection.created_ms,
                        last_used_ms: connection.last_used_ms,
                        key_sha256: connection.key_sha256,
                        posts: 0,
                    },
                )
            })))
        }
        SCHEMA_VERSION => serde_json::from_slice(bytes).map_err(read)?,
        newer => return Err(format!("schema {newer} is newer than this build reads")),
    };
    stored
        .connections
        .retain(|connection| valid_name(&connection.name) && connection.key_sha256.len() == 64);
    stored.connections.truncate(MAX_CONNECTIONS);
    // The ended keys, read back as [`Access::end`] keeps them: each a key's
    // hash, once with its newest reason, none a standing connection's, the
    // newest MAX_ENDED (verify round 1, F1).
    let mut seen = std::collections::BTreeSet::new();
    let mut ended: Vec<Gone> = std::mem::take(&mut stored.ended)
        .into_iter()
        .rev()
        .filter(|gone| {
            gone.key_sha256.len() == 64
                && !stored
                    .connections
                    .iter()
                    .any(|connection| same_hash(&connection.key_sha256, &gone.key_sha256))
                && seen.insert(gone.key_sha256.clone())
        })
        .take(MAX_ENDED)
        .collect();
    ended.reverse();
    stored.ended = ended;
    Ok(stored)
}

/// The connections, the waiting requests and the recently ended keys. Pure:
/// the runtime saves, records and publishes what each step changed.
#[derive(Debug, Default)]
pub struct Access {
    connections: Vec<Connection>,
    pending: Vec<Pending>,
    invites: Vec<Invite>,
    /// The keys and records that ended, by the key's hash and the
    /// connection's or request's id, newest last, at most [`MAX_ENDED`],
    /// written back with every save ([`Stored::ended`]).
    ended: VecDeque<Gone>,
}

/// A key or record that ended, and why.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    key_sha256: String,
    /// The connection's or request's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    ended: Ended,
}

impl Access {
    pub fn restored(stored: Stored) -> Self {
        Self {
            connections: stored.connections,
            ended: stored.ended.into(),
            ..Self::default()
        }
    }

    pub fn stored(&self) -> Stored {
        Stored {
            schema_version: SCHEMA_VERSION,
            connections: self.connections.clone(),
            ended: self.ended.iter().cloned().collect(),
        }
    }

    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    pub fn pending(&self) -> &[Pending] {
        &self.pending
    }

    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// The seats taken of the sixteen: the connections and the made bots
    /// whose code is live.
    fn seats(&self, now_ms: u64) -> usize {
        self.connections.len()
            + self
                .invites
                .iter()
                .filter(|invite| invite.live(now_ms))
                .count()
    }

    /// Whether a connection or a made bot holds `name`.
    fn bot_named(&self, name: &str) -> bool {
        self.connections
            .iter()
            .any(|connection| same_name(&connection.name, name))
            || self
                .invites
                .iter()
                .any(|invite| same_name(&invite.name, name))
    }

    pub fn connection(&self, id: &str) -> Option<&Connection> {
        self.connections
            .iter()
            .find(|connection| connection.id == id)
    }

    /// Where the key whose hash is `key_sha256` stands. Every record is
    /// compared, so the time taken does not say which one matched.
    pub fn standing(&self, key_sha256: &str) -> Standing {
        let mut found = Standing::Unknown;
        for connection in &self.connections {
            if same_hash(&connection.key_sha256, key_sha256) {
                found = Standing::Connected(connection.clone());
            }
        }
        for pending in &self.pending {
            if same_hash(&pending.key_sha256, key_sha256) {
                found = Standing::Pending {
                    id: pending.id.clone(),
                    name: pending.name.clone(),
                };
            }
        }
        if found == Standing::Unknown
            && let Some(ended) = self
                .ended
                .iter()
                .rev()
                .find(|gone| same_hash(&gone.key_sha256, key_sha256))
                .map(|gone| gone.ended)
        {
            found = Standing::Ended(ended);
        }
        found
    }

    /// Why connection or request `id` ended, while the record of it lasts:
    /// a command already running on its credential is told the same as its
    /// key's next look (B27, B29).
    pub fn ended_of(&self, id: &str) -> Option<Ended> {
        self.ended
            .iter()
            .rev()
            .find(|gone| gone.id.as_deref() == Some(id))
            .map(|gone| gone.ended)
    }

    /// `hide bot request` for `name` with the key whose hash is
    /// `key_sha256`, asking for `mode`. A key already known answers where
    /// it stands, so the same command asked again converges (engineering
    /// 11); a new key names what it asks for (D-13) and is put up for the
    /// operator, merged with a waiting request of the same name, and past
    /// four the oldest waiting request is dropped (B9). A bot it names is
    /// judged by the runtime, which knows the bots, before this.
    pub fn request(
        &mut self,
        name: &str,
        key_sha256: &str,
        program: Option<String>,
        now_ms: u64,
        id: String,
        mode: Option<Mode>,
    ) -> Result<Requested, RequestRefusal> {
        let standing = self.standing(key_sha256);
        if standing != Standing::Unknown {
            return Ok(Requested {
                standing,
                put_up: false,
                expired: None,
            });
        }
        let mode = mode.ok_or(RequestRefusal::ModeRequired)?;
        if self.bot_named(name) {
            return Err(RequestRefusal::NameTaken);
        }
        if self.seats(now_ms) >= MAX_CONNECTIONS {
            return Err(RequestRefusal::Limit);
        }
        let mut request = Pending {
            id: id.clone(),
            line: id.clone(),
            name: name.to_owned(),
            mode,
            program,
            requested_ms: now_ms,
            key_sha256: key_sha256.to_owned(),
        };
        let mut expired = None;
        if let Some(same) = self
            .pending
            .iter()
            .position(|pending| same_name(&pending.name, name))
        {
            // One waiting request per name (B9): the newer key takes its
            // place, and the older key's next look reads it as expired.
            let earlier = self.pending.remove(same);
            request.line = earlier.line;
            self.end(earlier.key_sha256, Some(earlier.id), Ended::Expired);
        } else if self.pending.len() >= MAX_PENDING {
            let oldest = self.pending.remove(0);
            expired = Some(oldest.id.clone());
            self.end(oldest.key_sha256, Some(oldest.id), Ended::Expired);
        }
        self.pending.push(request);
        Ok(Requested {
            standing: Standing::Pending {
                id,
                name: name.to_owned(),
            },
            put_up: true,
            expired,
        })
    }

    /// The operator approves the waiting request `id` for what it asked
    /// (B4, D-13).
    pub fn approve(&mut self, id: &str, now_ms: u64) -> Result<&Connection, &'static str> {
        let index = self
            .pending
            .iter()
            .position(|pending| pending.id == id)
            .ok_or("access_request_gone")?;
        if self.seats(now_ms) >= MAX_CONNECTIONS {
            return Err("access_limit");
        }
        if self.bot_named(&self.pending[index].name) {
            return Err("access_name_taken");
        }
        let pending = self.pending.remove(index);
        self.connections.push(Connection {
            id: pending.id,
            name: pending.name,
            mode: pending.mode,
            program: pending.program,
            created_ms: now_ms,
            last_used_ms: now_ms,
            key_sha256: pending.key_sha256,
            posts: 0,
        });
        Ok(self.connections.last().expect("just pushed"))
    }

    /// The operator makes a connection named `name` of kind `mode`, which a
    /// program joins with `code` for ten minutes. Its name may be no
    /// connection's, request's or other made connection's; it takes a seat
    /// while its code is live; and past four, the oldest made one whose code
    /// ended goes, or, all four live, none is made.
    pub fn invite(
        &mut self,
        id: String,
        code: String,
        name: &str,
        mode: Mode,
        now_ms: u64,
    ) -> Result<&Invite, &'static str> {
        if !reservable_name(name)
            || !valid_id(&id)
            || normalize_code(&code).as_deref() != Some(&code)
        {
            return Err("invalid_request");
        }
        if self.bot_named(name)
            || self
                .pending
                .iter()
                .any(|pending| same_name(&pending.name, name))
        {
            return Err("access_name_taken");
        }
        if self.seats(now_ms) >= MAX_CONNECTIONS {
            return Err("access_limit");
        }
        if self.invites.len() >= MAX_INVITES {
            let ended = self
                .invites
                .iter()
                .position(|invite| !invite.live(now_ms))
                .ok_or("access_invite_limit")?;
            self.invites.remove(ended);
        }
        self.invites.push(Invite {
            id,
            name: name.to_owned(),
            mode,
            code,
            created_ms: now_ms,
            expires_ms: now_ms + INVITE_TTL_MS,
        });
        Ok(self.invites.last().expect("just pushed"))
    }

    /// A new code for made bot `id`, live for ten minutes from now; one
    /// whose code had ended takes a seat again, if one is free.
    pub fn renew(&mut self, id: &str, code: String, now_ms: u64) -> Result<&Invite, &'static str> {
        if normalize_code(&code).as_deref() != Some(&code) {
            return Err("invalid_request");
        }
        let index = self
            .invites
            .iter()
            .position(|invite| invite.id == id)
            .ok_or("access_invite_gone")?;
        if !self.invites[index].live(now_ms) && self.seats(now_ms) >= MAX_CONNECTIONS {
            return Err("access_limit");
        }
        let invite = &mut self.invites[index];
        invite.code = code;
        invite.created_ms = now_ms;
        invite.expires_ms = now_ms + INVITE_TTL_MS;
        Ok(invite)
    }

    /// Made bot `id` while its code is live, for the sentence its window
    /// copies again.
    pub fn invite_code(&self, id: &str, now_ms: u64) -> Result<&Invite, &'static str> {
        let invite = self
            .invites
            .iter()
            .find(|invite| invite.id == id)
            .ok_or("access_invite_gone")?;
        if invite.live(now_ms) {
            Ok(invite)
        } else {
            Err("access_invite_expired")
        }
    }

    /// The operator takes back made bot `id`; its code joins nothing more.
    pub fn cancel(&mut self, id: &str) -> Result<Invite, &'static str> {
        let index = self
            .invites
            .iter()
            .position(|invite| invite.id == id)
            .ok_or("access_invite_gone")?;
        Ok(self.invites.remove(index))
    }

    /// `hide bot join <code>` with the key whose hash is `key_sha256`. A
    /// key already known answers where it stands, so a join whose answer was
    /// lost converges when run again (engineering 11); otherwise the made
    /// bot whose live code this is becomes the key's connection, under the
    /// name and mode the operator gave it, and the code is spent. Every made
    /// bot's code is compared, so the time taken says nothing of which.
    pub fn join(
        &mut self,
        code: &str,
        key_sha256: &str,
        program: Option<String>,
        now_ms: u64,
    ) -> Result<Requested, &'static str> {
        let standing = self.standing(key_sha256);
        if standing != Standing::Unknown {
            return Ok(Requested {
                standing,
                put_up: false,
                expired: None,
            });
        }
        let mut found = None;
        for (index, invite) in self.invites.iter().enumerate() {
            if same_hash(&invite.code, code) & invite.live(now_ms) {
                found = Some(index);
            }
        }
        let index = found.ok_or("access_code_invalid")?;
        // A live code holds its seat, so the list has room for it.
        let invite = self.invites.remove(index);
        self.connections.push(Connection {
            id: invite.id,
            name: invite.name,
            mode: invite.mode,
            program,
            created_ms: now_ms,
            last_used_ms: now_ms,
            key_sha256: key_sha256.to_owned(),
            posts: 0,
        });
        let connection = self.connections.last().expect("just pushed").clone();
        Ok(Requested {
            standing: Standing::Connected(connection),
            put_up: true,
            expired: None,
        })
    }

    /// The operator refuses the waiting request `id` (B7).
    pub fn refuse(&mut self, id: &str) -> Result<Pending, &'static str> {
        let index = self
            .pending
            .iter()
            .position(|pending| pending.id == id)
            .ok_or("access_request_gone")?;
        let pending = self.pending.remove(index);
        self.end(
            pending.key_sha256.clone(),
            Some(pending.id.clone()),
            Ended::Refused,
        );
        Ok(pending)
    }

    /// Ends connection `id`: the operator's disconnect, or the tool's own
    /// `hide bot leave`, which is the same (D-32).
    pub fn revoke(&mut self, id: &str) -> Result<Connection, &'static str> {
        let index = self
            .connections
            .iter()
            .position(|connection| connection.id == id)
            .ok_or("access_connection_gone")?;
        let connection = self.connections.remove(index);
        self.end(
            connection.key_sha256.clone(),
            Some(connection.id.clone()),
            Ended::Revoked,
        );
        Ok(connection)
    }

    /// Notes that connection `id` ran a command at `now_ms`. Its last use
    /// moves only once a minute (B34); whether it moved, so the store is
    /// saved and the screen told no more often than that.
    pub fn used(&mut self, id: &str, now_ms: u64) -> bool {
        match self
            .connections
            .iter_mut()
            .find(|connection| connection.id == id)
        {
            Some(connection)
                if now_ms.saturating_sub(connection.last_used_ms) >= USE_INTERVAL_MS =>
            {
                connection.last_used_ms = now_ms;
                true
            }
            _ => false,
        }
    }

    /// Connection `id`'s bot took a post or a reply from it (B1); whether
    /// it stands, so the store is saved for it.
    pub fn posted(&mut self, id: &str) -> bool {
        self.connections
            .iter_mut()
            .find(|connection| connection.id == id)
            .map(|connection| connection.posts = connection.posts.saturating_add(1))
            .is_some()
    }

    /// Bot `bot` was deleted (D-22, B29): its connections end and their
    /// tools' next look reads [`Ended::BotDeleted`], and the requests and
    /// made connections that name it go. The connections that ended.
    pub fn bot_deleted(&mut self, bot: &str) -> Vec<Connection> {
        let of_bot = |mode: &Mode| mode.bot() == Some(bot);
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.connections)
            .into_iter()
            .partition(|connection| of_bot(&connection.mode));
        self.connections = kept;
        let (asked, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|pending| of_bot(&pending.mode));
        self.pending = waiting;
        self.invites.retain(|invite| !of_bot(&invite.mode));
        for (key_sha256, id) in ended
            .iter()
            .map(|connection| (connection.key_sha256.clone(), connection.id.clone()))
            .chain(
                asked
                    .into_iter()
                    .map(|pending| (pending.key_sha256, pending.id)),
            )
        {
            self.end(key_sha256, Some(id), Ended::BotDeleted);
        }
        ended
    }

    fn end(&mut self, key_sha256: String, id: Option<String>, ended: Ended) {
        if self.ended.len() >= MAX_ENDED {
            self.ended.pop_front();
        }
        self.ended.push_back(Gone {
            key_sha256,
            id,
            ended,
        });
    }
}

/// What a connection's kind must allow for a command (B20-B23, PRD
/// external-connections D-10, B16). The one table: hided judges a
/// connection's command by it at the command boundary, and the core again
/// when the command runs (`runtime::access`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Need {
    /// Reaches Hide's work or what is no one bot's: agents, panes, missions,
    /// letters and watches, the operator's screen (Views, files, the
    /// project's records), devices and the settings-wide state. A full
    /// connection runs it.
    Full,
    /// Talks with a Hide Bot bot: its list, its threads, a post, a reply and
    /// a read. Every connection runs it; the core holds a bot connection to
    /// its own bot where the command names one ([`BOT_TALK_ONLY`]).
    Talk,
    /// The operator's alone, whatever the kind: adding or removing a device
    /// (operator decision 2026-11-21), as approving a connection is.
    Operator,
    /// Means an agent in a Hide pane: no connection runs it; it starts an
    /// agent and asks it instead (B22).
    Agent,
    /// A spawn under a parent: a connection is never one (B23).
    Parent,
    /// A parentless start is available to full connections and pane
    /// agents. A thread must delegate under its own registration.
    Handoff,
    /// Makes a mission or changes one its caller conducts: an agent in a
    /// Hide pane, or a Hide Bot seat's thread, which conducts the missions
    /// it makes itself (PRD bot-thread-conductor D-20, B23); a connection
    /// conducts none, a Conductor it starts does (PRD hide-external-control
    /// D-12).
    Conduct,
    /// Reads the caller's project's Memory: an agent's checkout, or a Hide
    /// Bot seat's bot's default project, the one its hooks are answered for
    /// (ADR 0068). A connection has no project and starts an agent there.
    Project,
}

/// A Hide Bot thread typed into a pane that is not one of the sessions it
/// started under itself or theirs (PRD Hide Bot 2 D-34).
pub const DESK_NOT_OWN_PANE: &str = "desk_pane_not_own";
/// What a thread refused [`DESK_NOT_OWN_PANE`] is told.
pub const DESK_NOT_OWN_PANE_NEXT: &str = "Hide Bot answers the prompts of the sessions its thread started with --parent here and of those under them only; for any other pane, ask the operator with hide thread ask";
/// A Hide Bot thread typed into its session while the session waits on a
/// person's step, such as a sign-in (PRD Hide Bot 2 B17).
pub const DESK_OPERATOR_STEP: &str = "desk_pane_operator_step";
/// What a thread refused [`DESK_OPERATOR_STEP`] is told.
pub const DESK_OPERATOR_STEP_NEXT: &str = "This session waits on a step only the operator takes, such as a sign-in; it is on the operator's Needs You list, so leave the pane to them";
/// A Hide Bot thread typed into its session while no prompt of the
/// session's own waits there (PRD Hide Bot 2 B17).
pub const DESK_NO_PROMPT: &str = "desk_pane_no_prompt";
/// What a thread refused [`DESK_NO_PROMPT`] is told.
pub const DESK_NO_PROMPT_NEXT: &str = "This session no longer shows the approval, choice or question you answered, and Hide Bot types only into the one it shows now; read it again with hide pane read and answer what it shows, or, with none showing, answer the session's letter with hide letter reply or tell it something with hide letter send";
/// What only the operator does, such as adding or removing a device.
pub const OPERATOR_ONLY: &str = "access_operator_only";
/// What a connection refused [`BOT_TALK_ONLY`] is told, by the core's
/// refusals and hided's alike.
pub const BOT_TALK_ONLY_NEXT_ACTION: &str = "This bot connection talks with its own bot only: list it with hide bot list, read its threads with hide bot list <bot> and hide bot read <n>, post with hide bot send <bot> and answer with hide bot reply <n>, see where it stands with hide bot status and end it with hide bot leave; for anything else ask the operator for a full connection";
/// A command only an agent in a Hide pane can mean (B22).
pub const NEEDS_AGENT: &str = "access_needs_agent";
/// A connection's spawn named a parent (B23).
pub const SPAWN_PARENT: &str = "access_spawn_parent";

/// Whether a connection of kind `mode` runs a command that needs `need`, or
/// the reason it is refused. Which bot a `Need::Talk` command names is
/// judged where it is read, against a bot connection's own bot.
pub fn admit(mode: &Mode, need: Need) -> Result<(), &'static str> {
    match (mode, need) {
        (_, Need::Talk) | (Mode::Full, Need::Full | Need::Handoff) => Ok(()),
        (Mode::Bot { .. }, _) => Err(BOT_TALK_ONLY),
        (Mode::Full, Need::Operator) => Err(OPERATOR_ONLY),
        (Mode::Full, Need::Agent | Need::Project | Need::Conduct) => Err(NEEDS_AGENT),
        (Mode::Full, Need::Parent) => Err(SPAWN_PARENT),
    }
}

/// Whether a Hide Bot seat's process runs a command that needs `need`: what
/// a full connection runs, and a spawn under a parent besides, since the
/// parent is the thread that asks, the seat the ledger, the letters and the
/// asks of its sessions read (PRD Hide Bot 2 D-33). A parent the thread is
/// not is refused by the ledger, as for any caller. It also reads its bot's
/// default project's Memory, which the core resolves for the seat (ADR
/// 0068), and conducts the missions its thread makes (PRD
/// bot-thread-conductor D-20): which mission is its thread's, and what of
/// one only the operator answers, the core judges where the command runs.
pub fn admit_seat(need: Need) -> Result<(), &'static str> {
    match need {
        Need::Parent | Need::Project | Need::Conduct => Ok(()),
        Need::Handoff => Err("mission_spawn_parent_required"),
        need => admit(&Mode::Full, need),
    }
}

/// What a delivery command needs: listing, showing, spawning and ending
/// agents and the connection's letters and watches need a full connection,
/// a spawn under a parent never runs, and what names the caller's own pane
/// (`here`, `--beside`, a plan node, registering, asking a person, a hook's
/// reads) needs an agent. A spawn with a task is Hide's own, which the
/// spawn's rule refuses any other caller (`coordination`).
pub fn delivery_need(command: &crate::delivery::Command) -> Need {
    use crate::coordination::Command as Agents;
    use crate::delivery::Command as Delivery;
    match command {
        Delivery::Agents { command } => match command {
            Agents::Show { id } if id == crate::coordination::HERE => Need::Agent,
            Agents::Spawn {
                parent: Some(_), ..
            } => Need::Parent,
            Agents::Spawn {
                beside, plan_node, ..
            } if *beside || plan_node.is_some() => Need::Agent,
            Agents::Spawn { .. } => Need::Handoff,
            Agents::List { .. } | Agents::Show { .. } | Agents::End { .. } => Need::Full,
            Agents::RegisterSelf { .. }
            | Agents::Register { .. }
            | Agents::Adopt { .. }
            | Agents::AskHuman { .. }
            | Agents::AskHumanClear => Need::Agent,
        },
        // A hook's own reads: a runtime in a pane asks them.
        Delivery::Pull { .. } | Delivery::Confirm { .. } => Need::Agent,
        Delivery::Send { .. }
        | Delivery::Reply { .. }
        | Delivery::Ack { .. }
        | Delivery::AckBundle { .. }
        | Delivery::Cancel { .. }
        | Delivery::Show { .. }
        | Delivery::Inbox { .. }
        | Delivery::WatchStart { .. }
        | Delivery::WatchStop { .. }
        | Delivery::WatchAssign { .. }
        | Delivery::WatchList => Need::Full,
    }
}

/// What a pane command needs: reading a pane and typing into one need a
/// full connection, and opening a pane beside the caller or naming its
/// purpose needs the caller's own pane.
pub fn pane_need(command: &crate::pane_command::PaneCommand) -> Need {
    use crate::pane_command::PaneCommand;
    match command {
        PaneCommand::Read { .. }
        | PaneCommand::ReadScreen { .. }
        | PaneCommand::AgentRead { .. }
        | PaneCommand::Send { .. } => Need::Full,
        PaneCommand::Open { .. } | PaneCommand::Purpose { .. } => Need::Agent,
    }
}

/// What a mission command needs: reading missions needs a full connection;
/// making one and conducting it needs its Conductor, a pane's agent or a
/// Hide Bot thread (PRD bot-thread-conductor D-20); taking one over and a
/// wait are a pane agent's alone, since a thread conducts only what it made
/// and a wait wakes a pane's turn (PRD core-wait D-21).
pub fn mission_need(command: &crate::missions::MissionCommand) -> Need {
    use crate::missions::MissionCommand;
    match command {
        MissionCommand::List | MissionCommand::Show { .. } => Need::Full,
        MissionCommand::Take { .. }
        | MissionCommand::Wait { .. }
        | MissionCommand::WaitList
        | MissionCommand::WaitCancel { .. } => Need::Agent,
        MissionCommand::Create { .. }
        | MissionCommand::Plan { .. }
        | MissionCommand::Node { .. }
        | MissionCommand::Start { .. }
        | MissionCommand::Decide { .. }
        | MissionCommand::Delay { .. }
        | MissionCommand::Close { .. }
        | MissionCommand::Reopen { .. }
        | MissionCommand::Record { .. }
        | MissionCommand::Skip { .. }
        | MissionCommand::Gate { .. }
        | MissionCommand::GateShow { .. }
        | MissionCommand::Defect { .. }
        | MissionCommand::Rename { .. }
        | MissionCommand::Settings => Need::Conduct,
    }
}

/// What a Memory command needs: reading a card or searching the cards reads
/// the caller's project; changing one is an agent's in that project.
pub fn memory_need(command: &crate::memory_command::MemoryCommand) -> Need {
    use crate::memory_command::MemoryCommand;
    match command {
        MemoryCommand::Show { .. } | MemoryCommand::Search { .. } => Need::Project,
        _ => Need::Agent,
    }
}

/// What a device command needs: a full connection lists and retries them,
/// and adding or removing one is the operator's alone.
pub fn device_need(command: &crate::device_command::DeviceCommand) -> Need {
    use crate::device_command::DeviceCommand;
    match command {
        DeviceCommand::List | DeviceCommand::Retry { .. } => Need::Full,
        DeviceCommand::Add { .. } | DeviceCommand::Remove { .. } | DeviceCommand::Rename { .. } => {
            Need::Operator
        }
    }
}

/// How another machine's core stands toward this one (PRD
/// device-connect-iroh D-72), read from the pairing facts hided tells the
/// core (`crate::peer_machines`). Its agents' commands enter here as a
/// full connection's do ([`Mode::Full`]), and the same table judges them: a
/// machine is opened whole or not at all.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoreStanding {
    /// It holds an active grant to open this machine: what it asks runs as
    /// a bot of the whole Hide would run it.
    Opens,
    /// Only this machine opens it. It asked for nothing here, so it writes
    /// nothing first: it answers a letter it got and sends the result
    /// report of what was started there, as a tool hears only what it
    /// asked for.
    Answers,
}

/// A machine with no active pairing in either direction asked, or this
/// machine's agent named one it may not open.
pub const MACHINE_NOT_PERMITTED: &str = "machine_not_permitted";

/// What an agent refused with [`MACHINE_NOT_PERMITTED`] does next.
pub const MACHINE_NOT_PERMITTED_NEXT: &str = "Another machine's core does this only for a machine it opened itself to: an agent on the machine that connected (hide device list) lists, shows, reads and starts agents there, writes to them and types into their panes with hide pane send; an agent there answers with hide letter reply and reports to the agent that started it, and writes nothing first. An agent on a connected device cannot use --device";

/// Where `machine` stands: it opens this machine while its grant here is
/// active, and otherwise it only answers while this machine's grant there
/// is. A paused, unconfirmed or removed pairing stands nowhere.
pub fn core_standing(machine: &crate::peer_machines::PeerMachine) -> Option<CoreStanding> {
    use crate::peer_machines::{PeerOpenedBy, PeerOpens};
    if machine.opened_by == Some(PeerOpenedBy::Active) {
        Some(CoreStanding::Opens)
    } else if machine.opens == Some(PeerOpens::Active) {
        Some(CoreStanding::Answers)
    } else {
        None
    }
}

/// Where this machine stands on `machine`, the mirror of
/// [`core_standing`]: it opens that machine while its own grant there is
/// active, and otherwise only answers it while that machine's grant here
/// is. An agent's command for another core is judged by it before it
/// leaves, so a letter the other core would refuse is refused at once.
pub fn core_standing_there(machine: &crate::peer_machines::PeerMachine) -> Option<CoreStanding> {
    use crate::peer_machines::{PeerOpenedBy, PeerOpens};
    if machine.opens == Some(PeerOpens::Active) {
        Some(CoreStanding::Opens)
    } else if machine.opened_by == Some(PeerOpenedBy::Active) {
        Some(CoreStanding::Answers)
    } else {
        None
    }
}

/// Whether this machine hands its settings to `machine` to copy
/// (mission-121, `crate::settings_copy`): only while this machine holds an
/// active grant to open it, so a copy goes only from the machine that opens
/// to the one it opens, never the other way.
pub fn settings_admit(machine: &crate::peer_machines::PeerMachine) -> Result<(), &'static str> {
    match machine.opens {
        Some(crate::peer_machines::PeerOpens::Active) => Ok(()),
        _ => Err(MACHINE_NOT_PERMITTED),
    }
}

/// Whether this machine answers `machine`'s ask for its own agent catalog
/// (with-hide/hide#3747): only while `machine` holds an active grant to open
/// this one, which already shows it this machine's Settings › Agents, so the
/// catalog tells it nothing new.
pub fn catalog_admit(machine: &crate::peer_machines::PeerMachine) -> Result<(), &'static str> {
    usage_admit(machine)
}

/// Whether this machine tells `machine` what a path is among its own
/// projects (with-hide/hide#3755): only while `machine` holds an active
/// grant to open this one, which already shows it every project here.
pub fn project_admit(machine: &crate::peer_machines::PeerMachine) -> Result<(), &'static str> {
    usage_admit(machine)
}

/// Whether this machine hands its usage days to `machine`: only while
/// `machine` holds an active grant to open this one, which already shows it
/// everything here, so the days tell it nothing new.
pub fn usage_admit(machine: &crate::peer_machines::PeerMachine) -> Result<(), &'static str> {
    match machine.opened_by {
        Some(crate::peer_machines::PeerOpenedBy::Active) => Ok(()),
        _ => Err(MACHINE_NOT_PERMITTED),
    }
}

/// What a delivery command another core's agent asks is, to a machine that
/// only answers ([`CoreStanding::Answers`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoreAsk {
    /// A reply to a letter.
    Reply,
    /// A `report` letter to an agent that asked that machine for a start
    /// (`ledger::CoreStart`).
    ResultReport,
    /// Anything else, a first letter among them.
    First,
}

/// Whether a core standing as `standing` runs `command` here, or the reason
/// it is refused. A core that opens this machine is a bot of the whole
/// Hide ([`admit`], [`delivery_need`]); one that only answers runs a reply and
/// the result report of a start this core asked it for, and is refused the
/// rest as a machine that may not write first.
pub fn core_admit(
    standing: CoreStanding,
    command: &crate::delivery::Command,
    ask: CoreAsk,
) -> Result<(), &'static str> {
    admit(&Mode::Full, delivery_need(command))?;
    match (standing, ask) {
        (CoreStanding::Opens, _)
        | (CoreStanding::Answers, CoreAsk::Reply | CoreAsk::ResultReport) => Ok(()),
        (CoreStanding::Answers, CoreAsk::First) => Err(MACHINE_NOT_PERMITTED),
    }
}

/// Whether a core standing as `standing` runs the call `asked` here. Only a
/// core that opens this machine asks one, and only these: listing and
/// showing agents, reading a pane, typing into one, and a start, each as
/// the bot table judges it for the whole Hide, so a start under a parent,
/// beside a pane or for a plan step is refused as a bot's is. Opening a pane
/// and everything else such a bot may do is not another machine's.
pub fn core_call_admit(
    standing: CoreStanding,
    asked: &crate::core_calls::Asked,
) -> Result<(), &'static str> {
    use crate::coordination::Command as Agents;
    use crate::core_calls::Asked;
    use crate::delivery::Command as Delivery;
    use crate::pane_command::PaneCommand;
    if standing != CoreStanding::Opens {
        return Err(MACHINE_NOT_PERMITTED);
    }
    match asked {
        Asked::Delivery(command)
            if matches!(
                **command,
                Delivery::Agents {
                    command: Agents::List { .. } | Agents::Show { .. } | Agents::Spawn { .. },
                }
            ) =>
        {
            admit(&Mode::Full, delivery_need(command))
        }
        Asked::Pane(
            command @ (PaneCommand::Read { .. }
            | PaneCommand::ReadScreen { .. }
            | PaneCommand::AgentRead { .. }
            | PaneCommand::Send { .. }),
        ) => admit(&Mode::Full, pane_need(command)),
        _ => Err(MACHINE_NOT_PERMITTED),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> String {
        key_hash(&format!("{n:064x}"))
    }

    fn id(n: u8) -> String {
        format!("{n:016x}")
    }

    fn full() -> Option<Mode> {
        Some(Mode::Full)
    }

    fn bot() -> Mode {
        Mode::Bot { bot: "b1".into() }
    }

    #[test]
    fn only_desks_and_a_bots_own_context_has_no_checkout() {
        use crate::workspace_control::Context;
        assert!(is_checkoutless_context(&crate::desk::desk_context("local")));
        assert!(is_checkoutless_context(&access_context("local", "abc123")));
        let workspace = Context {
            device_id: "local".into(),
            workspace_id: "w1".into(),
            checkout_id: "c1".into(),
            checkout_path: "/work/app".into(),
        };
        assert!(!is_checkoutless_context(&workspace));
    }

    #[test]
    fn a_request_asked_again_is_the_same_request_and_after_approval_the_same_connection() {
        let mut access = Access::default();
        let first = access
            .request("hermes", &key(1), None, 1, id(1), full())
            .unwrap();
        assert!(first.put_up);
        // Asked again, it keeps its id, whatever id this ask brought.
        let again = access
            .request("hermes", &key(1), None, 2, id(9), full())
            .unwrap();
        assert!(!again.put_up);
        assert_eq!(again.standing, first.standing);
        let Standing::Pending { id: pending, .. } = first.standing else {
            panic!("pending")
        };
        assert_eq!(pending, id(1));
        access.approve(&pending, 3).unwrap();
        let connected = access
            .request("hermes", &key(1), None, 4, id(1), full())
            .unwrap();
        assert!(matches!(
            connected.standing,
            Standing::Connected(Connection {
                mode: Mode::Full,
                ..
            })
        ));
        assert_eq!(
            access
                .request("hermes", &key(1), None, 5, id(1), full())
                .unwrap()
                .standing,
            connected.standing
        );
        // A known key is answered where it stands whatever it asks for now.
        assert_eq!(
            access
                .request("hermes", &key(1), None, 6, id(1), None)
                .unwrap()
                .standing,
            connected.standing
        );
    }

    #[test]
    fn a_new_request_names_a_bot_or_the_full_hide_and_is_approved_as_it_asked() {
        let mut access = Access::default();
        assert_eq!(
            access
                .request("hermes", &key(1), None, 0, id(1), None)
                .unwrap_err(),
            RequestRefusal::ModeRequired
        );
        assert!(access.pending().is_empty());
        access
            .request("hermes", &key(1), None, 0, id(1), Some(bot()))
            .unwrap();
        assert_eq!(access.pending()[0].mode, bot());
        assert_eq!(access.approve(&id(1), 1).unwrap().mode, bot());
    }

    #[test]
    fn deleting_a_bot_ends_its_connections_requests_and_made_connections_only() {
        let mut access = Access::default();
        let other = Mode::Bot { bot: "b2".into() };
        for (n, mode) in [(1, bot()), (2, other.clone()), (3, Mode::Full)] {
            access
                .request(&format!("t{n}"), &key(n), None, 0, id(n), Some(mode))
                .unwrap();
            access.approve(&id(n), 0).unwrap();
        }
        access
            .request("asking", &key(4), None, 0, id(4), Some(bot()))
            .unwrap();
        access.invite(id(5), CODE.into(), "made", bot(), 0).unwrap();
        let ended = access.bot_deleted("b1");
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].id, id(1));
        assert_eq!(access.standing(&key(1)), Standing::Ended(Ended::BotDeleted));
        assert_eq!(access.standing(&key(4)), Standing::Ended(Ended::BotDeleted));
        assert!(access.pending().is_empty() && access.invites().is_empty());
        let kept: Vec<&Mode> = access.connections().iter().map(|c| &c.mode).collect();
        assert_eq!(kept, [&other, &Mode::Full]);
    }

    #[test]
    fn requests_of_one_name_merge_and_a_fifth_name_drops_the_oldest() {
        let mut access = Access::default();
        access
            .request("a", &key(1), None, 1, id(1), full())
            .unwrap();
        access
            .request("a", &key(2), None, 2, id(2), full())
            .unwrap();
        assert_eq!(access.pending().len(), 1);
        assert_eq!(access.standing(&key(1)), Standing::Ended(Ended::Expired));
        let newer = &access.pending()[0];
        assert_eq!(
            (&newer.id, &newer.line),
            (&id(2), &id(1)),
            "the newer request stands on the first one's line"
        );
        for (n, name) in [(3, "b"), (4, "c"), (5, "d")] {
            access
                .request(name, &key(n), None, u64::from(n), id(n), full())
                .unwrap();
        }
        let fifth = access
            .request("e", &key(6), None, 6, id(6), full())
            .unwrap();
        assert_eq!(fifth.expired.as_deref(), Some(id(2).as_str()));
        assert_eq!(access.pending().len(), MAX_PENDING);
        assert_eq!(access.standing(&key(2)), Standing::Ended(Ended::Expired));
    }

    #[test]
    fn sixteen_connections_refuse_a_new_request_before_it_waits() {
        let mut access = Access::default();
        for n in 0..MAX_CONNECTIONS as u8 {
            let Standing::Pending { id, .. } = access
                .request(&format!("t{n}"), &key(n), None, 0, id(n), full())
                .unwrap()
                .standing
            else {
                panic!("pending")
            };
            access.approve(&id, 0).unwrap();
        }
        assert_eq!(
            access
                .request("one-more", &key(200), None, 0, id(200), full())
                .unwrap_err(),
            RequestRefusal::Limit
        );
        assert!(access.pending().is_empty());
    }

    #[test]
    fn refused_and_revoked_keys_say_why_and_a_new_key_asks_again() {
        let mut access = Access::default();
        access
            .request("t", &key(1), None, 0, id(1), full())
            .unwrap();
        access.refuse(&id(1)).unwrap();
        assert_eq!(access.standing(&key(1)), Standing::Ended(Ended::Refused));
        assert!(
            access
                .request("t", &key(2), None, 0, id(2), full())
                .unwrap()
                .put_up
        );
        access.approve(&id(2), 0).unwrap();
        access.revoke(&id(2)).unwrap();
        assert_eq!(access.standing(&key(2)), Standing::Ended(Ended::Revoked));
        assert!(access.connections().is_empty());
    }

    #[test]
    fn a_connected_name_is_not_requested_twice() {
        let mut access = Access::default();
        access
            .request("t", &key(1), None, 0, id(1), full())
            .unwrap();
        access.approve(&id(1), 0).unwrap();
        assert_eq!(
            access
                .request("t", &key(2), None, 0, id(2), full())
                .unwrap_err(),
            RequestRefusal::NameTaken
        );
    }

    const CODE: &str = "K7Q4MZ2PX3RD";
    const OTHER_CODE: &str = "0123456789AB";

    fn connect(access: &mut Access, n: u8) {
        access
            .request(&format!("t{n}"), &key(n), None, 0, id(n), full())
            .unwrap();
        access.approve(&id(n), 0).unwrap();
    }

    #[test]
    fn a_made_bot_joins_once_with_its_code_and_a_lost_answer_converges() {
        let mut access = Access::default();
        access
            .invite(id(1), CODE.into(), "hermes", bot(), 0)
            .unwrap();
        let joined = access.join(CODE, &key(1), None, 1).unwrap();
        assert!(joined.put_up);
        let Standing::Connected(connection) = &joined.standing else {
            panic!("connected")
        };
        assert_eq!(
            (
                connection.id.as_str(),
                connection.name.as_str(),
                &connection.mode
            ),
            (id(1).as_str(), "hermes", &bot())
        );
        assert!(access.invites().is_empty());
        // The same key run again, its first answer lost, is the same bot.
        let again = access.join(CODE, &key(1), None, 2).unwrap();
        assert!(!again.put_up);
        assert_eq!(again.standing, joined.standing);
        // The code is spent: another key gets nothing.
        assert_eq!(
            access.join(CODE, &key(2), None, 2).unwrap_err(),
            "access_code_invalid"
        );
        assert_eq!(access.connections().len(), 1);
    }

    #[test]
    fn an_ended_code_joins_nothing_and_a_new_code_replaces_it() {
        let mut access = Access::default();
        access
            .invite(id(1), CODE.into(), "hermes", bot(), 0)
            .unwrap();
        assert_eq!(
            access.join(CODE, &key(1), None, INVITE_TTL_MS).unwrap_err(),
            "access_code_invalid"
        );
        assert_eq!(
            access.invite_code(&id(1), INVITE_TTL_MS).unwrap_err(),
            "access_invite_expired"
        );
        access
            .renew(&id(1), OTHER_CODE.into(), INVITE_TTL_MS)
            .unwrap();
        assert_eq!(
            access
                .join(CODE, &key(1), None, INVITE_TTL_MS + 1)
                .unwrap_err(),
            "access_code_invalid"
        );
        assert!(
            access
                .join(OTHER_CODE, &key(1), None, INVITE_TTL_MS + 1)
                .unwrap()
                .put_up
        );
    }

    #[test]
    fn a_made_bot_holds_a_seat_while_its_code_is_live_and_its_name_while_it_waits() {
        let mut access = Access::default();
        for n in 0..(MAX_CONNECTIONS - 1) as u8 {
            connect(&mut access, n);
        }
        access
            .invite(id(100), CODE.into(), "hermes", bot(), 0)
            .unwrap();
        assert_eq!(
            access
                .request("late", &key(101), None, 1, id(101), full())
                .unwrap_err(),
            RequestRefusal::Limit
        );
        assert_eq!(
            access
                .invite(id(102), OTHER_CODE.into(), "late", bot(), 1)
                .unwrap_err(),
            "access_limit"
        );
        // Its code ended: the seat is free, the name still its own, in any case.
        let ended = INVITE_TTL_MS;
        assert!(
            access
                .request("late", &key(101), None, ended, id(101), full())
                .unwrap()
                .put_up
        );
        assert_eq!(
            access
                .request("HERMES", &key(103), None, ended, id(103), full())
                .unwrap_err(),
            RequestRefusal::NameTaken
        );
        access.approve(&id(101), ended).unwrap();
        // Every seat is taken now, so a new code waits for one.
        assert_eq!(
            access
                .renew(&id(100), OTHER_CODE.into(), ended)
                .unwrap_err(),
            "access_limit"
        );
        assert_eq!(access.cancel(&id(100)).unwrap().name, "hermes");
    }

    #[test]
    fn a_made_bot_takes_no_name_a_connection_a_request_or_another_made_bot_has() {
        let mut access = Access::default();
        connect(&mut access, 1);
        access
            .request("asking", &key(2), None, 0, id(2), full())
            .unwrap();
        access.invite(id(3), CODE.into(), "made", bot(), 0).unwrap();
        for name in ["T1", "Asking", "MADE"] {
            assert_eq!(
                access
                    .invite(id(4), OTHER_CODE.into(), name, bot(), 0)
                    .unwrap_err(),
                "access_name_taken",
                "{name}"
            );
        }
    }

    #[test]
    fn past_four_made_bots_the_oldest_whose_code_ended_goes() {
        let mut access = Access::default();
        for n in 0..MAX_INVITES as u8 {
            access
                .invite(
                    id(n),
                    OTHER_CODE.into(),
                    &format!("b{n}"),
                    bot(),
                    u64::from(n),
                )
                .unwrap();
        }
        assert_eq!(
            access
                .invite(id(9), CODE.into(), "fifth", bot(), 5)
                .unwrap_err(),
            "access_invite_limit"
        );
        // The first two have ended; the oldest of them goes.
        access
            .invite(id(9), CODE.into(), "fifth", bot(), INVITE_TTL_MS + 1)
            .unwrap();
        let names: Vec<&str> = access
            .invites()
            .iter()
            .map(|invite| invite.name.as_str())
            .collect();
        assert_eq!(names, ["b1", "b2", "b3", "fifth"]);
    }

    #[test]
    fn a_new_name_is_a_file_name_on_every_system() {
        for name in ["hermes", "night.ly", "a_b-c"] {
            assert!(reservable_name(name), "{name}");
        }
        for name in ["con", "NUL", "com1", "lpt9.key", "hermes.", "", "-x"] {
            assert!(!reservable_name(name), "{name}");
        }
        let mut access = Access::default();
        assert_eq!(
            access
                .invite(id(1), CODE.into(), "aux", bot(), 0)
                .unwrap_err(),
            "invalid_request"
        );
    }

    #[test]
    fn a_code_reads_in_one_form_and_never_reaches_a_debug_line() {
        assert_eq!(normalize_code("k7q4-mz2p-x3rd").as_deref(), Some(CODE));
        assert_eq!(normalize_code("K7Q4 MZ2P X3RD").as_deref(), Some(CODE));
        assert_eq!(spaced_code(CODE), "K7Q4-MZ2P-X3RD");
        for wrong in [
            "K7Q4-MZ2P",
            "K7Q4-MZ2P-X3RDX",
            "I7Q4-MZ2P-X3RD",
            "K7Q4-MZ2P-X3R!",
        ] {
            assert_eq!(normalize_code(wrong), None, "{wrong}");
        }
        let mut access = Access::default();
        access
            .invite(id(1), CODE.into(), "hermes", bot(), 0)
            .unwrap();
        assert_eq!(access.invites()[0].code(), CODE);
        assert!(!format!("{access:?}").contains(CODE));
    }

    #[test]
    fn last_use_moves_once_a_minute() {
        let mut access = Access::default();
        access
            .request("t", &key(1), None, 0, id(1), full())
            .unwrap();
        access.approve(&id(1), 0).unwrap();
        assert!(!access.used(&id(1), USE_INTERVAL_MS - 1));
        assert!(access.used(&id(1), USE_INTERVAL_MS));
        assert!(!access.used(&id(1), USE_INTERVAL_MS + 1));
    }

    #[test]
    fn the_store_keeps_only_the_keys_hash_and_reads_back_what_it_wrote() {
        let mut access = Access::default();
        let raw = format!("{:064x}", 7);
        access
            .request(
                "t",
                &key_hash(&raw),
                Some("/usr/bin/python3".into()),
                0,
                id(7),
                Some(bot()),
            )
            .unwrap();
        access.approve(&id(7), 0).unwrap();
        let bytes = encode(&access.stored()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(&raw));
        assert_eq!(decode(&bytes).unwrap(), access.stored());
    }

    #[test]
    fn a_bot_connection_only_talks_and_a_full_one_runs_what_the_operator_does() {
        assert_eq!(admit(&Mode::Full, Need::Full), Ok(()));
        assert_eq!(admit(&Mode::Full, Need::Talk), Ok(()));
        assert_eq!(admit(&Mode::Full, Need::Operator), Err(OPERATOR_ONLY));
        assert_eq!(admit(&Mode::Full, Need::Agent), Err(NEEDS_AGENT));
        assert_eq!(admit(&Mode::Full, Need::Project), Err(NEEDS_AGENT));
        assert_eq!(admit(&Mode::Full, Need::Parent), Err(SPAWN_PARENT));
        assert_eq!(admit(&Mode::Full, Need::Handoff), Ok(()));
        assert_eq!(admit(&Mode::Full, Need::Conduct), Err(NEEDS_AGENT));
        assert_eq!(admit(&bot(), Need::Talk), Ok(()));
        for need in [
            Need::Full,
            Need::Operator,
            Need::Agent,
            Need::Project,
            Need::Parent,
            Need::Conduct,
        ] {
            assert_eq!(admit(&bot(), need), Err(BOT_TALK_ONLY), "{need:?}");
        }
        assert_eq!(admit_seat(Need::Project), Ok(()));
        assert_eq!(admit_seat(Need::Agent), Err(NEEDS_AGENT));
    }

    /// PRD bot-thread-conductor D-20, B23: a Hide Bot seat makes and conducts
    /// missions, which a full connection still does not, and taking one over
    /// or waiting stays a pane agent's.
    #[test]
    fn a_seat_conducts_missions_and_a_full_connection_still_does_not() {
        use crate::missions::MissionCommand;
        let create = MissionCommand::Create {
            title: "Fix the bug".into(),
            scope: None,
            cap: None,
            github: None,
        };
        let take = MissionCommand::Take {
            mission: "mission-1".into(),
            handover: None,
        };
        assert_eq!(admit_seat(mission_need(&create)), Ok(()));
        assert_eq!(admit(&Mode::Full, mission_need(&create)), Err(NEEDS_AGENT));
        assert_eq!(admit_seat(mission_need(&take)), Err(NEEDS_AGENT));
        assert_eq!(
            admit_seat(mission_need(&MissionCommand::WaitList)),
            Err(NEEDS_AGENT)
        );
        assert_eq!(admit_seat(mission_need(&MissionCommand::List)), Ok(()));
    }

    #[test]
    fn a_schema_one_store_moves_act_to_the_whole_hide_and_ends_view_only_for_approval_again() {
        let (act, view) = (key(1), key(2));
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 1,
            "connections": [
                {"id": id(1), "name": "acts", "level": "act", "created_ms": 1,
                 "last_used_ms": 2, "key_sha256": act},
                {"id": id(2), "name": "looks", "level": "view", "program": "cron",
                 "created_ms": 1, "last_used_ms": 2, "key_sha256": view},
            ],
        }))
        .unwrap();
        let access = Access::restored(decode(&bytes).unwrap());
        let Standing::Connected(moved) = access.standing(&act) else {
            panic!("the Act connection stands")
        };
        assert_eq!((moved.name.as_str(), &moved.mode), ("acts", &Mode::Full));
        assert_eq!(access.standing(&view), Standing::Ended(Ended::Reapprove));
        assert_eq!(access.connections().len(), 1);
        // Saved, it is schema 3, names no level and keeps the ended key
        // only as one to request again.
        let saved = encode(&access.stored()).unwrap();
        let text = String::from_utf8_lossy(&saved);
        assert!(text.contains("\"schema_version\": 3"), "{text}");
        assert!(!text.contains("level") && !text.contains("looks"), "{text}");
        assert_eq!(decode(&saved).unwrap(), access.stored());
        assert_eq!(
            decode(&saved).unwrap().ended,
            [Gone {
                key_sha256: view.clone(),
                id: Some(id(2)),
                ended: Ended::Reapprove,
            }]
        );
        // Verify round 1 F1: another connection approved and saved, then a
        // restart, and the View only key is still told to request again.
        let mut access = Access::restored(decode(&saved).unwrap());
        access
            .request("hermes", &key(3), None, 0, id(3), Some(Mode::Full))
            .unwrap();
        access.approve(&id(3), 0).unwrap();
        let again = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
        assert_eq!(again.standing(&view), Standing::Ended(Ended::Reapprove));
    }

    #[test]
    fn a_schema_two_store_keeps_the_whole_hide_as_full_and_ends_own_work_for_a_new_request() {
        let (all, own) = (key(1), key(2));
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 2,
            "connections": [
                {"id": id(1), "name": "hoyeon", "mode": {"kind": "all"}, "created_ms": 1,
                 "last_used_ms": 2, "key_sha256": all},
                {"id": id(2), "name": "nightly", "mode": {"kind": "own"}, "program": "cron",
                 "created_ms": 1, "last_used_ms": 2, "key_sha256": own},
            ],
        }))
        .unwrap();
        let access = Access::restored(decode(&bytes).unwrap());
        let Standing::Connected(kept) = access.standing(&all) else {
            panic!("the whole Hide's connection stands")
        };
        assert_eq!((kept.name.as_str(), &kept.mode), ("hoyeon", &Mode::Full));
        assert_eq!(access.standing(&own), Standing::Ended(Ended::Reapprove));
        let saved = encode(&access.stored()).unwrap();
        let text = String::from_utf8_lossy(&saved);
        assert!(text.contains("\"schema_version\": 3"), "{text}");
        assert!(!text.contains("nightly"), "{text}");

        // Verify round 1 F1: another connection approved and saved, then a
        // restart, and the own-work key is still told to request again.
        let mut access = Access::restored(decode(&saved).unwrap());
        access
            .request("hermes", &key(3), None, 0, id(3), Some(Mode::Full))
            .unwrap();
        access.approve(&id(3), 0).unwrap();
        let again = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
        assert_eq!(again.standing(&own), Standing::Ended(Ended::Reapprove));
        assert!(matches!(again.standing(&key(3)), Standing::Connected(_)));
        assert_eq!(again.connections().len(), 2);
    }

    /// Verify round 1, F1, and the final e2e's d3: a schema 3 file's ended
    /// keys are read back as [`Access::end`] keeps them, so no file grows
    /// them past the cap: a bad hash, an older repeat and a standing
    /// connection's key leave, and the newest MAX_ENDED stay.
    #[test]
    fn a_schema_three_stores_ended_keys_are_read_back_held_to_their_cap() {
        let standing = key(1);
        let gone =
            |hash: String, ended: &str| serde_json::json!({"key_sha256": hash, "ended": ended});
        let mut ended = vec![
            gone(key(2), "revoked"),
            gone("short".to_owned(), "revoked"),
            gone(standing.clone(), "revoked"),
        ];
        ended.extend((10..10 + MAX_ENDED as u8 + 4).map(|n| gone(key(n), "bot_deleted")));
        ended.push(gone(key(2), "reapprove"));
        let bytes = serde_json::to_vec(&serde_json::json!({
            "schema_version": 3,
            "connections": [
                {"id": id(1), "name": "hoyeon", "mode": {"kind": "full"}, "created_ms": 1,
                 "last_used_ms": 2, "key_sha256": standing},
            ],
            "ended": ended,
        }))
        .unwrap();
        let read = decode(&bytes).unwrap().ended;
        assert_eq!(read.len(), MAX_ENDED);
        assert_eq!(read.last().map(|gone| gone.ended), Some(Ended::Reapprove));
        assert_eq!(
            read.iter().filter(|gone| gone.key_sha256 == key(2)).count(),
            1
        );
        assert!(
            read.iter()
                .all(|gone| gone.key_sha256.len() == 64 && gone.key_sha256 != standing)
        );
        let mut access = Access::restored(decode(&bytes).unwrap());
        assert!(matches!(access.standing(&standing), Standing::Connected(_)));
        assert_eq!(access.standing(&key(2)), Standing::Ended(Ended::Reapprove));
        assert_eq!(access.standing(&key(10)), Standing::Unknown);
        assert_eq!(
            access.standing(&key(15)),
            Standing::Ended(Ended::BotDeleted)
        );
        // Ends past the cap push the oldest out, and the file keeps the cap.
        for n in 0..MAX_ENDED as u8 {
            access.end(key(150 + n), None, Ended::Revoked);
        }
        assert_eq!(access.standing(&key(2)), Standing::Unknown);
        assert_eq!(access.stored().ended.len(), MAX_ENDED);
    }

    /// The final e2e's d3: an ended connection keeps its one reason through
    /// every restart, whichever way it ended.
    #[test]
    fn an_ended_connection_reads_the_same_reason_after_every_restart() {
        let mut access = Access::default();
        for (n, mode) in [(1, Mode::Full), (2, bot())] {
            access
                .request(&format!("tool{n}"), &key(n), None, 0, id(n), Some(mode))
                .unwrap();
            access.approve(&id(n), 0).unwrap();
        }
        access.revoke(&id(1)).unwrap();
        access.bot_deleted("b1");
        for _ in 0..3 {
            access = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
            assert_eq!(access.standing(&key(1)), Standing::Ended(Ended::Revoked));
            assert_eq!(access.standing(&key(2)), Standing::Ended(Ended::BotDeleted));
            assert_eq!(access.ended_of(&id(2)), Some(Ended::BotDeleted));
        }
    }

    #[test]
    fn a_newer_schema_is_refused_so_an_older_build_never_opens_a_bot_connection_wide() {
        // What this build writes, as a build that reads schema 2 at most
        // meets it: refused, so it starts with no tool connected.
        let mut access = Access::default();
        access
            .request("hermes", &key(1), None, 0, id(1), Some(bot()))
            .unwrap();
        access.approve(&id(1), 0).unwrap();
        let written: serde_json::Value =
            serde_json::from_slice(&encode(&access.stored()).unwrap()).unwrap();
        assert_eq!(written["schema_version"], 3);
        assert_eq!(
            written["connections"][0]["mode"],
            serde_json::json!({"kind": "bot", "bot": "b1"})
        );
        let mut newer = written;
        newer["schema_version"] = serde_json::json!(4);
        assert_eq!(
            decode(&serde_json::to_vec(&newer).unwrap()).unwrap_err(),
            "schema 4 is newer than this build reads"
        );
    }

    #[test]
    fn a_mode_reads_and_writes_as_its_kind() {
        for (mode, wire) in [
            (Mode::Full, serde_json::json!({"kind": "full"})),
            (bot(), serde_json::json!({"kind": "bot", "bot": "b1"})),
        ] {
            assert_eq!(serde_json::to_value(&mode).unwrap(), wire);
            assert_eq!(serde_json::from_value::<Mode>(wire).unwrap(), mode);
        }
        for earlier in ["all", "own", "workspace"] {
            assert!(
                serde_json::from_value::<Mode>(serde_json::json!({"kind": earlier})).is_err(),
                "{earlier}"
            );
        }
    }

    #[test]
    fn another_core_runs_what_a_tool_at_act_runs_and_one_that_only_answers_writes_nothing_first() {
        use crate::coordination::Command as Agents;
        use crate::delivery::Command as Delivery;
        use crate::peer_machines::{PeerMachine, PeerOpenedBy, PeerOpens};
        let machine = |opens, opened_by| PeerMachine {
            key: "a".repeat(64),
            device_id: "mini".into(),
            name: "Mac mini".into(),
            named: false,
            system: None,
            opens,
            opened_by,
            connected: true,
            settings_copy: false,
            usage_days: false,
            agent_catalog: false,
            project_kind: false,
            path: None,
            reason: None,
            update: None,
            hide: None,
            wsl: None,
            helper_device: None,
            ssh: None,
        };
        // Standing follows the active pairings only.
        for (opens, opened_by, standing) in [
            (None, Some(PeerOpenedBy::Active), Some(CoreStanding::Opens)),
            (
                Some(PeerOpens::Active),
                Some(PeerOpenedBy::Active),
                Some(CoreStanding::Opens),
            ),
            (Some(PeerOpens::Active), None, Some(CoreStanding::Answers)),
            (
                Some(PeerOpens::Active),
                Some(PeerOpenedBy::Paused),
                Some(CoreStanding::Answers),
            ),
            (None, Some(PeerOpenedBy::Paused), None),
            (Some(PeerOpens::Paused), None, None),
            (Some(PeerOpens::PausedThere), None, None),
            (Some(PeerOpens::Confirming), None, None),
            (Some(PeerOpens::Removing), None, None),
            (Some(PeerOpens::Unpaired), None, None),
        ] {
            assert_eq!(
                core_standing(&machine(opens, opened_by)),
                standing,
                "{opens:?} {opened_by:?}"
            );
        }
        // Usage days go only to a machine that may open this one, which
        // already sees everything here; one this machine opens asks, and is
        // not handed this machine's days.
        for (opens, opened_by, admitted) in [
            (None, Some(PeerOpenedBy::Active), true),
            (Some(PeerOpens::Active), Some(PeerOpenedBy::Active), true),
            (Some(PeerOpens::Active), None, false),
            (None, Some(PeerOpenedBy::Paused), false),
            (None, None, false),
        ] {
            assert_eq!(
                usage_admit(&machine(opens, opened_by)).is_ok(),
                admitted,
                "{opens:?} {opened_by:?}"
            );
        }
        let send = Delivery::Send {
            target: "agent-1".into(),
            intent: "i".into(),
            body: "b".into(),
            kind: "request".into(),
            now: false,
            force: false,
        };
        let reply = Delivery::Reply {
            id: "letter-1".into(),
            intent: "i".into(),
            body: "b".into(),
            now: false,
        };
        let list = Delivery::Agents {
            command: Agents::List {
                live: false,
                machine: None,
            },
        };
        let pull = Delivery::Inbox { bundle: false };
        // A core that opens this machine: the bot table for the whole Hide.
        assert_eq!(
            core_admit(CoreStanding::Opens, &send, CoreAsk::First),
            Ok(())
        );
        assert_eq!(
            core_admit(CoreStanding::Opens, &reply, CoreAsk::Reply),
            Ok(())
        );
        assert_eq!(
            core_admit(CoreStanding::Opens, &list, CoreAsk::First),
            Ok(())
        );
        assert_eq!(
            core_admit(
                CoreStanding::Opens,
                &Delivery::Agents {
                    command: Agents::Show { id: "here".into() }
                },
                CoreAsk::First
            ),
            Err(NEEDS_AGENT)
        );
        // One that only answers: a reply and a result report, nothing first.
        assert_eq!(
            core_admit(CoreStanding::Answers, &reply, CoreAsk::Reply),
            Ok(())
        );
        assert_eq!(
            core_admit(CoreStanding::Answers, &send, CoreAsk::ResultReport),
            Ok(())
        );
        for first in [&send, &list, &pull] {
            assert_eq!(
                core_admit(CoreStanding::Answers, first, CoreAsk::First),
                Err(MACHINE_NOT_PERMITTED)
            );
        }
    }

    #[test]
    fn a_core_that_opens_this_machine_types_into_its_panes_and_one_that_only_answers_does_not() {
        use crate::core_calls::Asked;
        use crate::pane_command::PaneCommand;
        let send = Asked::Pane(PaneCommand::Send {
            pane: "h5:pA".into(),
            text: Some("retry".into()),
            keys: vec![crate::engine::keys::PaneKey::Esc],
            enter: true,
            paste: false,
        });
        let open = Asked::Pane(PaneCommand::Open {
            command: "ls".into(),
            focus: false,
        });
        assert_eq!(core_call_admit(CoreStanding::Opens, &send), Ok(()));
        assert_eq!(
            core_call_admit(CoreStanding::Answers, &send),
            Err(MACHINE_NOT_PERMITTED)
        );
        // Opening a pane there stays no other machine's.
        assert_eq!(
            core_call_admit(CoreStanding::Opens, &open),
            Err(MACHINE_NOT_PERMITTED)
        );
    }

    #[test]
    fn names_and_keys_are_checked_by_shape() {
        assert!(valid_name("hermes-ctong_1.2"));
        assert!(!valid_name("-x"));
        assert!(!valid_name("a b"));
        assert!(!valid_name(&"a".repeat(NAME_LIMIT + 1)));
        assert!(valid_key(&format!("{:064x}", 1)));
        assert!(!valid_key(&format!("{:064X}", 255)));
        assert!(valid_id("0123456789abcdef"));
        assert!(!valid_id("0123456789ABCDEF"));
        assert!(!valid_id("0123"));
    }
}
