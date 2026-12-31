//! A local program acts as the operator. A bot connection joins with
//! a single-use code and talks only with the bot that issued it.

use std::collections::VecDeque;
use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Approved connections at most (D-21).
pub const MAX_CONNECTIONS: usize = 16;
/// A live code holds one seat.
pub const MAX_INVITES: usize = 4;
/// How long a made bot's code joins it, from its making or its new code.
pub const INVITE_TTL_MS: u64 = 10 * 60_000;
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
/// Schema 4 separates former broad keys from bot connections, and schema 5
/// keeps the road each key joined by.
const SCHEMA_VERSION: u32 = 5;

/// A direct caller can carry a former id to recognize retries across an
/// upgrade. Neither form is a connection id (sixteen hex digits).
pub const LOCAL: &str = "operator";
pub fn is_local(id: &str) -> bool {
    id == LOCAL || id.strip_prefix(LOCAL).is_some_and(valid_id)
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Mode {
    /// Talks with bot `bot`, by its id, which a rename of the bot leaves as
    /// it is (D-32): its threads, posts, replies and files, and nothing
    /// else of Hide (`Need::Talk`).
    Bot { bot: String },
}

impl Mode {
    /// The kind alone, as a diagnostic record and the usage statistics name
    /// it: no bot id, which is the operator's own name for a bot.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Bot { .. } => "bot",
        }
    }

    /// The bot a bot connection talks with.
    pub fn bot(&self) -> &str {
        match self {
            Self::Bot { bot } => bot,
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
/// trailing dot). Existing keys retain the name they were issued with.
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

/// An invite's one-time code: 16 random bytes in unpadded base64url
/// (22 characters, matching QR v2 and `hide_relay_protocol::bot::valid_code`).
pub const INVITE_CODE_BYTES: usize = 16;
pub const INVITE_CODE_LEN: usize = 22;

/// Whether `code` is a canonical 16-byte unpadded base64url invite code.
pub fn valid_invite_code(code: &str) -> bool {
    if code.len() != INVITE_CODE_LEN || !code.is_ascii() {
        return false;
    }
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(code) else {
        return false;
    };
    bytes.len() == INVITE_CODE_BYTES && URL_SAFE_NO_PAD.encode(&bytes) == code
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

/// A random connection id chosen when making the code.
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

/// The road a key joined by and every later call of it arrives on: this
/// computer's own door, or Hide's relay from another computer. A key is
/// looked up on the road it came by alone ([`Access::standing`]), so on the
/// other one it is a key this core never knew.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyRoad {
    Local,
    Relay,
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
    pub road: KeyRoad,
    /// The posts and replies its bot's threads took from it (PRD
    /// external-connections B1), counted as each is taken.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub posts: u64,
}

fn is_zero(count: &u64) -> bool {
    *count == 0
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
    /// D-14). These keys stay ended.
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

/// Where a key stands on this core.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Standing {
    Converted(Converted),
    Connected(Connection),
    Ended(Ended),
    /// This core does not know the key: never asked, a request waiting
    /// when this core last stopped, or one ended before the newest
    /// [`MAX_ENDED`] ends.
    Unknown,
}

/// The retired request spelling still needs a single unambiguous mode.
pub const MODE_REQUIRED: &str = "access_mode_required";
/// An invitation or command named a bot this
/// machine has no bot of, by id or name (D-13, B28).
pub const BOT_UNKNOWN: &str = "access_bot_unknown";
/// An invitation or command while Hide Bot is off (D-22,
/// B30): the connection stands and runs again once it is on.
pub const BOT_OFF: &str = "access_bot_off";
/// A bot connection ran a command that is no talk with its bot, or named
/// another bot (B6, B16).
pub const BOT_TALK_ONLY: &str = "access_bot_talk_only";
/// A connection's reply to a thread whose card waits for the operator
/// (PRD external-connections D-28, B13): only Hide answers a card that
/// allows a command or an edit.
pub const APPROVAL_OPERATOR_ONLY: &str = "access_approval_operator_only";
/// A program's post, reply or read wait past
/// [`crate::model::DESK_CONNECTION_IN_FLIGHT`] going at once (D-30, B17).
/// Local programs share one count including the operator's window posts.
/// Only programs receive this refusal. A window can still post.
pub const IN_FLIGHT: &str = "access_in_flight";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Joined {
    pub standing: Standing,
    pub created: bool,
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
/// alone, with the road it came by; hided hashes the key the tool sent and
/// forgets it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Call {
    /// `hide bot status`: where the key stands, putting nothing up.
    Status { key_sha256: String, road: KeyRoad },
    /// Looks up an interrupted join without redeeming the code.
    JoinStatus {
        code: String,
        key_sha256: String,
        road: KeyRoad,
    },
    /// `hide bot join <code>`: the bot the operator made with this code
    /// becomes the connection of this key, or a key already joined answers
    /// where it stands.
    Join {
        code: String,
        key_sha256: String,
        road: KeyRoad,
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
    Leave { key_sha256: String, road: KeyRoad },
    /// A tool's command: the connection its key proves, for a credential.
    Prove { key_sha256: String, road: KeyRoad },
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
    /// Up to sixteen former keys, outside the seats and name registry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub converted: Vec<Converted>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ended: Vec<Gone>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Converted {
    pub id: String,
    pub name: String,
    key_sha256: String,
}

pub(crate) fn encode(stored: &Stored) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(stored).map_err(|error| error.to_string())
}

#[cfg(test)]
pub(crate) fn decode(bytes: &[u8]) -> Result<Stored, String> {
    decode_store(bytes).map(|(stored, _)| stored)
}

/// Return whether this read replaced an older format.
pub(crate) fn decode_store(bytes: &[u8]) -> Result<(Stored, bool), String> {
    #[derive(Deserialize)]
    struct Version {
        #[serde(default)]
        schema_version: u32,
    }
    let version: Version = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let read = |error: serde_json::Error| error.to_string();
    // No build before schema 5 recorded a road, and none was released that
    // joined over the relay, so its keys are this computer's own.
    let local = |mut row: serde_json::Value| {
        if let Some(fields) = row.as_object_mut() {
            fields.insert("road".to_owned(), serde_json::json!(KeyRoad::Local));
        }
        row
    };
    let mut stored = match version.schema_version {
        v @ 0..=4 => {
            #[derive(Deserialize)]
            struct Earlier {
                #[serde(default)]
                connections: Vec<serde_json::Value>,
                #[serde(default)]
                converted: Vec<Converted>,
                #[serde(default)]
                ended: Vec<serde_json::Value>,
            }
            let old: Earlier = serde_json::from_slice(bytes).map_err(read)?;
            let mut stored = Stored {
                schema_version: SCHEMA_VERSION,
                converted: old.converted,
                ended: old
                    .ended
                    .into_iter()
                    .map(|row| serde_json::from_value(local(row)))
                    .collect::<Result<_, _>>()
                    .map_err(read)?,
                ..Stored::default()
            };
            for row in old.connections {
                let kind = if v <= 1 {
                    &row["level"]
                } else {
                    &row["mode"]["kind"]
                };
                match (v, kind.as_str()) {
                    (0 | 1, Some("act")) | (2, Some("all")) | (3, Some("full")) => {
                        stored
                            .converted
                            .push(serde_json::from_value(row).map_err(read)?);
                    }
                    (0 | 1, Some("view")) | (2, Some("own")) => {
                        let key: Converted = serde_json::from_value(row).map_err(read)?;
                        stored.ended.push(Gone {
                            id: Some(key.id),
                            key_sha256: key.key_sha256,
                            road: KeyRoad::Local,
                            ended: Ended::Reapprove,
                        });
                    }
                    (3 | 4, Some("bot")) => stored
                        .connections
                        .push(serde_json::from_value(local(row)).map_err(read)?),
                    _ => return Err(format!("unknown connection kind in schema {v}")),
                }
            }
            stored
        }
        SCHEMA_VERSION => serde_json::from_slice(bytes).map_err(read)?,
        newer => return Err(format!("schema {newer} is newer than this build reads")),
    };
    stored.connections.retain(|connection| {
        valid_id(&connection.id)
            && valid_name(&connection.name)
            && connection.key_sha256.len() == 64
    });
    stored.connections.truncate(MAX_CONNECTIONS);
    stored.converted.retain(|key| {
        valid_id(&key.id)
            && valid_name(&key.name)
            && key.key_sha256.len() == 64
            && !stored
                .connections
                .iter()
                .any(|bot| bot.is(&key.key_sha256, KeyRoad::Local))
            && !stored
                .ended
                .iter()
                .any(|gone| gone.is(&key.key_sha256, KeyRoad::Local))
    });
    stored.converted.truncate(MAX_CONNECTIONS);
    // The ended keys, read back as [`Access::end`] keeps them: each a key's
    // hash and road, once with its newest reason, none a standing
    // connection's, the newest MAX_ENDED (verify round 1, F1).
    let mut seen = std::collections::BTreeSet::new();
    let mut ended: Vec<Gone> = std::mem::take(&mut stored.ended)
        .into_iter()
        .rev()
        .filter(|gone| {
            gone.key_sha256.len() == 64
                && !stored
                    .connections
                    .iter()
                    .any(|connection| connection.is(&gone.key_sha256, gone.road))
                && seen.insert((gone.key_sha256.clone(), gone.road))
        })
        .take(MAX_ENDED)
        .collect();
    ended.reverse();
    stored.ended = ended;
    Ok((stored, version.schema_version != SCHEMA_VERSION))
}

/// What the relay supervisor and bot door need from the core's bot
/// connections: the ids of the standing ones that joined by the relay (so a
/// disconnect or bot delete closes open relay sessions at once) and when the
/// last pending invite expires (so the relay comes up for an invite, which
/// may join by it, and stops once it lapses). A connection of this computer
/// wants no relay, but Hide still runs for it ([`Self::keeps_running`]).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct BotRelayDemand {
    pub connections: Vec<String>,
    pub invite_until_ms: Option<u64>,
    /// Whether a connection that joined on this computer stands.
    pub local: bool,
}

impl BotRelayDemand {
    /// Whether Hide stays up for its bots with no window open: the relay is
    /// wanted, or a program on this computer holds a connection.
    pub fn keeps_running(&self, now_ms: u64) -> bool {
        self.local || self.is_live(now_ms)
    }

    /// Whether the relay is wanted.
    pub fn is_live(&self, now_ms: u64) -> bool {
        !self.connections.is_empty() || self.invite_until_ms.is_some_and(|until| now_ms < until)
    }

    pub fn stands(&self, id: &str) -> bool {
        self.connections.iter().any(|standing| standing == id)
    }
}

/// Joined bots, former keys, invitations and recently ended keys.
/// the runtime saves, records and publishes what each step changed.
#[derive(Debug, Default)]
pub struct Access {
    connections: Vec<Connection>,
    converted: Vec<Converted>,
    invites: Vec<Invite>,
    /// The keys and records that ended, by the key's hash, its road and the
    /// connection's or request's id, newest last, at most [`MAX_ENDED`],
    /// written back with every save ([`Stored::ended`]).
    ended: VecDeque<Gone>,
}

/// A key or record that ended, and why.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    key_sha256: String,
    road: KeyRoad,
    /// The connection's or request's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    ended: Ended,
}

impl Connection {
    /// Whether this is the connection of the key `key_sha256` on `road`.
    fn is(&self, key_sha256: &str, road: KeyRoad) -> bool {
        same_hash(&self.key_sha256, key_sha256) & (self.road == road)
    }
}

impl Gone {
    /// Whether this is the end of the key `key_sha256` on `road`.
    fn is(&self, key_sha256: &str, road: KeyRoad) -> bool {
        same_hash(&self.key_sha256, key_sha256) & (self.road == road)
    }
}

impl Access {
    pub fn restored(stored: Stored) -> Self {
        Self {
            connections: stored.connections,
            converted: stored.converted,
            ended: stored.ended.into(),
            ..Self::default()
        }
    }

    pub fn stored(&self) -> Stored {
        Stored {
            schema_version: SCHEMA_VERSION,
            connections: self.connections.clone(),
            converted: self.converted.clone(),
            ended: self.ended.iter().cloned().collect(),
        }
    }

    pub fn connections(&self) -> &[Connection] {
        &self.connections
    }

    pub fn converted(&self, caller: &str) -> Option<&Converted> {
        let id = caller.strip_prefix(LOCAL)?;
        self.converted.iter().find(|key| key.id == id)
    }

    pub fn invites(&self) -> &[Invite] {
        &self.invites
    }

    /// What the bots want of the relay and of Hide's idle exit. A former
    /// broad key wants neither: it runs as the operator does.
    pub fn bot_relay_demand(&self) -> BotRelayDemand {
        BotRelayDemand {
            connections: self
                .connections
                .iter()
                .filter(|connection| connection.road == KeyRoad::Relay)
                .map(|connection| connection.id.clone())
                .collect(),
            invite_until_ms: self.invites.iter().map(|invite| invite.expires_ms).max(),
            local: self
                .connections
                .iter()
                .any(|connection| connection.road == KeyRoad::Local),
        }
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

    /// Where the key whose hash is `key_sha256` stands on `road`, the one
    /// place that decides it: a key of the other road is as unknown here as
    /// one that never joined. A former broad key is this computer's own.
    /// Every record is compared, so the time taken does not say which one
    /// matched.
    pub fn standing(&self, key_sha256: &str, road: KeyRoad) -> Standing {
        let mut found = Standing::Unknown;
        for connection in &self.connections {
            if connection.is(key_sha256, road) {
                found = Standing::Connected(connection.clone());
            }
        }
        for key in &self.converted {
            if same_hash(&key.key_sha256, key_sha256) & (road == KeyRoad::Local) {
                found = Standing::Converted(key.clone());
            }
        }
        if found == Standing::Unknown
            && let Some(ended) = self
                .ended
                .iter()
                .rev()
                .find(|gone| gone.is(key_sha256, road))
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
        if !reservable_name(name) || !valid_id(&id) || !valid_invite_code(&code) {
            return Err("invalid_request");
        }
        if self.bot_named(name) {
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
        if !valid_invite_code(&code) {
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

    /// Inspect every entry even on a match, as for key lookup.
    pub(crate) fn live_invite(&self, code: &str, now_ms: u64) -> Option<usize> {
        let mut found = None;
        for (index, invite) in self.invites.iter().enumerate() {
            if same_hash(&invite.code, code) & invite.live(now_ms) {
                found = Some(index);
            }
        }
        found
    }

    /// `hide bot join <code>` with the key whose hash is `key_sha256`, which
    /// came by `road` and is bound to it from then on. A key already known
    /// on that road answers where it stands, so a join whose answer was
    /// lost converges when run again (engineering 11); otherwise the made
    /// bot whose live code this is becomes the key's connection, under the
    /// name and mode the operator gave it, and the code is spent. Every made
    /// bot's code is compared, so the time taken says nothing of which.
    pub fn join(
        &mut self,
        code: &str,
        key_sha256: &str,
        road: KeyRoad,
        program: Option<String>,
        now_ms: u64,
    ) -> Result<Joined, &'static str> {
        let standing = self.standing(key_sha256, road);
        if standing != Standing::Unknown {
            return Ok(Joined {
                standing,
                created: false,
            });
        }
        let index = self
            .live_invite(code, now_ms)
            .ok_or("access_code_invalid")?;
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
            road,
            posts: 0,
        });
        let connection = self.connections.last().expect("just pushed").clone();
        Ok(Joined {
            standing: Standing::Connected(connection),
            created: true,
        })
    }

    /// Leaving a converted key drops the default program name, even when
    /// an older copy of the key turns up again.
    pub(crate) fn forget_converted(&mut self, key: Converted) {
        self.converted.retain(|old| old != &key);
        self.end(key.key_sha256, KeyRoad::Local, Some(key.id), Ended::Revoked);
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
            connection.road,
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
    /// tools' next look reads [`Ended::BotDeleted`], and the
    /// made connections that name it go. The connections that ended.
    pub fn bot_deleted(&mut self, bot: &str) -> Vec<Connection> {
        let of_bot = |mode: &Mode| mode.bot() == bot;
        let (ended, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.connections)
            .into_iter()
            .partition(|connection| of_bot(&connection.mode));
        self.connections = kept;
        self.invites.retain(|invite| !of_bot(&invite.mode));
        for connection in &ended {
            self.end(
                connection.key_sha256.clone(),
                connection.road,
                Some(connection.id.clone()),
                Ended::BotDeleted,
            );
        }
        ended
    }

    fn end(&mut self, key_sha256: String, road: KeyRoad, id: Option<String>, ended: Ended) {
        if self.ended.len() >= MAX_ENDED {
            self.ended.pop_front();
        }
        self.ended.push_back(Gone {
            key_sha256,
            road,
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
    /// project's records), devices and settings.
    Work,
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
    /// A parentless start is available to the operator and pane
    /// agents. A thread must delegate under its own registration.
    Handoff,
    /// Makes a mission or changes one its caller conducts: an agent in a
    /// Hide pane, or a Hide Bot seat's thread, which conducts the missions
    /// it makes itself (PRD bot-thread-conductor D-20, B23); a connection
    /// conducts none, a Conductor it starts does (PRD hide-external-control
    /// D-12).
    Conduct,
    /// Folds a question the caller's own conversation put to the operator: a
    /// pane agent's session, or a Hide Bot seat's thread.
    OwnAsk,
    /// Reads Memory in the caller's checkout or the seat's default project.
    Project,
    /// Changes Memory in a checkout. The core applies the checkout's own
    /// rules for each operation. A bot seat can only read.
    ProjectWrite,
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
pub const BOT_TALK_ONLY_NEXT_ACTION: &str = "The conversation is read-only. Start a new thread with hide bot send <bot>. List bots with hide bot list, list threads with hide bot list <bot> and read with hide bot read <n>. A connection can use hide bot reply <n> only in threads it started with its own bot. Omit --from when connected. Check the connection with hide bot status or end it with hide bot leave. For anything else run hide directly on this computer";
/// A command only an agent in a Hide pane can mean (B22).
pub const NEEDS_AGENT: &str = "access_needs_agent";
/// A connection's spawn named a parent (B23).
pub const SPAWN_PARENT: &str = "access_spawn_parent";

/// Whether a connection of kind `mode` runs a command that needs `need`, or
/// the reason it is refused. Which bot a `Need::Talk` command names is
/// judged where it is read, against a bot connection's own bot.
pub fn admit(_: &Mode, need: Need) -> Result<(), &'static str> {
    match need {
        Need::Talk => Ok(()),
        _ => Err(BOT_TALK_ONLY),
    }
}

/// A terminal has no pane, parent or mission role.
pub fn admit_local(need: Need) -> Result<(), &'static str> {
    match need {
        Need::Talk
        | Need::Work
        | Need::Handoff
        | Need::Operator
        | Need::Project
        | Need::ProjectWrite => Ok(()),
        Need::Agent | Need::Conduct | Need::OwnAsk => Err(NEEDS_AGENT),
        Need::Parent => Err(SPAWN_PARENT),
    }
}

/// A Hide Bot seat can delegate as a parent. The parent is the thread
/// that asks, the seat the ledger, the letters and the
/// asks of its sessions read (PRD Hide Bot 2 D-33). A parent the thread is
/// not is refused by the ledger, as for any caller. It also reads its bot's
/// default project's Memory, which the core resolves for the seat (ADR
/// 0068), and conducts the missions its thread makes (PRD
/// bot-thread-conductor D-20): which mission is its thread's, and what of
/// one only the operator answers, the core judges where the command runs.
pub fn admit_seat(need: Need) -> Result<(), &'static str> {
    match need {
        Need::Parent | Need::Project | Need::Conduct | Need::OwnAsk => Ok(()),
        Need::ProjectWrite => Err(NEEDS_AGENT),
        Need::Handoff => Err("mission_spawn_parent_required"),
        Need::Operator => Err(OPERATOR_ONLY),
        need => admit_local(need),
    }
}

/// What a delivery command needs: listing, showing, spawning and ending
/// agents and the operator's letters and watches are direct commands.
/// A spawn under a parent and what names the caller's own pane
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
            Agents::List { .. } | Agents::Show { .. } | Agents::End { .. } => Need::Work,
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
        | Delivery::WatchList => Need::Work,
    }
}

/// A direct caller reads panes and types into them. Opening one beside
/// the caller or naming its purpose needs the caller's own pane.
pub fn pane_need(command: &crate::pane_command::PaneCommand) -> Need {
    use crate::pane_command::PaneCommand;
    match command {
        PaneCommand::Read { .. }
        | PaneCommand::ReadScreen { .. }
        | PaneCommand::AgentRead { .. }
        | PaneCommand::Send { .. } => Need::Work,
        PaneCommand::Open { .. } | PaneCommand::Purpose { .. } => Need::Agent,
    }
}

/// The operator reads missions directly. Making a mission or
/// conducting it needs its Conductor, a pane's agent or a
/// Hide Bot thread (PRD bot-thread-conductor D-20); taking one over and a
/// wait are a pane agent's alone, since a thread conducts only what it made
/// and a wait wakes a pane's turn (PRD core-wait D-21).
pub fn mission_need(command: &crate::missions::MissionCommand) -> Need {
    use crate::missions::MissionCommand;
    match command {
        MissionCommand::List | MissionCommand::Show { .. } => Need::Work,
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

/// A terminal in the project keeps its checkout's Memory access. A seat
/// may only read its default project.
pub fn memory_need(command: &crate::memory_command::MemoryCommand) -> Need {
    use crate::memory_command::MemoryCommand;
    match command {
        MemoryCommand::Show { .. } | MemoryCommand::Search { .. } => Need::Project,
        _ => Need::ProjectWrite,
    }
}

/// Listing and retrying are work. Changes require the operator.
pub fn device_need(command: &crate::device_command::DeviceCommand) -> Need {
    use crate::device_command::DeviceCommand;
    match command {
        DeviceCommand::List
        | DeviceCommand::Retry { .. }
        | DeviceCommand::Leftover { remove: false, .. } => Need::Work,
        DeviceCommand::Add { .. }
        | DeviceCommand::Remove { .. }
        | DeviceCommand::Leftover { remove: true, .. }
        | DeviceCommand::Rename { .. } => Need::Operator,
    }
}

/// How another machine's core stands toward this one (PRD
/// device-connect-iroh D-72), read from the pairing facts hided tells the
/// core (`crate::peer_machines`). A paired machine still needs a grant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoreStanding {
    /// It holds an active grant to open this machine.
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
pub const MACHINE_NOT_PERMITTED_NEXT: &str = "Another machine's core does this only for a machine it opened itself to (hide device list): an agent on the machine that connected lists, shows, reads and starts agents there, writes to them and types into their panes with hide pane send; a Hide Bot thread there lists, shows, reads and writes to them, and starts agents with --parent here; an agent on the opened machine answers with hide letter reply and reports to the agent that started it, and writes nothing first. A direct terminal or external caller cannot list, show, read, write to or type into another machine's own agents, and an agent on a connected device cannot use --device";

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

/// Whether `machine` may read this machine's bots and call them (PRD
/// bot-other-device): only while it holds an active grant to open this one,
/// which already lets it write to and read every thread here on its screen.
/// A grant paused or taken back takes the bots with it.
pub fn bots_admit(machine: &crate::peer_machines::PeerMachine) -> Result<(), &'static str> {
    usage_admit(machine)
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
    admit_local(delivery_need(command))?;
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
            admit_local(delivery_need(command))
        }
        Asked::Pane(
            command @ (PaneCommand::Read { .. }
            | PaneCommand::ReadScreen { .. }
            | PaneCommand::AgentRead { .. }
            | PaneCommand::Send { .. }),
        ) => admit_local(pane_need(command)),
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

    const CODE: &str = "EREREREREREREREREREREQ";
    const OTHER_CODE: &str = "IiIiIiIiIiIiIiIiIiIiIg";

    fn connect(access: &mut Access, n: u8) {
        access
            .invite(id(n), CODE.into(), &format!("t{n}"), bot(), 0)
            .unwrap();
        access.join(CODE, &key(n), KeyRoad::Local, None, 0).unwrap();
    }

    #[test]
    fn a_made_bot_joins_once_with_its_code_and_a_lost_answer_converges() {
        let mut access = Access::default();
        access
            .invite(id(1), CODE.into(), "hermes", bot(), 0)
            .unwrap();
        let joined = access.join(CODE, &key(1), KeyRoad::Local, None, 1).unwrap();
        assert!(joined.created);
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
        let again = access.join(CODE, &key(1), KeyRoad::Local, None, 2).unwrap();
        assert!(!again.created);
        assert_eq!(again.standing, joined.standing);
        // The code is spent: another key gets nothing.
        assert_eq!(
            access
                .join(CODE, &key(2), KeyRoad::Local, None, 2)
                .unwrap_err(),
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
            access
                .join(CODE, &key(1), KeyRoad::Local, None, INVITE_TTL_MS)
                .unwrap_err(),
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
                .join(CODE, &key(1), KeyRoad::Local, None, INVITE_TTL_MS + 1)
                .unwrap_err(),
            "access_code_invalid"
        );
        assert!(
            access
                .join(OTHER_CODE, &key(1), KeyRoad::Local, None, INVITE_TTL_MS + 1)
                .unwrap()
                .created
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
                .invite(id(102), OTHER_CODE.into(), "late", bot(), 1)
                .unwrap_err(),
            "access_limit"
        );
        // Its code ended: the seat is free, the name still its own, in any case.
        let ended = INVITE_TTL_MS;
        assert_eq!(
            access
                .invite(id(103), OTHER_CODE.into(), "HERMES", bot(), ended)
                .unwrap_err(),
            "access_name_taken"
        );
        access
            .invite(id(101), OTHER_CODE.into(), "late", bot(), ended)
            .unwrap();
        access
            .join(OTHER_CODE, &key(101), KeyRoad::Local, None, ended)
            .unwrap();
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
    fn a_made_bot_takes_no_name_a_connection_or_another_made_bot_has() {
        let mut access = Access::default();
        connect(&mut access, 1);
        access.invite(id(3), CODE.into(), "made", bot(), 0).unwrap();
        for name in ["T1", "MADE"] {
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
    fn a_code_never_reaches_a_debug_line() {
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
        connect(&mut access, 1);
        assert!(!access.used(&id(1), USE_INTERVAL_MS - 1));
        assert!(access.used(&id(1), USE_INTERVAL_MS));
        assert!(!access.used(&id(1), USE_INTERVAL_MS + 1));
    }

    #[test]
    fn the_store_keeps_only_the_keys_hash_and_reads_back_what_it_wrote() {
        let mut access = Access::default();
        let raw = format!("{:064x}", 7);
        connect(&mut access, 7);
        let bytes = encode(&access.stored()).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains(&raw));
        assert_eq!(decode(&bytes).unwrap(), access.stored());
    }

    #[test]
    fn a_bot_connection_only_talks_and_the_local_cli_runs_what_the_operator_does() {
        assert_eq!(admit_local(Need::Work), Ok(()));
        assert_eq!(admit_local(Need::Talk), Ok(()));
        assert_eq!(admit_local(Need::Operator), Ok(()));
        assert_eq!(admit_seat(Need::Operator), Err(OPERATOR_ONLY));
        assert_eq!(admit_local(Need::Agent), Err(NEEDS_AGENT));
        assert_eq!(admit_local(Need::Project), Ok(()));
        assert_eq!(admit_local(Need::ProjectWrite), Ok(()));
        assert_eq!(admit_seat(Need::ProjectWrite), Err(NEEDS_AGENT));
        assert_eq!(admit_local(Need::Parent), Err(SPAWN_PARENT));
        assert_eq!(admit_local(Need::Handoff), Ok(()));
        assert_eq!(admit_local(Need::Conduct), Err(NEEDS_AGENT));
        assert_eq!(admit(&bot(), Need::Talk), Ok(()));
        for need in [
            Need::Work,
            Need::Operator,
            Need::Agent,
            Need::Project,
            Need::ProjectWrite,
            Need::Parent,
            Need::Conduct,
        ] {
            assert_eq!(admit(&bot(), need), Err(BOT_TALK_ONLY), "{need:?}");
        }
        assert_eq!(admit_seat(Need::Project), Ok(()));
        assert_eq!(admit_seat(Need::Agent), Err(NEEDS_AGENT));
        // It folds the questions of its own thread, as an agent its session's.
        assert_eq!(admit_seat(Need::OwnAsk), Ok(()));
        assert_eq!(admit_local(Need::OwnAsk), Err(NEEDS_AGENT));
    }

    /// PRD bot-thread-conductor D-20, B23: a Hide Bot seat makes and conducts
    /// missions, which a direct caller cannot do, and taking one over
    /// or waiting stays a pane agent's.
    #[test]
    fn a_seat_conducts_missions_and_a_local_call_does_not() {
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
        assert_eq!(admit_local(mission_need(&create)), Err(NEEDS_AGENT));
        assert_eq!(admit_seat(mission_need(&take)), Err(NEEDS_AGENT));
        assert_eq!(
            admit_seat(mission_need(&MissionCommand::WaitList)),
            Err(NEEDS_AGENT)
        );
        assert_eq!(admit_seat(mission_need(&MissionCommand::List)), Ok(()));
    }

    #[test]
    fn live_broad_keys_move_once_without_holding_a_name_or_seat() {
        use serde_json::json;
        for (version, kind, limited) in [(1, "act", "view"), (2, "all", "own"), (3, "full", "bot")]
        {
            let row = |n, name, kind: &str| {
                let mut row = json!({"id":id(n),"name":name,"key_sha256":key(n),"created_ms":10,"last_used_ms":11,"posts":7});
                if version == 1 {
                    row["level"] = json!(kind);
                } else {
                    row["mode"] = if kind == "bot" {
                        json!({"kind":kind,"bot":"b1"})
                    } else {
                        json!({"kind":kind})
                    };
                }
                row
            };
            let bytes = serde_json::to_vec(&json!({"schema_version":version,"connections":[row(1,"old",kind),row(2,"second",limited)],"pending":[row(3,"never",kind)],"ended":[{"key_sha256":key(4),"ended":"revoked"}]})).unwrap();
            let mut access = Access::restored(decode(&bytes).unwrap());
            assert_eq!(access.standing(&key(3), KeyRoad::Local), Standing::Unknown);
            assert_eq!(
                access.standing(&key(4), KeyRoad::Local),
                Standing::Ended(Ended::Revoked)
            );
            assert_eq!(access.connections().len(), usize::from(version == 3));
            if version == 3 {
                assert!(
                    matches!(access.standing(&key(2), KeyRoad::Local),Standing::Connected(c) if c.mode==bot() && c.posts==7 && c.last_used_ms==11)
                );
            } else {
                assert_eq!(
                    access.standing(&key(2), KeyRoad::Local),
                    Standing::Ended(Ended::Reapprove)
                );
            }
            access.invite(id(5), CODE.into(), "old", bot(), 0).unwrap();
            let saved = access.stored();
            assert_eq!(saved.schema_version, 5);
            let again = Access::restored(decode(&encode(&saved).unwrap()).unwrap());
            assert_eq!(again.stored(), saved);
            assert!(
                matches!(again.standing(&key(1), KeyRoad::Local),Standing::Converted(k) if k.name=="old" && k.id==id(1))
            );
        }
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
                {"id": id(1), "name": "hoyeon", "mode": {"kind": "bot", "bot":"b1"}, "created_ms": 1,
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
        assert!(matches!(
            access.standing(&standing, KeyRoad::Local),
            Standing::Connected(_)
        ));
        assert_eq!(
            access.standing(&key(2), KeyRoad::Local),
            Standing::Ended(Ended::Reapprove)
        );
        assert_eq!(access.standing(&key(10), KeyRoad::Local), Standing::Unknown);
        assert_eq!(
            access.standing(&key(15), KeyRoad::Local),
            Standing::Ended(Ended::BotDeleted)
        );
        // Ends past the cap push the oldest out, and the file keeps the cap.
        for n in 0..MAX_ENDED as u8 {
            access.end(key(150 + n), KeyRoad::Local, None, Ended::Revoked);
        }
        assert_eq!(access.standing(&key(2), KeyRoad::Local), Standing::Unknown);
        assert_eq!(access.stored().ended.len(), MAX_ENDED);
    }

    /// The final e2e's d3: an ended connection keeps its one reason through
    /// every restart, whichever way it ended.
    #[test]
    fn an_ended_connection_reads_the_same_reason_after_every_restart() {
        let mut access = Access::default();
        connect(&mut access, 1);
        connect(&mut access, 2);
        access.revoke(&id(1)).unwrap();
        access.bot_deleted("b1");
        for _ in 0..3 {
            access = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
            assert_eq!(
                access.standing(&key(1), KeyRoad::Local),
                Standing::Ended(Ended::Revoked)
            );
            assert_eq!(
                access.standing(&key(2), KeyRoad::Local),
                Standing::Ended(Ended::BotDeleted)
            );
            assert_eq!(access.ended_of(&id(2)), Some(Ended::BotDeleted));
        }
    }

    #[test]
    fn a_newer_schema_is_refused_so_an_older_build_never_opens_a_bot_connection_wide() {
        // What this build writes, as a build that reads schema 2 at most
        // meets it: refused, so it starts with no tool connected.
        let mut access = Access::default();
        connect(&mut access, 1);
        let written: serde_json::Value =
            serde_json::from_slice(&encode(&access.stored()).unwrap()).unwrap();
        assert_eq!(written["schema_version"], 5);
        assert_eq!(
            written["connections"][0]["mode"],
            serde_json::json!({"kind": "bot", "bot": "b1"})
        );
        let mut newer = written;
        newer["schema_version"] = serde_json::json!(6);
        assert_eq!(
            decode(&serde_json::to_vec(&newer).unwrap()).unwrap_err(),
            "schema 6 is newer than this build reads"
        );
    }

    /// D3 of mission-159: on the road it did not join by, a key answers what
    /// one that never joined does, whether it stands, ended or joins again.
    #[test]
    fn a_key_stands_only_on_the_road_it_joined_by() {
        use KeyRoad::{Local, Relay};
        for (own, other) in [(Local, Relay), (Relay, Local)] {
            let mut access = Access::default();
            access
                .invite(id(1), CODE.into(), "hermes", bot(), 0)
                .unwrap();
            let joined = access.join(CODE, &key(1), own, None, 1).unwrap().standing;
            assert!(matches!(&joined, Standing::Connected(c) if c.road == own));
            access = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
            assert_eq!(access.standing(&key(1), own), joined);
            assert_eq!(access.standing(&key(1), other), Standing::Unknown);
            // Its spent code run again by the other road is a stranger's.
            assert_eq!(
                access.join(CODE, &key(1), other, None, 2),
                access.join(CODE, &key(9), other, None, 2)
            );
            assert_eq!(access.connections().len(), 1);

            access.revoke(&id(1)).unwrap();
            access = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
            assert_eq!(
                access.standing(&key(1), own),
                Standing::Ended(Ended::Revoked)
            );
            assert_eq!(access.standing(&key(1), other), Standing::Unknown);
        }
    }

    /// A live code joined with a key the other road knows makes the second
    /// road its own connection, as it would for any key: the first keeps its
    /// road, and each ends alone.
    #[test]
    fn a_live_code_by_the_other_road_never_moves_the_first_connection() {
        let mut access = Access::default();
        connect(&mut access, 1);
        access
            .invite(id(2), OTHER_CODE.into(), "second", bot(), 0)
            .unwrap();
        assert!(
            access
                .join(OTHER_CODE, &key(1), KeyRoad::Relay, None, 0)
                .unwrap()
                .created
        );
        let of = |access: &Access, road| match access.standing(&key(1), road) {
            Standing::Connected(connection) => connection.id,
            other => panic!("{other:?}"),
        };
        assert_eq!(of(&access, KeyRoad::Local), id(1));
        assert_eq!(of(&access, KeyRoad::Relay), id(2));
        access.revoke(&id(1)).unwrap();
        access = Access::restored(decode(&encode(&access.stored()).unwrap()).unwrap());
        assert_eq!(
            access.standing(&key(1), KeyRoad::Local),
            Standing::Ended(Ended::Revoked)
        );
        assert_eq!(of(&access, KeyRoad::Relay), id(2));
    }

    /// The bytes a schema 4 build wrote: each key it kept, standing, former
    /// or ended, is this computer's own afterwards, and nothing else moves.
    #[test]
    fn a_schema_four_stores_keys_are_this_computers_own() {
        use serde_json::json;
        let before = json!({
            "schema_version": 4,
            "connections": [{"id": id(1), "name": "hermes", "mode": {"kind": "bot", "bot": "b1"},
                "program": "/usr/bin/python3", "created_ms": 10, "last_used_ms": 11,
                "key_sha256": key(1), "posts": 7}],
            "converted": [{"id": id(2), "name": "old", "key_sha256": key(2)}],
            "ended": [{"key_sha256": key(3), "id": id(3), "ended": "revoked"},
                {"key_sha256": key(4), "ended": "bot_deleted"}],
        });
        let (stored, upgraded) = decode_store(before.to_string().as_bytes()).unwrap();
        assert!(upgraded);
        let mut after = before;
        after["schema_version"] = json!(5);
        after["connections"][0]["road"] = json!("local");
        after["ended"][0]["road"] = json!("local");
        after["ended"][1]["road"] = json!("local");
        assert_eq!(serde_json::to_value(&stored).unwrap(), after);

        let access = Access::restored(stored);
        assert!(matches!(
            access.standing(&key(1), KeyRoad::Local),
            Standing::Connected(_)
        ));
        assert!(matches!(
            access.standing(&key(2), KeyRoad::Local),
            Standing::Converted(_)
        ));
        for n in 1..=4 {
            assert_eq!(
                access.standing(&key(n), KeyRoad::Relay),
                Standing::Unknown,
                "{n}"
            );
        }
        // A row of this build that names no road is refused, not guessed.
        after["connections"][0]
            .as_object_mut()
            .unwrap()
            .remove("road");
        assert!(decode(after.to_string().as_bytes()).is_err());
    }

    #[test]
    fn a_mode_reads_and_writes_as_its_kind() {
        let wire = serde_json::json!({"kind": "bot", "bot": "b1"});
        assert_eq!(serde_json::to_value(bot()).unwrap(), wire);
        assert_eq!(serde_json::from_value::<Mode>(wire).unwrap(), bot());
        for earlier in ["full", "all", "own", "workspace"] {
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
            bot_talk: false,
            bot_asks: false,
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
        let relay_code = URL_SAFE_NO_PAD.encode([0x42u8; INVITE_CODE_BYTES]);
        assert!(valid_invite_code(&relay_code));
        // Non-canonical trailing bits are rejected.
        let mut bad = relay_code.clone();
        bad.pop();
        bad.push('B');
        assert!(!valid_invite_code(&bad));
        for old in ["K7Q4MZ2PX3RD", "K7Q4-MZ2P-X3RD", "K7Q4 MZ2P X3RD"] {
            assert!(!valid_invite_code(old), "{old}");
        }
    }

    #[test]
    fn relay_codes_and_bot_relay_demand_track_invites_and_connections() {
        let code_a = URL_SAFE_NO_PAD.encode([1u8; INVITE_CODE_BYTES]);
        let code_b = URL_SAFE_NO_PAD.encode([2u8; INVITE_CODE_BYTES]);
        let key_sha = key_hash(&format!("{:064x}", 7));
        let mut access = Access::default();
        assert!(!access.bot_relay_demand().is_live(100));

        access
            .invite(
                "00000000000000a1".into(),
                code_a.clone(),
                "hermes",
                Mode::Bot {
                    bot: "bot-1".into(),
                },
                100,
            )
            .unwrap();
        let demand = access.bot_relay_demand();
        assert!(demand.connections.is_empty());
        assert_eq!(demand.invite_until_ms, Some(100 + INVITE_TTL_MS));
        assert!(demand.is_live(100));
        assert!(!demand.is_live(100 + INVITE_TTL_MS));

        access
            .renew("00000000000000a1", code_b.clone(), 500)
            .unwrap();
        assert_eq!(
            access.bot_relay_demand().invite_until_ms,
            Some(500 + INVITE_TTL_MS)
        );
        assert!(
            access
                .join(&code_a, &key_sha, KeyRoad::Local, None, 600)
                .is_err()
        );

        let joined = access
            .join(&code_b, &key_sha, KeyRoad::Relay, None, 600)
            .unwrap();
        assert!(joined.created);
        let demand = access.bot_relay_demand();
        assert_eq!(demand.connections, vec!["00000000000000a1"]);
        assert_eq!(demand.invite_until_ms, None);
        assert!(demand.is_live(999_999_999));
        assert!(demand.stands("00000000000000a1"));

        access.revoke("00000000000000a1").unwrap();
        let demand = access.bot_relay_demand();
        assert!(!demand.is_live(700));
        assert!(!demand.keeps_running(700));
        assert!(!demand.stands("00000000000000a1"));

        // One that joined on this computer keeps Hide running, not the relay.
        connect(&mut access, 1);
        let demand = access.bot_relay_demand();
        assert!(!demand.is_live(700));
        assert!(demand.keeps_running(700));
        assert!(!demand.stands(&id(1)));
        access.revoke(&id(1)).unwrap();
        assert!(!access.bot_relay_demand().keeps_running(700));
    }
}
