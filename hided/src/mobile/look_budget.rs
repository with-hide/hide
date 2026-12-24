//! What the Views a phone opens may spend of this computer's day on Hide's
//! relay (mission-177; `docs/relay-protocol/routing.md`, The Views' share).
//!
//! The relay forwards 1 GiB a day for one computer's room and then closes
//! it, conversation included. The content of Views is what spends it, so
//! hided counts that content and stops sending it at [`DAY_BYTES`], which
//! leaves the rest of the day to everything else.
//!
//! What is counted: the envelopes a View's content leaves in over the relay,
//! header and encryption included, as the relay counts them, for every phone
//! of this computer together. A phone on the direct road spends nothing.
//!
//! The day is the last twenty-four hours, kept by the hour, and not a window
//! of its own: the relay's window starts when the relay chooses and starts
//! again when it restarts, so only a sum that holds over every twenty-four
//! hours stays under it whichever ones it counts.
//!
//! At the cap: a View goes only while all of it fits in what is left, so a
//! small one still goes when a large one does not and none is cut in the
//! middle; one that does not fit is answered with when it will
//! ([`LookBudget::room_for`]). What is sent is counted as it leaves, so
//! phones that start a View at the same moment can pass the cap by one View
//! each, of the relay's four phones, far inside what is left to the room.
//!
//! The count is this process's, so a phone that reconnects finds it as it
//! was, and, as numbers alone, in `mobile-views.json` of the state folder, written each
//! [`SAVE_EVERY`] bytes and when Hide stops, so a restart does too; a crash
//! forgets less than that.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::store;

const MIB: u64 = 1024 * 1024;
/// The most of twenty-four hours the Views take, of the relay's 1 GiB
/// (`MAX_BYTES_PER_ROOM_PER_DAY`, `hide-relay/src/limits.rs`).
pub const DAY_BYTES: u64 = 700 * MIB;
/// How much may be spent past what is on disk.
const SAVE_EVERY: u64 = 4 * MIB;
const HOUR_MS: u64 = 60 * 60 * 1000;
/// An hour's bytes count until a day after its end.
const COUNTED_HOURS: u64 = 25;

#[derive(Default, Deserialize, Serialize)]
struct Spent {
    /// Bytes by the hour they left in, counted from the Unix epoch.
    #[serde(default)]
    hours: BTreeMap<u64, u64>,
}

impl Spent {
    /// Leaves the hours that still count at `now_ms`. A clock set back
    /// leaves hours that have not come: their bytes were spent, so they
    /// count as this hour's.
    fn at(&mut self, now_ms: u64) -> u64 {
        let hour = now_ms / HOUR_MS;
        let ahead = sum(self.hours.split_off(&(hour + 1)).values());
        if ahead > 0 {
            self.add(hour, ahead);
        }
        self.hours = self
            .hours
            .split_off(&(hour + 1).saturating_sub(COUNTED_HOURS));
        hour
    }

    fn add(&mut self, hour: u64, bytes: u64) {
        let spent = self.hours.entry(hour).or_default();
        *spent = spent.saturating_add(bytes);
    }

    fn total(&self) -> u64 {
        sum(self.hours.values())
    }
}

/// A damaged file can hold any numbers, so no sum of them may overflow.
fn sum<'a>(bytes: impl Iterator<Item = &'a u64>) -> u64 {
    bytes.fold(0, |sum, bytes| sum.saturating_add(*bytes))
}

#[derive(Default)]
struct State {
    spent: Spent,
    unsaved: u64,
}

pub struct LookBudget {
    path: PathBuf,
    state: Mutex<State>,
    /// One write at a time, each of the count as it then is.
    saving: Mutex<()>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LookBudget {
    pub fn load(path: PathBuf) -> Self {
        let spent = store::read(&path);
        Self {
            path,
            state: Mutex::new(State { spent, unsaved: 0 }),
            saving: Mutex::new(()),
        }
    }

    /// Whether a View that takes `bytes` fits in what is left; else when it
    /// will, in Unix milliseconds.
    pub fn room_for(&self, now_ms: u64, bytes: u64) -> Result<(), u64> {
        let mut state = lock(&self.state);
        let hour = state.spent.at(now_ms);
        let mut taken = state.spent.total().saturating_add(bytes);
        if taken <= DAY_BYTES {
            return Ok(());
        }
        // The oldest hours leave first; a day from now all of them have.
        let opens = state.spent.hours.iter().find_map(|(hour, spent)| {
            taken = taken.saturating_sub(*spent);
            (taken <= DAY_BYTES).then_some(hour + COUNTED_HOURS)
        });
        Err(opens.unwrap_or(hour + COUNTED_HOURS) * HOUR_MS)
    }

    /// Counts `bytes` that left for the relay; true when the count is to be
    /// saved ([`Self::save`]).
    #[must_use]
    pub fn charge(&self, now_ms: u64, bytes: u64) -> bool {
        let mut state = lock(&self.state);
        let hour = state.spent.at(now_ms);
        state.spent.add(hour, bytes);
        state.unsaved = state.unsaved.saturating_add(bytes);
        let due = state.unsaved >= SAVE_EVERY;
        if due {
            state.unsaved = 0;
        }
        due
    }

    /// Writes the count. Blocks on the disk.
    pub fn save(&self) {
        let _one = lock(&self.saving);
        let spent = Spent {
            hours: lock(&self.state).spent.hours.clone(),
        };
        store::write_logged(&self.path, &spent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY_MS: u64 = 24 * HOUR_MS;

    fn budget(dir: &std::path::Path) -> LookBudget {
        LookBudget::load(store::views_path(dir))
    }

    /// Whatever twenty-four hours the relay counts, the Views took no more
    /// than their share of them: spent whole and again as soon as it opens,
    /// no window of a day holds both.
    #[test]
    fn no_day_holds_more_than_the_views_share_whenever_it_starts() {
        let dir = tempfile::tempdir().unwrap();
        let budget = budget(dir.path());
        let view = 14 * MIB;
        let mut sent: Vec<(u64, u64)> = Vec::new();
        // A phone that opens a large View every ten minutes for three days,
        // from the middle of an hour.
        let mut now = 1_000 * DAY_MS + HOUR_MS / 2;
        let end = now + 3 * DAY_MS;
        let mut opens = None;
        while now < end {
            match budget.room_for(now, view) {
                Ok(()) => {
                    assert!(opens.is_none_or(|opens| now >= opens), "opened early");
                    let _ = budget.charge(now, view);
                    sent.push((now, view));
                }
                Err(until) => {
                    assert!(until > now && until <= now + DAY_MS + HOUR_MS);
                    opens = Some(until);
                }
            }
            now += 10 * 60 * 1000;
        }
        assert!(opens.is_some(), "the share was never spent");
        let most = sent
            .iter()
            .map(|(from, _)| {
                sent.iter()
                    .filter(|(at, _)| at >= from && *at < from + DAY_MS)
                    .map(|(_, bytes)| bytes)
                    .sum::<u64>()
            })
            .max()
            .unwrap();
        assert!(most <= DAY_BYTES, "{most}");
        assert!(most + 2 * view > DAY_BYTES, "the share is there to use");
    }

    /// A View is judged by its own size: a small one goes where a large one
    /// waits, and each is told when it fits itself.
    #[test]
    fn a_small_view_goes_where_a_large_one_waits() {
        let dir = tempfile::tempdir().unwrap();
        let budget = budget(dir.path());
        let first = 1_000 * DAY_MS;
        let _ = budget.charge(first, 5 * MIB);
        let second = first + 3 * HOUR_MS;
        let _ = budget.charge(second, DAY_BYTES - 6 * MIB);
        assert_eq!(budget.room_for(second, MIB), Ok(()));
        let soon = budget.room_for(second, 6 * MIB).unwrap_err();
        let later = budget.room_for(second, 7 * MIB).unwrap_err();
        assert_eq!(soon, first + 25 * HOUR_MS);
        assert_eq!(later, second + 25 * HOUR_MS);
        assert_eq!(budget.room_for(soon, 6 * MIB), Ok(()));
        assert_eq!(budget.room_for(later, 7 * MIB), Ok(()));
    }

    /// What was spent stands across a restart, and opens again when the
    /// answer said.
    #[test]
    fn the_count_is_kept_across_a_restart_until_it_opens() {
        let dir = tempfile::tempdir().unwrap();
        let now = 1_000 * DAY_MS;
        let before = budget(dir.path());
        assert_eq!(before.room_for(now, 1), Ok(()));
        assert!(before.charge(now, DAY_BYTES), "a large spend is saved");
        before.save();
        let after = budget(dir.path());
        let opens = after.room_for(now + 1, 1).expect_err("spent");
        assert!(after.room_for(opens - 1, 1).is_err());
        assert_eq!(after.room_for(opens, 1), Ok(()));
        assert!(!after.charge(opens, 1), "a small spend waits");
    }

    /// A damaged file's numbers close the Views for a day at most.
    #[test]
    fn a_damaged_count_overflows_nothing_and_ends_with_the_day() {
        let dir = tempfile::tempdir().unwrap();
        let hour = 1_000 * 24;
        std::fs::write(
            store::views_path(dir.path()),
            format!(
                r#"{{"hours":{{"{}":{},"{hour}":{}}}}}"#,
                hour - 1,
                u64::MAX,
                u64::MAX
            ),
        )
        .unwrap();
        let budget = budget(dir.path());
        let now = hour * HOUR_MS;
        let opens = budget.room_for(now, MIB).expect_err("spent");
        let _ = budget.charge(now, u64::MAX);
        assert!(opens <= now + DAY_MS + HOUR_MS);
        assert_eq!(budget.room_for(now + DAY_MS + HOUR_MS, MIB), Ok(()));
    }

    /// A clock set back neither forgets what was spent nor keeps the Views
    /// closed until the wrong day comes.
    #[test]
    fn a_clock_set_back_keeps_the_count_for_a_day() {
        let dir = tempfile::tempdir().unwrap();
        let budget = budget(dir.path());
        let _ = budget.charge(1_400 * DAY_MS, DAY_BYTES);
        let now = 1_000 * DAY_MS;
        let opens = budget.room_for(now, 1).expect_err("still spent");
        assert!(opens <= now + DAY_MS + HOUR_MS);
        assert_eq!(budget.room_for(opens, 1), Ok(()));
    }
}
