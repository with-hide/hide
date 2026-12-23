//! A turn its agent's account had no usage left for: what each agent's
//! refusal says of it, and when it opens again.
//!
//! Only what an agent says is read. Claude Code and Codex name the refusal in
//! the error's `data`, Grok by its own error code; Pi's and omp's connectors
//! answer such a turn as an ordinary end and Antigravity's refusal was never
//! seen over ACP, so theirs look as any other end does.

use hide_desk::AdapterId;
use hide_desk::rpc::RpcError;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use serde_json::Value;

/// When a used-up account opens again, as far as its agent says.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Limit {
    pub opens_at_unix_ms: Option<u64>,
    /// It opens bit by bit over a rolling window this long, and names no time.
    pub rolling_hours: Option<u32>,
}

/// Grok's error code for a refused request past its limit (1.0.116).
const GROK_RATE_LIMITED: i64 = -32003;

/// The limit `error`, an answer to a turn of `adapter`, names; none for any
/// other failure. `now_ms` and `zone` read a time the agent wrote in words.
pub(super) fn refused(
    adapter: AdapterId,
    error: &RpcError,
    now_ms: u64,
    zone: &TimeZone,
) -> Option<Limit> {
    let data = error.data.as_ref();
    let field = |name: &str| data.and_then(|data| data[name].as_str());
    if adapter == AdapterId::CLAUDE {
        // Its time comes apart from the refusal ([`claude_opens`]).
        return (field("errorKind") == Some("rate_limit")).then(Limit::default);
    }
    if adapter == AdapterId::CODEX {
        return (field("codexErrorInfo") == Some("usageLimitExceeded")).then(|| Limit {
            opens_at_unix_ms: words(error).and_then(|said| codex_opens(said, now_ms, zone)),
            rolling_hours: None,
        });
    }
    if adapter == AdapterId::GROK && error.code == GROK_RATE_LIMITED {
        return Some(Limit {
            opens_at_unix_ms: None,
            rolling_hours: words(error).and_then(rolling_hours),
        });
    }
    None
}

/// The words `error` carries beside its message, where Codex and Grok put
/// what happened while the message says only its kind.
pub(super) fn words(error: &RpcError) -> Option<&str> {
    let data = error.data.as_ref()?;
    data["message"].as_str().or_else(|| data.as_str())
}

/// When the account Claude Code runs on opens again, from the limit its
/// adapter tells in a `session/update` once a request was refused for it.
pub(super) fn claude_opens(params: &Value) -> Option<u64> {
    let told = params.pointer("/update/_meta/_claude~1rateLimit")?;
    (told["status"] == "rejected")
        .then(|| told["resetsAt"].as_u64())
        .flatten()
        .map(|at_s| at_s.saturating_mul(1000))
}

/// `… try again at 5:32 PM.` or `… try again at Jan 19th, 2027 5:32 PM.`, the
/// two ways Codex words a reset in the machine's own time zone.
fn codex_opens(said: &str, now_ms: u64, zone: &TimeZone) -> Option<u64> {
    const AT: &str = "try again at ";
    let from = said.to_ascii_lowercase().find(AT)? + AT.len();
    let said = said
        .get(from..)?
        .lines()
        .next()?
        .trim()
        .trim_end_matches('.');
    let (day, time) = match said.split_once(", ") {
        Some((day, rest)) => {
            let (year, time) = rest.split_once(' ')?;
            let day = day.trim_end_matches(|c: char| c.is_ascii_lowercase());
            (
                Date::strptime("%b %d %Y", format!("{day} {year}")).ok()?,
                time,
            )
        }
        None => {
            let now = jiff::Timestamp::from_millisecond(i64::try_from(now_ms).ok()?).ok()?;
            (now.to_zoned(zone.clone()).date(), said)
        }
    };
    let time = Time::strptime("%I:%M %p", time).ok()?;
    let at = DateTime::from_parts(day, time)
        .to_zoned(zone.clone())
        .ok()?
        .timestamp()
        .as_millisecond();
    u64::try_from(at).ok()
}

/// `Usage resets over a rolling 24-hour window`, as Grok says it.
fn rolling_hours(said: &str) -> Option<u32> {
    let (_, rest) = said.split_once("rolling ")?;
    rest.split_once("-hour")?.0.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_797_990_000_000;

    fn error(code: i64, message: &str, data: Value) -> RpcError {
        RpcError {
            code,
            message: message.into(),
            data: Some(data),
        }
    }

    fn read(adapter: AdapterId, error: &RpcError) -> Option<Limit> {
        let seoul = TimeZone::fixed(jiff::tz::offset(9));
        refused(adapter, error, NOW, &seoul)
    }

    fn at(year: i16, month: i8, day: i8, hour: i8, minute: i8) -> Option<u64> {
        let seoul = TimeZone::fixed(jiff::tz::offset(9));
        let at = jiff::civil::date(year, month, day).at(hour, minute, 0, 0);
        u64::try_from(at.to_zoned(seoul).unwrap().timestamp().as_millisecond()).ok()
    }

    /// The refusals as recorded from signed-in agents on 2026-12-23 (Codex's
    /// and Grok's), and Codex's other wording, for a reset on the same day.
    #[test]
    fn each_agents_refusal_says_its_limit_and_when_it_opens() {
        let codex = |said: &str| {
            let data = json!({"message": said, "codexErrorInfo": "usageLimitExceeded"});
            read(AdapterId::CODEX, &error(-32603, "Internal error", data)).unwrap()
        };
        let later = codex(
            "You've hit your usage limit. Upgrade to Plus to continue using Codex, or try again at Jan 19th, 2027 5:32 PM.",
        );
        assert_eq!(later.opens_at_unix_ms, at(2027, 1, 19, 17, 32));
        let today = codex("You've hit your usage limit. Try again at 11:05 PM.");
        assert_eq!(today.opens_at_unix_ms, at(2026, 12, 23, 23, 5));
        // A wording it does not know gives the limit and no time.
        assert_eq!(codex("You've hit your usage limit."), Limit::default());

        let said = "API error (status 429 Too Many Requests): subscription:free-usage-exhausted: You've used all the included free usage for model grok-4.7 for now. Usage resets over a rolling 24-hour window \u{2014} tokens (actual/limit): 609268/600000.";
        let grok = error(-32003, "Rate limited", json!({"message": said}));
        assert_eq!(
            read(AdapterId::GROK, &grok),
            Some(Limit {
                opens_at_unix_ms: None,
                rolling_hours: Some(24)
            })
        );
        assert_eq!(words(&grok), Some(said));

        let claude = error(
            -32603,
            "Internal error: You've hit your session limit",
            json!({"errorKind": "rate_limit"}),
        );
        assert_eq!(read(AdapterId::CLAUDE, &claude), Some(Limit::default()));
    }

    /// Any other failure, and an agent that names no limit, is no limit: a
    /// code or a field of one agent's says nothing of another's.
    #[test]
    fn a_failure_that_names_no_limit_is_none() {
        let overloaded = error(-32603, "Overloaded", json!({"errorKind": "overloaded"}));
        assert_eq!(read(AdapterId::CLAUDE, &overloaded), None);
        let codex = error(-32603, "x", json!({"codexErrorInfo": "serverOverloaded"}));
        assert_eq!(read(AdapterId::CODEX, &codex), None);
        let bare = RpcError {
            code: -32603,
            message: "429 rate limit".into(),
            data: None,
        };
        for adapter in [AdapterId::PI, AdapterId::OMP, AdapterId::GROK] {
            assert_eq!(read(adapter, &bare), None);
        }
        let coded = error(GROK_RATE_LIMITED, "x", json!({}));
        assert_eq!(read(AdapterId::PI, &coded), None);
    }

    #[test]
    fn claude_tells_when_a_refused_account_opens_again() {
        let told = |status: &str| {
            json!({"sessionId": "s", "update": {"sessionUpdate": "usage_update",
                "_meta": {"_claude/rateLimit": {"status": status, "resetsAt": 1_798_000_000}}}})
        };
        assert_eq!(claude_opens(&told("rejected")), Some(1_798_000_000_000));
        assert_eq!(claude_opens(&told("allowed_warning")), None);
    }
}
