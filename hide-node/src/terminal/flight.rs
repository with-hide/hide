//! A link's typed writes, until something read after them confirms progress.
//!
//! The reader takes its snapshot at the read, before taking an owner's lock.
//! A later write keeps its larger number. No elapsed time confirms a write.
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug, Default)]
pub struct Flight {
    waiting: AtomicU64,
    written: AtomicU64,
    heard: AtomicU64,
}

impl Flight {
    pub fn accepted(&self) {
        self.waiting.fetch_add(1, Ordering::AcqRel);
    }

    pub fn dropped(&self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
    }

    /// Numbers a write whose return was successful. The owner serializes
    /// this with recording the number on the pane or screen it belongs to.
    pub fn wrote(&self) -> u64 {
        self.written.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// One load when no new write needs clearing; called at the read.
    pub fn read(&self) -> Option<u64> {
        let seen = self.written.load(Ordering::Acquire);
        self.unheard(seen).then_some(seen)
    }

    pub fn heard(&self, seen: u64) {
        self.heard.fetch_max(seen, Ordering::AcqRel);
    }

    pub fn unheard(&self, number: u64) -> bool {
        number > self.heard.load(Ordering::Acquire)
    }

    /// Whether every write handed over has returned.
    #[cfg(test)]
    pub fn all_returned(&self) -> bool {
        self.waiting.load(Ordering::Acquire) == 0
    }

    pub fn in_doubt(&self) -> bool {
        self.waiting.load(Ordering::Acquire) > 0
            || self.unheard(self.written.load(Ordering::Acquire))
    }
}
