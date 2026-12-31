//! Why a provider refused a turn, read in one place from what each agent
//! says of it: the hook that tells the turn's end (`hide-agent-hooks`), the
//! session record that does (the parent module), and the conversation's end
//! line (`thread`).

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The longest refusal line, in bytes: one line of a letter or a row, never
/// the agent's whole message.
pub const REFUSAL_LINE_LIMIT: usize = 200;

/// Why the provider refused a turn, as the agent said it: a usage limit or
/// another error, and the first line it showed for it.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    pub kind: RefusalKind,
    pub line: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    /// The account's usage limit: a reset or another account ends it.
    Limit,
    /// Any other refusal: the provider failed, was overloaded or refused
    /// the request.
    Error,
}

/// The names a host has for an account that has used up what it may use:
/// OpenCode's error, Hermes's failure class, and the providers' own types,
/// which Hermes passes on beside it.
const USED_UP_KINDS: [&str; 4] = [
    "provider.quota",
    "billing",
    "usage_limit_reached",
    "insufficient_quota",
];

/// The words by which the providers behind Pi, omp, Hermes and OpenCode say
/// the same in a message: a plan's window (OpenAI's, Anthropic's refusals for
/// a subscription), a quota, or credits that ran out. A bare `quota` or
/// `billing` is none of them: a limit of the minute names both.
const USED_UP: [&str; 11] = [
    "usage limit",
    "usage_limit",
    "insufficient_quota",
    "exceeded your current quota",
    "quota reached",
    "account's rate limit",
    "out of credits",
    "out of extra usage",
    "credit balance",
    "insufficient credits",
    "insufficient balance",
];

/// A limit that passes by itself, whatever else it says: one of the minute,
/// or the provider's own load, which Claude Code 2.1.358 words as `Server is
/// temporarily limiting requests (not your usage limit)` and as `Request
/// rejected (429)`.
const PASSING: [&str; 9] = [
    "per minute",
    "per-minute",
    "perminute",
    "per min",
    "per second",
    "(rpm)",
    "(tpm)",
    "not your usage limit",
    "request rejected (429)",
];

/// Whether `words` holds any of `any`, whatever their case.
fn says(words: &str, any: &[&str]) -> bool {
    let words = words.to_lowercase();
    any.iter().any(|word| words.contains(word))
}

impl Refusal {
    /// A refusal the agent names itself. `named_limit` is its own word that a
    /// limit refused it, which is the account's unless `message` says that
    /// the limit passes by itself; the line is `message`'s first, else
    /// `name`.
    fn named(named_limit: bool, message: &str, name: &str) -> Self {
        let line = message.lines().map(str::trim).find(|line| !line.is_empty());
        Self {
            kind: if named_limit && !says(message, &PASSING) {
                RefusalKind::Limit
            } else {
                RefusalKind::Error
            },
            line: cut_line(line.unwrap_or(name)),
        }
    }

    /// Claude Code's: `error`, one of its kinds (`rate_limit`,
    /// `server_error`, `overloaded`, ...), with the message it showed. Its
    /// `StopFailure` and the record it writes for the refusal
    /// (`isApiErrorMessage`) say it alike.
    pub fn claude(error: &str, message: &str) -> Self {
        Self::named(error == "rate_limit", message, error)
    }

    /// The refusal of Claude Code's record of it: `None` for any other
    /// record.
    pub(crate) fn of_claude_record(record: &Value) -> Option<Self> {
        if record["isApiErrorMessage"] != true {
            return None;
        }
        let content = &record["message"]["content"];
        let message = content
            .as_str()
            .or_else(|| {
                content
                    .as_array()?
                    .iter()
                    .find_map(|block| block["text"].as_str())
            })
            .unwrap_or_default();
        Some(Self::claude(
            record["error"].as_str().unwrap_or("error"),
            message,
        ))
    }

    /// Codex's: the `error` its `task_complete` carries, whose
    /// `codex_error_info` names a used-up limit `usage_limit_exceeded`.
    /// `None` for a turn that ended without one.
    pub(crate) fn of_codex_end(payload: &Value) -> Option<Self> {
        let error = payload.get("error").filter(|error| error.is_object())?;
        let named = error["codex_error_info"].as_str().unwrap_or("error");
        let message = error["message"].as_str().unwrap_or_default();
        Some(Self::named(named == "usage_limit_exceeded", message, named))
    }

    /// Grok's: a `turn_completed` with `stop_reason` `rate_limit` or `error`,
    /// or any other end that carries an `error`. `None` for a turn that
    /// finished or that the operator stopped.
    pub(crate) fn of_grok_end(update: &Value) -> Option<Self> {
        let stop = update["stop_reason"].as_str().unwrap_or_default();
        let error = &update["error"];
        if stop == "cancelled" || !(matches!(stop, "rate_limit" | "error") || error.is_object()) {
            return None;
        }
        // Its own `message` can be no more than `Internal error`; what the
        // provider said is in `data` (1.0.116).
        let data = &error["data"];
        let told = data.as_str().or(data["message"].as_str());
        let message = [told, error["message"].as_str()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n");
        Some(Self::named(stop == "rate_limit", &message, "error"))
    }

    /// The refusal a host told in its own words: `kind`, its name for the
    /// failure where it has one, and the message.
    pub fn told(kind: Option<&str>, message: &str) -> Self {
        let said = message.trim();
        let named = kind
            .unwrap_or_default()
            .split_whitespace()
            .any(|kind| USED_UP_KINDS.contains(&kind));
        // Pi passes on the provider's answer as it came: its message is the
        // line a person reads.
        let answered = said
            .find('{')
            .and_then(|at| serde_json::from_str::<Value>(&said[at..]).ok())
            .and_then(|answer| {
                ["/message", "/error/message"]
                    .iter()
                    .find_map(|at| answer.pointer(at)?.as_str().map(str::to_owned))
            });
        let refused = (named || says(said, &USED_UP)) && !says(said, &PASSING);
        Self {
            line: Self::named(
                false,
                answered.as_deref().unwrap_or(said),
                kind.unwrap_or("error"),
            )
            .line,
            kind: if refused {
                RefusalKind::Limit
            } else {
                RefusalKind::Error
            },
        }
    }
}

/// A restored checkpoint is peer or store data: the line is one the reader
/// could have kept.
pub(super) fn deserialize_kept<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Refusal>, D::Error> {
    let kept = Option::<Refusal>::deserialize(deserializer)?;
    if kept
        .as_ref()
        .is_some_and(|refusal| refusal.line.len() > REFUSAL_LINE_LIMIT)
    {
        return Err(serde::de::Error::custom("turn_refusal_capacity"));
    }
    Ok(kept)
}

/// `line`, cut to [`REFUSAL_LINE_LIMIT`].
fn cut_line(line: &str) -> String {
    let mut end = line.len().min(REFUSAL_LINE_LIMIT);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_owned()
}
