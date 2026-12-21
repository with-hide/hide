use super::*;
use crate::usage::retry::parse_http_month;
use crate::zoneinfo::{Zone, civil_from_days, days_from_civil, days_in_month};
use serde_json::Value;
const RESET_HORIZON_SECONDS: i64 = 8 * 86_400;

/// What the core's own node read for Claude Code: the account endpoint's
/// windows (`usage_api`), or the text `/usage` printed when that read failed
/// (`usage_text`).
pub(super) fn parse(body: &str, now_s: u64) -> Result<LimitReading, Cause> {
    let value: Value = serde_json::from_str(body).map_err(|_| Cause::FormatChanged)?;
    if let Some(windows) = value.get("usage_api") {
        return parse_api(windows, now_s);
    }
    match value.get("usage_text").and_then(Value::as_str) {
        Some(text) => parse_text(text, now_s),
        None => Err(Cause::FormatChanged),
    }
}

/// The endpoint's windows as the node copied them: `five_hour` and
/// `seven_day` for all models, null when the plan has no such window, and
/// `scoped`, the weekly windows of one model each.
fn parse_api(value: &Value, now_s: u64) -> Result<LimitReading, Cause> {
    let mut windows = Vec::new();
    for (name, kind) in [
        ("five_hour", WindowKind::FiveHour),
        ("seven_day", WindowKind::Weekly),
    ] {
        if let Some(window) = value.get(name).filter(|window| !window.is_null()) {
            windows.push(WindowReading {
                kind,
                scope: Scope::All,
                outcome: api_outcome(kind, window),
            });
        }
    }
    let scoped = value.get("scoped").and_then(Value::as_array);
    for window in scoped.into_iter().flatten() {
        // A window scoped to something other than a model has no row.
        let Some(label) = window.get("label").and_then(Value::as_str) else {
            continue;
        };
        if label.len() > 64 {
            return Err(Cause::Capped);
        }
        if windows.len() >= 16 {
            return Err(Cause::Capped);
        }
        let scope = Scope::Model {
            label: label.into(),
        };
        let outcome = api_outcome(WindowKind::Weekly, window);
        if let Some(previous) = windows
            .iter_mut()
            .find(|w: &&mut WindowReading| w.kind == WindowKind::Weekly && w.scope == scope)
        {
            previous.outcome = WindowOutcome::Unreadable {
                cause: Cause::FormatChanged,
            };
        } else {
            windows.push(WindowReading {
                kind: WindowKind::Weekly,
                scope,
                outcome,
            });
        }
    }
    complete(LimitSource::ClaudeUsage, windows, now_s)
}

/// A percent from 0 to 100 and an RFC 3339 reset; a zero five-hour window
/// with no reset has not started, and anything else missing is unreadable.
fn api_outcome(kind: WindowKind, window: &Value) -> WindowOutcome {
    let used = window
        .get("used_percent")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && (0.0..=100.0).contains(n));
    let reset = window
        .get("resets_at")
        .and_then(Value::as_str)
        .and_then(hide_session::parse_rfc3339);
    match (used, reset) {
        (Some(used_percent), Some(resets_at_s)) => WindowOutcome::Open {
            used_percent,
            resets_at_s,
        },
        (Some(0.0), None) if kind == WindowKind::FiveHour => WindowOutcome::NotStarted,
        _ => WindowOutcome::Unreadable {
            cause: Cause::FormatChanged,
        },
    }
}

/// The text `claude -p /usage` prints.
fn parse_text(text: &str, now_s: u64) -> Result<LimitReading, Cause> {
    let mut windows = Vec::new();
    let mut recognized = false;
    let mut unknown_line = false;
    let mut valid_lines = 0;
    for line in text
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("Current "))
    {
        recognized = true;
        let Some((kind, scope, printed)) = usage_line(line) else {
            unknown_line = true;
            continue;
        };
        if matches!(&scope, Scope::Model { label } if label.len() > 64) {
            return Err(Cause::Capped);
        }
        if windows.len() >= 16 {
            return Err(Cause::Capped);
        }
        let outcome = match parse_printed_window(printed) {
            None => WindowOutcome::Unreadable {
                cause: Cause::FormatChanged,
            },
            Some(parsed) => {
                valid_lines += 1;
                match parsed.reset {
                    None if kind == WindowKind::FiveHour && parsed.used_percent == 0.0 => {
                        WindowOutcome::NotStarted
                    }
                    None => WindowOutcome::Unreadable {
                        cause: Cause::FormatChanged,
                    },
                    Some(reset) => match resolve_reset(&reset, now_s) {
                        Ok(resets_at_s) => WindowOutcome::Open {
                            used_percent: parsed.used_percent,
                            resets_at_s,
                        },
                        Err(cause) => WindowOutcome::Unreadable { cause },
                    },
                }
            }
        };
        if let Some(previous) = windows
            .iter_mut()
            .find(|w: &&mut WindowReading| w.kind == kind && w.scope == scope)
        {
            previous.outcome = WindowOutcome::Unreadable {
                cause: Cause::FormatChanged,
            };
        } else {
            windows.push(WindowReading {
                kind,
                scope,
                outcome,
            });
        }
    }
    if !recognized {
        return Err(text_without_windows(text));
    }
    if valid_lines == 0 {
        return Err(Cause::FormatChanged);
    }
    // Only an answer read whole says the plan has no five-hour window: a line
    // of no known window may be that one under another name.
    if unknown_line && !windows.iter().any(|w| w.kind == WindowKind::FiveHour) {
        windows.push(WindowReading {
            kind: WindowKind::FiveHour,
            scope: Scope::All,
            outcome: WindowOutcome::Unreadable {
                cause: Cause::FormatChanged,
            },
        });
    }
    complete(LimitSource::ClaudeUsage, windows, now_s)
}

/// Why `/usage` printed no `Current …` line. The summary a CLI with no
/// subscription sign-in prints (its `Total duration (API):` line, under
/// `Total cost:` in 2.1.274 and `Estimated cost:` in 2.1.329) is the one answer that
/// says the account is signed out; any other text, an empty one included,
/// is not known, and its shape alone, never its words, goes to the log so
/// the next one can be named.
fn text_without_windows(text: &str) -> Cause {
    let summary = text
        .lines()
        .any(|line| line.trim_start().starts_with("Total duration (API):"));
    if summary {
        return Cause::SignedOut;
    }
    crate::diagnostic!(serde_json::json!({
        "component": "usage", "kind": "claude_usage_text_unrecognized",
        "chars": text.chars().count(),
        "lines": text.lines().filter(|line| !line.trim().is_empty()).count(),
    }));
    Cause::FormatChanged
}

/// The window a `Current …` line names and what it prints after the colon;
/// `None` for a line of no window this parser knows.
fn usage_line(line: &str) -> Option<(WindowKind, Scope, &str)> {
    if let Some(printed) = line.strip_prefix("Current session:") {
        return Some((WindowKind::FiveHour, Scope::All, printed));
    }
    let (label, printed) = line.strip_prefix("Current week (")?.split_once("):")?;
    let scope = match label {
        "" => return None,
        "all models" => Scope::All,
        label => Scope::Model {
            label: label.into(),
        },
    };
    Some((WindowKind::Weekly, scope, printed))
}

/// What one line prints of its window.
#[derive(Clone, Debug, PartialEq)]
struct PrintedWindow {
    used_percent: f64,
    /// The wall time after `resets `, unparsed; absent when the CLI
    /// printed no reset.
    reset: Option<String>,
}

/// A printed wall time: `<Mon> <D>[, <YYYY>] at <h>[:mm](am|pm) (<zone>)`.
#[derive(Clone, Debug, PartialEq)]
struct WallTime {
    year: Option<i64>,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    zone: String,
}

/// ` <n>% (used|left)` and then any number of ` · ` segments, of which
/// `resets <wall time>` is the reset and every other one is ignored: Claude
/// Code 2.1.352 put `day <n> of 7` between the two. `None` when the percent is
/// not first, two resets disagree, or a reset is there only in other words.
fn parse_printed_window(printed: &str) -> Option<PrintedWindow> {
    static PERCENT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = PERCENT.get_or_init(|| {
        regex::Regex::new(r"^ (\d+(?:\.\d+)?)% (used|left)$").expect("the percent pattern compiles")
    });
    let mut segments = printed.split(" · ");
    let captures = pattern.captures(segments.next()?)?;
    let percent = captures[1].parse::<f64>().ok()?;
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return None;
    }
    let used_percent = if &captures[2] == "used" {
        percent
    } else {
        100.0 - percent
    };
    let mut reset = None;
    let mut reworded = false;
    for segment in segments {
        match segment.strip_prefix("resets ") {
            Some(wall_time) if reset.is_some_and(|known| known != wall_time) => return None,
            Some(wall_time) => reset = Some(wall_time),
            None => reworded |= segment.contains("reset"),
        }
    }
    if reset.is_none() && reworded {
        return None;
    }
    Some(PrintedWindow {
        used_percent,
        reset: reset.map(str::to_owned),
    })
}

fn parse_wall_time(text: &str) -> Option<WallTime> {
    static WALL_TIME: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let pattern = WALL_TIME.get_or_init(|| {
        regex::Regex::new(
            r"^([A-Z][a-z]{2}) (\d{1,2})(?:, (\d{4}))? at (\d{1,2})(?::(\d{2}))?(am|pm) \(([^)]+)\)$",
        )
        .expect("the wall time pattern compiles")
    });
    let captures = pattern.captures(text)?;
    let month = parse_http_month(&captures[1])?;
    let day = captures[2].parse::<i64>().ok()?;
    let year = captures
        .get(3)
        .map(|year| year.as_str().parse::<i64>())
        .transpose()
        .ok()?;
    let clock_hour = captures[4].parse::<i64>().ok()?;
    if !(1..=12).contains(&clock_hour) {
        return None;
    }
    let minute = captures
        .get(5)
        .map_or(Some(0), |minute| minute.as_str().parse::<i64>().ok())?;
    if !(0..=59).contains(&minute) {
        return None;
    }
    let hour = match (&captures[6], clock_hour) {
        ("am", 12) => 0,
        ("am", hour) => hour,
        ("pm", 12) => 12,
        (_, hour) => hour + 12,
    };
    Some(WallTime {
        year,
        month,
        day,
        hour,
        minute,
        zone: captures[7].to_owned(),
    })
}

/// The instant a printed wall time names. With a year printed it is that
/// wall clock in that zone. Without one, it is the first instant at or
/// after `now` whose wall clock in that zone matches - unless the wall time
/// matched within the last window, in which case it has just passed and
/// the reset that passed is meant.
fn resolve_reset(text: &str, now_unix_seconds: u64) -> Result<u64, Cause> {
    let line = parse_wall_time(text).ok_or(Cause::FormatChanged)?;
    let now = i64::try_from(now_unix_seconds).map_err(|_| Cause::FormatChanged)?;
    let zone = Zone::load(&line.zone).map_err(|_| Cause::FormatChanged)?;
    let (year_now, _, _) = civil_from_days(
        (now + i64::from(zone.offset_at(now).map_err(|_| Cause::FormatChanged)?))
            .div_euclid(86_400),
    );
    let years = match line.year {
        Some(year) => vec![year],
        None => vec![year_now - 1, year_now, year_now + 1],
    };
    let mut candidates = Vec::new();
    for year in years {
        if !(1..=days_in_month(year, line.month)).contains(&line.day) {
            continue;
        }
        let local = days_from_civil(year, line.month, line.day) * 86_400
            + line.hour * 3_600
            + line.minute * 60;
        candidates.extend(zone.instants_of(local).map_err(|_| Cause::FormatChanged)?);
    }
    candidates.sort_unstable();
    let next = candidates.iter().copied().find(|instant| *instant >= now);
    let previous = candidates
        .iter()
        .copied()
        .rev()
        .find(|instant| *instant < now);
    let chosen = match (next, previous) {
        (_, Some(previous)) if now - previous <= RESET_HORIZON_SECONDS => previous,
        (Some(next), _) => next,
        (None, Some(previous)) => previous,
        (None, None) => return Err(Cause::FormatChanged),
    };
    u64::try_from(chosen).map_err(|_| Cause::FormatChanged)
}
