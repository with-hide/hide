//! Hide Bot's seats (ADR 0066, PRD hide-bot-threads D-06..D-09): a seat is
//! one agent process a thread sits in, and the seat line is the threads
//! that wait for one. The rules that grant, take, close and count seats
//! live here once, for any cap or none (mission-135), a seat added when a
//! thread or a box needs one and none is empty; each
//! seat's process is its runner's (`seat.rs`). A seat opened ahead of a
//! post (mission-132) is held for the box being written in
//! ([`Preload`], `preload.rs`) and counted with the rest.

use crate::desk::AdapterId;
use crate::model::{DeskHostState, DeskSelection};

use super::preload::DeskBox;
use super::{Approval, Refusal, Turn};

/// The memory every seat's process tree may hold together (D-07), over the
/// cap each holds alone (`hide_desk::host::MAX_RSS_BYTES`): half the
/// machine's memory (mission-135), [`FALLBACK_SEATS_RSS_BYTES`] where the
/// system does not say how much it has.
///
/// - Counts: the resident memory of each seat's process tree as its runner
///   last measured it, at the seat's open, at each turn's end in any seat
///   and at each new grant, added over the seats with a process.
/// - Past it: the seat that rested longest among those not busy closes
///   (`memory_total`), and the next while still past it; its thread keeps
///   its session and loads it on its next message, and is not stopped.
/// - None to close: no empty seat is granted, so the threads that want one
///   wait in the seat line until a seat frees.
fn max_seats_rss_bytes() -> u64 {
    // A test's figures do not hang on the machine that runs it.
    if cfg!(test) {
        return FALLBACK_SEATS_RSS_BYTES;
    }
    static MAX: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MAX.get_or_init(|| {
        let total = hide_platform::memory::total();
        let max = half_of(total.as_ref().ok().copied());
        crate::diagnostic!(serde_json::json!({
            "component": "desk",
            "kind": "desk.seats_memory_cap",
            "bytes": max,
            "machine_bytes": total.as_ref().ok(),
            "error": total.as_ref().err().map(ToString::to_string),
        }));
        max
    })
}

/// How long a seat rests before it closes once nothing runs in it (operator
/// decision 2026-12-24): its process holds about 270 MB, and its thread's
/// session loads again in about a second. Shorter than every choice of the
/// session sleep setting, whose Off alone keeps it.
pub(super) const IDLE_REST_MS: u64 = 30 * 60 * 1000;

/// The seats' memory together where the machine's memory cannot be read:
/// the fixed total before it was half the machine's.
pub(super) const FALLBACK_SEATS_RSS_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// Half of `machine` bytes, or the fallback when the machine's memory is
/// unknown.
fn half_of(machine: Option<u64>) -> u64 {
    machine.map_or(FALLBACK_SEATS_RSS_BYTES, |machine| machine / 2)
}

/// Why a seat closed, as `desk.seat_closed` names it (D-23); a process that
/// ended on its own is named by its end (`seat::EndCause`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Close {
    /// A thread waiting in line took the seat that rested longest (D-08).
    IdleTaken,
    /// The seats held more memory together than the seats' memory total ([`max_seats_rss_bytes`]).
    MemoryTotal,
    /// The cap was lowered below the seats in use (B27).
    CapLowered,
    /// Hide Bot was turned off (D-19).
    LabsOff,
    /// Its thread's bot was deleted (PRD Hide Bot 2 B28).
    BotDeleted,
    /// Its thread was deleted from its row's right-click.
    ThreadDeleted,
    /// The device it worked for had its grant to open this machine paused
    /// (PRD bot-other-device): what it left running ends with it.
    GrantPaused,
    /// It rested [`IDLE_REST_MS`] with nothing running, or past the session
    /// sleep setting (mission-132).
    Slept,
    /// It was opened ahead of a post whose box is no longer written in
    /// (mission-132).
    Abandoned,
    /// It was opened ahead of a post that would now open another process:
    /// its thread's profile, its bot's pick or what its bot tells a new
    /// session changed (mission-132); the fit opens the new one.
    Changed,
}

impl Close {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Close::IdleTaken => "idle_taken",
            Close::MemoryTotal => "memory_total",
            Close::CapLowered => "cap_lowered",
            Close::LabsOff => "labs_off",
            Close::BotDeleted => "bot_deleted",
            Close::ThreadDeleted => "thread_deleted",
            Close::GrantPaused => "grant_paused",
            Close::Slept => "slept",
            Close::Abandoned => "abandoned",
            Close::Changed => "changed",
        }
    }
}

/// What a seat's process is doing, as its worker last said.
#[derive(Clone, Debug, Default)]
pub(super) struct Host {
    pub(super) state: Option<DeskHostState>,
    pub(super) detail: Option<String>,
    /// A session is open in the seat's process.
    pub(super) open: bool,
}

/// What a seat was opened for ahead of its post (mission-132): the box
/// being written in, and, for a bot's box, the pick its new post would take,
/// which the process opened with. Its one owner is the seat; it is let go
/// once a message of its box comes, which makes the seat its thread's
/// ordinary one, and closed with its process when the box is no longer
/// written in, its pick moved on, it rested as long as it may
/// ([`Seats::rested`]) or its open failed.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Preload {
    pub(super) for_box: DeskBox,
    /// The agent, profile, model and effort of a bot's box when it opened;
    /// none for a thread's box, whose thread names them.
    pub(super) pick: Option<DeskSelection>,
    /// What its bot told the session it opened (its brief, folder and
    /// Memory), so a bot edited since closes it and the next opens with the
    /// edit (review round 1, S2).
    pub(super) bot: super::seat::SeatBot,
}

/// One seat: the thread sitting in it, its process, and what that process
/// does for the thread now. A seat runs one turn at a time and a seat that
/// takes another thread ends its process first (D-08), so the turn, the
/// waiting cards, the refusal to tell and the session not yet told the
/// guide are the seat's, and leave with its process.
#[derive(Default)]
pub(super) struct Seat {
    pub(super) thread: Option<u64>,
    /// The profile its thread named when its process was asked to open
    /// (mission-132): a turn of a thread that names another opens a new
    /// process, so an open process is its thread's only in this one.
    pub(super) profile: Option<String>,
    /// The revision that supplied this process's account and program.
    pub(super) profile_version: Option<u64>,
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
    /// The identity of the seat's process (`hide:desk:<grant>`), from its
    /// bind, while its session opens, until the seat lets that process go;
    /// a command under any other grant is refused (D-06, ADR 0068).
    pub(super) grant: Option<u64>,
    /// The memory its process tree held at its runner's last measure.
    pub(super) rss_bytes: Option<u64>,
    /// The session that opened new on a command and has not been told
    /// Hide Bot's guide yet, which goes with its first ordinary message
    /// (`hide_desk::Guide`). It joins the thread's line only once that
    /// message's turn ended done in an open session, so a session loaded
    /// again is always one that was told; it lives in memory only.
    pub(super) untold: Option<(AdapterId, String)>,
    /// The agent session its open process runs, from the open's report,
    /// until the seat lets that process go: what a mission its thread makes
    /// records as its Conductor's session, which the thread's line holds only
    /// once a turn in it ended done (PRD bot-thread-conductor D-20).
    pub(super) session: Option<(AdapterId, String)>,
    /// What it was opened for ahead of a post, until a message comes
    /// (mission-132): a thread's box sits in it as that thread, a bot's box
    /// for a new post with no thread.
    pub(super) preload: Option<Preload>,
    /// The tag of the open a preload ordered, whose reports are still to
    /// come; a turn's own open is answered by its turn's tag.
    pub(super) opening: Option<u64>,
    /// The work its process's agent still runs in the background, as its
    /// record last said (`SeatReport::Running`); it goes with the process,
    /// which ends that work with it.
    pub(super) running: crate::model::DeskRunningWork,
    /// Since when its agent's record proves that nothing it started still runs
    /// in the background (`record::Record::nothing_runs`), so its process ends
    /// no work with it. An empty [`Seat::running`] alone does not say so: the
    /// record may be unread, or its agent one that leaves such work unsaid.
    pub(super) idle_since_ms: Option<u64>,
    /// Its open process's agent takes a message into the turn it runs.
    pub(super) steers: bool,
    /// The waiting message given to its running turn whose answer is still
    /// to come (`desk/deliver.rs`).
    pub(super) handing: Option<super::deliver::Handing>,
    /// Its process was left by an earlier Hide, and its runner reads what was
    /// said before; until it has, the seat starts and answers nothing
    /// (`desk/take_over.rs`).
    pub(super) taking_over: Option<super::take_over::TakingOver>,
    /// Its open process was left by an earlier Hide and its agent loads a
    /// session again ([`Seat::outdated`]).
    pub(super) reopens: bool,
    /// Its open process was left by an earlier Hide, so its record is followed
    /// only from the turn it was taken over in and says nothing of what the
    /// process started before.
    pub(super) left: bool,
}

impl Seat {
    /// Whether its thread still needs it: a turn runs, a card waits, a
    /// refusal is still to be told, or the agent has not said whether it
    /// took a message given to its turn.
    pub(super) fn busy(&self) -> bool {
        self.turn.is_some()
            || !self.approvals.is_empty()
            || self.refusal.is_some()
            || self.handing.is_some()
            || self.taking_over.is_some()
    }

    /// Whether its next message opens another process, which loads the
    /// session: the one it has runs with the program, account and
    /// instructions of before this Hide. One that still runs work in the
    /// background is kept, since that work would end with it.
    pub(super) fn outdated(&self) -> bool {
        self.reopens && !self.running.named()
    }

    /// When it has rested as long as it may: [`IDLE_REST_MS`] after both its
    /// last turn ended and its record proved that nothing runs, so work that
    /// ends late leaves its agent that long to go on by itself; `sleep_ms`,
    /// the session sleep setting's, after the turn while nothing is proven, as
    /// of a process an earlier Hide left ([`Seat::left`]).
    fn rested_at(&self, sleep_ms: u64) -> u64 {
        match self.idle_since_ms.filter(|_| !self.left) {
            Some(idle) => self.quiet_since_ms.max(idle).saturating_add(IDLE_REST_MS),
            None => self.quiet_since_ms.saturating_add(sleep_ms),
        }
    }

    /// Lets its process go: the seat holds no session, identity or measure
    /// until the next process opens in it, and nothing opened ahead of a
    /// post.
    pub(super) fn release(&mut self) {
        self.host = Host {
            state: Some(DeskHostState::Idle),
            ..Host::default()
        };
        self.grant = None;
        self.rss_bytes = None;
        self.untold = None;
        self.session = None;
        self.profile = None;
        self.profile_version = None;
        self.preload = None;
        self.opening = None;
        self.running = crate::model::DeskRunningWork::default();
        self.idle_since_ms = None;
        self.steers = false;
        self.reopens = false;
        self.left = false;
    }

    /// Whether it holds a thread or a box written in.
    fn held(&self) -> bool {
        self.thread.is_some() || self.preload.is_some()
    }
}

/// The seats opened so far, held or empty; the cap decides how many hold a
/// thread, and with no cap only the memory total holds them back.
#[derive(Default)]
pub(super) struct Seats {
    seats: Vec<Seat>,
}

/// Whether `held` seats leave room for one more under `cap`; no cap always
/// does (mission-135).
fn under(held: usize, cap: Option<u16>) -> bool {
    cap.is_none_or(|cap| held < usize::from(cap))
}

impl Seats {
    /// An empty seat: the first, or the number of a new one after the
    /// others, which [`Seats::opened`] opens as the seat is taken.
    pub(super) fn empty(&self) -> usize {
        self.seats
            .iter()
            .position(|seat| !seat.held())
            .unwrap_or(self.seats.len())
    }

    /// Seat `at`, opened with every seat before it when there are fewer:
    /// a seat [`Seats::free`] or [`Seats::preload_room`] named past the
    /// others.
    pub(super) fn opened(&mut self, at: usize) -> &mut Seat {
        if self.seats.len() <= at {
            self.seats.resize_with(at + 1, Seat::default);
        }
        &mut self.seats[at]
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (usize, &Seat)> {
        self.seats.iter().enumerate()
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = (usize, &mut Seat)> {
        self.seats.iter_mut().enumerate()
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

    /// The seat whose process acts as `hide:desk:<grant>`: while its
    /// session opens, so its session start's hooks are answered (ADR 0068),
    /// and while it is open; none once that process let its session go, its
    /// seat closed or another thread took it, so the identity of a seat
    /// given up is refused (D-06).
    pub(super) fn granted(&self, grant: u64) -> Option<usize> {
        self.seats.iter().position(|seat| {
            seat.grant == Some(grant)
                && (seat.host.open || seat.host.state == Some(DeskHostState::Starting))
        })
    }

    /// The seats a thread sits in or a box written in holds.
    #[cfg(test)]
    pub(super) fn occupied(&self) -> usize {
        self.counted(|_| false)
    }

    fn counted(&self, exempt: impl Fn(u64) -> bool) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.held() && seat.thread.is_none_or(|n| !exempt(n)))
            .count()
    }

    /// The seat holding bot `bot`'s box for a new post (mission-132).
    pub(super) fn of_post(&self, bot: &str, pick: Option<&DeskSelection>) -> Option<usize> {
        self.seats.iter().position(|seat| {
            seat.preload.as_ref().is_some_and(|preload| {
                matches!(&preload.for_box, DeskBox::Post(id) if id == bot)
                    && pick.is_none_or(|wanted| preload.pick.as_ref() == Some(wanted))
            })
        })
    }

    /// The seats whose process has a measure.
    pub(super) fn measured(&self) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.rss_bytes.is_some())
            .count()
    }

    /// The memory every seat's process holds, as last measured.
    pub(super) fn rss_total(&self, exempt: impl Fn(u64) -> bool) -> u64 {
        self.seats
            .iter()
            .filter(|seat| seat.thread.is_none_or(|n| !exempt(n)))
            .filter_map(|seat| seat.rss_bytes)
            .sum()
    }

    /// The seat a thread waiting in line takes, when one is free or quiet:
    /// an empty one, opened if none is, while fewer than `cap` seats hold a
    /// thread (always, with no cap) and the seats hold no more memory than
    /// the seats' memory total ([`max_seats_rss_bytes`]), else the one [`Seats::quietest`] names,
    /// which keeps the count (D-07, D-08).
    pub(super) fn free(
        &self,
        cap: Option<u16>,
        keeps: impl Fn(u64) -> bool,
        exempt: impl Fn(u64) -> bool,
    ) -> Option<usize> {
        if under(self.counted(&exempt), cap) && self.rss_total(&exempt) <= max_seats_rss_bytes() {
            return Some(self.empty());
        }
        self.quietest(&keeps, &exempt)
    }

    /// The empty seat a box being written in may open its process in ahead
    /// of its post (mission-132, engineering principle 15): only while that
    /// leaves another empty seat under `cap` for a post sent meanwhile, no
    /// thread waits in the seat line (`line_waits`) and the seats hold no
    /// more memory than the seats' memory total ([`max_seats_rss_bytes`]). Counts the seats held, a
    /// preload's among them; at the cap the box opens nothing, takes no
    /// quiet seat and closes none, and its post takes a seat as any post
    /// does once it is sent.
    pub(super) fn preload_room(
        &self,
        cap: Option<u16>,
        line_waits: bool,
        exempt: impl Fn(u64) -> bool,
    ) -> Option<usize> {
        if line_waits {
            return None;
        }
        self.box_room(cap, true, exempt)
    }

    /// Typing leaves one seat free. An explicit model request can take
    /// that seat, and gives it up like a preload when a message needs it.
    pub(super) fn box_room(
        &self,
        cap: Option<u16>,
        reserve: bool,
        exempt: impl Fn(u64) -> bool,
    ) -> Option<usize> {
        if !under(self.counted(&exempt) + usize::from(reserve), cap)
            || self.rss_total(&exempt) > max_seats_rss_bytes()
        {
            return None;
        }
        Some(self.empty())
    }

    /// The seats that rested as long as they may at `now_ms`
    /// ([`Seat::rested_at`], with the session sleep setting's `sleep_ms`):
    /// held, not busy, not wanted by their thread (`keeps`), and quiet since
    /// their last turn ended or their preload opened.
    pub(super) fn rested(
        &self,
        sleep_ms: u64,
        now_ms: u64,
        keeps: impl Fn(u64) -> bool,
    ) -> Vec<usize> {
        self.seats
            .iter()
            .enumerate()
            .filter(|(_, seat)| {
                seat.held()
                    && !seat.busy()
                    && seat.thread.is_none_or(|thread| !keeps(thread))
                    && seat.quiet_since_ms > 0
                    && now_ms >= seat.rested_at(sleep_ms)
            })
            .map(|(at, _)| at)
            .collect()
    }

    /// The seat to close next, and why: while more seats hold a thread
    /// than `cap`, or while they hold more memory than
    /// the seats' memory total ([`max_seats_rss_bytes`]), the one [`Seats::quietest`] names; none when
    /// every seat is busy, which then closes after its work, since the
    /// fit is read again after every report (B27, B28).
    pub(super) fn to_close(
        &self,
        cap: Option<u16>,
        keeps: impl Fn(u64) -> bool,
        exempt: impl Fn(u64) -> bool,
    ) -> Option<(usize, Close)> {
        let why = if cap.is_some_and(|cap| self.counted(&exempt) > usize::from(cap)) {
            Close::CapLowered
        } else if self.rss_total(&exempt) > max_seats_rss_bytes() {
            Close::MemoryTotal
        } else {
            return None;
        };
        self.quietest(&keeps, &exempt).map(|seat| (seat, why))
    }

    /// The held seat to give up first: one opened ahead of a post before
    /// any thread's (mission-132, review round 1: a box still written in
    /// never costs a thread its process), then the one that rested longest
    /// (the earliest last answer or preload, then the lowest number); never
    /// one that is [`Seat::busy`] or whose thread `keeps` says still needs
    /// it, as one with waiting messages does (D-08).
    fn quietest(
        &self,
        keeps: &impl Fn(u64) -> bool,
        exempt: &impl Fn(u64) -> bool,
    ) -> Option<usize> {
        self.seats
            .iter()
            .enumerate()
            .filter(|(_, seat)| {
                seat.thread.is_none_or(|n| !exempt(n))
                    && seat.held()
                    && !seat.busy()
                    && seat.thread.is_none_or(|thread| !keeps(thread))
            })
            .min_by_key(|(at, seat)| (seat.preload.is_none(), seat.quiet_since_ms, *at))
            .map(|(at, _)| at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    /// Seats 0.. holding `threads`, each `(thread, rested since)`.
    fn seated(threads: &[(u64, u64)]) -> Seats {
        let mut seats = Seats::default();
        for (at, (thread, quiet)) in threads.iter().enumerate() {
            let seat = seats.opened(at);
            seat.thread = Some(*thread);
            seat.quiet_since_ms = *quiet;
        }
        seats
    }

    fn busy(seats: &mut Seats, seat: usize) {
        seats.get_mut(seat).unwrap().refusal = Some(Refusal {
            kind: hide_desk::permission::CardKind::Command,
            command: String::new(),
            text: None,
            said: 0,
            due: false,
        });
    }

    #[test]
    fn a_conversation_never_takes_a_thread_slot_or_its_memory_but_still_sleeps() {
        let room = 7;
        let mut seats = seated(&[(room, 1)]);
        seats.seats[0].rss_bytes = Some(u64::MAX);
        assert_eq!(seats.free(Some(1), |_| false, |n| n == room), Some(1));
        assert_eq!(seats.to_close(Some(1), |_| false, |n| n == room), None);
        assert_eq!(seats.rested(10, 12, |_| false), [0]);
    }

    #[test]
    fn a_waiting_thread_takes_an_empty_seat_under_the_cap_then_the_quietest_and_never_a_busy_one() {
        let seats = seated(&[]);
        assert_eq!(
            seats.free(Some(1), |_| true, |_| false),
            Some(0),
            "an empty seat first"
        );
        let seats = seated(&[(1, 30), (2, 10), (3, 10)]);
        assert_eq!(
            seats.free(Some(8), |_| true, |_| false),
            Some(3),
            "under the cap, a new seat"
        );
        assert_eq!(
            seats.free(Some(3), |_| false, |_| false),
            Some(1),
            "at the cap, the earliest rest, then the lowest seat"
        );
        assert_eq!(
            seats.free(Some(3), |thread| thread != 1, |_| false),
            Some(0)
        );
        assert_eq!(
            seats.free(Some(3), |_| true, |_| false),
            None,
            "a seat whose thread has more to send is never taken"
        );
        let mut seats = seated(&[(1, 30), (2, 10)]);
        busy(&mut seats, 1);
        assert_eq!(
            seats.free(Some(2), |_| false, |_| false),
            Some(0),
            "a busy seat is never taken"
        );
    }

    /// B27: a cap lowered under the seats in use closes the quietest first
    /// and a busy seat only once its work ended.
    #[test]
    fn a_lowered_cap_closes_the_quietest_seat_and_a_busy_one_only_after_its_work() {
        let mut seats = seated(&[(1, 30), (2, 10), (3, 20)]);
        busy(&mut seats, 1);
        assert_eq!(seats.to_close(Some(3), |_| false, |_| false), None);
        assert_eq!(
            seats.to_close(Some(1), |_| false, |_| false),
            Some((2, Close::CapLowered))
        );
        seats.get_mut(2).unwrap().thread = None;
        assert_eq!(
            seats.to_close(Some(1), |_| false, |_| false),
            Some((0, Close::CapLowered))
        );
        seats.get_mut(0).unwrap().thread = None;
        assert_eq!(
            seats.to_close(Some(1), |_| false, |_| false),
            None,
            "the busy seat stays"
        );
        seats.get_mut(1).unwrap().refusal = None;
        assert_eq!(
            seats.to_close(Some(1), |_| false, |_| false),
            None,
            "now within the cap"
        );
    }

    /// B28: past the memory every seat holds together the quietest quiet
    /// seat closes, and with none to close no new seat is granted.
    #[test]
    fn past_the_memory_total_the_quietest_quiet_seat_closes_and_no_new_seat_is_granted() {
        let mut seats = seated(&[(1, 30), (2, 10), (3, 20)]);
        for (seat, gib) in [(0, 3), (1, 3), (2, 2)] {
            seats.get_mut(seat).unwrap().rss_bytes = Some(gib * GIB);
        }
        assert_eq!(seats.rss_total(|_| false), 8 * GIB);
        assert_eq!(
            seats.to_close(Some(8), |_| false, |_| false),
            None,
            "at the total, nothing closes"
        );
        assert_eq!(seats.free(Some(8), |_| true, |_| false), Some(3));
        seats.get_mut(2).unwrap().rss_bytes = Some(3 * GIB);
        assert_eq!(
            seats.to_close(Some(8), |_| false, |_| false),
            Some((1, Close::MemoryTotal))
        );
        for seat in 0..3 {
            busy(&mut seats, seat);
        }
        assert_eq!(
            seats.to_close(Some(8), |_| false, |_| false),
            None,
            "every seat is busy"
        );
        assert_eq!(
            seats.free(Some(8), |_| false, |_| false),
            None,
            "the line waits for a seat"
        );
    }

    /// Mission-135: with no cap a thread waiting in line takes an empty
    /// seat, opened past every seat held, as long as the seats hold no more
    /// memory together than the total; no cap closes none.
    #[test]
    fn with_no_cap_a_thread_opens_a_seat_past_eight_until_the_memory_total() {
        let mut seats = seated(&(1..=8).map(|thread| (thread, 10)).collect::<Vec<_>>());
        assert_eq!(
            seats.free(None, |_| true, |_| false),
            Some(8),
            "a ninth seat"
        );
        let ninth = seats.opened(8);
        ninth.thread = Some(9);
        ninth.quiet_since_ms = 20;
        assert_eq!(seats.occupied(), 9);
        assert_eq!(seats.to_close(None, |_| false, |_| false), None);
        assert_eq!(seats.preload_room(None, false, |_| false), Some(9));
        seats.get_mut(0).unwrap().rss_bytes = Some(9 * GIB);
        assert_eq!(
            seats.free(None, |_| true, |_| false),
            None,
            "past the memory total the line waits"
        );
        assert_eq!(
            seats.to_close(None, |_| false, |_| false),
            Some((0, Close::MemoryTotal))
        );
    }

    /// Mission-135: the seats may hold half the machine's memory together,
    /// and eight gigabytes where the system does not say how much it has.
    #[test]
    fn the_seats_memory_total_is_half_the_machine_s_and_eight_gib_when_unknown() {
        assert_eq!(half_of(Some(64 * GIB)), 32 * GIB);
        assert_eq!(half_of(Some(16 * GIB)), 8 * GIB);
        assert_eq!(half_of(Some(5 * GIB)), 5 * GIB / 2);
        assert_eq!(half_of(None), 8 * GIB);
        assert_eq!(FALLBACK_SEATS_RSS_BYTES, 8 * GIB);
    }

    fn preloaded(seats: &mut Seats, seat: usize, for_box: DeskBox, quiet: u64) {
        let held = seats.opened(seat);
        if let DeskBox::Thread(thread) = for_box {
            held.thread = Some(thread);
        }
        held.preload = Some(Preload {
            for_box,
            pick: None,
            bot: Default::default(),
        });
        held.quiet_since_ms = quiet;
    }

    /// Mission-132, engineering principle 15: a box written in opens its
    /// process only in an empty seat that leaves another empty one for a
    /// post sent meanwhile, never while a thread waits in line, and its
    /// seat counts toward the cap and is the first given up, before any
    /// thread's however long that one rested (review round 1, O1).
    #[test]
    fn a_preload_leaves_the_last_empty_seat_to_a_sent_post_and_is_the_first_given_up() {
        let mut seats = seated(&[(1, 30), (2, 10)]);
        assert_eq!(
            seats.preload_room(Some(4), false, |_| false),
            Some(2),
            "two empty seats"
        );
        assert_eq!(
            seats.preload_room(Some(4), true, |_| false),
            None,
            "a thread waits in line"
        );
        assert_eq!(
            seats.preload_room(Some(3), false, |_| false),
            None,
            "the last empty seat"
        );
        preloaded(&mut seats, 2, DeskBox::Post("hide".into()), 50);
        assert_eq!(seats.occupied(), 3, "the preload counts");
        assert_eq!(seats.of_post("hide", None), Some(2));
        assert_eq!(
            seats.preload_room(Some(4), false, |_| false),
            None,
            "it took the room it had"
        );
        assert_eq!(
            seats.free(Some(4), |_| false, |_| false),
            Some(3),
            "a sent post takes the empty seat"
        );
        assert_eq!(
            seats.free(Some(3), |_| false, |_| false),
            Some(2),
            "at the cap the newest preload goes before threads that rested longer"
        );
        seats.get_mut(2).unwrap().rss_bytes = Some(9 * GIB);
        assert_eq!(
            seats.preload_room(Some(8), false, |_| false),
            None,
            "past the memory total"
        );
        assert_eq!(
            seats.to_close(Some(8), |_| false, |_| false),
            Some((2, Close::MemoryTotal)),
            "past the memory total the preload closes, not a thread's"
        );
    }

    /// Mission-132: a held seat closes once it rested past the sleep
    /// setting, a preload's from its open, and never one that is busy or
    /// whose thread has a message to send.
    #[test]
    fn a_seat_rests_past_the_sleep_setting_unless_busy_or_wanted() {
        let hour = 3_600_000;
        let mut seats = seated(&[(1, hour), (2, 3 * hour), (3, hour)]);
        preloaded(&mut seats, 3, DeskBox::Post("hide".into()), hour);
        busy(&mut seats, 2);
        assert_eq!(
            seats.rested(2 * hour, 3 * hour, |thread| thread == 3),
            vec![0, 3],
            "the first quiet seat and the preload; not the busy one, the young one or the wanted one"
        );
        assert_eq!(
            seats.rested(2 * hour, 3 * hour - 1, |_| false),
            Vec::<usize>::new()
        );
        // With nothing running each rests its half hour alone, the busy and
        // the wanted one still not, nor one an earlier Hide left.
        for seat in 0..4 {
            seats.get_mut(seat).unwrap().idle_since_ms = Some(1);
        }
        let half = 3 * hour + IDLE_REST_MS;
        assert_eq!(seats.rested(12 * hour, half - 1, |_| false), vec![0, 3]);
        assert_eq!(
            seats.rested(12 * hour, half, |thread| thread == 1),
            vec![1, 3]
        );
        // Whether its agent loads a session again or not.
        seats.get_mut(1).unwrap().left = true;
        assert_eq!(seats.rested(12 * hour, half, |_| false), vec![0, 3]);
        seats.get_mut(0).unwrap().quiet_since_ms = 0;
        assert_eq!(
            seats.rested(2 * hour, 3 * hour, |_| true),
            vec![3],
            "a seat with no rest yet"
        );
    }

    /// D-06, ADR 0068: a grant names its seat while its process opens the
    /// seat's session and holds it, and not once that process failed to.
    #[test]
    fn a_grant_names_its_seat_only_while_its_process_opens_or_holds_it() {
        let mut seats = seated(&[(1, 0)]);
        let seat = seats.get_mut(0).unwrap();
        seat.grant = Some(7);
        seat.host.state = Some(DeskHostState::Stopped);
        assert_eq!(seats.granted(7), None, "neither opening nor open");
        seats.get_mut(0).unwrap().host.state = Some(DeskHostState::Starting);
        assert_eq!(seats.granted(7), Some(0), "its session start's hooks");
        seats.get_mut(0).unwrap().host.state = Some(DeskHostState::Thinking);
        seats.get_mut(0).unwrap().host.open = true;
        assert_eq!(seats.granted(7), Some(0));
        assert_eq!(seats.granted(8), None);
        seats.get_mut(0).unwrap().release();
        assert_eq!(seats.granted(7), None, "a process let go is refused");
    }
}
