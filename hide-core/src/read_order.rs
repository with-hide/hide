//! The order of session reads against the reports that ask for them.
//!
//! A hook's stop comes before the session read that says how the turn ended
//! and what it still waits on, and nothing in the engine's state or in what
//! an earlier read found tells whether a read was made after the stop: the
//! engine often moves only after it, and a session never read, or one read
//! before its turn began, holds nothing to judge by. So the two sides share
//! one counter. The core stamps a stop it records, the label worker stamps
//! each read as it starts and keeps the newest stamp whose read has
//! answered, and a stop is read once that stamp is past its own.

use std::sync::atomic::{AtomicU64, Ordering};

static CLOCK: AtomicU64 = AtomicU64::new(1);

/// The next place in the order, past every one taken before it by any
/// thread. Zero is never taken: it says no place.
pub(crate) fn next() -> u64 {
    CLOCK.fetch_add(1, Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::next;

    #[test]
    fn every_place_is_past_the_ones_taken_before_it() {
        let (first, second) = (next(), next());
        assert!(first > 0 && second > first);
    }
}
