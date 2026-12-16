//! `agy -p "/usage" --output-format json`: each group of models shares a
//! weekly bucket and, since at least agy 1.5.30, a five-hour one, each saying
//! what fraction is left and when it refills. The Gemini group is what agy's
//! own models spend, so its buckets are the account's windows; every other
//! group's are windows scoped to its models.
use super::*;
use serde_json::Value;

const ACCOUNT: [&str; 2] = ["gemini-5h", "gemini-weekly"];

pub(super) fn parse(body: &str, now_s: u64) -> Result<LimitReading, Cause> {
    let value: Value = serde_json::from_str(body).map_err(|_| Cause::FormatChanged)?;
    let groups = value
        .pointer("/command/data/groups")
        .and_then(Value::as_array)
        .ok_or(Cause::FormatChanged)?;
    let mut windows = Vec::new();
    for group in groups {
        for bucket in group
            .get("buckets")
            .and_then(Value::as_array)
            .ok_or(Cause::FormatChanged)?
        {
            let kind = match bucket.get("window").and_then(Value::as_str) {
                Some("5h") => WindowKind::FiveHour,
                Some("weekly") => WindowKind::Weekly,
                _ => continue,
            };
            let scope = if bucket
                .get("id")
                .and_then(Value::as_str)
                .is_some_and(|id| ACCOUNT.contains(&id))
            {
                Scope::All
            } else {
                Scope::Model {
                    label: group
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|name| {
                            !name.trim().is_empty()
                                && name.len() <= 128
                                && !name.chars().any(char::is_control)
                        })
                        .ok_or(Cause::FormatChanged)?
                        .to_owned(),
                }
            };
            let left = bucket
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .filter(|n| n.is_finite() && (0.0..=1.0).contains(n));
            let reset = bucket
                .get("reset_time")
                .and_then(Value::as_str)
                .and_then(hide_session::parse_rfc3339);
            let outcome = match (left, reset) {
                (Some(left), Some(resets_at_s)) => WindowOutcome::Open {
                    used_percent: ((1.0 - left) * 100.0).clamp(0.0, 100.0),
                    resets_at_s,
                },
                // agy 1.5.30 leaves the refill time out of a bucket nothing
                // has spent yet. As for Claude Code and Codex CLI, an unspent
                // five-hour window has not started, and a weekly one with no
                // reset stays unreadable.
                (Some(1.0), None) if kind == WindowKind::FiveHour => WindowOutcome::NotStarted,
                _ => WindowOutcome::Unreadable {
                    cause: Cause::FormatChanged,
                },
            };
            if windows
                .iter()
                .any(|window: &WindowReading| window.kind == kind && window.scope == scope)
            {
                return Err(Cause::FormatChanged);
            }
            windows.push(WindowReading {
                kind,
                scope,
                outcome,
            });
        }
    }
    if windows.is_empty() {
        return Err(Cause::FormatChanged);
    }
    complete(LimitSource::AntigravityUsage, windows, now_s)
}
