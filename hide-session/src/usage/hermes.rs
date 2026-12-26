//! A model call of Hermes Agent's as its plugin hook tells it
//! (`post_api_request` and `post_auxiliary_call`, Hermes 1.1.1), which is the
//! only place that has a call's day: Hermes's database keeps one running
//! total per session and model. Hide's plugin hands the call over
//! (`hide-agent-hooks/src/hermes_plugin/plugin.py`), and it is kept for the
//! ledger by `super::kept`.

use serde::Deserialize;

use super::records::{bounded, required};
use super::{Event, Tokens, UNNAMED_SESSION, key};

#[derive(Deserialize)]
struct Call {
    /// Unique per call: `<session>:<task>:<turn>:api:<n>`, or an id of its
    /// own for a call beside the turn. Those retry under one id, each attempt
    /// answered and billed, so the start is part of the key; a hook told
    /// twice names the same one.
    request: String,
    /// Unix seconds.
    started_at: f64,
    ended_at: f64,
    /// Empty for a call Hermes makes in no turn, as `/compress` does.
    session: String,
    cwd: Option<String>,
    model: String,
    provider: Option<String>,
    usage: Option<Usage>,
}

/// Counters the provider did not give read zero beside a `..._reported` that
/// says so.
#[derive(Deserialize)]
struct Usage {
    /// Without what was read from or written to the cache.
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
    cache_write_by_ttl: Vec<(String, u64)>,
    reasoning_tokens: u64,
    cache_reported: bool,
    cache_write_reported: bool,
    prompt_reported: bool,
}

/// The call the plugin told, normalized; a call the provider gave no or not
/// every counter of is incomplete, never one that spent nothing. Its key is
/// the same in every build (`super::kept`).
pub fn event(call: serde_json::Value) -> Result<Event, &'static str> {
    let call: Call = serde_json::from_value(call).map_err(|_| "record_invalid")?;
    let started = micros(call.started_at)?;
    let request = bounded(Some(call.request).filter(|id| !id.is_empty()), 512)?.unwrap_or_default();
    let session = if call.session.is_empty() {
        UNNAMED_SESSION.to_owned()
    } else {
        required(Some(call.session), 128)?
    };
    let (tokens, incomplete) = call.usage.map_or_else(
        || (Tokens::default(), true),
        |usage| {
            (
                Tokens {
                    input: usage.input_tokens,
                    output: usage.output_tokens,
                    cache_read: usage.cache_read_tokens,
                    cache_write: usage.cache_write_tokens,
                    cache_write_1h: usage
                        .cache_write_by_ttl
                        .iter()
                        .find(|(kept, _)| kept == "1h")
                        .map_or(0, |(_, tokens)| *tokens),
                    reasoning: Some(usage.reasoning_tokens).filter(|n| *n > 0),
                },
                !(usage.cache_reported && usage.cache_write_reported && usage.prompt_reported),
            )
        },
    );
    if !tokens.consistent() {
        return Err("tokens_inconsistent");
    }
    Ok(Event {
        key: key(&[&session, &request, &started.to_string()]),
        at_ms: micros(call.ended_at)? / 1000,
        model: required(Some(call.model), 128)?,
        tokens,
        recorded_cost_micro_usd: None,
        session,
        // A folder no project can be found by is no folder.
        cwd: bounded(call.cwd, 4096).unwrap_or(None),
        provider: bounded(call.provider, 128)?,
        incomplete,
    })
}

fn micros(seconds: f64) -> Result<u64, &'static str> {
    // Up to the year 5138.
    if !(1e9..1e11).contains(&seconds) {
        return Err("timestamp_invalid");
    }
    Ok((seconds * 1e6).round() as u64)
}
