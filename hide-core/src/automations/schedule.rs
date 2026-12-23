//! When an automation runs (PRD automations D-06, B6, B7): one of the form's
//! choices (every day, weekdays, chosen days of the week, every N minutes,
//! every N hours from a time), a five-field cron line, or one date and time
//! (mission-104 O-1), read in the zone of the machine that runs it.
//!
//! Every repeating choice compiles to the same cron form and one walk finds
//! its next time, so a choice and the cron line it equals answer alike. The
//! shortest period is five minutes (D-16): a cron line that would run two
//! times closer than that is refused. One time has no period: it runs once,
//! at its wall time, and has no next time after that. A call may name it
//! from now (`once in 7d 09:00`, [`Asked`]); the core reads that into the
//! date and time it names when it takes the call, and keeps only those. The
//! calendar comes from `jiff`, which the core already uses for zones: a time
//! a spring-forward skips runs at the time the clock jumps to, and a time a
//! fall-back repeats runs once, at its first instant.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
#[cfg(test)]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far ahead a next time is looked for: a cron line with no time in five
/// years (the 30th of February) never runs and is refused.
const HORIZON_DAYS: u32 = 5 * 366;

/// The longest cron line read; a longer one is refused, not cut.
const CRON_CAP: usize = 128;

/// No two runs of a schedule are closer than this (D-16).
const SHORTEST_PERIOD_MINUTES: u8 = 5;

/// The periods the form offers in minutes (D-06): each divides the hour,
/// so every hour runs alike.
pub const EVERY_MINUTES: [u8; 4] = [5, 10, 15, 30];

/// How far ahead one time may be (mission-104 O-1): a time later than this
/// many days from now is refused, so a slip of the year or a count read as
/// minutes instead of days never waits unseen for years.
pub const ONCE_HORIZON_DAYS: u32 = 366;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// A day of the week, as the form and the CLI name it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, schemars(rename = "AutomationWeekday"))]
pub enum Weekday {
    Sun,
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
}

impl Weekday {
    const ALL: [Self; 7] = [
        Self::Sun,
        Self::Mon,
        Self::Tue,
        Self::Wed,
        Self::Thu,
        Self::Fri,
        Self::Sat,
    ];

    /// Cron's number for the day: Sunday is 0.
    fn number(self) -> u8 {
        self as u8
    }
}

/// A wall time, `HH:MM`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
}

impl Clock {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let (hour, minute) = text.split_once(':').ok_or("schedule_time_invalid")?;
        let field = |value: &str, max: u8| {
            (value.len() == 2 && value.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| value.parse::<u8>().ok())
                .flatten()
                .filter(|value| *value <= max)
                .ok_or("schedule_time_invalid")
        };
        Ok(Self {
            hour: field(hour, 23)?,
            minute: field(minute, 59)?,
        })
    }
}

crate::schema::written_as_text!(Clock, Day);

impl Serialize for Clock {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{:02}:{:02}", self.hour, self.minute))
    }
}

impl<'de> Deserialize<'de> for Clock {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// A wall date, `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Day(Date);

impl Day {
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        const INVALID: &str = "schedule_date_invalid";
        let field = |value: Option<&str>, len: usize| {
            value
                .filter(|value| value.len() == len && value.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|value| value.parse::<i16>().ok())
                .ok_or(INVALID)
        };
        let mut parts = text.split('-');
        let (year, month, day) = (
            field(parts.next(), 4)?,
            field(parts.next(), 2)?,
            field(parts.next(), 2)?,
        );
        if parts.next().is_some() {
            return Err(INVALID);
        }
        let month = i8::try_from(month).map_err(|_| INVALID)?;
        let day = i8::try_from(day).map_err(|_| INVALID)?;
        Date::new(year, month, day).map(Self).map_err(|_| INVALID)
    }

    pub fn date(self) -> Date {
        self.0
    }
}

impl Serialize for Day {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let date = self.0;
        serializer.serialize_str(&format!(
            "{:04}-{:02}-{:02}",
            date.year(),
            date.month(),
            date.day()
        ))
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

/// What the operator chose (B6): kept as chosen, so the form opens on it
/// again, and read through [`Schedule::compile`].
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[cfg_attr(test, schemars(rename = "AutomationSchedule"))]
pub enum Schedule {
    Daily {
        time: Clock,
    },
    Weekdays {
        time: Clock,
    },
    Weekly {
        days: Vec<Weekday>,
        time: Clock,
    },
    /// Every `minutes` minutes, one of `EVERY_MINUTES`, counted from each
    /// hour's start: every 15 minutes is :00, :15, :30 and :45.
    EveryMinutes {
        minutes: u8,
    },
    /// Every `hours` hours (1 to 12) on the minute of `time`, counted from
    /// its hour: every 3 hours from 09:00 is 00:00, 03:00, ..., 21:00.
    EveryHours {
        hours: u8,
        time: Clock,
    },
    Cron {
        expr: String,
    },
    /// One time (mission-104 O-1): runs at that wall date and time, then
    /// never again. Always the date itself: a time a call names from now is
    /// read into it when the core takes the call ([`Asked::resolve`]).
    Once {
        date: Day,
        time: Clock,
    },
    /// A bot automation's wait (mission-169, round-3 구조 결정 1): no time,
    /// but a pull request merged, its CI ended, a branch in its default
    /// branch, a mission or a node done, or a check command that exits 0,
    /// judged by Hide's own waits (`runtime/waits.rs`), which wake the
    /// automation's thread when it ends. Once, it ends the automation with
    /// that run; `repeat`, a pull request's CI or a check command alone,
    /// waits again: CI for a newer push's checks, a check command `every`
    /// after it woke (ADR 0030, Waits).
    Wait {
        target: crate::waits::WaitTarget,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        repeat: bool,
    },
}

/// A schedule as a call names it (mission-104 O-1): any schedule, or one
/// time named from now, which the core reads into the date and time it
/// names when it makes, edits or previews ([`Asked::resolve`]). Only the
/// schedule that comes out is kept or shown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Asked {
    Schedule(Schedule),
    FromNow(FromNow),
}

/// One time named from now, read in the zone of the machine that runs it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FromNow {
    /// The date `days` after today, at `time` (`once in 7d 09:00`).
    OnceInDays { days: u32, time: Clock },
    /// Now and `minutes` more, to the minute (`once in 3h`, `once in 30m`).
    OnceInMinutes { minutes: u32 },
}

impl From<Schedule> for Asked {
    fn from(schedule: Schedule) -> Self {
        Self::Schedule(schedule)
    }
}

impl Asked {
    /// The schedule a make, an edit or a preview at `now` keeps: read in
    /// `zone` ([`Asked::resolve`]) and then checked ([`Schedule::validate`]).
    pub fn checked(self, now: u64, zone: &TimeZone) -> Result<Schedule, &'static str> {
        let schedule = self.resolve(now, zone)?;
        schedule.validate(now, zone)?;
        Ok(schedule)
    }

    /// The schedule this names at `now` in `zone`: a time named from now
    /// becomes the date and time it falls on, to the minute. Only a count
    /// too large to be a time is refused here; whether the time is past or
    /// too far is [`Schedule::validate`]'s.
    pub fn resolve(self, now: u64, zone: &TimeZone) -> Result<Schedule, &'static str> {
        const TOO_FAR: &str = "schedule_once_too_far";
        let from_now = match self {
            Self::Schedule(schedule) => return Ok(schedule),
            Self::FromNow(from_now) => from_now,
        };
        let zoned = |unix_ms: u64| {
            i64::try_from(unix_ms)
                .ok()
                .and_then(|ms| Timestamp::from_millisecond(ms).ok())
                .map(|at| at.to_zoned(zone.clone()))
                .ok_or(TOO_FAR)
        };
        let (date, time) = match from_now {
            FromNow::OnceInDays { days, time } => {
                // One past the horizon still reads, so the refusal is the
                // horizon's, said once by `validate`.
                if days > ONCE_HORIZON_DAYS + 1 {
                    return Err(TOO_FAR);
                }
                let today = zoned(now)?.date();
                let date = today
                    .checked_add(jiff::Span::new().days(i64::from(days)))
                    .map_err(|_| TOO_FAR)?;
                (date, time)
            }
            FromNow::OnceInMinutes { minutes } => {
                let at = u64::from(minutes)
                    .checked_mul(60_000)
                    .and_then(|span| now.checked_add(span))
                    .ok_or(TOO_FAR)?;
                let at = zoned(at)?;
                let clock = Clock {
                    hour: u8::try_from(at.hour()).map_err(|_| TOO_FAR)?,
                    minute: u8::try_from(at.minute()).map_err(|_| TOO_FAR)?,
                };
                (at.date(), clock)
            }
        };
        Ok(Schedule::Once {
            date: Day(date),
            time,
        })
    }
}

/// The fields of a cron line, each the set of values it allows.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Cron {
    minutes: Vec<u8>,
    hours: Vec<u8>,
    days: Vec<u8>,
    months: Vec<u8>,
    weekdays: Vec<u8>,
    /// Cron's rule: when both the day of the month and the day of the week
    /// are restricted, a day matching either one runs.
    days_restricted: bool,
    weekdays_restricted: bool,
}

/// How the screen words a schedule (B6): the choice it equals, or the cron
/// line itself when it equals none. The screen writes the words.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Meaning {
    /// The choice the schedule reads as; a cron line that equals a choice
    /// reads as that choice ("평일 09:00").
    pub reads_as: Schedule,
}

impl Schedule {
    /// The schedule as a cron line's sets, or why it cannot run (B7). Each
    /// reason is a code the form and the CLI word.
    fn compile(&self) -> Result<Cron, &'static str> {
        let every_day = || (0..7).collect::<Vec<u8>>();
        let at = |time: &Clock, weekdays: Vec<u8>, restricted: bool| Cron {
            minutes: vec![time.minute],
            hours: vec![time.hour],
            days: (1..=31).collect(),
            months: (1..=12).collect(),
            weekdays,
            days_restricted: false,
            weekdays_restricted: restricted,
        };
        let cron = match self {
            Self::Daily { time } => at(time, every_day(), false),
            Self::Weekdays { time } => at(time, (1..=5).collect(), true),
            Self::Weekly { days, time } => {
                if days.is_empty() {
                    return Err("schedule_days_missing");
                }
                let mut numbers: Vec<u8> = days.iter().map(|day| day.number()).collect();
                numbers.sort_unstable();
                numbers.dedup();
                let restricted = numbers.len() < 7;
                at(time, numbers, restricted)
            }
            Self::EveryMinutes { minutes } => {
                if !EVERY_MINUTES.contains(minutes) {
                    return Err("schedule_minutes_out_of_range");
                }
                Cron {
                    minutes: (0..60).step_by(usize::from(*minutes)).collect(),
                    hours: (0..24).collect(),
                    ..at(&Clock { hour: 0, minute: 0 }, every_day(), false)
                }
            }
            Self::EveryHours { hours, time } => {
                if !(1..=12).contains(hours) {
                    return Err("schedule_hours_out_of_range");
                }
                let mut cron = at(time, every_day(), false);
                cron.hours = (0..24u8)
                    .filter(|hour| (hour + 24 - time.hour) % hours == 0)
                    .collect();
                cron
            }
            Self::Cron { expr } => parse_cron(expr)?,
            // One time has no cron form: its own arm answers it.
            Self::Once { .. } => return Err("schedule_once_not_repeating"),
            // A wait has no time at all.
            Self::Wait { .. } => return Err("schedule_wait_not_timed"),
        };
        if too_often(&cron) {
            return Err("schedule_too_often");
        }
        Ok(cron)
    }

    /// Refuses a schedule that cannot run, made or edited at `now`, with
    /// why (B7, B10): the check the form, the CLI and a preview make. One
    /// time must be after `now` and within [`ONCE_HORIZON_DAYS`].
    pub fn validate(&self, now: u64, zone: &TimeZone) -> Result<(), &'static str> {
        if let Self::Wait { target, repeat } = self {
            return validate_wait(target, *repeat);
        }
        if self.is_once() {
            let at = self.once_at(zone).ok_or("schedule_date_invalid")?;
            if at <= now {
                return Err("schedule_once_past");
            }
            if at > now.saturating_add(u64::from(ONCE_HORIZON_DAYS) * DAY_MS) {
                return Err("schedule_once_too_far");
            }
            return Ok(());
        }
        let cron = self.compile()?;
        // A line that names no real day never runs.
        next_of(&cron, 0, zone).ok_or("schedule_never")?;
        Ok(())
    }

    /// The first time after `after_unix_ms` the schedule runs, in `zone`;
    /// `None` for a schedule that cannot run, or one time already past.
    pub fn next_after(&self, after_unix_ms: u64, zone: &TimeZone) -> Option<u64> {
        if self.is_once() {
            return self.once_at(zone).filter(|at| *at > after_unix_ms);
        }
        next_of(&self.compile().ok()?, after_unix_ms, zone)
    }

    /// Whether it runs once (mission-104 O-1).
    pub fn is_once(&self) -> bool {
        matches!(self, Self::Once { .. })
    }

    /// A wait's target and whether it waits again, for a wait.
    pub fn wait(&self) -> Option<(&crate::waits::WaitTarget, bool)> {
        match self {
            Self::Wait { target, repeat } => Some((target, *repeat)),
            _ => None,
        }
    }

    /// One time's instant in `zone`, past or not; none for a repeating
    /// schedule.
    pub fn once_at(&self, zone: &TimeZone) -> Option<u64> {
        let Self::Once { date, time } = self else {
            return None;
        };
        let local = date.date().at(time.hour as i8, time.minute as i8, 0, 0);
        // A skipped time runs where the clock jumps to; a repeated one at its
        // first instant, as a repeating schedule's does.
        let at = zone.to_ambiguous_zoned(local).compatible().ok()?;
        u64::try_from(at.timestamp().as_millisecond()).ok()
    }

    /// The choice the schedule reads as (B6): a cron line equal to a choice
    /// reads as that choice, anything else as itself.
    pub fn meaning(&self) -> Meaning {
        let reads_as = match self {
            Self::Cron { .. } => self
                .compile()
                .ok()
                .and_then(|cron| choice_of(&cron))
                .unwrap_or_else(|| self.clone()),
            choice => choice.clone(),
        };
        Meaning { reads_as }
    }
}

/// Refuses a wait an automation cannot hold, with why: free memory, which
/// says nothing of a moment the thread should wake for, a target this build
/// would refuse from `hide wait` (an ask a window sent as written), and
/// `repeat` on anything but a pull request's CI or a check command, since a
/// merge, a branch in its default branch or a mission done stays so and
/// would wake it again at once. A wait Hide could not hold on this machine now (a mission it does
/// not keep, a folder it cannot read) is the runtime's to refuse.
fn validate_wait(target: &crate::waits::WaitTarget, repeat: bool) -> Result<(), &'static str> {
    use crate::waits::WaitTarget;
    if matches!(target, WaitTarget::Memory(_)) {
        return Err("automation_wait_memory");
    }
    if !target.valid() {
        return Err(match target {
            WaitTarget::Run(_) => "wait_run_invalid",
            _ => "wait_target_invalid",
        });
    }
    if repeat && !matches!(target, WaitTarget::Run(_) | WaitTarget::Ci(_)) {
        return Err("automation_wait_once");
    }
    Ok(())
}

/// Whether two runs could come closer than `SHORTEST_PERIOD_MINUTES`
/// (D-16): two minutes of an hour, or the last minute of an hour and the
/// first of the next one that runs too. An hour that ends a day is taken as
/// followed by the next day's first, which any day may be.
fn too_often(cron: &Cron) -> bool {
    let (Some(first), Some(last)) = (cron.minutes.first(), cron.minutes.last()) else {
        return true;
    };
    let within = cron
        .minutes
        .windows(2)
        .any(|pair| pair[1] - pair[0] < SHORTEST_PERIOD_MINUTES);
    let across = 60 + first - last < SHORTEST_PERIOD_MINUTES
        && cron
            .hours
            .iter()
            .any(|hour| cron.hours.contains(&((hour + 1) % 24)));
    within || across
}

/// The choice a cron line equals, when it equals one.
fn choice_of(cron: &Cron) -> Option<Schedule> {
    if cron.days_restricted || cron.months.len() != 12 {
        return None;
    }
    if cron.minutes.len() > 1 {
        // Every N minutes: every hour of every day, a step of N from :00.
        let step = cron.minutes[1];
        let stepped: Vec<u8> = (0..60).step_by(usize::from(step)).collect();
        return (EVERY_MINUTES.contains(&step)
            && stepped == cron.minutes
            && cron.hours.len() == 24
            && cron.weekdays.len() == 7)
            .then_some(Schedule::EveryMinutes { minutes: step });
    }
    let minute = *cron.minutes.first()?;
    let weekdays: Vec<Weekday> = cron
        .weekdays
        .iter()
        .map(|number| Weekday::ALL[usize::from(*number)])
        .collect();
    let all_days = weekdays.len() == 7;
    let first_hour = *cron.hours.first()?;
    if cron.hours.len() == 1 {
        let time = Clock {
            hour: first_hour,
            minute,
        };
        return Some(if all_days {
            Schedule::Daily { time }
        } else if cron.weekdays == [1, 2, 3, 4, 5] {
            Schedule::Weekdays { time }
        } else {
            Schedule::Weekly {
                days: weekdays,
                time,
            }
        });
    }
    // Every N hours: the hours a step of N from the first one makes.
    let step = cron.hours.get(1)? - first_hour;
    let stepped: Vec<u8> = (0..24u8)
        .filter(|hour| (hour + 24 - first_hour) % step == 0)
        .collect();
    (all_days && (1..=12).contains(&step) && stepped == cron.hours).then_some(
        Schedule::EveryHours {
            hours: step,
            time: Clock {
                hour: first_hour,
                minute,
            },
        },
    )
}

fn next_of(cron: &Cron, after_unix_ms: u64, zone: &TimeZone) -> Option<u64> {
    let after = Timestamp::from_millisecond(i64::try_from(after_unix_ms).ok()?).ok()?;
    let start = after.to_zoned(zone.clone());
    let mut date = start.date();
    // The first day's hours well before `after` cannot be next; two hours
    // spare a clock change. A five-minute schedule's missed times are
    // counted by this walk under the core's lock (`take_due`).
    let first_hour = u8::try_from(start.hour()).unwrap_or(0).saturating_sub(2);
    for day in 0..HORIZON_DAYS {
        if day_matches(cron, date) {
            for hour in &cron.hours {
                if day == 0 && *hour < first_hour {
                    continue;
                }
                for minute in &cron.minutes {
                    let local = date.at(*hour as i8, *minute as i8, 0, 0);
                    // A skipped time runs where the clock jumps to; a
                    // repeated one at its first instant.
                    let Ok(at) = zone.to_ambiguous_zoned(local).compatible() else {
                        continue;
                    };
                    let at = at.timestamp();
                    if at > after {
                        return u64::try_from(at.as_millisecond()).ok();
                    }
                }
            }
        }
        date = date.tomorrow().ok()?;
    }
    None
}

fn day_matches(cron: &Cron, date: Date) -> bool {
    let month = u8::try_from(date.month()).unwrap_or(0);
    if !cron.months.contains(&month) {
        return false;
    }
    let day = cron.days.contains(&u8::try_from(date.day()).unwrap_or(0));
    let weekday = cron
        .weekdays
        .contains(&u8::try_from(date.weekday().to_sunday_zero_offset()).unwrap_or(7));
    match (cron.days_restricted, cron.weekdays_restricted) {
        (true, true) => day || weekday,
        (true, false) => day,
        (false, true) => weekday,
        (false, false) => true,
    }
}

/// Reads a five-field cron line: numbers, `*`, lists, ranges and steps, and
/// three-letter month and day names. Seconds, years and the `@` forms are
/// not cron's five fields and are refused.
fn parse_cron(expr: &str) -> Result<Cron, &'static str> {
    const INVALID: &str = "schedule_cron_invalid";
    if expr.len() > CRON_CAP {
        return Err(INVALID);
    }
    let fields: Vec<&str> = expr.split_whitespace().collect();
    let [minutes, hours, days, months, weekdays] = fields.as_slice() else {
        return Err(INVALID);
    };
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
    let mut weekday_set = field(weekdays, 0, 7, &DAYS, 0)?;
    // 7 is Sunday too.
    if let Some(seven) = weekday_set.iter().position(|day| *day == 7) {
        weekday_set.remove(seven);
        if !weekday_set.contains(&0) {
            weekday_set.insert(0, 0);
        }
    }
    Ok(Cron {
        minutes: field(minutes, 0, 59, &[], 0)?,
        hours: field(hours, 0, 23, &[], 0)?,
        days: field(days, 1, 31, &[], 1)?,
        months: field(months, 1, 12, &MONTHS, 1)?,
        days_restricted: !days.starts_with('*'),
        weekdays_restricted: !weekdays.starts_with('*'),
        weekdays: weekday_set,
    })
}

/// One field's values, sorted: `*`, `a`, `a-b`, each with an optional `/s`,
/// joined by `,`. `names` spell the values from `first` on.
fn field(text: &str, min: u8, max: u8, names: &[&str], first: u8) -> Result<Vec<u8>, &'static str> {
    const INVALID: &str = "schedule_cron_invalid";
    let value = |part: &str| -> Result<u8, &'static str> {
        let lower = part.to_ascii_lowercase();
        if let Some(index) = names.iter().position(|name| *name == lower) {
            return Ok(first + index as u8);
        }
        (!part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u8>().ok())
            .flatten()
            .filter(|value| (min..=max).contains(value))
            .ok_or(INVALID)
    };
    let mut values = Vec::new();
    for item in text.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => {
                let step = step.parse::<u8>().map_err(|_| INVALID)?;
                if step == 0 {
                    return Err(INVALID);
                }
                (range, step)
            }
            None => (item, 1),
        };
        let (low, high) = if range == "*" {
            (min, max)
        } else if let Some((low, high)) = range.split_once('-') {
            (value(low)?, value(high)?)
        } else {
            let low = value(range)?;
            // `a/s` runs from `a` to the field's end.
            (low, if item.contains('/') { max } else { low })
        };
        if low > high {
            return Err(INVALID);
        }
        values.extend((low..=high).step_by(usize::from(step)));
    }
    values.sort_unstable();
    values.dedup();
    if values.is_empty() {
        return Err(INVALID);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seoul() -> TimeZone {
        TimeZone::get("Asia/Seoul").unwrap()
    }

    fn new_york() -> TimeZone {
        TimeZone::get("America/New_York").unwrap()
    }

    /// Unix ms of a wall time in `zone`.
    fn at(zone: &TimeZone, text: &str) -> u64 {
        let local: jiff::civil::DateTime = text.parse().unwrap();
        u64::try_from(
            zone.to_ambiguous_zoned(local)
                .compatible()
                .unwrap()
                .timestamp()
                .as_millisecond(),
        )
        .unwrap()
    }

    fn time(text: &str) -> Clock {
        Clock::parse(text).unwrap()
    }

    fn cron(expr: &str) -> Schedule {
        Schedule::Cron { expr: expr.into() }
    }

    #[test]
    fn weekdays_skip_the_weekend() {
        let zone = seoul();
        let schedule = Schedule::Weekdays {
            time: time("09:00"),
        };
        // Friday 2026-11-20 10:00 → Monday 2026-11-23 09:00.
        let next = schedule.next_after(at(&zone, "2026-11-20T10:00"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-23T09:00")));
        // Thursday 08:59 → the same morning.
        let next = schedule.next_after(at(&zone, "2026-11-19T08:59"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-19T09:00")));
    }

    #[test]
    fn a_next_time_is_strictly_after_the_given_one() {
        let zone = seoul();
        let schedule = Schedule::Daily {
            time: time("09:00"),
        };
        let nine = at(&zone, "2026-11-19T09:00");
        assert_eq!(
            schedule.next_after(nine, &zone),
            Some(at(&zone, "2026-11-20T09:00"))
        );
    }

    #[test]
    fn every_three_hours_counts_from_the_chosen_hour_around_the_day() {
        let zone = seoul();
        let schedule = Schedule::EveryHours {
            hours: 3,
            time: time("09:30"),
        };
        let next = schedule.next_after(at(&zone, "2026-11-19T22:00"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-20T00:30")));
        let next = schedule.next_after(at(&zone, "2026-11-19T09:31"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-19T12:30")));
    }

    #[test]
    fn a_weekly_choice_runs_on_each_chosen_day() {
        let zone = seoul();
        let schedule = Schedule::Weekly {
            days: vec![Weekday::Tue, Weekday::Sat],
            time: time("07:15"),
        };
        // Thursday → Saturday, then Saturday → Tuesday.
        let saturday = at(&zone, "2026-11-21T07:15");
        assert_eq!(
            schedule.next_after(at(&zone, "2026-11-19T12:00"), &zone),
            Some(saturday)
        );
        assert_eq!(
            schedule.next_after(saturday, &zone),
            Some(at(&zone, "2026-11-24T07:15"))
        );
    }

    /// B7, D-16: a schedule that would run two times closer than five
    /// minutes, an unreadable line, a week with no day and periods the form
    /// does not offer are refused with why.
    #[test]
    fn a_schedule_that_cannot_run_is_refused_with_why() {
        let zone = seoul();
        for (schedule, reason) in [
            (cron("*/4 * * * *"), "schedule_too_often"),
            (cron("0,3 9 * * *"), "schedule_too_often"),
            (cron("* 9 * * *"), "schedule_too_often"),
            // 09:58 and then 10:00.
            (cron("0,58 9,10 * * *"), "schedule_too_often"),
            (cron("0,58 23,0 * * *"), "schedule_too_often"),
            (
                Schedule::EveryMinutes { minutes: 7 },
                "schedule_minutes_out_of_range",
            ),
            (cron("0 9 * *"), "schedule_cron_invalid"),
            (cron("0 25 * * *"), "schedule_cron_invalid"),
            (cron("@daily"), "schedule_cron_invalid"),
            (cron("0 9 30 2 *"), "schedule_never"),
            (
                Schedule::Weekly {
                    days: vec![],
                    time: time("09:00"),
                },
                "schedule_days_missing",
            ),
            (
                Schedule::EveryHours {
                    hours: 13,
                    time: time("09:00"),
                },
                "schedule_hours_out_of_range",
            ),
        ] {
            assert_eq!(schedule.validate(0, &zone), Err(reason), "{schedule:?}");
        }
        assert_eq!(Clock::parse("9:00"), Err("schedule_time_invalid"));
        assert_eq!(Clock::parse("24:00"), Err("schedule_time_invalid"));
        assert!(cron("0 */2 * * *").validate(0, &zone).is_ok());
        assert!(cron("*/5 * * * *").validate(0, &zone).is_ok());
        assert!(cron("0,58 9 * * *").validate(0, &zone).is_ok());
        for minutes in EVERY_MINUTES {
            assert!(
                Schedule::EveryMinutes { minutes }
                    .validate(0, &zone)
                    .is_ok()
            );
        }
    }

    /// D-06, D-16: every five minutes runs at each fifth minute of every
    /// hour, past midnight too.
    #[test]
    fn every_few_minutes_runs_from_each_hours_start() {
        let zone = seoul();
        let schedule = Schedule::EveryMinutes { minutes: 15 };
        let next = schedule.next_after(at(&zone, "2026-11-19T09:07"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-19T09:15")));
        let next = schedule.next_after(at(&zone, "2026-11-19T23:50"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-20T00:00")));
        let five = Schedule::EveryMinutes { minutes: 5 };
        let next = five.next_after(at(&zone, "2026-11-19T21:59"), &zone);
        assert_eq!(next, Some(at(&zone, "2026-11-19T22:00")));
    }

    /// B6: a cron line that equals a choice reads as that choice.
    #[test]
    fn a_cron_line_reads_as_the_choice_it_equals() {
        let cases = [
            (
                "0 9 * * 1-5",
                Schedule::Weekdays {
                    time: time("09:00"),
                },
            ),
            (
                "30 8 * * *",
                Schedule::Daily {
                    time: time("08:30"),
                },
            ),
            (
                "0 7 * * sat,sun",
                Schedule::Weekly {
                    days: vec![Weekday::Sun, Weekday::Sat],
                    time: time("07:00"),
                },
            ),
            (
                "15 1/4 * * *",
                Schedule::EveryHours {
                    hours: 4,
                    time: time("01:15"),
                },
            ),
            ("*/10 * * * *", Schedule::EveryMinutes { minutes: 10 }),
            ("0,30 * * * *", Schedule::EveryMinutes { minutes: 30 }),
            ("*/10 9 * * *", cron("*/10 9 * * *")),
            ("0 9 1 * *", cron("0 9 1 * *")),
        ];
        for (expr, choice) in cases {
            assert_eq!(cron(expr).meaning().reads_as, choice, "{expr}");
        }
    }

    /// The zone's own rules: a time a spring-forward skips runs where the
    /// clock lands, a repeated time once.
    #[test]
    fn daylight_saving_edges_run_once_and_never_vanish() {
        let zone = new_york();
        let schedule = Schedule::Daily {
            time: time("02:30"),
        };
        // 2026-03-08 02:30 does not exist in New York: it runs at 03:30.
        let next = schedule
            .next_after(at(&zone, "2026-03-07T12:00"), &zone)
            .unwrap();
        assert_eq!(next, at(&zone, "2026-03-08T03:30"));
        let one_thirty = Schedule::Daily {
            time: time("01:30"),
        };
        // 2026-11-01 01:30 happens twice; the run is at the first, and the
        // next one is the following day.
        let first = one_thirty
            .next_after(at(&zone, "2026-10-31T12:00"), &zone)
            .unwrap();
        let second = one_thirty.next_after(first, &zone).unwrap();
        assert_eq!(second - first, 25 * 3_600_000);
    }

    fn once(date: &str, time_of_day: &str) -> Schedule {
        Schedule::Once {
            date: Day::parse(date).unwrap(),
            time: time(time_of_day),
        }
    }

    fn asked(value: serde_json::Value) -> Asked {
        serde_json::from_value(value).unwrap()
    }

    /// mission-104 O-1: each form a call names is read at `now` into the
    /// date and time it falls on in the machine's zone, which is all that is
    /// kept: the date given, a date some days from today at a time, and now
    /// and some minutes more, to the minute.
    #[test]
    fn a_once_time_named_from_now_is_read_into_its_date_and_time() {
        let zone = seoul();
        let now = at(&zone, "2026-11-25T22:47:31");
        let read = |value| asked(value).resolve(now, &zone);
        assert_eq!(
            read(serde_json::json!({"kind": "once", "date": "2026-12-02", "time": "09:00"})),
            Ok(once("2026-12-02", "09:00"))
        );
        assert_eq!(
            read(serde_json::json!({"kind": "once_in_days", "days": 7, "time": "09:00"})),
            Ok(once("2026-12-02", "09:00"))
        );
        // Three hours on crosses midnight in the machine's zone.
        assert_eq!(
            read(serde_json::json!({"kind": "once_in_minutes", "minutes": 180})),
            Ok(once("2026-11-26", "01:47"))
        );
        assert_eq!(
            read(serde_json::json!({"kind": "once_in_minutes", "minutes": 30})),
            Ok(once("2026-11-25", "23:17"))
        );
        assert_eq!(
            read(serde_json::json!({"kind": "daily", "time": "09:00"})),
            Ok(Schedule::Daily {
                time: time("09:00")
            }),
            "a repeating schedule is itself"
        );
        assert_eq!(
            read(serde_json::json!({"kind": "once_in_days", "days": u32::MAX, "time": "09:00"})),
            Err("schedule_once_too_far")
        );
        // Past the calendar's last year.
        assert_eq!(
            read(serde_json::json!({"kind": "once_in_minutes", "minutes": u32::MAX})),
            Err("schedule_once_too_far")
        );
    }

    /// mission-104 O-1, O-2: one time runs at its wall time, has no next time
    /// after it, and is refused once past or more than a year ahead; the
    /// five-minute rule does not apply to it.
    #[test]
    fn one_time_runs_once_and_is_refused_past_or_too_far() {
        let zone = seoul();
        let schedule = once("2026-12-02", "09:00");
        let nine = at(&zone, "2026-12-02T09:00");
        assert_eq!(schedule.next_after(nine - 1, &zone), Some(nine));
        assert_eq!(schedule.next_after(nine, &zone), None, "never again");
        assert_eq!(schedule.once_at(&zone), Some(nine));
        assert_eq!(schedule.validate(nine - 60_000, &zone), Ok(()));
        assert_eq!(
            schedule.validate(nine, &zone),
            Err("schedule_once_past"),
            "a time that is now is past"
        );
        let a_day = 24 * 3_600_000;
        let horizon = u64::from(ONCE_HORIZON_DAYS) * a_day;
        assert_eq!(schedule.validate(nine - horizon, &zone), Ok(()));
        assert_eq!(
            schedule.validate(nine - horizon - 60_000, &zone),
            Err("schedule_once_too_far")
        );
        assert_eq!(schedule.meaning().reads_as, schedule);
        assert_eq!(Day::parse("2026-02-30"), Err("schedule_date_invalid"));
        assert_eq!(Day::parse("2026-2-03"), Err("schedule_date_invalid"));
        assert_eq!(
            serde_json::to_value(&schedule).unwrap(),
            serde_json::json!({"kind": "once", "date": "2026-12-02", "time": "09:00"})
        );
        assert!(
            serde_json::from_value::<Schedule>(
                serde_json::json!({"kind": "once_in_days", "days": 7, "time": "09:00"})
            )
            .is_err(),
            "a time named from now is never a kept schedule"
        );
    }

    #[test]
    fn a_schedule_round_trips_as_the_operator_chose_it() {
        let schedule = Schedule::Weekly {
            days: vec![Weekday::Mon, Weekday::Fri],
            time: time("09:05"),
        };
        let text = serde_json::to_string(&schedule).unwrap();
        assert_eq!(
            text,
            r#"{"kind":"weekly","days":["mon","fri"],"time":"09:05"}"#
        );
        assert_eq!(serde_json::from_str::<Schedule>(&text).unwrap(), schedule);
    }
}
