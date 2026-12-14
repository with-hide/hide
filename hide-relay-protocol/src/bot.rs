//! Copyable invite code and Noise-encrypted request/answer contract for a bot
//! connection through Hide's relay (`docs/RELAY_PROTOCOL.md`, Bot connections).
//!
//! No sockets, timers, persistence or admission decisions live here. A bot
//! connection rides the same relay room and `Noise_NK_25519_ChaChaPoly_BLAKE2b`
//! session as a phone; its first application message carries `"client_kind":
//! "bot"` and either the one-time 16-byte code with a fresh key (join) or the
//! standing key with one bot command.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, admission::room_id, decode, encode};

/// Text prefix of every copyable bot invite code (`hb1-<base64url JSON>`).
pub const INVITE_PREFIX: &str = "hb1-";
/// Current schema version inside [`BotInvite`].
pub const INVITE_VERSION: u8 = 1;
/// Maximum byte length of a serialized copyable invite code.
pub const MAX_INVITE_LEN: usize = 512;
/// Raw byte length of the one-time invite code (128 bits, matching QR v2).
pub const CODE_BYTES: usize = 16;
/// Length of a bot connection key in lowercase hex characters (32 random bytes).
pub const KEY_HEX_LEN: usize = 64;

/// Discriminator inside the first encrypted application message of a Noise
/// session; keeps bot sessions disjoint from phone sessions (`"phone"`).
pub const CLIENT_KIND: &str = "bot";
/// Current bot relay application protocol version.
pub const PROTOCOL_VERSION: u8 = 1;
/// Maximum serialized byte length of a client message inside Noise.
/// Covers a 64 KiB UTF-8 post body with JSON escaping plus envelope metadata,
/// well under `noise::MAX_MESSAGE` (256 KiB).
pub const MAX_REQUEST: usize = 128 * 1024;
/// Maximum serialized byte length of a server answer inside Noise.
pub const MAX_ANSWER: usize = crate::noise::MAX_MESSAGE;
/// Maximum UTF-8 byte length of a `send` or `reply` body (matches the core's
/// `MAX_MESSAGE_BYTES`).
pub const MAX_BODY_BYTES: usize = 64 * 1024;
/// Maximum byte length of a bot id or name in `list` and `send`.
pub const MAX_BOT_NAME_BYTES: usize = 256;
/// Maximum byte length of an idempotency `--intent` key.
pub const MAX_INTENT_BYTES: usize = 256;
/// Maximum `--limit` for `list <bot>` (matches `DESK_THREAD_LIST_MAX`).
pub const MAX_LIST_LIMIT: u32 = 100;
/// Maximum byte length of an error code in [`BotServerMessage::Error`].
pub const MAX_ERROR_CODE_BYTES: usize = 64;
/// Maximum byte length of a human-readable error message in
/// [`BotServerMessage::Error`].
pub const MAX_ERROR_MESSAGE_BYTES: usize = 1024;
/// Upper bound of `read --wait` through the relay in milliseconds (30 seconds),
/// well below the relay's 90-second idle timeout so an outside command never
/// camps on one of the room's four peer seats.
pub const RELAY_WAIT_MAX_MS: u64 = 30_000;
/// Maximum concurrent relay sessions one bot connection key may hold on the Mac.
pub const MAX_SESSIONS_PER_CONNECTION: usize = 2;
/// Maximum concurrent authenticated bot relay sessions across all bot keys on
/// one Mac, leaving room seats for phones.
pub const MAX_RELAY_SESSIONS: usize = 2;
/// Each bot Noise session accepts exactly one authentication attempt (its first
/// message); any failure refuses and closes the session.
pub const MAX_AUTH_ATTEMPTS_PER_SESSION: usize = 1;
/// Maximum failed bot join attempts across the relay door in a 60-second window
/// before further join attempts are refused without touching the core lock.
pub const MAX_FAILED_JOINS_PER_MINUTE: usize = 30;

/// Whether `code` is a valid one-time invite code: 16 raw bytes in unpadded
/// base64url (22 characters, matching QR v2).
pub fn valid_code(code: &str) -> bool {
    decode::<CODE_BYTES>(code).is_ok()
}

/// Whether `key` is a 32-byte connection key encoded as 64 lowercase hex digits.
pub fn valid_key(key: &str) -> bool {
    key.len() == KEY_HEX_LEN
        && key
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Whether `first` is the first application message of a bot session.
pub fn is_bot(first: &Value) -> bool {
    first.get("client_kind").and_then(Value::as_str) == Some(CLIENT_KIND)
}

/// Decodes a base64url-encoded 32-byte X25519 static public key and rejects the
/// all-zero key.
pub fn decode_noise_key(noise_key: &str) -> Result<[u8; 32], Error> {
    let bytes = decode::<32>(noise_key).map_err(|_| Error::InvalidKey)?;
    if bytes == [0; 32] {
        return Err(Error::InvalidKey);
    }
    Ok(bytes)
}

/// Whether `room` is a valid 32-byte base64url room hash.
pub fn valid_room(room: &str) -> bool {
    decode::<32>(room).is_ok()
}

/// Copyable invite code for a bot connection: `hb1-<base64url JSON>`.
///
/// Keys are raw public bytes encoded base64url without padding: `device_key`
/// is Ed25519 (deriving `room`), `noise_key` is nonzero X25519, and `code` is
/// 16 random bytes in the same encoding (matching QR v2).
#[derive(Clone, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BotInvite {
    pub v: u8,
    pub device_key: String,
    pub noise_key: String,
    pub room: String,
    pub code: String,
}

/// Never prints the code, keys or room so diagnostics cannot leak invite
/// material or name a device.
impl std::fmt::Debug for BotInvite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotInvite")
            .field("v", &self.v)
            .finish_non_exhaustive()
    }
}

impl BotInvite {
    pub fn new(
        device_key: &[u8; 32],
        noise_key: &[u8; 32],
        code: &[u8; CODE_BYTES],
    ) -> Result<Self, Error> {
        let value = Self {
            v: INVITE_VERSION,
            device_key: encode(device_key),
            noise_key: encode(noise_key),
            room: room_id(device_key),
            code: encode(code),
        };
        value.validate()?;
        Ok(value)
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.v != INVITE_VERSION {
            return Err(Error::UnsupportedVersion);
        }
        let device_key = decode::<32>(&self.device_key).map_err(|_| Error::InvalidInvite)?;
        ed25519_dalek::VerifyingKey::from_bytes(&device_key).map_err(|_| Error::InvalidInvite)?;
        let noise_key = decode::<32>(&self.noise_key).map_err(|_| Error::InvalidInvite)?;
        decode::<CODE_BYTES>(&self.code).map_err(|_| Error::InvalidInvite)?;
        if noise_key == [0; 32] || self.room != room_id(&device_key) {
            return Err(Error::InvalidInvite);
        }
        Ok(())
    }

    pub fn noise_key_bytes(&self) -> Result<[u8; 32], Error> {
        decode_noise_key(&self.noise_key)
    }

    pub fn encode(&self) -> Result<String, Error> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| Error::InvalidInvite)?;
        let text = format!("{INVITE_PREFIX}{}", encode(&bytes));
        if text.len() > MAX_INVITE_LEN {
            return Err(Error::SizeLimit);
        }
        Ok(text)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_INVITE_LEN {
            return Err(Error::SizeLimit);
        }
        let payload = text
            .strip_prefix(INVITE_PREFIX)
            .ok_or(Error::InvalidInvite)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(payload)
            .map_err(|_| Error::InvalidInvite)?;
        let value: Self = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidInvite)?;
        value.validate()?;
        Ok(value)
    }
}

/// The single command an authenticated bot connection runs inside its Noise
/// session. `--file` and `--from` are not part of the wire vocabulary: unknown
/// fields are rejected by serde.
#[derive(Clone, Deserialize, Serialize, Eq, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BotCall {
    /// `hide bot list` (when `bot` is `None`, listing this connection's bot)
    /// or `hide bot list <bot> [--limit <n>]` (listing that bot's threads).
    List {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bot: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
    },
    /// `hide bot send <bot> --body <text> --intent <key>` (text only).
    Send {
        bot: String,
        body: String,
        intent: String,
    },
    /// `hide bot read <n> [--after <item> | --before <item>] [--wait]`.
    Read {
        thread: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<u64>,
        #[serde(default, skip_serializing_if = "is_false")]
        wait: bool,
    },
    /// `hide bot reply <n> --body <text> --intent <key>` (text only).
    Reply {
        thread: u64,
        body: String,
        intent: String,
    },
    /// `hide bot status`. Struct variant so `deny_unknown_fields` rejects extra
    /// fields such as `all` (serde ignores unknown fields on unit variants of
    /// internally tagged enums).
    Status {},
    /// `hide bot leave`. Struct variant for the same reason as [`Self::Status`].
    Leave {},
}

/// Redacts post bodies and bot names so diagnostics carry no user text.
impl std::fmt::Debug for BotCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::List { bot, limit } => f
                .debug_struct("List")
                .field("has_bot", &bot.is_some())
                .field("limit", limit)
                .finish(),
            Self::Send { body, .. } => f
                .debug_struct("Send")
                .field("body_bytes", &body.len())
                .finish_non_exhaustive(),
            Self::Read {
                thread,
                after,
                before,
                wait,
            } => f
                .debug_struct("Read")
                .field("thread", thread)
                .field("after", after)
                .field("before", before)
                .field("wait", wait)
                .finish(),
            Self::Reply { thread, body, .. } => f
                .debug_struct("Reply")
                .field("thread", thread)
                .field("body_bytes", &body.len())
                .finish_non_exhaustive(),
            Self::Status {} => f.write_str("Status"),
            Self::Leave {} => f.write_str("Leave"),
        }
    }
}

impl BotCall {
    pub fn validate(&self) -> Result<(), Error> {
        match self {
            Self::List { bot, limit } => {
                if bot.is_none() && limit.is_some() {
                    return Err(Error::InvalidMessage);
                }
                if let Some(bot) = bot
                    && !valid_word(bot, MAX_BOT_NAME_BYTES)
                {
                    return Err(Error::InvalidMessage);
                }
                if let Some(limit) = limit
                    && !(1..=MAX_LIST_LIMIT).contains(limit)
                {
                    return Err(Error::InvalidMessage);
                }
            }
            Self::Send { bot, body, intent } => {
                if !valid_word(bot, MAX_BOT_NAME_BYTES) || !valid_intent(intent) {
                    return Err(Error::InvalidMessage);
                }
                validate_body(body)?;
            }
            Self::Read {
                thread,
                after,
                before,
                ..
            } => {
                if *thread == 0 || (after.is_some() && before.is_some()) {
                    return Err(Error::InvalidMessage);
                }
            }
            Self::Reply {
                thread,
                body,
                intent,
            } => {
                if *thread == 0 || !valid_intent(intent) {
                    return Err(Error::InvalidMessage);
                }
                validate_body(body)?;
            }
            Self::Status {} | Self::Leave {} => {}
        }
        Ok(())
    }
}

/// First (and only) encrypted application message an outside `hide bot` command
/// sends inside a Noise session: either redeeming a one-time invite code with a
/// fresh key, or authenticating with an existing key to run one [`BotCall`].
#[derive(Clone, Eq, PartialEq)]
pub enum BotClientMessage {
    Join { code: String, key: String },
    Call { key: String, call: BotCall },
}

/// Redacts credentials, codes and post bodies.
impl std::fmt::Debug for BotClientMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Join { .. } => f.write_str("BotClientMessage::Join([redacted])"),
            Self::Call { call, .. } => f
                .debug_struct("BotClientMessage::Call")
                .field("call", call)
                .finish_non_exhaustive(),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RawClientMessage {
    client_kind: String,
    v: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    call: Option<BotCall>,
}

impl BotClientMessage {
    pub fn validate(&self) -> Result<(), Error> {
        match self {
            Self::Join { code, key } => {
                if !valid_code(code) || !valid_key(key) {
                    return Err(Error::InvalidMessage);
                }
            }
            Self::Call { key, call } => {
                if !valid_key(key) {
                    return Err(Error::InvalidMessage);
                }
                call.validate()?;
            }
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<String, Error> {
        self.validate()?;
        let raw = match self {
            Self::Join { code, key } => RawClientMessage {
                client_kind: CLIENT_KIND.to_owned(),
                v: PROTOCOL_VERSION,
                code: Some(code.clone()),
                key: key.clone(),
                call: None,
            },
            Self::Call { key, call } => RawClientMessage {
                client_kind: CLIENT_KIND.to_owned(),
                v: PROTOCOL_VERSION,
                code: None,
                key: key.clone(),
                call: Some(call.clone()),
            },
        };
        let text = serde_json::to_string(&raw).map_err(|_| Error::InvalidMessage)?;
        if text.len() > MAX_REQUEST {
            return Err(Error::SizeLimit);
        }
        Ok(text)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_REQUEST {
            return Err(Error::SizeLimit);
        }
        let raw: RawClientMessage =
            serde_json::from_str(text).map_err(|_| Error::InvalidMessage)?;
        if raw.client_kind != CLIENT_KIND {
            return Err(Error::InvalidMessage);
        }
        if raw.v != PROTOCOL_VERSION {
            return Err(Error::UnsupportedVersion);
        }
        if !valid_key(&raw.key) {
            return Err(Error::InvalidMessage);
        }
        let message = match (raw.code, raw.call) {
            (Some(code), None) => Self::Join { code, key: raw.key },
            (None, Some(call)) => Self::Call { key: raw.key, call },
            _ => return Err(Error::InvalidMessage),
        };
        message.validate()?;
        Ok(message)
    }
}

/// Refusal reasons returned before a command runs. Used, expired or wrong codes
/// and unknown, revoked or ended keys all return [`BotRefusal::Unauthorized`]
/// without revealing which condition failed.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BotRefusal {
    Unauthorized,
    Busy,
    InvalidRequest,
}

/// The single encrypted answer the Mac sends inside a bot connection's Noise
/// session before closing it.
#[derive(Clone, Deserialize, Serialize, Eq, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum BotServerMessage {
    /// Successful command result, matching the local `hide bot` answer object.
    Answer { value: Value },
    /// Application-level failure after authentication succeeded.
    Error { code: String, message: String },
    /// Pre-command authentication or session refusal.
    Refused { reason: BotRefusal },
}

/// Redacts answer payloads and error messages so diagnostics carry no post text.
impl std::fmt::Debug for BotServerMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Answer { .. } => f.write_str("BotServerMessage::Answer([redacted])"),
            Self::Error { code, .. } => f
                .debug_struct("BotServerMessage::Error")
                .field("code", code)
                .finish_non_exhaustive(),
            Self::Refused { reason } => f
                .debug_struct("BotServerMessage::Refused")
                .field("reason", reason)
                .finish(),
        }
    }
}

impl BotServerMessage {
    pub fn validate(&self) -> Result<(), Error> {
        match self {
            Self::Answer { value } => {
                if !value.is_object() {
                    return Err(Error::InvalidMessage);
                }
            }
            Self::Error { code, message } => {
                if !valid_error_code(code) || !valid_word(message, MAX_ERROR_MESSAGE_BYTES) {
                    return Err(Error::InvalidMessage);
                }
            }
            Self::Refused { .. } => {}
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<String, Error> {
        self.validate()?;
        let text = serde_json::to_string(self).map_err(|_| Error::InvalidMessage)?;
        if text.len() > MAX_ANSWER {
            return Err(Error::SizeLimit);
        }
        Ok(text)
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_ANSWER {
            return Err(Error::SizeLimit);
        }
        let message: Self = serde_json::from_str(text).map_err(|_| Error::InvalidMessage)?;
        message.validate()?;
        Ok(message)
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn validate_body(body: &str) -> Result<(), Error> {
    if body.len() > MAX_BODY_BYTES {
        return Err(Error::SizeLimit);
    }
    if body.trim().is_empty() {
        return Err(Error::InvalidMessage);
    }
    Ok(())
}

fn valid_word(value: &str, max_bytes: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max_bytes && !value.chars().any(char::is_control)
}

fn valid_intent(value: &str) -> bool {
    valid_word(value, MAX_INTENT_BYTES) && !value.starts_with('-')
}

fn valid_error_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= MAX_ERROR_CODE_BYTES
        && code.as_bytes()[0].is_ascii_lowercase()
        && code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}
