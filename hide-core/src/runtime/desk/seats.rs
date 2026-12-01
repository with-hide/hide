//! Hide Bot's seats (ADR 0066, PRD hide-bot-threads D-06..D-09): a seat is
//! one agent process a thread sits in, and the seat line is the threads
//! that wait for one. This build runs one seat (`runnable`); the rules that
//! grant, take and order seats are written for any number, so more seats
//! change `runnable` and the worker's routing, and no rule here.

use crate::desk::AdapterId;
use crate::model::DeskHostState;

use super::{Approval, Refusal, Turn};

/// What a seat's process is doing, as its worker last said.
#[derive(Clone, Debug, Default)]
pub(super) struct Host {
    pub(super) state: Option<DeskHostState>,
    pub(super) detail: Option<String>,
    /// A session is open in the seat's process.
    pub(super) open: bool,
}

/// One seat: the thread sitting in it, its process, and what that process
/// does for the thread now. A seat runs one turn at a time and a seat that
/// takes another thread ends its process first (D-08), so the turn, the
/// waiting cards, the refusal to tell and the session not yet told the
/// guide are the seat's, and leave with its process.
#[derive(Default)]
pub(super) struct Seat {
    pub(super) thread: Option<u64>,
    pub(super) host: Host,
    /// When its thread's last turn ended, which orders the quiet seats a
    /// new thread takes (D-08); zero before any.
    pub(super) quiet_since_ms: u64,
    /// The turn under way: its tag and the reply written so far.
    pub(super) turn: Option<Turn>,
    pub(super) approvals: Vec<Approval>,
    /// The operator's last refusal in the turn under way, told to the agent
    /// once that turn ends: always when it carries a line (`거절…`), and a
    /// plain one only when the agent wrote nothing after it and no message
    /// of the operator's waits.
    pub(super) refusal: Option<Refusal>,
    /// The session that opened new on a command and has not been told
    /// Hide Bot's guide yet, which goes with its first ordinary message
    /// (`hide_desk::Guide`). It joins the thread's line only once that
    /// message's turn ended done in an open session, so a session loaded
    /// again is always one that was told; it lives in memory only.
    pub(super) untold: Option<(AdapterId, String)>,
}

impl Seat {
    /// Whether its thread still needs it: a turn runs, a card waits or a
    /// refusal is still to be told.
    pub(super) fn busy(&self) -> bool {
        self.turn.is_some() || !self.approvals.is_empty() || self.refusal.is_some()
    }
}

pub(super) struct Seats {
    seats: Vec<Seat>,
}

impl Default for Seats {
    fn default() -> Self {
        Self {
            seats: vec![Seat::default()],
        }
    }
}

/// The seats a cap of `threads_cap` runs: one in this build, whatever the
/// cap, until seats of their own come (node `seats`). The settings refuse a
/// cap of zero.
pub(super) fn runnable(threads_cap: u8) -> usize {
    usize::from(threads_cap).min(1)
}

impl Seats {
    /// The seats, holding exactly `runnable(threads_cap)`.
    pub(super) fn fit(&mut self, threads_cap: u8) {
        self.seats.resize_with(runnable(threads_cap), Seat::default);
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &Seat)> {
        self.seats.iter().enumerate()
    }

    pub(super) fn get(&self, seat: usize) -> Option<&Seat> {
        self.seats.get(seat)
    }

    pub(super) fn get_mut(&mut self, seat: usize) -> Option<&mut Seat> {
        self.seats.get_mut(seat)
    }

    /// The seat thread `number` sits in.
    pub(super) fn of(&self, number: u64) -> Option<usize> {
        self.seats
            .iter()
            .position(|seat| seat.thread == Some(number))
    }

    /// Whether any seat's process has a session open: only then does
    /// Hide Bot's identity act.
    pub(super) fn any_open(&self) -> bool {
        self.seats.iter().any(|seat| seat.host.open)
    }

    /// The seat a thread waiting in line takes, when one is free or quiet:
    /// an empty one first, else the one whose thread rested longest (the
    /// earliest last answer, then the lowest number), never one that is
    /// [`Seat::busy`] or holds a thread `keeps` says still needs it (D-08).
    pub(super) fn free(&self, keeps: impl Fn(u64) -> bool) -> Option<usize> {
        if let Some(empty) = self.seats.iter().position(|seat| seat.thread.is_none()) {
            return Some(empty);
        }
        self.seats
            .iter()
            .enumerate()
            .filter(|(_, seat)| !seat.busy() && seat.thread.is_some_and(|thread| !keeps(thread)))
            .min_by_key(|(at, seat)| (seat.quiet_since_ms, *at))
            .map(|(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_seat_runs_whatever_the_cap_says() {
        assert_eq!(runnable(1), 1);
        assert_eq!(runnable(8), 1);
        let mut seats = Seats::default();
        seats.fit(8);
        assert_eq!(seats.iter().count(), 1);
    }

    #[test]
    fn a_waiting_thread_takes_an_empty_seat_then_the_quietest_and_never_a_busy_one() {
        let mut seats = Seats {
            seats: vec![Seat::default(), Seat::default(), Seat::default()],
        };
        assert_eq!(seats.free(|_| true), Some(0), "an empty seat first");
        for (at, (thread, quiet)) in [(1, 30), (2, 10), (3, 10)].into_iter().enumerate() {
            let seat = seats.get_mut(at).unwrap();
            seat.thread = Some(thread);
            seat.quiet_since_ms = quiet;
        }
        assert_eq!(
            seats.free(|_| false),
            Some(1),
            "the earliest rest, then the lowest seat"
        );
        assert_eq!(seats.free(|thread| thread != 1), Some(0));
        assert_eq!(seats.free(|_| true), None, "a busy seat is never taken");
    }
}
