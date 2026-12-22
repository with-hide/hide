//! Each machine's memory pressure, as its own node answers it
//! (`Call::MemoryPressure`), for agent sleep's pressure rule and for a wait
//! on free memory (`waits::WaitTarget::Memory`).
//!
//! The read never runs under `Mutex<Runtime>`: a machine's session-sync
//! coordinator drives a [`PressureReader`], whose worker asks the node and
//! hands the answer in, and the minute decision acts on the last answer it
//! holds. A device answers with its own machine's pressure, so an agent there
//! sleeps by the memory it uses.

use std::sync::Arc;
use std::time::Duration;

use hide_node_link::memory::{MemoryPressure, PressureAnswer};
use hide_node_link::protocol::Call;

use crate::minute::{MINUTE_MS, minute_ms};
use crate::node_access::{NodeLink, call_as};
use crate::waits::{MemoryAsk, MemoryValue};

/// Read four times for each minute decision, every 15 s, so the minute acts
/// on a level at most that old: once pressure ends, the next decision sees
/// it. The read is one kernel value or one small file on the machine.
const READS_PER_MINUTE: u64 = 4;
/// The node reads one kernel value or one small file; a machine too pressed
/// or too far to answer in this is unread for the minute.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// An answer older than this, from a reader that stalled, is no answer: four
/// reads' time, so a stalled reader sleeps one agent at most.
const FRESH_FOR_MS: u64 = MINUTE_MS;

/// One machine's last answer, and when it came.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PressureReading {
    pub(crate) answer: Result<PressureAnswer, String>,
    pub(crate) read_at_unix_ms: u64,
}

impl PressureReading {
    /// The answer the minute decision sleeps an agent for: a fresh one of
    /// warning or critical. A failed, stale or normal reading sleeps nothing.
    pub(crate) fn pressing(&self, now_unix_ms: u64) -> Option<PressureAnswer> {
        if !self.fresh(now_unix_ms) {
            return None;
        }
        match self.answer {
            Ok(
                answer @ PressureAnswer {
                    level: MemoryPressure::Warning | MemoryPressure::Critical,
                    ..
                },
            ) => Some(answer),
            Ok(_) | Err(_) => None,
        }
    }

    /// What it says of a wait on free memory asking `ask` at `now`: met when
    /// it is fresh, its level normal and, with a size, that much memory
    /// available; unread when it lacks a value the ask needs (a failed read
    /// lacks the level); otherwise, a stale reading included, still waiting.
    pub(crate) fn judge(&self, ask: MemoryAsk, now_unix_ms: u64) -> Judged {
        let answer = match self.answer_for(ask) {
            Ok(answer) => answer,
            Err(value) => return Judged::Unread(value),
        };
        let available = match (ask.available, answer.available_bytes) {
            (Some(size), Some(bytes)) => bytes >= size.bytes(),
            _ => true,
        };
        if self.fresh(now_unix_ms) && answer.level == MemoryPressure::Normal && available {
            Judged::Met
        } else {
            Judged::Waiting
        }
    }

    /// The value `ask` needs that this reading cannot give, whatever its
    /// age: the level when the read failed (a Linux without PSI, a node too
    /// old to know the call), else the memory available a node before it
    /// did not answer.
    pub(crate) fn unread_for(&self, ask: MemoryAsk) -> Option<MemoryValue> {
        self.answer_for(ask).err()
    }

    /// What it can give a memory wait: whether its read failed, and whether
    /// it holds the memory available. A new reading of another shape moves
    /// what a memory wait shows as unread.
    pub(crate) fn shape(&self) -> (bool, bool) {
        match &self.answer {
            Err(_) => (true, false),
            Ok(answer) => (false, answer.available_bytes.is_some()),
        }
    }

    /// The machine's memory in bytes, when its answer gave it.
    pub(crate) fn total_bytes(&self) -> Option<u64> {
        self.answer.as_ref().ok()?.total_bytes
    }

    fn answer_for(&self, ask: MemoryAsk) -> Result<&PressureAnswer, MemoryValue> {
        let answer = self.answer.as_ref().map_err(|_| MemoryValue::Level)?;
        if ask.available.is_some() && answer.available_bytes.is_none() {
            return Err(MemoryValue::Available);
        }
        Ok(answer)
    }

    fn fresh(&self, now_unix_ms: u64) -> bool {
        now_unix_ms.saturating_sub(self.read_at_unix_ms) <= FRESH_FOR_MS
    }
}

/// What a reading says of one wait on free memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Judged {
    Met,
    Waiting,
    Unread(MemoryValue),
}

/// Reads one machine's pressure on a worker, [`READS_PER_MINUTE`] times a
/// minute.
pub(crate) struct PressureReader {
    inner: crate::reader::BackgroundRead<(), PressureReading>,
}

impl PressureReader {
    /// Reads the pressure of `node`'s machine.
    pub(crate) fn new(node: Arc<dyn NodeLink>) -> Self {
        Self {
            inner: crate::reader::BackgroundRead::new(
                Duration::from_millis(minute_ms() / READS_PER_MINUTE),
                Duration::ZERO,
                move |_: &()| read_now(node.as_ref()),
            ),
        }
    }

    /// An answer on the wake its worker finishes; `None` otherwise.
    pub(crate) fn read_if_due(&mut self) -> Option<PressureReading> {
        self.inner.poll(())
    }
}

/// The pressure of `node`'s machine now. Waits on the node, so only a
/// worker may call it; a node that cannot answer, one too old to know the
/// call included, is a failed read.
pub(crate) fn read_now(node: &dyn NodeLink) -> PressureReading {
    let answer = call_as::<PressureAnswer>(node, Call::MemoryPressure, READ_TIMEOUT)
        .map_err(|error| error.to_string());
    PressureReading {
        answer,
        read_at_unix_ms: crate::runtime::unix_milliseconds(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_node_link::memory::PressureSource;

    fn reading(level: Result<MemoryPressure, String>) -> PressureReading {
        PressureReading {
            answer: level.map(|level| PressureAnswer::level(level, PressureSource::System)),
            read_at_unix_ms: 1_000_000,
        }
    }

    fn level(reading: &PressureReading, now: u64) -> Option<MemoryPressure> {
        reading.pressing(now).map(|answer| answer.level)
    }

    /// Warning and critical press while fresh; normal, an error and an
    /// answer from a reader that stalled do not.
    #[test]
    fn only_a_fresh_warning_or_critical_answer_presses() {
        let now = 1_000_000 + MINUTE_MS;
        assert_eq!(
            level(&reading(Ok(MemoryPressure::Warning)), now),
            Some(MemoryPressure::Warning)
        );
        assert_eq!(
            level(&reading(Ok(MemoryPressure::Critical)), now),
            Some(MemoryPressure::Critical)
        );
        assert_eq!(level(&reading(Ok(MemoryPressure::Normal)), now), None);
        assert_eq!(level(&reading(Err("no psi".into())), now), None);
        let stale = now + 1;
        assert_eq!(level(&reading(Ok(MemoryPressure::Critical)), stale), None);
    }

    /// The plain ask is met only by a fresh normal answer; warning,
    /// critical, an error and a stale normal answer do not meet it, and
    /// only an error is unread.
    #[test]
    fn the_plain_ask_is_met_only_by_a_fresh_normal_answer() {
        let plain = MemoryAsk::default();
        let now = 1_000_000 + MINUTE_MS;
        let judge = |level, at| reading(level).judge(plain, at);
        assert_eq!(judge(Ok(MemoryPressure::Normal), now), Judged::Met);
        assert_eq!(judge(Ok(MemoryPressure::Normal), now + 1), Judged::Waiting);
        assert_eq!(judge(Ok(MemoryPressure::Warning), now), Judged::Waiting);
        assert_eq!(judge(Ok(MemoryPressure::Critical), now), Judged::Waiting);
        assert_eq!(
            judge(Err("no psi".into()), now),
            Judged::Unread(MemoryValue::Level)
        );
    }

    /// A sized ask needs normal pressure and the size available, in GB of
    /// 2^30 bytes; a node that answers no size is unread for it, and a
    /// failed read is unread for every ask.
    #[test]
    fn a_sized_ask_needs_normal_pressure_and_the_size_available() {
        let sized = MemoryAsk {
            available: crate::waits::Gb::parse("4GB"),
        };
        let now = 1_000_000;
        let with = |level, available: Option<u64>| PressureReading {
            answer: Ok(PressureAnswer {
                available_bytes: available,
                ..PressureAnswer::level(level, PressureSource::System)
            }),
            read_at_unix_ms: now,
        };
        assert_eq!(
            with(MemoryPressure::Normal, Some(4 << 30)).judge(sized, now),
            Judged::Met
        );
        assert_eq!(
            with(MemoryPressure::Normal, Some((4 << 30) - 1)).judge(sized, now),
            Judged::Waiting
        );
        assert_eq!(
            with(MemoryPressure::Warning, Some(8 << 30)).judge(sized, now),
            Judged::Waiting
        );
        assert_eq!(
            with(MemoryPressure::Normal, None).judge(sized, now),
            Judged::Unread(MemoryValue::Available)
        );
        assert_eq!(
            with(MemoryPressure::Normal, None).unread_for(MemoryAsk::default()),
            None
        );
        assert_eq!(
            reading(Err("no psi".into())).unread_for(sized),
            Some(MemoryValue::Level)
        );
    }
}
