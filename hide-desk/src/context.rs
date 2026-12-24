//! How full a session's context window is, as its agent tells it: ACP's
//! `usage_update` (Claude Code, Codex, Pi), or, from an agent that sends
//! none and tells it in a prompt's answer instead
//! ([`crate::AdapterId::context_in_reply`]), that answer read against the
//! window its model list names.

use std::collections::HashMap;

use serde_json::Value;

/// Models whose windows one session keeps; a longer list is read to here.
const MAX_MODELS: usize = 64;

/// Grok's notification of its model list, sent after `session/new` and when
/// the list moves; a `session/load` answer carries the list instead.
pub const MODELS_UPDATE: &str = "_x.ai/models/update";

/// The tokens the session's next model call starts from, of its model's
/// window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Usage {
    pub used: u64,
    pub size: u64,
}

impl Usage {
    /// ACP's `usage_update`: `used` tokens of `size`; none when either is
    /// missing or the window is empty, which no share can be read of.
    pub(crate) fn of_update(update: &Value) -> Option<Self> {
        let used = update.get("used")?.as_u64()?;
        let size = update.get("size")?.as_u64().filter(|size| *size > 0)?;
        Some(Self { used, size })
    }

    /// A prompt's answer from an agent that tells its context there: its
    /// `_meta` carries the turn's last model call (`inputTokens`,
    /// `outputTokens`) and the model that made it (`modelId`), whose window
    /// `windows` names. Its `_meta.usage` sums every call of the turn, so
    /// it is not read: in a turn of three calls it said 109,320 input tokens
    /// where the context held 36,572 (grok 1.0.104, 2026-12-05). None when
    /// the answer names no model whose window is known.
    pub fn of_answer(answer: &Value, windows: &Windows) -> Option<Self> {
        let meta = answer.get("_meta")?;
        let input = meta.get("inputTokens")?.as_u64()?;
        let output = meta.get("outputTokens").and_then(Value::as_u64)?;
        let size = windows.of(meta.get("modelId")?.as_str()?)?;
        Some(Self {
            used: input.saturating_add(output),
            size,
        })
    }
}

/// Each listed model's context window, by model id.
#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Windows(HashMap<String, u64>);

impl Windows {
    /// A model list (`{availableModels: [{modelId, _meta:
    /// {totalContextTokens}}]}`): a session answer's `models`, or the
    /// params of [`MODELS_UPDATE`]. Only Grok names a window there.
    pub fn read(models: &Value) -> Self {
        let listed = models
            .get("availableModels")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        Self(
            listed
                .iter()
                .filter_map(|model| {
                    let id = model.get("modelId")?.as_str()?;
                    let size = model
                        .pointer("/_meta/totalContextTokens")?
                        .as_u64()
                        .filter(|size| *size > 0)?;
                    Some((id.to_owned(), size))
                })
                .take(MAX_MODELS)
                .collect(),
        )
    }

    fn of(&self, model: &str) -> Option<u64> {
        self.0.get(model).copied()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::session::{Update, read_update};

    #[test]
    fn a_usage_update_reads_as_tokens_of_the_window() {
        // claude-agent-acp 0.99.1's report at a turn's result.
        let update = json!({"sessionId": "s", "update": {"sessionUpdate": "usage_update",
            "used": 45_210, "size": 1_000_000, "cost": {"amount": 0.12, "currency": "USD"}}});
        assert_eq!(
            read_update(&update),
            Update::Usage(Usage {
                used: 45_210,
                size: 1_000_000
            })
        );
        for broken in [
            json!({"sessionUpdate": "usage_update", "used": 10}),
            json!({"sessionUpdate": "usage_update", "used": 10, "size": 0}),
            json!({"sessionUpdate": "usage_update", "used": "10", "size": 100}),
        ] {
            assert_eq!(read_update(&json!({"update": broken})), Update::Other);
        }
    }

    /// The list and the answer as grok 1.0.104 sent them on 2026-12-05.
    fn grok_windows() -> Windows {
        Windows::read(&json!({"currentModelId": "grok-4.7", "availableModels": [
            {"modelId": "grok-4.7", "name": "Grok 4.7",
                "_meta": {"totalContextTokens": 256_000, "contextWindows": [256_000, 500_000]}},
            {"modelId": "grok-unsized", "name": "No window"}
        ]}))
    }

    #[test]
    fn a_grok_answer_reads_its_last_model_call_not_the_turns_sum() {
        let answer = json!({"stopReason": "end_turn", "_meta": {
            "modelId": "grok-4.7", "inputTokens": 36_572, "outputTokens": 54,
            "totalTokens": 36_633,
            "usage": {"inputTokens": 109_320, "outputTokens": 347, "modelCalls": 3}}});
        assert_eq!(
            Usage::of_answer(&answer, &grok_windows()),
            Some(Usage {
                used: 36_626,
                size: 256_000
            })
        );
        let windowless =
            json!({"_meta": {"modelId": "grok-unsized", "inputTokens": 1, "outputTokens": 1}});
        assert_eq!(Usage::of_answer(&windowless, &grok_windows()), None);
        let unknown = json!({"_meta": {"modelId": "grok-9", "inputTokens": 1, "outputTokens": 1}});
        assert_eq!(Usage::of_answer(&unknown, &grok_windows()), None);
        // Claude Code's answer sums the turn in `usage` and names no model.
        let claude = json!({"stopReason": "end_turn", "usage": {"inputTokens": 120_000}});
        assert_eq!(Usage::of_answer(&claude, &grok_windows()), None);
    }
}
