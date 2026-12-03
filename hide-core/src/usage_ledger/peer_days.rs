//! What a machine hands one that opens it when that machine asks for its
//! usage days (`hide_peer_protocol::core::Ask::Usage`), and how the asking
//! machine reads the answer. Only the answering machine's own days cross:
//! those it read from its own node, never days it was handed or read from a
//! device of its own, so no day is handed on twice. Whole days only, oldest
//! first, cut to fit a frame: `until` names the first day left for the next
//! ask.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::DAILY_LIMIT;
use super::store::{AI_ROW_LIMIT, AiRow, Daily, Totals};

/// The answer's own budget, under the peer frame's 1 MiB with room for the
/// call around it.
pub const ANSWER_BYTES: usize = 768 * 1024;
const NAME_BYTES: usize = 128;

/// What the asking machine sends: the first day it wants, or every kept day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ask {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    pub agent: String,
    pub day: String,
    pub model: String,
    pub totals: Totals,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiDay {
    pub day: String,
    pub provider: String,
    pub model: String,
    pub feature: String,
    pub totals: Totals,
    pub attempts: u64,
    pub unknown: u64,
}

/// Every day of the answering machine from `since` up to `until`
/// (exclusive; through its last kept day when absent).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    pub days: Vec<Day>,
    pub ai: Vec<AiDay>,
}

/// The answer `device`'s own rows give from `since`.
pub fn answer(
    rows: &[Daily],
    ai: &[AiRow],
    device: &str,
    since: Option<&str>,
) -> Result<Answer, &'static str> {
    let wanted = |day: &str| since.is_none_or(|since| day >= since);
    let mut days = BTreeMap::<&str, (Vec<Day>, Vec<AiDay>)>::new();
    for row in rows
        .iter()
        .filter(|row| row.device == device && wanted(&row.day))
    {
        days.entry(row.day.as_str()).or_default().0.push(Day {
            agent: row.agent.clone(),
            day: row.day.clone(),
            model: row.model.clone(),
            totals: row.totals.clone(),
        });
    }
    for row in ai.iter().filter(|row| wanted(&row.day)) {
        days.entry(row.day.as_str()).or_default().1.push(AiDay {
            day: row.day.clone(),
            provider: row.provider.clone(),
            model: row.model.clone(),
            feature: row.feature.clone(),
            totals: row.totals.clone(),
            attempts: row.attempts,
            unknown: row.unknown,
        });
    }
    let mut out = Answer {
        since: since.map(str::to_owned),
        ..Answer::default()
    };
    let mut bytes = 0usize;
    for (day, (sessions, hide)) in days {
        let size = serde_json::to_vec(&(&sessions, &hide))
            .map_err(|_| "usage_answer_invalid")?
            .len();
        // A day is never split; the first one always goes, so every answer
        // moves the asker forward.
        if bytes > 0 && bytes + size > ANSWER_BYTES {
            out.until = Some(day.to_owned());
            break;
        }
        bytes += size;
        out.days.extend(sessions);
        out.ai.extend(hide);
    }
    Ok(out)
}

fn name(text: &str) -> bool {
    !text.is_empty() && text.len() <= NAME_BYTES && !text.chars().any(char::is_control)
}

fn date(text: &str) -> bool {
    text.parse::<jiff::civil::Date>()
        .is_ok_and(|day| day.to_string() == text)
}

/// The answer a machine handed, refused whole when any row is not one this
/// build would have written itself.
pub fn read(value: serde_json::Value) -> Result<Answer, &'static str> {
    let answer: Answer = serde_json::from_value(value).map_err(|_| "usage_answer_invalid")?;
    if answer.days.len() > DAILY_LIMIT || answer.ai.len() > AI_ROW_LIMIT {
        return Err("usage_answer_capacity");
    }
    let bounds = [answer.since.as_deref(), answer.until.as_deref()];
    if bounds.iter().flatten().any(|day| !date(day)) {
        return Err("usage_answer_invalid");
    }
    let inside = |day: &str| {
        date(day)
            && answer.since.as_deref().is_none_or(|since| day >= since)
            && answer.until.as_deref().is_none_or(|until| day < until)
    };
    let sessions = answer
        .days
        .iter()
        .all(|row| inside(&row.day) && super::query::counted_agent(&row.agent) && name(&row.model));
    let hide = answer.ai.iter().all(|row| {
        inside(&row.day)
            && name(&row.provider)
            && name(&row.feature)
            && (row.model.is_empty() || name(&row.model))
    });
    if !sessions || !hide {
        return Err("usage_answer_invalid");
    }
    Ok(answer)
}

impl Answer {
    /// The rows as this store keeps them, under `device`.
    pub fn rows(&self, device: &str) -> (Vec<Daily>, Vec<AiRow>) {
        (
            self.days
                .iter()
                .map(|row| Daily {
                    device: device.to_owned(),
                    agent: row.agent.clone(),
                    day: row.day.clone(),
                    model: row.model.clone(),
                    totals: row.totals.clone(),
                })
                .collect(),
            self.ai
                .iter()
                .map(|row| AiRow {
                    day: row.day.clone(),
                    provider: row.provider.clone(),
                    model: row.model.clone(),
                    feature: row.feature.clone(),
                    totals: row.totals.clone(),
                    attempts: row.attempts,
                    unknown: row.unknown,
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests;
