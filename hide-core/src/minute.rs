//! The minute this core's slow passes keep: agent sleep decides once in it,
//! the memory a machine reports is read four times in it, waits are passed
//! six times in it, and it is the least time between two waits on free
//! memory let go on one machine (operator decision D1, mission-151).
//!
//! It is 60 s on every machine of an operator. A test daemon under a fixture
//! HOME may run a shorter one (`hided::env::HIDE_TEST_MINUTE_MS`), so an
//! end-to-end test that crosses several of these passes waits for the passes
//! and not for the clock. Nothing else is scaled by it: the quiet a pane has
//! before a bell rings protects a person who is typing, and what a person or
//! an agent asked for in minutes or hours keeps its own length.

use std::sync::OnceLock;

/// An operator's minute.
pub(crate) const MINUTE_MS: u64 = 60_000;

static FIXTURE_MINUTE_MS: OnceLock<u64> = OnceLock::new();

/// The minute a test daemon keeps, set once by its program before its core
/// starts.
pub fn set_fixture_minute(ms: u64) {
    assert!(ms > 0, "a minute lasts at least a millisecond");
    FIXTURE_MINUTE_MS
        .set(ms)
        .expect("the fixture's minute is set once, before the core starts");
}

pub(crate) fn minute_ms() -> u64 {
    FIXTURE_MINUTE_MS.get().copied().unwrap_or(MINUTE_MS)
}
