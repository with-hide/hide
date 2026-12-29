//! The doorbell submits one short line through the engine's `agent.prompt` so a
//! pending letter reaches its resting or eligible working agent. The engine has no
//! atomic composer guard: memory facts and the native owner must agree, and
//! an agent with a composer declaration must also read empty before typing.
//! A held draft is released only by a confirmed version's positive empty
//! read (`composer.rs`). Nothing clears or restores the person's input.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Weak};
use std::thread;
use std::time::Duration;

use serde_json::json;

use crate::agent_state::agent_turn::{self, KeysRefused, ScreenUnsettled};
use crate::engine::{Clear, Engine, EngineError, Readiness, Wait};
use crate::model::TurnPhase;
use crate::recover::lock;
use crate::runtime::Runtime;
use crate::runtime::delivery::{Observation, ProjectedTurn};
use crate::runtime::mission_events::SendFailure;

use super::Actor;
use super::ledger::{BELL_ROUND_MS, BELLS, Ledger, Letter, State};
use super::worker::{Client, Effect, Rang, now};

/// How long a recipient works on without a rest, counted from the later of
/// the letter's arrival and the start of its work, before the letter is
/// delivered to it mid-turn (PRD letters-to-busy-agents D-04). A letter sent
/// with `--now` does not wait (D-05).
pub(crate) const MID_TURN_WAIT_MS: u64 = 5 * 60_000;
const WORK_PER_PASS: usize = 8;
const RPC_TIMEOUT: Duration = Duration::from_millis(500);
/// Prompt submission acknowledges ordered PTY writes, including the engine's
/// input-reader boundary. It needs more time than a state read, not a turn wait.
const PROMPT_TIMEOUT: Duration = Duration::from_secs(5);
/// Timeout for `Call::OwedConfirmations`: `owed::take` removes the record on
/// the node as it answers, so a slow connected device link needs the same
/// headroom as a prompt call rather than `RPC_TIMEOUT` (500 ms).
const OWED_RPC_TIMEOUT: Duration = PROMPT_TIMEOUT;
/// Maximum consecutive failed pre-ring (or post-exit) `OwedConfirmations` asks
/// for one handover before the doorbell stops holding and lets the bell ring
/// (or stops retrying for an ended recipient).
const PRE_RING_OWED_FAILURES: u8 = 3;
/// A letter refused between its verdict and the input, or whose bell failed
/// before anything was typed, is tried again in the same pane episode after
/// this long, doubling up to `RETRY_LIMIT_MS`. The refusal or failure can
/// come from a fact the episode does not carry, such as the engine's readiness,
/// the letter itself or the delivery store's answer, so waiting for the
/// episode to move could wait until the letter expires.
pub(crate) const RETRY_FIRST_MS: u64 = 5_000;
pub(crate) const RETRY_LIMIT_MS: u64 = 120_000;
/// How long after a hook pull (`Letter::handed_at_unix_ms`) the doorbell waits
/// before asking `OwedConfirmations` ahead of a retry bell, so a hook still
/// inside its 1.85 s budget finishes confirming or writing its owed record.
pub(crate) const OWED_SETTLE_MS: u64 = RETRY_FIRST_MS;
/// How long a pane whose letters wait on a possible draft rests, with no
/// input hide routed and no change of the engine's status, before the operator is
/// shown that they wait (`docs/delivery.md`, Delivering a held letter now).
pub(crate) const WAITING_MARK_REST_MS: u64 = 120_000;

/// Why a pending letter was not belled. Each is an expected wait, so it goes
/// to the diagnostic log and never to the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// The agent kind is not one whose menus were seen to read `blocked`.
    Kind,
    /// Something can cover the agent's prompt unseen, and the pane's hook has
    /// not said it tells when that happens ([`rings`]): the letter rides the
    /// next prompt.
    CoverUntold,
    /// No positive native session, or the pane now hosts another one.
    Session,
    /// The pane or its device is not observed.
    Absent,
    /// The agent works, and not yet long enough since the letter arrived for
    /// a mid-turn delivery (`MID_TURN_WAIT_MS`).
    Working,
    /// The engine reports a permission or selection menu.
    Blocked,
    /// The agent's session says its last turn waits for the operator to
    /// approve a plan, a menu the engine reads as an ordinary stop.
    AwaitingOperator,
    /// The agent's session can say it waits for the operator, and no read of
    /// it settled that for the engine's current state.
    SessionUnread,
    /// The engine reports a status that is not rest (or none at all).
    Status,
    /// Input hide routed after the last submission and the last start of
    /// work: an unsent draft, a prompt Esc brought back, a recalled input.
    Draft,
    /// Less than the quiet period since the last input or the last change of
    /// status.
    Quiet,
    /// The engine reports the agent not ready for input (`interactive_ready:
    /// false`), or holds it at its blocked prompt while the core's turn,
    /// which a hook that reports the turn working decides, shows no prompt.
    NotReady,
    /// The core's turn for the pass that last observed the pane is not laid
    /// yet: the hook's and the session read's facts of that pass are laid
    /// just after it observes, outside the lock.
    Unprojected,
    /// A bell already typed in this turn names the letter: at rest it named
    /// every waiting letter, and mid-turn the next bell waits until the agent
    /// has taken the letter it was typed for.
    Announced,
    /// The agent works in the turn the letter's own bell opened or went into,
    /// by its session file: that turn's hooks bring the letter.
    InBellTurn,
    /// The engine is still starting the agent it launched (`launch_pending`).
    Launching,
    /// The engine's agent in the pane has another name, kind or native session
    /// than the one the verdict was read for.
    Identity,
    /// The engine's status or state sequence moved after the verdict.
    Moved,
    /// Hide routed input to the pane after the verdict.
    Input,
    /// The letter was confirmed, cancelled, expired or reserved after the
    /// verdict, or the receiver took every status cell a ring was for.
    Letter,
    /// Three reservations consumed and this pane is eligible for another bell.
    Exhausted,
    /// Right before a forced letter's bell, the screen could not be read as
    /// an empty composer: no declaration for the kind, none where it is
    /// declared, as under a menu or a dialog, or a failed or cut read.
    ComposerUnread,
    /// The screen was read and shows no composer where the agent's
    /// declaration puts it: the pane is too narrow for the agent to draw
    /// one, or a menu or a dialog covers it. A draft whose read found no
    /// composer is held for this, not as a draft, and so is a bell whose
    /// read right before typing found none. Only the operator clears it, by
    /// widening the pane or closing what covers the composer; the screen is
    /// read again when it can have changed (a key, a state change, a new
    /// size of the pane).
    ComposerUnreadable,
    /// A `progress` letter, which no bell rings for (`Ledger::rings`): its
    /// recipient waits on no answer of its sender, and it rides the next
    /// handover of its recipient's letters.
    Rides,
    /// The operator's own words wait in the pane's line: they go first, and
    /// the bell at the rest after the turn they start (PRD desk-queue D-13).
    Queued,
    /// The agent moved its conversation to its own background session,
    /// outside its pane (`Runtime::in_background`): what the pane shows is
    /// not its conversation, so nothing is typed there, and the store ends
    /// its letters (with-hide/hide#4066).
    Background,
    /// Waiting to settle an unconfirmed pull's owed confirmation with the
    /// pane's node before ringing a retry bell (bounded by
    /// `PRE_RING_OWED_FAILURES`).
    OwedConfirmations,
    /// The operator stopped the recipient's mission: nothing of Hide's
    /// starts it until the mission goes on (`runtime/mission_halt.rs`).
    Halted,
}

impl Hold {
    /// What an operator reads of a held answer (`AnswerHold`): the holds a
    /// press of `지금 보내기` can lift, and a menu the Conductor itself waits
    /// at; the rest end on their own.
    fn answer_hold(self) -> crate::runtime::missions::AnswerHold {
        use crate::runtime::missions::AnswerHold;
        match self {
            Self::Working => AnswerHold::Working,
            Self::Draft | Self::ComposerUnread => AnswerHold::Typing,
            Self::Quiet => AnswerHold::Recent,
            Self::Blocked | Self::AwaitingOperator => AnswerHold::Approval,
            Self::Halted => AnswerHold::Halted,
            _ => AnswerHold::Other,
        }
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Kind => "kind_not_belled",
            Self::CoverUntold => "cover_untold",
            Self::Session => "session_changed",
            Self::Absent => "pane_unavailable",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::AwaitingOperator => "awaiting_operator",
            Self::SessionUnread => "session_unread",
            Self::Status => "status_not_at_rest",
            Self::Draft => "draft",
            Self::Quiet => "quiet_period",
            Self::NotReady => "not_ready",
            Self::Unprojected => "turn_unprojected",
            Self::Announced => "announced",
            Self::InBellTurn => "in_bell_turn",
            Self::Launching => "launch_pending",
            Self::Identity => "identity_changed",
            Self::Moved => "sequence_moved",
            Self::Input => "input_after_verdict",
            Self::Letter => "letter_changed",
            Self::Exhausted => "attempts_exhausted",
            Self::ComposerUnread => "composer_unconfirmed",
            Self::ComposerUnreadable => "composer_unreadable",
            Self::Rides => "rides_next_handover",
            Self::Queued => "operator_line_first",
            Self::Background => "in_background",
            Self::OwedConfirmations => "owed_confirmations",
            Self::Halted => "mission_halted",
        }
    }
}

/// The adapter declares whether a kind accepts a bell. The verdict still
/// requires a resting or eligible working state, no Hide-routed draft and
/// no native wait; a kind with tool letters is rung only at rest.
/// `docs/delivery.md` records the observed menu states and the residual
/// for input that bypasses Hide.
pub(crate) fn bell_target(kind: &str) -> bool {
    hide_agent_adapter::adapter(kind).is_some_and(|row| row.bell.is_some())
}

/// Whether the bell rings for an agent of `kind` in `pane`, the pane as last
/// observed: a kind the adapter rings, and, where something can cover its
/// prompt unseen (`Bell::covered_unseen`), a pane whose hook tells of it. A
/// pane it does not ring gets its letters with whatever prompt comes next.
pub(crate) fn rings(kind: &str, pane: Option<&Observation>) -> bool {
    hide_agent_adapter::adapter(kind)
        .and_then(|row| row.bell)
        .is_some_and(|bell| {
            !bell.covered_unseen
                || pane
                    .and_then(|pane| pane.projected)
                    .is_some_and(|projected| projected.turn.tells_cover)
        })
}

/// Whether the agent's session read settled the engine's current state (PRD
/// codex-plan-approval-hold D-06, D-07). Not a turn: a state no read settled
/// holds the bell while the row shows what the engine says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Turn {
    /// The agent's session read reports no turns, so it says nothing here.
    NotReported,
    /// The read reports turns, and none read for the current state and
    /// session settled them: a file not found, a failed read, a helper that
    /// predates the field, a state newer than the last read.
    Unread,
    /// A read for the current state and session settled it; what it says
    /// waits is the core's turn (`TurnProjection::operator_wait`).
    Read,
}

/// How long a letter waits while its recipient works: from its arrival, and
/// not at all when it was sent with `--now` (PRD letters-to-busy-agents
/// D-04, D-05).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Patience {
    pub arrived_at_unix_ms: u64,
    pub now: bool,
    /// Sent with `--force` (PRD engine-bundle-1 D-14): the composer read
    /// right before the bell decides instead of the draft and quiet clocks.
    pub forced: bool,
    /// Its recipient waits on its sender's answer (`Ledger::awaited`): a
    /// question or plan approval of the agent's own does not hold it, since
    /// it is the answer.
    pub answers: bool,
}

impl Patience {
    /// The patience of `letter` by its own fields; whether it answers what
    /// its recipient waits on is the runtime's to read
    /// (`Runtime::letter_patience`).
    pub(crate) fn of(letter: &Letter) -> Self {
        Self {
            arrived_at_unix_ms: letter.created_at_unix_ms,
            now: letter.immediate,
            forced: letter.forced,
            answers: false,
        }
    }

    /// Whether a recipient that has worked without a rest since
    /// `working_since` is to be given the letter mid-turn at `now`.
    pub(crate) fn due(self, working_since: u64, now: u64) -> bool {
        self.now
            || now.saturating_sub(working_since.max(self.arrived_at_unix_ms)) >= MID_TURN_WAIT_MS
    }
}

/// Whether a bell can be typed into the pane. Two kinds of fact decide it.
///
/// The turn is the core's (`Observation::projected_turn`, the same answer the
/// row's axes are drawn from): no approval prompt and no question or plan
/// approval of the agent's own waits, and the agent is at rest, or works and
/// has worked without a rest for as long as the letter waits (`Patience`).
///
/// Whether the pane takes input now is apart from the turn, so a row shown
/// at rest is never read as safe to type into: the engine knows the agent's state
/// and does not hold it at its blocked prompt (where `agent.prompt`
/// refuses); for an agent whose read reports turns, a read settled the engine's
/// current state; hide has routed no input for the quiet period and none
/// newer than the last submission and the last start of work (input before
/// either was consumed by it, a menu answer for one); and the pane still
/// hosts the session the letter was written for.
///
/// The words a stopped turn left in its terminal's input, read once per
/// stop for the strip above the conversation box (`runtime/leftover.rs`):
/// first what the terminal may no longer hold as read is let go, then each
/// pane whose stopped turn rests is read off the lock, at most `budget` of
/// them this pass. Returns the engine calls made.
pub(crate) fn leftovers(owner: &Mutex<Runtime>, stop: &AtomicBool, budget: usize) -> usize {
    let due = {
        let mut guard = lock(owner);
        guard.follow_leftovers();
        guard.leftover_reads_due()
    };
    let mut count = 0;
    for read in due.iter().take(budget) {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let Some(engine) = lock(owner).delivery_engine(&read.device_id) else {
            continue;
        };
        let words = super::composer::left(engine.as_ref(), &read.raw_pane_id, &read.kind);
        count += 1;
        lock(owner).note_leftover_read(read, words);
    }
    count
}

/// A forced letter skips the kind's bell declaration, the mid-turn wait, an
/// unsettled session read, the draft and the quiet period: the doorbell reads
/// the composer empty right before it types instead. It still waits for a
/// menu, a question of the agent's own, and a kind that takes letters at its
/// tools while it works, whose next tool hands the letter over.
pub(crate) fn judge(observation: &Observation, patience: Patience, now: u64) -> Result<(), Hold> {
    verdict(observation, Some(patience), now)
}

/// The same verdict for the operator's own words that waited in the pane's
/// line (PRD desk-queue D-02): the agent at rest, asking nothing, its session
/// read settled and no draft in its composer. A letter's other waits are
/// not the operator's: every agent with a session input takes them, not only
/// a kind a bell rings for, never mid-turn, and with no quiet period, since
/// the words are the operator's own and go a few seconds after the turn
/// ends (B4).
pub(crate) fn judge_operator(observation: &Observation) -> Result<(), Hold> {
    verdict(observation, None, 0)
}

/// `letter` is the waiting letter's patience; `None` for the operator's
/// own line.
fn verdict(observation: &Observation, letter: Option<Patience>, now: u64) -> Result<(), Hold> {
    let forced = letter.is_some_and(|patience| patience.forced);
    if observation.telemetry_stale {
        return Err(Hold::Status);
    }
    if letter.is_some() && !forced && !bell_target(&observation.actor.kind) {
        return Err(Hold::Kind);
    }
    if observation.actor.require_native_identity().is_err() {
        return Err(Hold::Session);
    }
    let (projected, phase) = match unheld_turn(observation) {
        Ok(projected) => (projected, projected.phase),
        Err(Hold::AwaitingOperator) if letter.is_some_and(|patience| patience.answers) => {
            answered_turn(observation)?
        }
        Err(hold) => return Err(hold),
    };
    if letter.is_some() && !forced && !rings(&observation.actor.kind, Some(observation)) {
        return Err(Hold::CoverUntold);
    }
    // A turn that waits on work of its own (a background task, children,
    // subagents) leaves the agent's prompt free: it is not working.
    match phase {
        TurnPhase::Resting | TurnPhase::Waiting => {}
        TurnPhase::Working
            if letter.is_some_and(|patience| {
                !super::mailbox::tool_letters(&observation.actor.kind)
                    && (patience.forced || patience.due(projected.working_since(observation), now))
            }) => {}
        TurnPhase::Working => return Err(Hold::Working),
        // `unheld_turn` holds a turn that asks.
        TurnPhase::Asking | TurnPhase::Unknown => return Err(Hold::Status),
    }
    takes_keys(observation)?;
    if observation.turn == Turn::Unread && !forced {
        return Err(Hold::SessionUnread);
    }
    if forced {
        return Ok(());
    }
    if observation.unsent_draft() {
        return Err(Hold::Draft);
    }
    if letter.is_some()
        && (now.saturating_sub(observation.last_input_at_unix_ms) < super::INPUT_QUIET_MS
            || now.saturating_sub(projected.changed_at(observation)) < super::INPUT_QUIET_MS)
    {
        return Err(Hold::Quiet);
    }
    Ok(())
}

/// The core's turn for a pane whose state the engine knows, with no approval
/// prompt and no question or plan approval of the agent's own waiting: the
/// first half of the gate before Hide types into a pane, which the bell and
/// a typed input's composer read share (`typed::composer_readable`).
pub(crate) fn unheld_turn(observation: &Observation) -> Result<&ProjectedTurn, Hold> {
    // The engine confirms the state it reports by its sequence, and names no
    // state of an agent it does not know.
    match agent_turn::screen_unsettled(&observation.status, observation.state_change_seq) {
        Some(ScreenUnsettled::Unconfirmed) => return Err(Hold::Working),
        Some(ScreenUnsettled::Unnamed) => return Err(Hold::Status),
        None => {}
    }
    let projected = observation.projected_turn().ok_or(Hold::Unprojected)?;
    if projected.turn.prompt {
        return Err(Hold::Blocked);
    }
    if projected.turn.operator_wait {
        return Err(Hold::AwaitingOperator);
    }
    Ok(projected)
}

/// The turn of a pane whose agent waits on the answer a letter brings, and
/// where it stands for that letter: the question or plan approval of its
/// own the turn waits on is what the letter answers, so the turn works or
/// rests as its activity says. What would take the typed keys still holds
/// the bell: a prompt on the screen (`unheld_turn` reads it first), the
/// engine's own blocked prompt (`takes_keys`), and a menu over the composer,
/// which the composer read right before typing finds (`Hold::ComposerUnreadable`;
/// docs/delivery/letters-while-working.md, A letter from the agent it waits
/// on).
fn answered_turn(observation: &Observation) -> Result<(&ProjectedTurn, TurnPhase), Hold> {
    let projected = observation.projected_turn().ok_or(Hold::Unprojected)?;
    let phase = match projected.turn.activity {
        crate::agent_state::AgentActivity::Working => TurnPhase::Working,
        crate::agent_state::AgentActivity::Stopped => TurnPhase::Resting,
        crate::agent_state::AgentActivity::Unknown => TurnPhase::Unknown,
    };
    Ok((projected, phase))
}

/// Whether the engine lets keys into a pane whose turn allows typing: the second
/// half of that gate, apart from the turn.
pub(crate) fn takes_keys(observation: &Observation) -> Result<(), Hold> {
    // The last look before keys (D-24): a prompt the turn does not show, or
    // a tool-letter kind's screen the engine reads as work (Grok's plan
    // review), so a turn the core reads as ended is not typed into while the
    // engine says so.
    match agent_turn::keys_refused(
        &observation.status,
        super::mailbox::tool_letters(&observation.actor.kind),
    ) {
        Some(KeysRefused::Prompt) => Err(Hold::NotReady),
        Some(KeysRefused::Working) => Err(Hold::Working),
        None => Ok(()),
    }
}

/// The panes the operator is shown letters and Hide's notices waiting on,
/// with how many of each and why: a pending letter or a status ring waits
/// there only because a draft may stand in the composer (`Hold::Draft`, the
/// doorbell's last reason for it, while the pane still holds that draft) or
/// because the screen shows no composer to read (`Hold::ComposerUnreadable`:
/// the pane is too narrow, or something covers it), and the pane has rested
/// for `WAITING_MARK_REST_MS`. Every other hold resolves itself and shows
/// nothing. A pane is listed only while a bell can still ring for one of
/// them, since Deliver now rings as the doorbell does; the counts are
/// everything held there, which the bell turn brings together, and the
/// reason the first of theirs (`held::HeldFor`). Letters and notices are
/// one reading of the holds (`held::Holds::items`). Memory only, bounded by
/// the open letters and the due rings.
pub(crate) fn letters_waiting(
    ledger: &Ledger,
    holds: &super::held::Holds,
    observations: &HashMap<String, Observation>,
    now: u64,
) -> BTreeMap<String, super::held::Waiting> {
    use super::held::{HeldFor, Waiting};
    if !holds.any_shown() {
        return BTreeMap::new();
    }
    let shown = |hold: Hold| matches!(hold, Hold::Draft | Hold::ComposerUnreadable);
    let mut waiting = BTreeMap::<&str, (Waiting, bool)>::new();
    for item in holds.items(ledger).filter(|item| shown(item.hold)) {
        let pane = item.recipient.pane_id.as_str();
        let Some(observation) = observations.get(pane).filter(|observation| {
            observation.actor.same_identity(item.recipient)
                && (item.hold == Hold::ComposerUnreadable || observation.unsent_draft())
        }) else {
            continue;
        };
        let rest_since = observation
            .last_input_at_unix_ms
            .max(observation.status_changed_at_unix_ms);
        if now.saturating_sub(rest_since) < WAITING_MARK_REST_MS {
            continue;
        }
        let reason = if item.hold == Hold::Draft {
            HeldFor::Draft
        } else {
            HeldFor::Unreadable
        };
        let (shown, ringable) = waiting.entry(pane).or_insert((
            Waiting {
                letters: 0,
                notices: 0,
                reason,
            },
            false,
        ));
        if item.notice {
            shown.notices += 1;
        } else {
            shown.letters += 1;
        }
        shown.reason = shown.reason.min(reason);
        *ringable |= item.ringable;
    }
    waiting
        .into_iter()
        .filter(|(_, (_, ringable))| *ringable)
        .map(|(pane, (shown, _))| (pane.to_owned(), shown))
        .collect()
}

/// One stretch of a pane in which a bell has no reason to be typed again:
/// the core's turn (`agent_state::turn_projection`) and when it last moved,
/// so a turn the hook alone starts or ends is a new episode, plus the native
/// facts a key or a new session moves.
#[derive(Clone, PartialEq, Eq)]
struct Episode {
    working: bool,
    turn_started_at: Option<u64>,
    turn_rested_at: Option<u64>,
    sequence: Option<u64>,
    input: u64,
    session: Option<String>,
}

impl From<&Observation> for Episode {
    fn from(value: &Observation) -> Self {
        let turn = value.projected_turn();
        Self {
            working: turn.is_some_and(ProjectedTurn::working),
            turn_started_at: turn.and_then(|turn| turn.started_at_unix_ms),
            turn_rested_at: turn.and_then(|turn| turn.rested_at_unix_ms),
            sequence: value.state_change_seq,
            input: value.last_input_at_unix_ms,
            session: value.actor.session.clone(),
        }
    }
}

/// A letter's last attempt that did not ring: the pane episode it was made
/// in, and when the letter may be tried again in that same episode.
struct Tried {
    episode: Episode,
    retry_at: u64,
    delay: u64,
    /// The bell failed rather than was refused.
    failed: bool,
    /// The try was a forced letter's, or a mission answer's pressed with
    /// `지금 보내기`: forcing is never held back by an ordinary try's backoff,
    /// and once tried it, and what it falls back to when the input holds
    /// text, wait like any other.
    forced: bool,
    /// The pane's size when the try was held because its composer could not
    /// be read (`Hold::ComposerUnread`, `Hold::ComposerUnreadable`), and
    /// `None` for every other try: a resized pane draws its screen anew, so
    /// the try is made again at once rather than after its backoff.
    unread_at: Option<Option<(u16, u16)>>,
}

impl Tried {
    /// Whether this try still stands for the pane as it is now: the same
    /// episode and, for a screen whose composer could not be read, the same
    /// size.
    fn stands(&self, episode: &Episode, size: Option<(u16, u16)>) -> bool {
        self.episode == *episode && self.unread_at.is_none_or(|at| at == size)
    }
}

/// The size a try held for `hold` records (`Tried::unread_at`).
fn unread_at(hold: Hold, size: Option<(u16, u16)>) -> Option<Option<(u16, u16)>> {
    matches!(hold, Hold::ComposerUnread | Hold::ComposerUnreadable).then_some(size)
}

/// A pane's last bell: the episode it was typed in and the letter it rang
/// for.
struct Rung {
    episode: Episode,
    letter: String,
    /// When it was rung: a bell its agent did not take in the same episode
    /// a round later (`BELL_ROUND_MS`) is announced no more, so the pane is
    /// rung again (B6).
    at: u64,
}

/// What the doorbell keeps between passes. Each map is keyed by a letter or
/// pane of the current pass and pruned to them, so it is bounded by the
/// <=1024 open letters.
#[derive(Default)]
pub(crate) struct Doorbell {
    tried: HashMap<String, Tried>,
    /// The episode each pane was belled in. The bell's own turn moves a pane
    /// at rest, so such a pane is not belled again until it has. A bell typed
    /// into a working pane moves nothing, so that pane is belled again, for a
    /// later letter, once the letter it rang for has left `pending`.
    rung: HashMap<String, Rung>,
    /// The panes whose last bell try the screen held, with the recipient it
    /// was tried for and the hold: text in the composer (`Hold::Draft`) or no
    /// composer on the screen (`Hold::ComposerUnreadable`). One bell names
    /// every letter waiting there, so each letter of that recipient that
    /// waits behind the tried one is held for the same, also while the tried
    /// one sits out its backoff, and its sender is told as the tried one's is
    /// (`runtime/held_letters.rs`). Pruned to the pending letters of that
    /// same recipient.
    screen_held: HashMap<String, (Actor, Hold)>,
    /// Why each letter waits, logged once per change.
    held: HashMap<String, Hold>,
    /// The composer reads made for panes held on a possible draft.
    composer: super::composer::Reader,
    /// The operator's answers to a mission's decision, by mission: the last
    /// attempt that did not type, and why each waits, logged once per
    /// change. Bounded by the open missions.
    answer_tried: HashMap<String, Tried>,
    answer_held: HashMap<String, Hold>,
    /// Typed input awaiting its record (`typed.rs`): when each notice or
    /// typing that did not go through may be tried again, keyed by the work
    /// it is for. Bounded by the current work.
    input_retry: HashMap<String, u64>,
    /// Why each brief waits to be typed again, logged once per change.
    input_held: HashMap<String, &'static str>,
    /// Each unconfirmed brief's last composer read: the typing and the
    /// pane's last input it was read at, and when it may be read again.
    input_read: HashMap<String, ((u8, u64), u64)>,
    /// Letters a hook handed over and did not confirm, by id, until their
    /// pane's node was asked for what its hooks owe (`settle_owed`).
    owed: HashMap<String, OwedWait>,
    /// Per-device backoff and consecutive failure count for transient
    /// `OwedConfirmations` failures, so one slow or unreachable device costs
    /// at most one ask per pass and never stalls other machines' bells.
    owed_device: HashMap<String, DeviceOwedWait>,
    /// What a pane's node handed over that the store has not taken yet, by
    /// pane: the node forgot it as it handed it over, so it is submitted
    /// again rather than asked for again.
    owed_taken: HashMap<String, (Actor, hide_agent_hooks::owed::Owed)>,
    /// Each status ring that did not type, by recipient, until the pane's
    /// episode moves or its retry time comes. Bounded by the receivers with a
    /// subject they were never rung for.
    status_tried: HashMap<String, Tried>,
    /// Why each status ring waits, by recipient, logged once per change,
    /// with since when and the cells it is for, which the pass publishes
    /// beside the letters' holds. Bounded as `status_tried` is.
    status_held: HashMap<String, super::held::NoticeHold>,
    /// The holds last handed to the runtime (`Runtime::publish_delivery_holds`),
    /// against which a pass checks whether they moved.
    published: super::held::Holds,
}

/// A pulled letter's ask of its pane's node.
#[derive(Default)]
struct OwedWait {
    /// When an ask that did not get through may be made again, and its
    /// last delay.
    retry_at: u64,
    delay: u64,
    /// When its pane's state had last moved as its node answered: it is
    /// asked about again only in a state that moved after that, once per
    /// move, since a hook of a later turn can keep what it missed then.
    answered_in: Option<u64>,
    /// The `handed_at_unix_ms` (0 when absent on a legacy record) whose
    /// handover was already checked cleanly against `OwedConfirmations`
    /// after the hook settled, so a retry bell does not re-ask for the same
    /// pull.
    answered_handover: Option<u64>,
    /// The `handed_at_unix_ms` whose bounded pre-ring / post-exit failure
    /// counter `pre_ring_failures` applies to.
    pre_ring_handover: Option<u64>,
    /// Consecutive transient `OwedConfirmations` failures for
    /// `pre_ring_handover`; once this reaches `PRE_RING_OWED_FAILURES`, the
    /// doorbell stops holding the bell so a broken link never silences a pane.
    pre_ring_failures: u8,
    /// Its pane's node refused the ask, as a node that does not know it
    /// does: it would refuse it again, so the letter is not asked about.
    refused: bool,
}

/// Per-device transient backoff for `Call::OwedConfirmations`.
#[derive(Default)]
struct DeviceOwedWait {
    retry_at: u64,
    delay: u64,
    failures: u8,
}

/// Outcome of one `Call::OwedConfirmations` ask to a pane's node.
enum OwedAsk {
    /// The store confirmed at least one letter from the owed record.
    Confirmed,
    /// The node handed over an owed record, queued in `owed_taken` until the
    /// store accepts it.
    Queued,
    /// The node answered with nothing owed (or nothing matching this session).
    Empty,
    /// The node refused the ask (e.g., an older node that does not know it).
    Refused,
    /// Transient link or node failure; backed off for retry.
    Failed,
}

/// Whether the doorbell may ring a pane after checking any pulled letters'
/// owed confirmations.
enum PreRingOwed {
    Clear,
    Wait,
}

fn has_unconfirmed_pull(letter: &Letter) -> bool {
    letter.state == State::Pending
        && (letter.handed || letter.handed_at_unix_ms.is_some() || letter.tool_handovers > 0)
}

/// Whether a letter whose recipient already ended (`State::NoRecipient`) had an
/// unconfirmed pull recently enough that its pane's node may still hold an owed
/// confirmation for it (`OWED_KEPT_MS`).
fn has_unconfirmed_ended_pull(letter: &Letter, now: u64) -> bool {
    letter.state == State::NoRecipient
        && !letter.intake_confirmed()
        && (letter.handed || letter.handed_at_unix_ms.is_some() || letter.tool_handovers > 0)
        && now
            < letter
                .finished_at_unix_ms
                .or(letter.handed_at_unix_ms)
                .unwrap_or(now)
                .saturating_add(hide_agent_hooks::delivery::OWED_KEPT_MS)
}

/// How one attempt ended without failing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// The line was sent whole, by this route.
    Rung(super::typed::SendRoute),
    Held(Hold),
    Stopped,
}

#[allow(clippy::disallowed_methods)] // a production wait, not test code
pub(crate) fn run(
    doorbell: &mut Doorbell,
    runtime: &Weak<Mutex<Runtime>>,
    client: &Client,
    stop: &AtomicBool,
) {
    while !stop.load(Ordering::Acquire) {
        let Some(owner) = runtime.upgrade() else {
            break;
        };
        doorbell.pass(&owner, client, stop, now());
        drop(owner);
        thread::sleep(Duration::from_millis(250));
    }
}

impl Doorbell {
    /// Queries `link` for `raw_pane_id`'s owed confirmations and updates
    /// `self.owed`, `self.owed_device`, `failed_devices`, and
    /// `self.owed_taken` for every `(id, handed_at)` in `due`.
    #[expect(
        clippy::too_many_arguments,
        reason = "shared RPC and backoff helper for settle_owed and pre-ring owed check"
    )]
    fn ask_owed(
        &mut self,
        client: &Client,
        recipient: &Actor,
        raw_pane_id: &str,
        link: &dyn crate::node_access::NodeLink,
        due: &[(String, u64)],
        observed_moved: Option<u64>,
        failed_devices: &mut HashSet<String>,
        now: u64,
    ) -> OwedAsk {
        let ids: Vec<&str> = due.iter().map(|(id, _)| id.as_str()).collect();
        let answer = crate::node_access::call_as::<Option<hide_agent_hooks::owed::Owed>>(
            link,
            hide_node_link::protocol::Call::OwedConfirmations {
                pane: raw_pane_id.to_owned(),
            },
            OWED_RPC_TIMEOUT,
        );
        let owed = match answer {
            Ok(owed) => owed,
            Err(error) => {
                // Only an ask that did not get through is made again: a node
                // that refused it would refuse it again.
                let refused = matches!(error, hide_node_link::LinkError::Refused(_));
                for (id, handed_at) in due {
                    let wait = self.owed.entry(id.clone()).or_default();
                    if refused {
                        wait.refused = true;
                    } else {
                        wait.delay = if wait.delay == 0 {
                            RETRY_FIRST_MS
                        } else {
                            wait.delay.saturating_mul(2).min(RETRY_LIMIT_MS)
                        };
                        wait.retry_at = now.saturating_add(wait.delay);
                        if wait.pre_ring_handover != Some(*handed_at) {
                            wait.pre_ring_handover = Some(*handed_at);
                            wait.pre_ring_failures = 0;
                        }
                        wait.pre_ring_failures = wait.pre_ring_failures.saturating_add(1);
                    }
                }
                if !refused {
                    let device = self
                        .owed_device
                        .entry(recipient.device_id.clone())
                        .or_default();
                    device.delay = if device.delay == 0 {
                        RETRY_FIRST_MS
                    } else {
                        device.delay.saturating_mul(2).min(RETRY_LIMIT_MS)
                    };
                    device.retry_at = now.saturating_add(device.delay);
                    device.failures = device.failures.saturating_add(1);
                    failed_devices.insert(recipient.device_id.clone());
                }
                crate::diagnostic!(json!({"component":"delivery",
                    "kind": if refused { "delivery.owed_ask_refused" } else { "delivery.owed_ask_failed" },
                    "pane_id":recipient.pane_id,"device_id":recipient.device_id,
                    "letters":ids,"reason":crate::node_access::link_failure_code(&error)}));
                return if refused {
                    OwedAsk::Refused
                } else {
                    OwedAsk::Failed
                };
            }
        };
        self.owed_device.remove(&recipient.device_id);
        crate::diagnostic!(json!({"component":"delivery","kind":"delivery.owed_asked",
            "pane_id":recipient.pane_id,"device_id":recipient.device_id,"letters":ids,
            "owed":owed.as_ref().map_or(0, |owed| owed.ids.len())}));
        let mark_answered = |this: &mut Self, record_handover: bool| {
            for (id, handed_at) in due {
                let wait = this.owed.entry(id.clone()).or_default();
                wait.delay = 0;
                wait.retry_at = 0;
                wait.pre_ring_failures = 0;
                if let Some(moved) = observed_moved {
                    wait.answered_in = Some(moved);
                }
                if record_handover {
                    wait.answered_handover = Some(*handed_at);
                }
            }
        };
        let Some(owed) = owed else {
            mark_answered(self, true);
            return OwedAsk::Empty;
        };
        match submit_owed(client, recipient, &owed) {
            Some(taken) if taken > 0 => {
                mark_answered(self, true);
                OwedAsk::Confirmed
            }
            Some(_) => {
                mark_answered(self, true);
                OwedAsk::Empty
            }
            None => {
                mark_answered(self, false);
                self.owed_taken
                    .insert(recipient.pane_id.clone(), (recipient.clone(), owed));
                OwedAsk::Queued
            }
        }
    }

    fn pre_ring_exhausted(&self, device_id: &str, id: &str, handed_at: u64) -> bool {
        self.owed_device
            .get(device_id)
            .is_some_and(|device| device.failures >= PRE_RING_OWED_FAILURES)
            || self.owed.get(id).is_some_and(|wait| {
                wait.pre_ring_handover == Some(handed_at)
                    && wait.pre_ring_failures >= PRE_RING_OWED_FAILURES
            })
    }

    /// Before ringing `recipient`, ensures any letter previously pulled for
    /// `recipient` has been checked against `Call::OwedConfirmations` once its
    /// hook budget (`OWED_SETTLE_MS`) has passed, so a hook that printed a
    /// letter and missed `LetterConfirm` (or a Hide restart right after pull)
    /// confirms it instead of ringing a second time. Bounded to
    /// `PRE_RING_OWED_FAILURES` failed asks per handover or device so a slow
    /// or broken device link never silences the pane forever, and skips a
    /// device that already failed an ask in this pass.
    #[expect(
        clippy::too_many_arguments,
        reason = "checks pre-ring owed state with pass-scoped failed_devices and work counter"
    )]
    fn settle_owed_before_ring(
        &mut self,
        owner: &Mutex<Runtime>,
        client: &Client,
        ledger: &Ledger,
        recipient: &Actor,
        failed_devices: &mut HashSet<String>,
        now: u64,
        count: &mut usize,
    ) -> PreRingOwed {
        let due: Vec<(String, u64)> = ledger
            .letters
            .iter()
            .filter(|letter| {
                letter.recipient.same_identity(recipient) && has_unconfirmed_pull(letter)
            })
            .filter_map(|letter| {
                let handed_at = letter.handed_at_unix_ms.unwrap_or_default();
                let wait = self.owed.get(&letter.id);
                if wait
                    .is_some_and(|wait| wait.refused || wait.answered_handover == Some(handed_at))
                    || self.pre_ring_exhausted(&recipient.device_id, &letter.id, handed_at)
                {
                    return None;
                }
                Some((letter.id.clone(), handed_at))
            })
            .collect();
        if due.is_empty() {
            return PreRingOwed::Clear;
        }
        if self.owed_taken.contains_key(&recipient.pane_id) {
            return PreRingOwed::Wait;
        }
        if due
            .iter()
            .any(|(_, handed_at)| now < handed_at.saturating_add(OWED_SETTLE_MS))
        {
            return PreRingOwed::Wait;
        }
        if failed_devices.contains(&recipient.device_id)
            || self
                .owed_device
                .get(&recipient.device_id)
                .is_some_and(|device| now < device.retry_at)
            || due
                .iter()
                .any(|(id, _)| self.owed.get(id).is_some_and(|wait| now < wait.retry_at))
        {
            return PreRingOwed::Wait;
        }
        let Some((observed, link)) = lock(owner).delivery_owed_source(recipient) else {
            return PreRingOwed::Clear;
        };
        *count += 1;
        match self.ask_owed(
            client,
            recipient,
            &observed.raw_pane_id,
            link.as_ref(),
            &due,
            None,
            failed_devices,
            now,
        ) {
            OwedAsk::Empty | OwedAsk::Refused => PreRingOwed::Clear,
            OwedAsk::Failed
                if due.iter().all(|(id, handed_at)| {
                    self.pre_ring_exhausted(&recipient.device_id, id, *handed_at)
                }) =>
            {
                PreRingOwed::Clear
            }
            OwedAsk::Confirmed | OwedAsk::Queued | OwedAsk::Failed => PreRingOwed::Wait,
        }
    }

    /// Asks the node of a pane's machine for the confirmations its hooks
    /// could not send in time (`hide_agent_hooks::owed`), and takes in the
    /// letters it hands over (`Effect::Owed`). Only a pane with a letter a
    /// hook pulled unconfirmed, at its prompt, tool, or turn end, is asked
    /// when it rests (the bell's rest: a turn the core does not know is not
    /// one) in a state that moved after the pull
    /// (`Letter::handed_at_unix_ms`), or once after its recipient ended
    /// `no_recipient` while no other live agent occupies the pane: the hook
    /// that pulled the letter ended before that, so whatever it kept is there.
    /// A node that answered is asked about the letter again once per later
    /// move of that state, not within it. An ask that did not get through is
    /// made again after the bell's retry delay, backed off per device so a
    /// slow device costs at most one ask per pass; one the node refused, as a
    /// node that does not know it does, is not. What the node handed over is
    /// submitted until the store takes it. The ask runs off the lock. Returns
    /// how many nodes were asked, which count toward the pass's work, and
    /// whether a letter was taken in.
    fn settle_owed(
        &mut self,
        owner: &Mutex<Runtime>,
        client: &Client,
        stop: &AtomicBool,
        ledger: &Ledger,
        failed_devices: &mut HashSet<String>,
        now: u64,
    ) -> (usize, bool) {
        let pulled: Vec<_> = ledger
            .letters
            .iter()
            .filter(|letter| {
                has_unconfirmed_pull(letter) || has_unconfirmed_ended_pull(letter, now)
            })
            .collect();
        self.owed
            .retain(|id, _| pulled.iter().any(|letter| letter.id == *id));
        self.owed_device.retain(|device, _| {
            pulled
                .iter()
                .any(|letter| letter.recipient.device_id == *device)
        });
        self.owed_taken.retain(|pane, _| {
            pulled
                .iter()
                .any(|letter| letter.recipient.pane_id == *pane)
        });
        let mut confirmed = false;
        let kept: Vec<_> = self.owed_taken.keys().cloned().collect();
        for pane in kept {
            let Some((recipient, owed)) = self.owed_taken.remove(&pane) else {
                continue;
            };
            match submit_owed(client, &recipient, &owed) {
                Some(taken) => confirmed |= taken > 0,
                None => {
                    self.owed_taken.insert(pane, (recipient, owed));
                }
            }
        }
        // Each recipient's letters that may be asked about now, picked
        // before the lock is taken.
        let mut due_by_recipient = Vec::<(&Actor, Vec<&Letter>)>::new();
        for &letter in &pulled {
            let wait = self.owed.entry(letter.id.clone()).or_default();
            if wait.refused
                || now < wait.retry_at
                || self.owed_taken.contains_key(&letter.recipient.pane_id)
            {
                continue;
            }
            match due_by_recipient
                .iter_mut()
                .find(|(recipient, _)| recipient.same_identity(&letter.recipient))
            {
                Some((_, letters)) => letters.push(letter),
                None => due_by_recipient.push((&letter.recipient, vec![letter])),
            }
        }
        let mut asked = 0;
        for (recipient, letters) in due_by_recipient {
            if stop.load(Ordering::Acquire) || asked >= WORK_PER_PASS {
                break;
            }
            if failed_devices.contains(&recipient.device_id)
                || self
                    .owed_device
                    .get(&recipient.device_id)
                    .is_some_and(|device| now < device.retry_at)
            {
                continue;
            }
            let has_pending = letters.iter().any(|letter| letter.state == State::Pending);
            if has_pending {
                let Some((observed, link)) = lock(owner).delivery_owed_source(recipient) else {
                    continue;
                };
                if !observed.projected_turn().is_some_and(|projected| {
                    matches!(projected.phase, TurnPhase::Resting | TurnPhase::Waiting)
                }) {
                    continue;
                }
                let due: Vec<(String, u64)> = letters
                    .iter()
                    .filter(|letter| letter.state == State::Pending)
                    .filter_map(|letter| {
                        let moved = observed.status_changed_at_unix_ms;
                        let handed_at = letter.handed_at_unix_ms.unwrap_or_default();
                        (moved > handed_at
                            && self
                                .owed
                                .get(&letter.id)
                                .and_then(|wait| wait.answered_in)
                                .is_none_or(|answered| moved > answered))
                        .then(|| (letter.id.clone(), handed_at))
                    })
                    .collect();
                if due.is_empty() {
                    continue;
                }
                asked += 1;
                if matches!(
                    self.ask_owed(
                        client,
                        recipient,
                        &observed.raw_pane_id,
                        link.as_ref(),
                        &due,
                        Some(observed.status_changed_at_unix_ms),
                        failed_devices,
                        now,
                    ),
                    OwedAsk::Confirmed
                ) {
                    confirmed = true;
                }
            } else {
                let due: Vec<(String, u64)> = letters
                    .iter()
                    .filter_map(|letter| {
                        let handed_at = letter.handed_at_unix_ms.unwrap_or_default();
                        if now < handed_at.saturating_add(OWED_SETTLE_MS) {
                            return None;
                        }
                        if self
                            .owed
                            .get(&letter.id)
                            .is_some_and(|wait| wait.answered_handover == Some(handed_at))
                            || self.pre_ring_exhausted(&recipient.device_id, &letter.id, handed_at)
                        {
                            return None;
                        }
                        Some((letter.id.clone(), handed_at))
                    })
                    .collect();
                if due.is_empty() {
                    continue;
                }
                let Some((raw_pane_id, link)) = lock(owner).delivery_owed_link_for_ended(recipient)
                else {
                    continue;
                };
                asked += 1;
                if matches!(
                    self.ask_owed(
                        client,
                        recipient,
                        &raw_pane_id,
                        link.as_ref(),
                        &due,
                        None,
                        failed_devices,
                        now,
                    ),
                    OwedAsk::Confirmed
                ) {
                    confirmed = true;
                }
            }
        }
        (asked, confirmed)
    }

    /// One look at every pane with a pending letter, at most
    /// `WORK_PER_PASS` of which reach the engine. The verdict is memory only;
    /// the engine calls, the reservation and the input run off the lock.
    pub(crate) fn pass(
        &mut self,
        owner: &Mutex<Runtime>,
        client: &Client,
        stop: &AtomicBool,
        now: u64,
    ) {
        // The strips over the conversation boxes owe nothing to the letters:
        // read before a pass that ends early on its ledger.
        let strips = leftovers(owner, stop, WORK_PER_PASS);
        let Some(ledger) = lock(owner).delivery_state().ok() else {
            return;
        };
        // A letter its pane's node owes a confirmation of is taken in before
        // any bell is judged: the next pass rings from the ledger it left.
        let mut failed_devices = HashSet::new();
        let (asked, confirmed) =
            self.settle_owed(owner, client, stop, &ledger, &mut failed_devices, now);
        if confirmed {
            return;
        }
        let mut targets = HashSet::new();
        let pending: Vec<_> = ledger
            .letters
            .iter()
            .filter(|letter| letter.state == State::Pending)
            .collect();
        end_interrupted(client, &pending);
        let ids: HashSet<_> = pending.iter().map(|letter| letter.id.as_str()).collect();
        self.forget(&ids);
        self.rung.retain(|pane, _| {
            pending
                .iter()
                .any(|letter| &letter.recipient.pane_id == pane)
        });
        // Kept only while a pending letter waits for that same recipient: a
        // pane whose agent changed starts over.
        self.screen_held.retain(|pane, (actor, _)| {
            pending.iter().any(|letter| {
                &letter.recipient.pane_id == pane && letter.recipient.same_identity(actor)
            })
        });
        let answers = lock(owner).mission_answers_due();
        // Hide's own notices due a bell: read here so a receiver held on a
        // possible draft keeps its composer read, as a letter's does.
        let rings = lock(owner).status_rings_due();
        // The operator's own waiting words go first at a rest, before any
        // letter is judged (PRD desk-queue D-13): a pane whose line waits
        // holds its letters (`Hold::Queued`).
        let line_drafts = lock(owner).send_queued_lines(now);
        // A Conductor's pane keeps its composer read as a recipient's does,
        // so a draft that did not read empty is not read again every pass;
        // so does a pane whose waiting line a draft holds, and a status
        // ring's receiver.
        self.composer.retain(|pane| {
            pending
                .iter()
                .any(|letter| letter.recipient.pane_id == pane)
                || answers.iter().any(|work| work.conductor.pane_id == pane)
                || line_drafts.iter().any(|actor| actor.pane_id == pane)
                || rings.iter().any(|ring| ring.actor.pane_id == pane)
        });
        let mut count = asked + strips;
        // A draft that holds the operator's line is read as a letter's is,
        // and the next pass sends the line once it reads empty.
        for actor in &line_drafts {
            if stop.load(Ordering::Acquire) || count >= WORK_PER_PASS {
                break;
            }
            let release = self.composer.release(owner, actor, now);
            count += usize::from(release.read);
        }
        // What each pane read for its draft this pass is held for: a draft,
        // or a screen that shows no composer.
        let mut drafts = HashMap::<String, Hold>::new();
        for &letter in &pending {
            if stop.load(Ordering::Acquire) || count >= WORK_PER_PASS {
                break;
            }
            // A bell left on its way was ended above, or could not be:
            // either way this pass's snapshot has no failure to read the
            // composer by, so the next pass rings the letter as it is now.
            if letter.bell_in_flight() {
                continue;
            }
            let pane = &letter.recipient.pane_id;
            // A letter that rings for none is counted among the letters
            // another bell names, never rung (`Hold::Rides`).
            let verdict = lock(owner).delivery_letter_verdict(letter, now);
            let (observed, answers) = match verdict {
                Ok(judged) => judged,
                Err(reason) => {
                    if reason == Hold::Absent {
                        self.link_lost(&letter.id);
                    }
                    // A draft the screen shows empty is released here, and
                    // the next pass rings with every guard; a screen with no
                    // composer on it holds the pane's letters for that.
                    let reason = if reason == Hold::Draft {
                        match drafts.get(pane) {
                            Some(&held) => held,
                            None => {
                                targets.insert(pane.clone());
                                let held =
                                    self.draft_hold(owner, &letter.recipient, now, &mut count);
                                drafts.insert(pane.clone(), held);
                                held
                            }
                        }
                    } else {
                        reason
                    };
                    self.hold(&letter.id, pane, reason);
                    continue;
                }
            };
            if letter.attempts() >= BELLS {
                // A live agent that took none of three bells is woken again a
                // round later (B6): the store gives the letter three more,
                // which the next pass rings through every guard a bell has.
                if letter.bell_round_due(now) {
                    bell_round(client, letter);
                }
                self.hold(&letter.id, pane, Hold::Exhausted);
                continue;
            }
            // Exhausted letters still expose a hold, but must not claim the
            // recipient's one bell slot ahead of a newer pending letter.
            if !targets.insert(pane.clone()) {
                // Behind the letter the pane's bell is tried for: the screen
                // that held that bell holds this letter too.
                let behind = self
                    .screen_held
                    .get(pane)
                    .filter(|(actor, _)| actor.same_identity(&letter.recipient))
                    .map(|(_, hold)| *hold);
                if let Some(hold) = behind {
                    self.hold(&letter.id, pane, hold);
                } else if matches!(
                    self.held.get(&letter.id),
                    Some(Hold::Draft | Hold::ComposerUnreadable)
                ) {
                    self.held.remove(&letter.id);
                }
                continue;
            }
            // The bell is worded in the operator's language, read with the
            // engine from what the runtime already holds.
            let Some((engine, language, size)) = ({
                let guard = lock(owner);
                guard
                    .delivery_engine(&letter.recipient.device_id)
                    .map(|engine| {
                        (
                            engine,
                            guard.interface_language(),
                            guard.delivery_pane_size(pane),
                        )
                    })
            }) else {
                self.link_lost(&letter.id);
                self.hold(&letter.id, pane, Hold::Absent);
                continue;
            };
            let episode = Episode::from(&observed);
            // A pane already rung in this turn: at rest the bell it was typed
            // names every waiting letter, and mid-turn the next is rung once
            // the agent has taken the last one.
            if self.rung.get(pane).is_some_and(|rung| {
                rung.episode == episode
                    && now.saturating_sub(rung.at) < BELL_ROUND_MS
                    && (!episode.working || ids.contains(rung.letter.as_str()))
            }) {
                self.hold(&letter.id, pane, Hold::Announced);
                continue;
            }
            let delay = match self.tried.get(&letter.id) {
                // Still held by its last reason, which stays logged. A letter
                // forced since that try does not wait out its backoff.
                Some(last)
                    if last.stands(&episode, size)
                        && now < last.retry_at
                        && !(letter.forced && !last.forced) =>
                {
                    continue;
                }
                Some(last) if last.stands(&episode, size) => {
                    last.delay.saturating_mul(2).min(RETRY_LIMIT_MS)
                }
                _ => RETRY_FIRST_MS,
            };
            if matches!(
                self.settle_owed_before_ring(
                    owner,
                    client,
                    &ledger,
                    &letter.recipient,
                    &mut failed_devices,
                    now,
                    &mut count,
                ),
                PreRingOwed::Wait
            ) {
                self.hold(&letter.id, pane, Hold::OwedConfirmations);
                continue;
            }
            count += 1;
            let others = pending
                .iter()
                .filter(|other| {
                    other.id != letter.id && other.recipient.same_identity(&letter.recipient)
                })
                .count();
            let sender = bell_sender(owner, &ledger, letter);
            let line = bell_line(&sender, letter, others, language);
            // The writer as the lineage names it, which the line never shows.
            let writer = crate::labels::input::Letter {
                from: crate::coordination::wire_name(&ledger, &letter.sender),
                kind: letter.kind.clone(),
                operator: letter.sender.operator_owned(),
                answer: answers,
            };
            match deliver(
                owner,
                client,
                engine.as_ref(),
                letter,
                &observed,
                (&line, &sender, writer),
                stop,
            ) {
                Ok(Outcome::Rung(route)) => {
                    self.held.remove(&letter.id);
                    self.tried.remove(&letter.id);
                    self.screen_held.remove(pane);
                    self.rung.insert(
                        pane.clone(),
                        Rung {
                            episode,
                            letter: letter.id.clone(),
                            at: now,
                        },
                    );
                    record(client, &letter.id, &observed, Rang::Sent(route));
                }
                Ok(Outcome::Held(reason)) => {
                    self.hold(&letter.id, pane, reason);
                    if matches!(reason, Hold::Draft | Hold::ComposerUnreadable) {
                        self.screen_held
                            .insert(pane.clone(), (letter.recipient.clone(), reason));
                    } else {
                        self.screen_held.remove(pane);
                    }
                    self.tried.insert(
                        letter.id.clone(),
                        Tried {
                            episode,
                            retry_at: now.saturating_add(delay),
                            delay,
                            failed: false,
                            forced: letter.forced,
                            unread_at: unread_at(reason, size),
                        },
                    );
                }
                Ok(Outcome::Stopped) => break,
                Err(failure) => {
                    let (code, typed) = match failure {
                        SendFailure::NotTyped(code) => (code, false),
                        SendFailure::MaybeTyped(code) => (code, true),
                    };
                    crate::diagnostic!(json!({"component":"delivery","kind":"doorbell.failed",
                        "letter_id":letter.id,"pane_id":pane,"code":code,"maybe_typed":typed}));
                    self.screen_held.remove(pane);
                    record(
                        client,
                        &letter.id,
                        &observed,
                        Rang::Failed {
                            code,
                            maybe_typed: typed,
                        },
                    );
                    // A failure before the prompt typed nothing, and a pane
                    // at rest has no reason to move, so it is tried again on
                    // the timer (with-hide/hide-private#307). One after it
                    // may have typed the bell: the agent's own record takes
                    // the letter within the record wait it gives any typed
                    // input (`typed::RECORD_WAIT_MS`), and the try after it
                    // reads the composer for the line first (`deliver`), so
                    // a resting pane that never moves neither waits for the
                    // deadline nor is typed into twice (with-hide/hide#2180).
                    // Each try spends one of the letter's three bells.
                    let retry_at = now.saturating_add(if typed {
                        super::typed::RECORD_WAIT_MS
                    } else {
                        delay
                    });
                    self.tried.insert(
                        letter.id.clone(),
                        Tried {
                            episode,
                            retry_at,
                            delay,
                            failed: true,
                            forced: letter.forced,
                            unread_at: None,
                        },
                    );
                }
            }
        }
        self.answers(owner, answers, stop, now, &mut count);
        self.inputs(owner, stop, now, &mut count);
        self.status_rings(owner, rings, stop, now, &mut count);
        if count < WORK_PER_PASS && !stop.load(Ordering::Acquire) {
            self.composer.check(owner, now);
        }
        // Each part of the holds is copied, outside the lock, only when it
        // moved since the last publish; an unchanged pass hands over nothing.
        let mut moved = super::held::HoldsMoved::default();
        if self.letters_moved() {
            self.published.letters = self
                .held
                .iter()
                .map(|(id, hold)| (id.clone(), *hold))
                .collect();
            moved.letters = Some(self.published.letters.clone());
        }
        if self.notices_moved() {
            self.published.notices = self
                .status_held
                .iter()
                .map(|(recipient, held)| (recipient.clone(), held.clone()))
                .collect();
            moved.notices = Some(self.published.notices.clone());
        }
        let mut guard = lock(owner);
        guard.publish_delivery_holds(moved, now);
    }

    /// Whether the letters' holds differ from the last ones published,
    /// compared in place with no copy: bounded by the open letters.
    fn letters_moved(&self) -> bool {
        let published = &self.published.letters;
        self.held.len() != published.len()
            || self
                .held
                .iter()
                .any(|(id, hold)| published.get(id) != Some(hold))
    }

    /// `letters_moved` for the rings' holds, bounded by the due rings.
    fn notices_moved(&self) -> bool {
        let published = &self.published.notices;
        self.status_held.len() != published.len()
            || self
                .status_held
                .iter()
                .any(|(recipient, held)| published.get(recipient) != Some(held))
    }

    /// Types the operator's answers to a mission's decision into its
    /// Conductor's conversation as the operator's own input (PRD
    /// mission-plan-visibility B26, B28), under the verdict a letter's bell
    /// waits for: at rest, or mid-turn once it has worked as long as a
    /// letter waits, never over a draft, a menu or a question of its own.
    /// A draft is read and released, and the composer read right before
    /// typing, as for a letter (`composer::Reader::release`, `clear_to_type`).
    fn answers(
        &mut self,
        owner: &Mutex<Runtime>,
        due: Vec<crate::runtime::mission_events::AnswerWork>,
        stop: &AtomicBool,
        now: u64,
        count: &mut usize,
    ) {
        self.answer_tried
            .retain(|mission, _| due.iter().any(|work| &work.mission == mission));
        self.answer_held
            .retain(|mission, _| due.iter().any(|work| &work.mission == mission));
        for work in due {
            if stop.load(Ordering::Acquire) || *count >= WORK_PER_PASS {
                break;
            }
            let verdict = lock(owner).mission_answer_verdict(&work, now);
            let observed = match verdict {
                Ok(observed) => observed,
                Err(reason) => {
                    let reason = if reason == Hold::Draft {
                        self.draft_hold(owner, &work.conductor, now, count)
                    } else {
                        reason
                    };
                    self.answer_hold(owner, &work, reason);
                    continue;
                }
            };
            let Some((engine, size)) = ({
                let guard = lock(owner);
                guard
                    .delivery_engine(&work.conductor.device_id)
                    .map(|engine| (engine, guard.delivery_pane_size(&work.conductor.pane_id)))
            }) else {
                self.answer_hold(owner, &work, Hold::Absent);
                continue;
            };
            let episode = Episode::from(&observed);
            if self.answer_tried.get(&work.mission).is_some_and(|last| {
                last.stands(&episode, size) && now < last.retry_at && !(work.forced && !last.forced)
            }) {
                continue;
            }
            *count += 1;
            match type_answer(owner, engine.as_ref(), &work, &observed, stop) {
                Ok(Outcome::Rung(_)) => {
                    self.answer_tried.remove(&work.mission);
                    self.answer_held.remove(&work.mission);
                    lock(owner).mission_answer_sent(&work.mission, work.key, Ok(()));
                }
                Ok(Outcome::Held(reason)) => {
                    if work.forced
                        && matches!(reason, Hold::ComposerUnread | Hold::ComposerUnreadable)
                    {
                        lock(owner).mission_answer_unforced(&work.mission);
                    }
                    self.answer_hold(owner, &work, reason);
                    self.answer_tried.insert(
                        work.mission.clone(),
                        Tried {
                            episode,
                            retry_at: now.saturating_add(RETRY_FIRST_MS),
                            delay: RETRY_FIRST_MS,
                            failed: false,
                            forced: work.forced,
                            unread_at: unread_at(reason, size),
                        },
                    );
                }
                Ok(Outcome::Stopped) => break,
                Err(failure) => {
                    // Nothing types it again on its own: a failure before the
                    // prompt goes back to the operator, one after it may
                    // already be in the conversation (B26, B28).
                    lock(owner).mission_answer_sent(&work.mission, work.key, Err(failure));
                }
            }
        }
    }

    /// Rings each resting receiver of a status cell about a subject it has
    /// never seen, once (PRD letters-missions-simplify D-17, B12): the bell's
    /// turn starts with its prompt pull, which gives the changed cells. A
    /// receiver at work is not rung, and reads them at its next turn, unless
    /// a cell of the ring reaches it mid-turn (`Cell::mid_turn`, PRD
    /// mission-speed-2 B7): that bell goes as a `--now` letter's does, at its
    /// next safe gap; an update of a subject it was rung for or saw rings
    /// nothing. A ring passes the gate a letter's bell does: a possible
    /// draft is read against the screen (`draft_hold`), each reason it waits
    /// is logged once per change, and the memory is checked again right
    /// before the line is typed (`ring_status`).
    fn status_rings(
        &mut self,
        owner: &Mutex<Runtime>,
        due: Vec<crate::runtime::StatusRing>,
        stop: &AtomicBool,
        now: u64,
        count: &mut usize,
    ) {
        self.status_tried
            .retain(|recipient, _| due.iter().any(|ring| &ring.recipient == recipient));
        self.status_held
            .retain(|recipient, _| due.iter().any(|ring| &ring.recipient == recipient));
        for ring in due {
            // Mid-turn only for a cell that reaches its receiver there; any
            // other waits for rest, the wait a letter has to sit out
            // restarting each pass.
            let rest = Patience {
                arrived_at_unix_ms: now,
                now: ring.mid_turn,
                forced: false,
                answers: false,
            };
            if stop.load(Ordering::Acquire) || *count >= WORK_PER_PASS {
                break;
            }
            let verdict = lock(owner).delivery_bell_verdict(&ring.actor, rest, now);
            let observed = match verdict {
                Ok(observed) => observed,
                Err(reason) => {
                    let reason = if reason == Hold::Draft {
                        self.draft_hold(owner, &ring.actor, now, count)
                    } else {
                        reason
                    };
                    self.status_hold(&ring, reason, now);
                    continue;
                }
            };
            let Some((engine, language, size)) = ({
                let guard = lock(owner);
                guard.delivery_engine(&ring.actor.device_id).map(|engine| {
                    (
                        engine,
                        guard.interface_language(),
                        guard.delivery_pane_size(&ring.actor.pane_id),
                    )
                })
            }) else {
                continue;
            };
            let episode = Episode::from(&observed);
            if self
                .status_tried
                .get(&ring.recipient)
                .is_some_and(|last| last.stands(&episode, size) && now < last.retry_at)
            {
                continue;
            }
            // A pane a letter's bell rang in this episode reads the cells in
            // that same turn.
            if self
                .rung
                .get(&observed.actor.pane_id)
                .is_some_and(|rung| rung.episode == episode)
            {
                self.status_held.remove(&ring.recipient);
                lock(owner).status_rung(&ring);
                continue;
            }
            *count += 1;
            let line = super::bell::line(&super::bell::Ring {
                sender: STATUS_SENDER,
                kind: "progress",
                body: &ring.line,
                others: ring.others,
                inbox: super::bell::names_inbox(&observed.actor.kind),
                language,
            });
            match ring_status(
                owner,
                engine.as_ref(),
                &ring,
                (&observed, rest, now),
                &line,
                stop,
            ) {
                Ok(Outcome::Rung(_)) => {
                    self.status_tried.remove(&ring.recipient);
                    self.status_held.remove(&ring.recipient);
                    lock(owner).status_rung(&ring);
                }
                Ok(Outcome::Held(reason)) => {
                    self.status_hold(&ring, reason, now);
                    self.status_tried.insert(
                        ring.recipient.clone(),
                        Tried {
                            episode,
                            retry_at: now.saturating_add(RETRY_FIRST_MS),
                            delay: RETRY_FIRST_MS,
                            failed: false,
                            forced: false,
                            unread_at: unread_at(reason, size),
                        },
                    );
                }
                Ok(Outcome::Stopped) => break,
                Err(failure) => {
                    let (code, typed) = match failure {
                        SendFailure::NotTyped(code) => (code, false),
                        SendFailure::MaybeTyped(code) => (code, true),
                    };
                    crate::diagnostic!(json!({"component":"status","kind":"status.ring_failed",
                        "recipient":ring.recipient,"pane_id":observed.actor.pane_id,
                        "code":code,"maybe_typed":typed}));
                    // A line that may have been typed is not typed again.
                    if typed {
                        lock(owner).status_rung(&ring);
                        continue;
                    }
                    self.status_tried.insert(
                        ring.recipient.clone(),
                        Tried {
                            episode,
                            retry_at: now.saturating_add(RETRY_LIMIT_MS),
                            delay: RETRY_LIMIT_MS,
                            failed: true,
                            forced: false,
                            unread_at: None,
                        },
                    );
                }
            }
        }
    }

    /// Typed input whose agent never recorded it (`typed.rs`): tells the
    /// agent that typed it, or wrote the letter, with the child's pane and
    /// how to read and answer its screen, and types a brief again once the
    /// agent is ready and its composer reads empty, when nothing moved on
    /// its pane since the typing or someone answered its screen. Each typing is reserved in the ledger first and the
    /// record is checked again right before, so a late record never brings
    /// a second copy.
    fn inputs(&mut self, owner: &Mutex<Runtime>, stop: &AtomicBool, now: u64, count: &mut usize) {
        use crate::runtime::typed_input::InputKey;
        let work = lock(owner).typed_input_work(now);
        let keys: HashSet<String> = work
            .iter()
            .map(|item| match &item.key {
                InputKey::Spawn(id) | InputKey::Letter(id) => id.clone(),
            })
            .collect();
        self.input_retry
            .retain(|key, _| key.split_once(':').is_some_and(|(_, id)| keys.contains(id)));
        self.input_held.retain(|key, _| keys.contains(key));
        self.input_read.retain(|key, _| keys.contains(key));
        for item in work {
            if stop.load(Ordering::Acquire) || *count >= WORK_PER_PASS {
                break;
            }
            let id = match &item.key {
                InputKey::Spawn(id) | InputKey::Letter(id) => id.clone(),
            };
            if let Some(by) = item.recorded {
                record_brief(owner, &id, by);
                continue;
            }
            // The composer first: a brief it still shows gets its Enter, and
            // its parent hears only if that is not taken either.
            if let Some(resubmit) = &item.resubmit {
                // Read once per typing and per input that reached the pane,
                // and again after a while, so a resting pane is not read on
                // every pass.
                let seen = (resubmit.attempts, item.observation.last_input_at_unix_ms);
                let due = self
                    .input_read
                    .get(&id)
                    .is_none_or(|(pair, retry_at)| *pair != seen || now >= *retry_at);
                if due {
                    *count += 1;
                    match resubmit_brief(owner, &id, &item.observation, resubmit) {
                        Ok(_) => {
                            self.input_read.remove(&id);
                            self.input_held.remove(&id);
                            continue;
                        }
                        Err(reason) => {
                            if self.input_held.insert(id.clone(), reason) != Some(reason) {
                                crate::diagnostic!(json!({"component":"delivery",
                                    "kind":"input.retype_held","spawn":id,
                                    "pane_id":item.observation.actor.pane_id,"reason":reason}));
                            }
                            // A screen that could not be read is read again
                            // soon; one read for what it is, after a while.
                            let wait = if matches!(
                                reason,
                                super::composer::UNCONFIRMED | "agent_unread" | "not_ready"
                            ) {
                                RETRY_FIRST_MS
                            } else {
                                RETRY_LIMIT_MS
                            };
                            self.input_read
                                .insert(id.clone(), (seen, now.saturating_add(wait)));
                        }
                    }
                }
            }
            if let Some(notice) = &item.notice {
                let key = format!("notice:{id}");
                if self.input_retry.get(&key).is_none_or(|at| now >= *at) {
                    *count += 1;
                    match send_input_notice(owner, &item.key, notice, &item.observation) {
                        Ok(()) => {
                            self.input_retry.remove(&key);
                        }
                        Err(code) => {
                            crate::diagnostic!(json!({"component":"delivery",
                                "kind":"input.notice_unsent","input":id,
                                "attempt":notice.attempt,"code":code}));
                            self.input_retry
                                .insert(key, now.saturating_add(RETRY_LIMIT_MS));
                        }
                    }
                }
            }
        }
    }

    /// Logs why an answer waits once per change and shows it waiting for
    /// the Conductor's turn.
    fn answer_hold(
        &mut self,
        owner: &Mutex<Runtime>,
        work: &crate::runtime::mission_events::AnswerWork,
        reason: Hold,
    ) {
        if self.answer_held.insert(work.mission.clone(), reason) != Some(reason) {
            crate::diagnostic!(json!({"component":"missions","kind":"mission.answer_held",
                "mission":work.mission,"pane_id":work.conductor.pane_id,"reason":reason.code()}));
        }
        lock(owner).mission_answer_held(&work.mission, reason.answer_hold());
    }

    /// Drops what the doorbell kept for letters that left the pass.
    fn forget(&mut self, ids: &HashSet<&str>) {
        self.held.retain(|id, _| ids.contains(id.as_str()));
        self.tried.retain(|id, _| ids.contains(id.as_str()));
    }

    /// The pane or its device's link went away after a failed bell. A
    /// failure after the prompt waits for the pane to move because the bell
    /// may have been typed; a link that comes back to an idle pane at the
    /// same state sequence shows no turn ever started, so the letter is
    /// tried again rather than waiting for a pane that has no reason to
    /// move, as one that failed before the prompt is.
    fn link_lost(&mut self, id: &str) {
        if self.tried.get(id).is_some_and(|tried| tried.failed) {
            self.tried.remove(id);
        }
    }

    /// Logs a letter's reason for waiting once per change of reason, with
    /// its id and pane and never its body.
    fn hold(&mut self, id: &str, pane_id: &str, reason: Hold) {
        if self.held.insert(id.to_owned(), reason) != Some(reason) {
            crate::diagnostic!(json!({"component":"delivery","kind":"doorbell.held",
                "letter_id":id,"pane_id":pane_id,"reason":reason.code()}));
        }
    }

    /// Keeps why a status ring waits, for the cells it is for now and since
    /// it first waited for one of them, and logs its reason once per change
    /// of reason, with its receiver and pane and never its line. The age
    /// carries over while a cell and episode of the ring before still
    /// waits; a ring whose every cell is new starts at `now`. A ring held
    /// as before allocates nothing.
    fn status_hold(&mut self, ring: &crate::runtime::StatusRing, reason: Hold, now: u64) {
        let cells = || ring.subjects.iter().zip(ring.episodes.iter().copied());
        let before = match self.status_held.get_mut(&ring.recipient) {
            Some(held) => {
                let same = held.subjects.len() == ring.subjects.len()
                    && held.subjects.iter().zip(cells()).all(
                        |((subject, episode), (now_subject, now_episode))| {
                            subject == now_subject && *episode == now_episode
                        },
                    );
                if !same {
                    let carries = held
                        .subjects
                        .iter()
                        .any(|(subject, episode)| cells().any(|cell| cell == (subject, *episode)));
                    if !carries {
                        held.since_unix_ms = now;
                    }
                    held.subjects = cells()
                        .map(|(subject, episode)| (subject.clone(), episode))
                        .collect();
                }
                if held.actor != ring.actor {
                    held.actor = ring.actor.clone();
                }
                Some(std::mem::replace(&mut held.hold, reason))
            }
            None => {
                self.status_held.insert(
                    ring.recipient.clone(),
                    super::held::NoticeHold {
                        actor: ring.actor.clone(),
                        hold: reason,
                        since_unix_ms: now,
                        subjects: cells()
                            .map(|(subject, episode)| (subject.clone(), episode))
                            .collect(),
                    },
                );
                None
            }
        };
        if before != Some(reason) {
            crate::diagnostic!(json!({"component":"status","kind":"status.ring_held",
                "recipient":ring.recipient,"pane_id":ring.actor.pane_id,
                "reason":reason.code()}));
        }
    }

    /// A possible draft read against the screen (`composer::Reader::release`),
    /// the one place a bell's draft meets it, for a letter, an answer and a
    /// status ring alike: a composer read empty releases the draft, so the
    /// next pass rings with every guard; a screen that shows no composer
    /// holds as `ComposerUnreadable`; anything else stays a draft. A read
    /// counts against the pass.
    fn draft_hold(
        &mut self,
        owner: &Mutex<Runtime>,
        recipient: &Actor,
        now: u64,
        count: &mut usize,
    ) -> Hold {
        let release = self.composer.release(owner, recipient, now);
        *count += usize::from(release.read);
        if release.unreadable {
            Hold::ComposerUnreadable
        } else {
            Hold::Draft
        }
    }
}

/// Sends the notice of an unconfirmed input to the agent that typed it, as
/// Hide's own `hide:input`, and records that it went. The intent names the
/// input and its typing, so a notice sent again is the same letter.
fn send_input_notice(
    owner: &Mutex<Runtime>,
    key: &crate::runtime::typed_input::InputKey,
    notice: &crate::runtime::typed_input::Notice,
    child: &Observation,
) -> Result<(), String> {
    use crate::runtime::typed_input::InputKey;
    // The notice is the sender's or the parent's status cell about the
    // child or the letter (PRD letters-missions-simplify D-16), news for
    // each typing that was not taken.
    let subject = match key {
        InputKey::Spawn(_) => crate::runtime::status_subject_child(&child.actor.pane_id),
        InputKey::Letter(id) => crate::runtime::status_subject_letter(id),
    };
    let (client, authority, actor) = {
        let mut guard = lock(owner);
        // A cell refused for room is not recorded as sent: the notice is
        // tried again after its wait, as a failed send is.
        // News, recorded as sent once posted: the moment it was found is the
        // fact.
        guard
            .post_status(
                &notice.target.actor,
                subject,
                notice.body.clone(),
                true,
                crate::runtime::unix_milliseconds(),
            )
            .map_err(|_| "status_full".to_owned())?;
        guard.hide_delivery(super::typed::INPUT_ROLE)?
    };
    let effect = match key {
        InputKey::Spawn(id) => Effect::Agents {
            authority,
            actor,
            mutation: Box::new(crate::coordination::Mutation::BriefNoticed {
                id: id.clone(),
                attempt: notice.attempt,
            }),
        },
        InputKey::Letter(id) => Effect::InputNoticed {
            id: id.clone(),
            attempt: notice.attempt,
        },
    };
    client.submit(effect, PROMPT_TIMEOUT).map(|_| ())?;
    crate::diagnostic!(json!({"component":"delivery","kind":"input.noticed",
        "intent":notice.intent,"pane_id":notice.target.actor.pane_id}));
    Ok(())
}

/// Tells the store that spawn `id`'s brief is in its agent's session file.
fn record_brief(owner: &Mutex<Runtime>, id: &str, by: &str) {
    // Its own statement, so the lock is let go before the submission.
    let delivery = lock(owner).hide_delivery(super::typed::INPUT_ROLE);
    let result = delivery.and_then(|(client, authority, actor)| {
        client.submit(
            Effect::Agents {
                authority,
                actor,
                mutation: Box::new(crate::coordination::Mutation::BriefConfirmed {
                    id: id.to_owned(),
                }),
            },
            PROMPT_TIMEOUT,
        )
    });
    crate::diagnostic!(
        json!({"component":"delivery","kind":"input.confirmed","spawn":id,
        "by":by,"code":result.err()})
    );
}

/// What a composer read for an unconfirmed brief did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resubmitted {
    /// The composer still showed the brief, or the agent's mark for it as
    /// a paste: Enter submitted it.
    Entered,
    /// The composer was empty with nothing moved since the typing, or after
    /// someone answered the screen: the brief was typed again.
    Retyped,
}

/// Why an empty composer is not typed into: the agent's state moved since
/// the typing and nobody answered its screen, so the text may have answered
/// a screen of its own (`typed::retype_due`).
const MOVED_UNANSWERED: &str = "moved_unanswered";

/// Reads the composer of spawn `id`'s pane once the engine reports the same
/// agent ready for input: still showing the brief, or the agent's mark for it
/// as a paste, it gets the Enter it lost; empty with nothing moved since the
/// typing, or after someone answered the screen, the brief is typed again;
/// anything else holds. Either spends one of the brief's typings, reserved in the ledger
/// first; a refusal before the reservation sends nothing and says why. Text
/// and Enter on a choice screen can pick an option, which a composer read
/// showing exactly the brief rules out.
fn resubmit_brief(
    owner: &Mutex<Runtime>,
    id: &str,
    observed: &Observation,
    resubmit: &crate::runtime::typed_input::Resubmit,
) -> Result<Resubmitted, &'static str> {
    let (engine, delivery) = {
        let guard = lock(owner);
        guard.line_clear(&observed.actor).map_err(Hold::code)?;
        guard
            .delivery_engine(&observed.actor.device_id)
            .zip(guard.hide_delivery(super::typed::INPUT_ROLE).ok())
            .ok_or("pane_unavailable")?
    };
    let agent = engine
        .delivery_agent(Wait::Small(RPC_TIMEOUT), &observed.raw_pane_id)
        .map_err(|_| "agent_unread")?;
    if agent.name != observed.actor.name {
        return Err("identity_changed");
    }
    if !agent.readiness.accepts_input() {
        return Err("not_ready");
    }
    let shows = super::composer::shows(
        engine.as_ref(),
        &observed.raw_pane_id,
        &observed.actor.kind,
        &resubmit.brief,
    )?;
    lock(owner).note_input_held(
        id,
        resubmit.attempts,
        shows == super::composer::Shows::Typed,
    );
    let action = match shows {
        super::composer::Shows::Typed => Resubmitted::Entered,
        super::composer::Shows::Empty if resubmit.retype => Resubmitted::Retyped,
        super::composer::Shows::Empty => return Err(MOVED_UNANSWERED),
        super::composer::Shows::Other => return Err(super::composer::NOT_EMPTY),
    };
    if !resubmit.left {
        return Err("attempts_spent");
    }
    // A brief typed again goes down the ladder like any input; its route is
    // decided before a typing is spent.
    let route = match action {
        Resubmitted::Entered => None,
        Resubmitted::Retyped => {
            let target = lock(owner).input_target(observed);
            Some(target)
        }
    };
    let (client, authority, actor) = delivery;
    client
        .submit(
            Effect::Agents {
                authority,
                actor,
                mutation: Box::new(crate::coordination::Mutation::BriefTyping {
                    id: id.to_owned(),
                }),
            },
            PROMPT_TIMEOUT,
        )
        .map_err(|code| match code.as_str() {
            // The record arrived meanwhile: nothing is sent again.
            "brief_confirmed" => "confirmed",
            "brief_attempts_spent" => "attempts_spent",
            _ => "reservation_failed",
        })?;
    lock(owner).note_hide_typing(&observed.actor.pane_id);
    // The reservation saved the route as `lost`; the outcome corrects it. A
    // correction that is not saved leaves it `lost`, so nothing is sent
    // again on a failed save (engineering principle 11).
    let clear = lock(owner).line_clear(&observed.actor).map_err(Hold::code);
    let (outcome, sent) = match (clear, route) {
        (Err(held), _) => (None, Err(held)),
        (Ok(_), None) => {
            match engine.send_keys(Wait::Small(RPC_TIMEOUT), &observed.raw_pane_id, &["Enter"]) {
                Ok(()) => (Some(super::typed::SendRoute::Typed), Ok(())),
                Err(EngineError::Request(_)) => (None, Err("prompt_failed")),
                Err(_) => (Some(super::typed::SendRoute::Lost), Err("prompt_failed")),
            }
        }
        (Ok(clear), Some(target)) => match crate::coordination::executor::send_brief(
            engine.as_ref(),
            &target,
            id,
            &resubmit.brief,
            clear,
        ) {
            Ok(route) => (Some(route), Ok(())),
            Err(_) => (None, Err("prompt_failed")),
        },
    };
    let mutation = match outcome {
        Some(route) => crate::coordination::Mutation::Briefed {
            id: id.to_owned(),
            route,
        },
        None => crate::coordination::Mutation::BriefUnsent { id: id.to_owned() },
    };
    // Its own statement, so the lock is let go before the submission.
    let delivery = lock(owner).hide_delivery(super::typed::INPUT_ROLE);
    let saved = delivery.and_then(|(client, authority, actor)| {
        client.submit(
            Effect::Agents {
                authority,
                actor,
                mutation: Box::new(mutation),
            },
            PROMPT_TIMEOUT,
        )
    });
    if let Err(code) = saved {
        crate::diagnostic!(json!({"component":"delivery",
            "kind":"input.route_unsaved","spawn":id,"code":code}));
    }
    sent?;
    crate::diagnostic!(json!({"component":"delivery",
        "kind": if action == Resubmitted::Entered { "input.entered" } else { "input.retyped" },
        "spawn":id,"pane_id":observed.actor.pane_id}));
    Ok(action)
}

/// The line the bell types for `letter`, naming its writer as the operator
/// knows it: the name it registered under, else the title Hide's screens give
/// it while its pane still hosts it, else its runtime's name. A pane whose
/// name would read as Hide's own notice uses its registration id instead.
/// A watch warning names the agent it watches. Memory only: the ledger is
/// the pass's copy and the title one short look under the lock.
fn bell_line(
    name: &str,
    letter: &Letter,
    others: usize,
    language: crate::model::InterfaceLanguage,
) -> String {
    super::bell::line(&super::bell::Ring {
        sender: name,
        kind: &letter.kind,
        body: &letter.body,
        others,
        // A kind the doorbell does not ring has no bell turn of its own, so
        // a forced bell there says where the letter is.
        inbox: super::bell::names_inbox(&letter.recipient.kind)
            || (letter.forced && !bell_target(&letter.recipient.kind)),
        language,
    })
}

/// The name a bell gives the letter's writer (`bell_line`). A Hide identity
/// that writes for someone, a Hide Bot thread (`hide:thread:<n>`, D-33) or an
/// external tool (`hide:access:<tool>`), is named by its own name, as its
/// envelope names it: the agent can answer it, and a session's conversation
/// reads a thread's letter as that thread's bot's (operator 2026-12-04), where
/// the runtime's name would have been `hide` for both.
fn bell_sender(owner: &Mutex<Runtime>, ledger: &Ledger, letter: &Letter) -> String {
    let about = letter
        .watch_warning
        .as_ref()
        .map_or(&letter.sender, |warning| &warning.target);
    if about.desk_thread_number().is_some() || about.access_connection().is_some() {
        return about.name.clone();
    }
    let registered = ledger
        .agents
        .iter()
        .rev()
        .find(|record| record.actor.same_identity(about));
    registered
        .and_then(|record| record.screen_name().map(str::to_owned))
        .or_else(|| lock(owner).delivery_title(about))
        .filter(|name| crate::display_text::one_line(name, 1).is_some())
        .and_then(|name| {
            if !about.code_owned() && super::is_hide_name(&name) {
                registered.map(|record| record.id.clone())
            } else {
                Some(name)
            }
        })
        .unwrap_or_else(|| crate::sidebar::provider_name(Some(&about.kind)))
}

/// Leaves a forced letter whose recipient's composer was not read empty as
/// an ordinary letter, logged with why and never with the screen's text.
/// Takes in what `recipient`'s node handed over (`Effect::Owed`): how many
/// letters it confirmed, or `None` when the store did not answer, so the
/// caller keeps it for the next pass.
fn submit_owed(
    client: &Client,
    recipient: &Actor,
    owed: &hide_agent_hooks::owed::Owed,
) -> Option<usize> {
    match client.submit(
        Effect::Owed {
            recipient: recipient.clone(),
            owed: owed.clone(),
        },
        Duration::from_secs(5),
    ) {
        Ok(taken) => {
            let taken = taken.as_array().map_or(0, Vec::len);
            crate::diagnostic!(
                json!({"component":"delivery","kind":"delivery.owed_confirmed",
                "pane_id":recipient.pane_id,"device_id":recipient.device_id,"confirmed":taken})
            );
            Some(taken)
        }
        Err(code) => {
            crate::diagnostic!(
                json!({"component":"delivery","kind":"doorbell.transaction_failed",
                "pane_id":recipient.pane_id,"code":code})
            );
            None
        }
    }
}

fn defer(client: &Client, letter: &Letter, reason: &str) {
    crate::diagnostic!(
        json!({"component":"delivery","kind":"delivery.forced_deferred",
        "letter_id":letter.id,"pane_id":letter.recipient.pane_id,"reason":reason})
    );
    if let Err(code) = client.submit(
        Effect::Deferred {
            id: letter.id.clone(),
            recipient: letter.recipient.clone(),
        },
        Duration::from_secs(5),
    ) {
        crate::diagnostic!(
            json!({"component":"delivery","kind":"doorbell.transaction_failed",
            "letter_id":letter.id,"code":code})
        );
    }
}

fn record(client: &Client, id: &str, observed: &Observation, rang: Rang) {
    if let Err(code) = client.submit(
        Effect::Bell {
            id: id.to_owned(),
            recipient: observed.actor.clone(),
            rang,
        },
        Duration::from_secs(5),
    ) {
        crate::diagnostic!(
            json!({"component":"delivery","kind":"doorbell.transaction_failed",
            "letter_id":id,"code":code})
        );
    }
}

/// A delivery call's failure as the code its hold records.
fn call_failure(error: EngineError) -> &'static str {
    match error {
        EngineError::Request(_) => "engine_parameters",
        EngineError::Answer(_) => "engine_format",
        _ => "engine_call_failed",
    }
}

/// Whether the engine still reports the agent the verdict was read for, at the
/// same status and sequence, and ready for input. The engine reports readiness
/// only for an agent it started itself; an agent typed into a shell reports
/// none, and the verdict's own facts decide it: the engine has seen it at rest for
/// the quiet period, it is the same agent and native session, and hide holds
/// no draft or recent key for it.
fn native_current(
    engine: &dyn Engine,
    observed: &Observation,
) -> Result<Result<(), Hold>, &'static str> {
    if observed.actor.require_native_identity().is_err() {
        return Ok(Err(Hold::Session));
    }
    let agent = engine
        .delivery_agent(Wait::Small(RPC_TIMEOUT), &observed.raw_pane_id)
        .map_err(call_failure)?;
    Ok(match agent.readiness {
        readiness if !readiness.accepts_input() => Err(if readiness == Readiness::Launching {
            Hold::Launching
        } else {
            Hold::NotReady
        }),
        _ if agent.pane_id != observed.raw_pane_id
            || agent.name != observed.actor.name
            || !agent.kind.as_deref().is_some_and(|kind| {
                hide_agent_adapter::canonical_kind(kind)
                    == hide_agent_adapter::canonical_kind(&observed.actor.kind)
            })
            || agent.session != observed.actor.session =>
        {
            Err(Hold::Identity)
        }
        _ if agent.status != observed.status
            || Some(agent.state_change_seq) != observed.state_change_seq =>
        {
            Err(Hold::Moved)
        }
        _ => Ok(()),
    })
}

/// What kept a pane from clearing the last checks before typing.
#[derive(Clone, Copy)]
enum NotClear {
    /// The engine no longer reports the agent the verdict was read for, ready.
    Native(Hold),
    /// The composer did not read empty: [`super::composer::NOT_EMPTY`],
    /// [`super::composer::UNREADABLE`] or [`super::composer::UNCONFIRMED`].
    Composer(&'static str),
}

impl NotClear {
    fn hold(self) -> Hold {
        match self {
            Self::Native(hold) => hold,
            Self::Composer(super::composer::NOT_EMPTY) => Hold::Draft,
            Self::Composer(super::composer::UNREADABLE) => Hold::ComposerUnreadable,
            Self::Composer(_) => Hold::ComposerUnread,
        }
    }
}

/// The last checks before the doorbell types into a pane, a letter's bell
/// and an operator's mission answer alike, made off the lock right before
/// the input: the engine still reports the agent the verdict was read for, and
/// an agent with a composer declaration shows its composer empty now, since
/// a delayed state update may cover a key the draft record has not seen
/// (docs/delivery.md, Reading the composer). `forced` reads the composer of
/// every kind, so one with no declaration is not clear. Text in the
/// composer is the agent's own while nothing reached the pane since its
/// last submission, as the core observes the pane once the screen is read
/// (`composer::unless_agents_own`), for every letter, forced or not. A
/// refusal is held and tried again on the caller's bounded retry.
fn clear_to_type(
    owner: &Mutex<Runtime>,
    engine: &dyn Engine,
    observed: &Observation,
    forced: bool,
) -> Result<Result<(), NotClear>, &'static str> {
    if let Err(hold) = native_current(engine, observed)? {
        return Ok(Err(NotClear::Native(hold)));
    }
    let declared = hide_agent_adapter::adapter(&observed.actor.kind)
        .is_some_and(|row| row.composer.supported().is_some());
    if !forced && !declared {
        return Ok(Ok(()));
    }
    let read = super::composer::clear(engine, &observed.raw_pane_id, &observed.actor.kind);
    let read = super::composer::unless_agents_own(read, &observed.actor, || {
        lock(owner).untouched_since_submission(&observed.actor)
    });
    Ok(read.map_err(NotClear::Composer))
}

/// All delivery pane writes go through this function. The last memory check
/// cannot eliminate an external socket/TUI input race (the approved D-18 limit).
/// A failure before `agent.prompt` is asked typed nothing; one after it may
/// have typed the bell.
fn deliver(
    owner: &Mutex<Runtime>,
    client: &Client,
    engine: &dyn Engine,
    letter: &Letter,
    observed: &Observation,
    (line, sender, writer): (&str, &str, crate::labels::input::Letter),
    stop: &AtomicBool,
) -> Result<Outcome, SendFailure> {
    if stop.load(Ordering::Acquire) {
        return Ok(Outcome::Stopped);
    }
    if let Some(held) = held_line(letter)
        && let Some(outcome) = after_lost(owner, client, engine, letter, observed, held, stop)?
    {
        return Ok(outcome);
    }
    if let Err(unclear) =
        clear_to_type(owner, engine, observed, letter.forced).map_err(SendFailure::NotTyped)?
    {
        if letter.forced
            && let NotClear::Composer(reason) = unclear
        {
            defer(client, letter, reason);
        }
        return Ok(Outcome::Held(unclear.hold()));
    }
    // The ladder's route is decided before a bell is spent.
    let target = lock(owner).input_target(observed);
    let clear = match reserve(owner, client, engine, letter, observed, line, stop)? {
        Ok(clear) => clear,
        Err(held) => return Ok(held),
    };
    // The line is the one the reservation saved, so the prompt hook of the
    // turn it opens is recognized by it (`mailbox::rang`).
    // The engine owns submission for each input reader, including Windows paste
    // bursts (herdrdev/herdr#3187). Raw pane
    // input bypasses that contract.
    // The message the bell writes into the conversation is the letter's,
    // never the operator's request (PRD session-record-goal-flow D-19): the
    // label reads it as a letter from `writer` by this record, as it reads
    // an operator's message by a submit.
    {
        let mut guard = lock(owner);
        guard.record_bell(&observed.actor.pane_id, line, sender, writer);
        guard.note_hide_typing(&observed.actor.pane_id);
    }
    // Arrival is not intake. Only a flushed prompt-hook confirmation clears
    // it, even where the agent's own way in took the line.
    sent(super::ladder::deliver(engine, &target, line, clear))
}

/// Spends one of `letter`'s bells on `line`, saved before anything is typed,
/// then checks again that the engine reports the agent the verdict was read
/// for and that the letter still waits for this bell. An `Err` is how the
/// attempt ends before typing: held, with that result recorded so the bell
/// is not read as on its way (`Letter::bell_ended`), or stopped, which
/// leaves it on its way for the next core's doorbell to end
/// (`end_interrupted`).
fn reserve(
    owner: &Mutex<Runtime>,
    client: &Client,
    engine: &dyn Engine,
    letter: &Letter,
    observed: &Observation,
    line: &str,
    stop: &AtomicBool,
) -> Result<Result<Clear, Outcome>, SendFailure> {
    let id = &letter.id;
    let reservation = client
        .submit(
            Effect::BellAttempt {
                id: id.to_owned(),
                observed: Box::new(observed.clone()),
                line: line.to_owned(),
            },
            Duration::from_secs(5),
        )
        .map_err(|cause| {
            // The store's own code: its refusal, a full queue, or no answer
            // in time, when the reservation may still have been saved.
            crate::diagnostic!(json!({"component":"delivery",
                "kind":"doorbell.reservation_failed","letter_id":id,
                "pane_id":observed.actor.pane_id,"cause":cause}));
            SendFailure::NotTyped("doorbell_reservation_failed")
        })?;
    let attempt = reservation["attempt"]
        .as_u64()
        .filter(|value| (1..=u64::from(BELLS)).contains(value))
        .ok_or(SendFailure::NotTyped("doorbell_reservation_format"))? as u8;
    let held = |reason: Hold| {
        record(
            client,
            id,
            observed,
            Rang::Failed {
                code: reason.code(),
                maybe_typed: false,
            },
        );
        Ok(Err(Outcome::Held(reason)))
    };
    // The durable save may wait. Reinspect the native owner afterwards
    // instead of treating the pre-save answer as current evidence.
    if stop.load(Ordering::Acquire) {
        return Ok(Err(Outcome::Stopped));
    }
    if let Err(reason) = native_current(engine, observed).map_err(SendFailure::NotTyped)? {
        return held(reason);
    }
    if stop.load(Ordering::Acquire) {
        return Ok(Err(Outcome::Stopped));
    }
    // Own the verdict before recording it: the writer also takes Runtime's
    // lock, including when the reservation became stale while it was saved.
    let current = lock(owner).delivery_bell_current(id, observed, Some(attempt));
    match current {
        Ok(clear) => Ok(Ok(clear)),
        Err(reason) => held(reason),
    }
}

/// The code of a bell left on its way: reserved, and its result never
/// recorded, because the core stopped or died first or the store did not
/// take the result.
pub(crate) const INTERRUPTED: &str = "bell_interrupted";

/// Ends the bells left on their way. Run at the start of every pass, before
/// it reserves a bell of its own: the doorbell is the only one that rings
/// and records each bell's result before its next, so a bell on its way
/// between passes is one an earlier core left or one whose result the store
/// did not take, and either may have been typed. Recorded as lost, each
/// letter goes on as after any lost bell: the next bell reads the composer
/// for its line (`after_lost`), and a letter with none left waits for its
/// agent's own hooks or `hide inbox`. A result the store does not take now
/// is tried again the next pass.
/// Asks the store for `letter`'s next round of bells (`Effect::BellRound`).
fn bell_round(client: &Client, letter: &Letter) {
    if let Err(code) = client.submit(
        Effect::BellRound {
            id: letter.id.clone(),
            recipient: letter.recipient.clone(),
        },
        Duration::from_secs(5),
    ) {
        crate::diagnostic!(
            json!({"component":"delivery","kind":"doorbell.transaction_failed",
            "letter_id":letter.id,"code":code})
        );
    }
}

fn end_interrupted(client: &Client, pending: &[&Letter]) {
    for letter in pending.iter().filter(|letter| letter.bell_in_flight()) {
        crate::diagnostic!(json!({"component":"delivery","kind":"doorbell.interrupted",
            "letter_id":letter.id,"pane_id":letter.recipient.pane_id,
            "attempt":letter.attempts()}));
        let recorded = client.submit(
            Effect::Bell {
                id: letter.id.clone(),
                recipient: letter.recipient.clone(),
                rang: Rang::Failed {
                    code: INTERRUPTED,
                    maybe_typed: true,
                },
            },
            Duration::from_secs(5),
        );
        if let Err(code) = recorded {
            crate::diagnostic!(
                json!({"component":"delivery","kind":"doorbell.transaction_failed",
                "letter_id":letter.id,"code":code})
            );
        }
    }
}

/// The line of `letter`'s last bell when that bell failed after the engine
/// was asked to type it, so the line may be in the agent's composer.
fn held_line(letter: &Letter) -> Option<&str> {
    letter
        .bell_failure
        .as_ref()
        .filter(|failure| failure.maybe_typed)
        .and(letter.bell_line.as_deref())
}

/// The try after a bell whose answer was lost and that the agent did not
/// record within the record wait. The composer decides it, read off the lock:
/// showing that line and nothing else, the line was typed and its Enter lost,
/// so the line gets its Enter and is not typed again; empty, the line never
/// arrived or was dropped, and the bell is rung as any other; anything else,
/// the operator's words among it, is never typed into or submitted, and the
/// letter holds as on a draft. A screen that cannot be read holds it too.
/// The Enter spends a bell, reserved first, as a typing does. `None` is
/// the empty composer: the caller rings.
fn after_lost(
    owner: &Mutex<Runtime>,
    client: &Client,
    engine: &dyn Engine,
    letter: &Letter,
    observed: &Observation,
    held: &str,
    stop: &AtomicBool,
) -> Result<Option<Outcome>, SendFailure> {
    if let Err(reason) = native_current(engine, observed).map_err(SendFailure::NotTyped)? {
        return Ok(Some(Outcome::Held(reason)));
    }
    let shows = super::composer::shows(engine, &observed.raw_pane_id, &observed.actor.kind, held);
    crate::diagnostic!(
        json!({"component":"delivery","kind":"doorbell.composer_after_lost",
        "letter_id":letter.id,"pane_id":observed.actor.pane_id,
        "shows":match shows {
            Ok(super::composer::Shows::Typed) => "bell",
            Ok(super::composer::Shows::Empty) => "empty",
            Ok(super::composer::Shows::Other) => "other",
            Err(code) => code,
        }})
    );
    match shows {
        Ok(super::composer::Shows::Empty) => return Ok(None),
        Ok(super::composer::Shows::Other) => return Ok(Some(Outcome::Held(Hold::Draft))),
        Err(_) => return Ok(Some(Outcome::Held(Hold::ComposerUnread))),
        Ok(super::composer::Shows::Typed) => {}
    }
    let target = lock(owner).input_target(observed);
    let clear = match reserve(owner, client, engine, letter, observed, held, stop)? {
        Ok(clear) => clear,
        Err(held) => return Ok(Some(held)),
    };
    lock(owner).note_hide_typing(&observed.actor.pane_id);
    crate::diagnostic!(json!({"component":"delivery","kind":"doorbell.entered",
        "letter_id":letter.id,"pane_id":observed.actor.pane_id}));
    sent(super::ladder::press_enter(engine, &target, clear)).map(Some)
}

/// A ladder's answer as one attempt's outcome: a lost answer may have
/// typed it, and a NotYet sent nothing.
fn sent(delivered: super::ladder::Delivered) -> Result<Outcome, SendFailure> {
    match delivered {
        super::ladder::Delivered::Sent(route) => Ok(Outcome::Rung(route)),
        super::ladder::Delivered::Lost(code) => Err(SendFailure::MaybeTyped(code)),
        super::ladder::Delivered::NotYet(code) => Err(SendFailure::NotTyped(code)),
    }
}

/// Types one answer, after the same last checks a bell makes
/// (`clear_to_type`): the engine still reports the agent the verdict was read
/// for, its composer reads empty, the pane has not moved, and the answer
/// still waits. Nothing is recorded as a letter's bell: the
/// conversation reads it as the operator's own message (D-13). Once
/// `agent.prompt` is asked, a failed or timed-out reply or one Hide cannot
/// read may follow a typed answer, so it is never typed again on its own.
/// The name a status ring gives its writer: Hide itself.
const STATUS_SENDER: &str = hide_session::bell_line::BELL_HIDE_SENDER;

/// Types a status ring's line into a resting receiver's pane, with every
/// guard a letter's bell has but the letter's own reservation: what the
/// ring is for lives in the core, and its turn's prompt pull reads it.
/// After the screen read right before typing, the memory is checked again
/// as a letter's bell does (`Runtime::status_ring_current`), so a key, a
/// move of the pane or the cells taken meanwhile type nothing.
fn ring_status(
    owner: &Mutex<Runtime>,
    engine: &dyn Engine,
    ring: &crate::runtime::StatusRing,
    (observed, patience, now): (&Observation, Patience, u64),
    line: &str,
    stop: &AtomicBool,
) -> Result<Outcome, SendFailure> {
    if stop.load(Ordering::Acquire) {
        return Ok(Outcome::Stopped);
    }
    if let Err(unclear) =
        clear_to_type(owner, engine, observed, false).map_err(SendFailure::NotTyped)?
    {
        return Ok(Outcome::Held(unclear.hold()));
    }
    let (target, clear) = {
        let mut guard = lock(owner);
        let clear = match guard.status_ring_current(ring, observed, patience, now) {
            Ok(clear) => clear,
            Err(reason) => return Ok(Outcome::Held(reason)),
        };
        // The label reads the line as Hide's, never the operator's request.
        guard.record_bell(
            &observed.actor.pane_id,
            line,
            STATUS_SENDER,
            crate::labels::input::Letter {
                from: STATUS_SENDER.to_owned(),
                kind: "progress".to_owned(),
                operator: false,
                answer: false,
            },
        );
        guard.note_hide_typing(&observed.actor.pane_id);
        (guard.input_target(observed), clear)
    };
    sent(super::ladder::deliver(engine, &target, line, clear))
}

fn type_answer(
    owner: &Mutex<Runtime>,
    engine: &dyn Engine,
    work: &crate::runtime::mission_events::AnswerWork,
    observed: &Observation,
    stop: &AtomicBool,
) -> Result<Outcome, SendFailure> {
    if stop.load(Ordering::Acquire) {
        return Ok(Outcome::Stopped);
    }
    if let Err(unclear) =
        clear_to_type(owner, engine, observed, work.forced).map_err(SendFailure::NotTyped)?
    {
        return Ok(Outcome::Held(unclear.hold()));
    }
    let clear = {
        let mut guard = lock(owner);
        let clear = match guard.mission_answer_current(work, observed) {
            Ok(clear) => clear,
            Err(reason) => return Ok(Outcome::Held(reason)),
        };
        // From here the answer may reach the conversation.
        guard.mission_answer_typing(&work.mission, work.key);
        guard.note_hide_typing(&observed.actor.pane_id);
        clear
    };
    // The operator's own words: typed, as the operator types them, down the
    // same rung every other typed input takes.
    let target = lock(owner).input_target(observed);
    sent(super::ladder::deliver(engine, &target, &work.line, clear))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::delivery::Actor;
    use hide_session::turns::Waiting;
    use serde_json::Value;
    use std::sync::Arc;

    const NOW: u64 = 1_000_000;
    /// A letter whose wait is over, or that never had one: the bell's
    /// verdict for a pane at rest, where the wait plays no part.
    const WAITED: Patience = Patience {
        arrived_at_unix_ms: 0,
        now: false,
        forced: false,
        answers: false,
    };

    /// A pane at rest: idle for a minute, last keys and submit a minute ago.
    fn at_rest(kind: &str) -> Observation {
        Observation {
            actor: Actor {
                pane_id: "pane".into(),
                name: "agent".into(),
                kind: kind.into(),
                device_id: "local".into(),
                session: Some("session".into()),
            },
            raw_pane_id: "pane".into(),
            observed_since_unix_ms: 0,
            terminal_id: None,
            status: "idle".into(),
            telemetry_stale: false,
            state_change_seq: Some(7),
            engine: None,
            status_changed_at_unix_ms: NOW - 60_000,
            last_input_at_unix_ms: NOW - 60_000,
            last_submit_at_unix_ms: NOW - 60_000,
            released_input_at_unix_ms: 0,
            input_generation: 0,
            pane_send_generation: None,
            answered_at_unix_ms: 0,
            observed_at_unix_ms: 0,
            hook_submit_at_unix_ms: 0,
            hide_typings: 0,
            submitted: None,
            at_work: None,
            writes_in_flight: 0,
            session: None,
            session_value: None,
            thread: None,
            host_scope: None,
            turn: if kind == "codex" {
                Turn::Read
            } else {
                Turn::NotReported
            },
            projected: None,
            observed_generation: 0,
            unreadable: None,
        }
        .laid(None, None)
    }

    #[test]
    fn native_alias_identity_preserves_pane_name_session_readiness_and_sequence_guards() {
        let flags = Arc::new(Mutex::new(json!({})));
        let answer = Arc::clone(&flags);
        let fake = crate::engine::fake::FakeEngine::start(move |method, _| {
            assert_eq!(method, "delivery_agent");
            let mut agent = json!({
                "pane_id": "pane", "terminal_id": "term", "workspace_id": "w1", "tab_id": "w1:t1",
                "name": "agent", "agent": "claude", "agent_status": "idle", "state_change_seq": 7,
                "focused": false, "revision": 1,
                "agent_session": {"source": "hook", "agent": "claude", "kind": "id", "value": "session"}
            });
            for (key, value) in answer.lock().unwrap().as_object().unwrap() {
                agent[key] = value.clone();
            }
            crate::engine::fake::reply(crate::engine::fake::delivery_agent(&agent))
        });
        let mut observed = at_rest(" CLAUDE_CODE ");
        observed.actor.session = crate::engine::tokens::session_digest("session");
        for (kind, canonical) in [
            (" CLAUDE-CODE ", "claude"),
            (" CLAUDE ", "claude"),
            (" CLAUDE_CODE ", "claude"),
            (" CODEX ", "codex"),
        ] {
            observed.actor.kind = kind.into();
            *flags.lock().unwrap() = json!({"agent": canonical});
            assert_eq!(
                native_current(fake.engine().as_ref(), &observed),
                Ok(Ok(())),
                "{kind}"
            );
        }
        observed.actor.kind = " CLAUDE_CODE ".into();
        for (change, expected) in [
            (json!({"pane_id": "another-pane"}), Hold::Identity),
            (json!({"name": "another-agent"}), Hold::Identity),
            (json!({"agent": "codex"}), Hold::Identity),
            (json!({"agent": "future-agent"}), Hold::Identity),
            (
                json!({"agent_session": {"source": "hook", "agent": "claude", "kind": "id", "value": "another-session"}}),
                Hold::Identity,
            ),
            (json!({"agent_session": null}), Hold::Identity),
            (json!({"interactive_ready": false}), Hold::NotReady),
            (json!({"launch_pending": true}), Hold::Launching),
            (json!({"agent_status": "working"}), Hold::Moved),
            (json!({"state_change_seq": 8}), Hold::Moved),
        ] {
            *flags.lock().unwrap() = change;
            assert_eq!(
                native_current(fake.engine().as_ref(), &observed),
                Ok(Err(expected))
            );
        }
        observed.actor.kind = "future-agent".into();
        *flags.lock().unwrap() = json!({"agent": "FUTURE-AGENT"});
        assert_eq!(
            native_current(fake.engine().as_ref(), &observed),
            Ok(Err(Hold::Identity))
        );
    }

    #[test]
    fn a_pane_at_rest_is_belled_for_claude_and_codex_with_idle_or_done() {
        for kind in ["claude", "codex"] {
            for status in ["idle", "done"] {
                let mut pane = at_rest(kind);
                pane.engine(status);
                assert_eq!(judge(&pane, WAITED, NOW), Ok(()), "{kind} {status}");
            }
        }
    }

    #[test]
    fn a_tool_letters_kind_rings_only_at_rest_with_no_draft_or_native_wait() {
        let mut pane = at_rest("grok");
        pane.reads(Waiting::Nothing);
        for status in ["idle", "done"] {
            pane.engine(status);
            assert_eq!(judge(&pane, WAITED, NOW), Ok(()));
        }
        pane.turn_started(1);
        pane.engine("working");
        assert_eq!(judge(&pane, WAITED, NOW), Err(Hold::Working));
        assert_eq!(
            judge(
                &pane,
                Patience {
                    now: true,
                    ..WAITED
                },
                NOW
            ),
            Err(Hold::Working)
        );
        pane.engine("idle");
        pane.last_input_at_unix_ms += 1;
        assert_eq!(judge(&pane, WAITED, NOW), Err(Hold::Draft));
        pane.last_submit_at_unix_ms = pane.last_input_at_unix_ms;
        for wait in [Waiting::PlanApproval, Waiting::Question] {
            pane.reads(wait);
            assert_eq!(judge(&pane, WAITED, NOW), Err(Hold::AwaitingOperator));
        }
        pane.turn = Turn::Unread;
        pane.engine("idle");
        assert_eq!(judge(&pane, WAITED, NOW), Err(Hold::SessionUnread));
        pane.reads(Waiting::Nothing);
        assert_eq!(judge(&pane, WAITED, NOW), Ok(()));
    }

    #[test]
    fn each_missing_condition_alone_holds_the_letter_for_its_own_reason() {
        type Change = fn(&mut Observation);
        let cases: [(&str, Change, Hold); 9] = [
            ("kind", |pane| pane.actor.kind = "cursor".into(), Hold::Kind),
            ("session", |pane| pane.actor.session = None, Hold::Session),
            (
                "working",
                |pane| {
                    pane.engine("working");
                    pane.turn_started(NOW - 120_000);
                },
                Hold::Working,
            ),
            ("menu", |pane| pane.engine("blocked"), Hold::Blocked),
            (
                "unknown status",
                |pane| pane.engine("unknown"),
                Hold::Status,
            ),
            (
                "no sequence",
                |pane| pane.state_change_seq = None,
                Hold::Status,
            ),
            (
                "draft after the last submit",
                |pane| pane.last_input_at_unix_ms = NOW - 40_000,
                Hold::Draft,
            ),
            (
                "key within the quiet period",
                |pane| {
                    pane.last_input_at_unix_ms = NOW - 5_000;
                    pane.last_submit_at_unix_ms = NOW - 5_000;
                },
                Hold::Quiet,
            ),
            (
                "status changed within the quiet period",
                |pane| pane.status_changed_at_unix_ms = NOW - 5_000,
                Hold::Quiet,
            ),
        ];
        for (name, change, expected) in cases {
            let mut pane = at_rest("claude");
            change(&mut pane);
            assert_eq!(judge(&pane, WAITED, NOW), Err(expected), "{name}");
        }
    }

    /// PRD codex-plan-approval-hold D-06, D-07, B3, B6, B7: a plan waiting
    /// for the operator's approval holds the letter at `done` or `idle`, so
    /// does a session not read for the current state, and an agent whose
    /// read reports no turns is belled as before.
    #[test]
    fn a_session_waiting_for_the_operator_or_not_read_holds_the_letter() {
        for status in ["idle", "done"] {
            let mut pane = at_rest("codex");
            pane.engine(status);
            pane.reads(Waiting::Question);
            assert_eq!(
                judge(&pane, WAITED, NOW),
                Err(Hold::AwaitingOperator),
                "{status}"
            );
            pane.reads(Waiting::PlanApproval);
            assert_eq!(
                judge(&pane, WAITED, NOW),
                Err(Hold::AwaitingOperator),
                "{status}"
            );
            pane.turn = Turn::Unread;
            pane.engine(status);
            assert_eq!(
                judge(&pane, WAITED, NOW),
                Err(Hold::SessionUnread),
                "{status}"
            );
            pane.reads(Waiting::Nothing);
            assert_eq!(judge(&pane, WAITED, NOW), Ok(()), "{status}");
        }
        let claude = at_rest("claude");
        assert_eq!(claude.turn, Turn::NotReported);
        assert_eq!(judge(&claude, WAITED, NOW), Ok(()));
    }

    /// docs/delivery/letters-while-working.md, A letter from the agent it
    /// waits on: a letter that answers what its recipient waits on is not
    /// held by the agent's own question or plan approval, a plan approval
    /// read with no native question being the wait a session read alone
    /// gives, and waits as any letter while the agent works; a prompt on the
    /// screen still holds it. A menu over the composer is the composer read's
    /// to hold, right before typing
    /// (`an_answer_over_a_menu_is_held_by_the_composer_read_and_typed_once_the_composer_shows`).
    #[test]
    fn an_answer_is_belled_over_the_agents_own_wait_but_never_into_a_prompt() {
        let answer = Patience {
            answers: true,
            ..WAITED
        };
        for status in ["idle", "done"] {
            for wait in [Waiting::Question, Waiting::PlanApproval] {
                let mut pane = at_rest("codex");
                pane.engine(status);
                pane.reads(wait);
                assert_eq!(
                    judge(&pane, WAITED, NOW),
                    Err(Hold::AwaitingOperator),
                    "{status} {wait:?}"
                );
                assert_eq!(judge(&pane, answer, NOW), Ok(()), "{status} {wait:?}");
            }
            let mut pane = at_rest("codex");
            pane.engine(status);
            pane.reads(Waiting::Nothing);
            assert_eq!(judge(&pane, answer, NOW), Ok(()), "{status}");
        }
        for wait in [Waiting::Question, Waiting::PlanApproval] {
            let mut pane = at_rest("codex");
            pane.engine("blocked");
            pane.reads(wait);
            assert_eq!(judge(&pane, answer, NOW), Err(Hold::Blocked), "{wait:?}");
        }
        let mut pane = at_rest("codex");
        pane.engine("working");
        pane.turn_started(NOW - 1_000);
        pane.reads(Waiting::Question);
        assert_eq!(judge(&pane, answer, NOW), Err(Hold::Working), "mid-turn");
    }

    #[test]
    fn a_key_before_the_pane_started_working_was_consumed_but_one_after_is_a_draft() {
        // A menu answer at NOW-90s, then the agent worked from NOW-80s.
        let mut pane = at_rest("codex");
        pane.last_input_at_unix_ms = NOW - 90_000;
        pane.last_submit_at_unix_ms = NOW - 200_000;
        pane.turn_started(NOW - 80_000);
        assert_eq!(judge(&pane, WAITED, NOW), Ok(()));
        // The same key typed after work began is still a draft, minutes later.
        pane.last_input_at_unix_ms = NOW - 70_000;
        assert_eq!(judge(&pane, WAITED, NOW), Err(Hold::Draft));
        assert_eq!(judge(&pane, WAITED, NOW + 600_000), Err(Hold::Draft));
        // Submitting it ends the draft.
        pane.last_submit_at_unix_ms = NOW - 69_000;
        assert_eq!(judge(&pane, WAITED, NOW), Ok(()));
    }

    /// PRD letters-to-busy-agents D-01, D-04, D-05, D-09: a working pane is
    /// belled once the letter has waited five minutes of its work, counted
    /// from the later of its arrival and the start of the work; at once for
    /// a letter sent with `--now`; and never over a draft typed since the
    /// work began, nor before the engine confirmed the state.
    #[test]
    fn a_working_pane_is_belled_after_the_wait_or_at_once_for_a_now_letter_and_never_over_a_draft()
    {
        let arrived = |at| Patience {
            arrived_at_unix_ms: at,
            now: false,
            forced: false,
            answers: false,
        };
        let urgent = Patience {
            arrived_at_unix_ms: NOW - 1_000,
            now: true,
            forced: false,
            answers: false,
        };
        let mut pane = at_rest("claude");
        pane.turn_started(NOW - MID_TURN_WAIT_MS);
        pane.status_changed_at_unix_ms = NOW - MID_TURN_WAIT_MS;
        pane.engine("working");
        // Arrived as the work began: due at five minutes, not before.
        assert_eq!(judge(&pane, arrived(NOW - MID_TURN_WAIT_MS), NOW), Ok(()));
        assert_eq!(
            judge(&pane, arrived(NOW - MID_TURN_WAIT_MS), NOW - 1),
            Err(Hold::Working)
        );
        // Arrived a minute ago: waits from then.
        assert_eq!(judge(&pane, arrived(NOW - 60_000), NOW), Err(Hold::Working));
        assert_eq!(
            judge(
                &pane,
                arrived(NOW - 60_000),
                NOW - 60_000 + MID_TURN_WAIT_MS
            ),
            Ok(())
        );
        // Sent with --now: at the next gap, forty seconds into the work.
        pane.turn_started(NOW - 40_000);
        pane.status_changed_at_unix_ms = NOW - 40_000;
        pane.engine("working");
        assert_eq!(judge(&pane, urgent, NOW), Ok(()));
        assert_eq!(judge(&pane, arrived(NOW - 1_000), NOW), Err(Hold::Working));
        // A key typed since the work began is a draft: the letter waits.
        pane.last_input_at_unix_ms = NOW - 35_000;
        assert_eq!(judge(&pane, urgent, NOW), Err(Hold::Draft));
        pane.last_input_at_unix_ms = NOW - 60_000;
        // A working state the engine has not confirmed waits.
        pane.state_change_seq = None;
        pane.engine("working");
        assert_eq!(judge(&pane, urgent, NOW), Err(Hold::Working));
        // A kind no bell rings for is never typed into, working or not.
        let mut pane = at_rest("cursor");
        pane.engine("working");
        assert_eq!(judge(&pane, urgent, NOW), Err(Hold::Kind));
    }

    /// A recipient pane at rest on an engine whose agent answer carries
    /// the readiness flags the test sets, with one letter pending for it.
    /// The delivery store runs without its own doorbell, so the passes a test
    /// drives at its chosen times are the only ones (issues 809, 814, 831).
    struct Bell {
        runtime: Arc<Mutex<Runtime>>,
        client: Client,
        fake: Arc<crate::engine::fake::FakeEngine<'static>>,
        flags: Arc<Mutex<Value>>,
        letter: String,
        /// What the pane's visible screen shows when the engine reads it.
        screen: Arc<Mutex<String>>,
        /// What the screen shows once the next input is typed, as the agent
        /// draws it in its composer before it takes the input.
        typed_screen: Arc<Mutex<Option<String>>>,
        /// How the engine answers a read of that screen.
        read_answer: Arc<Mutex<ReadAnswer>>,
        /// A key that reaches the pane, at this time, while the engine answers
        /// the next read.
        key_during_read: Arc<Mutex<Option<u64>>>,
        /// A key arriving after the durable reservation, while the engine
        /// still answers with the native state the bell was admitted for.
        key_after_reservation: Arc<Mutex<Option<u64>>>,
        _worker: crate::delivery::worker::Worker,
        _root: tempfile::TempDir,
    }

    impl Bell {
        fn start(flags: Value) -> Self {
            Self::with_submission_error(flags, None)
        }

        fn with_submission_error(flags: Value, submission_error: Option<&'static str>) -> Self {
            Self::build("codex", flags, submission_error)
        }

        /// A recipient of agent `kind` (its engine name), showing `screen`.
        fn of_kind(kind: &'static str, screen: &str) -> Self {
            let bell = Self::build(kind, json!({}), None);
            *bell.screen.lock().unwrap() = screen.to_owned();
            bell
        }

        fn build(kind: &'static str, flags: Value, submission_error: Option<&'static str>) -> Self {
            use crate::delivery::Command;
            use crate::runtime::delivery::tests::{authority, fixture_of, recipient_at_rest};
            let root = tempfile::tempdir().unwrap();
            let (runtime, sender, _, path) = fixture_of(root.path(), kind);
            let flags = Arc::new(Mutex::new(flags));
            let answer = Arc::clone(&flags);
            let screen = Arc::new(Mutex::new(CODEX_EMPTY.to_owned()));
            let shown = Arc::clone(&screen);
            let typed_screen = Arc::new(Mutex::new(None::<String>));
            let drawn = Arc::clone(&typed_screen);
            let drawn_on = Arc::clone(&screen);
            let read_answer = Arc::new(Mutex::new(ReadAnswer::Screen));
            let answered = Arc::clone(&read_answer);
            let key_during_read = Arc::new(Mutex::new(None::<u64>));
            let typed_during_read = Arc::clone(&key_during_read);
            let key_after_reservation = Arc::new(Mutex::new(None::<u64>));
            let reserved_key = Arc::clone(&key_after_reservation);
            let owner = Arc::downgrade(&runtime);
            let fake = crate::engine::fake::FakeEngine::start(move |method, _| {
                use crate::engine::fake::{refused, reply, unanswered};
                match method {
                    "read_screen" => {
                        // The operator's key reaches the core while the
                        // engine answers, after the screen it answers was
                        // drawn.
                        if let Some(at) = typed_during_read.lock().unwrap().take()
                            && let Some(runtime) = owner.upgrade()
                        {
                            runtime
                                .lock()
                                .unwrap()
                                .note_delivery_key_at("recipient", at);
                        }
                        let truncated = match *answered.lock().unwrap() {
                            ReadAnswer::Screen => false,
                            ReadAnswer::Truncated => true,
                            ReadAnswer::Refused("timeout") => {
                                return unanswered("read timed out");
                            }
                            ReadAnswer::Refused(code) => {
                                return refused(code, "read refused");
                            }
                        };
                        reply(crate::engine::answers::PaneText {
                            text: shown.lock().unwrap().clone(),
                            truncated,
                        })
                    }
                    "prompt_agent" => match submission_error {
                        Some("timeout") => unanswered("submission timed out"),
                        Some(code) => refused(code, "submission refused"),
                        None => {
                            if let Some(typed) = drawn.lock().unwrap().take() {
                                *drawn_on.lock().unwrap() = typed;
                            }
                            reply(())
                        }
                    },
                    "delivery_agent" => {
                        if let Some(runtime) = owner.upgrade() {
                            let mut guard = runtime.lock().unwrap();
                            let reserved = guard
                                .delivery_state()
                                .unwrap()
                                .letters
                                .iter()
                                .any(|letter| letter.bell_in_flight());
                            if reserved && let Some(at) = reserved_key.lock().unwrap().take() {
                                guard.note_delivery_key_at("recipient", at);
                            }
                        }
                        let mut agent = json!({
                            "pane_id": "recipient", "terminal_id": "terminal",
                            "workspace_id": "w1", "tab_id": "w1:t1", "focused": false,
                            "revision": 1, "name": "recipient", "agent": kind,
                            "agent_status": "idle", "state_change_seq": 2,
                            "agent_session": {"source": "hook", "agent": kind,
                                "kind": "id", "value": "recipient-native"},
                        });
                        for (key, value) in answer.lock().unwrap().as_object().unwrap() {
                            agent[key] = value.clone();
                        }
                        reply(crate::engine::fake::delivery_agent(&agent))
                    }
                    "submit_text" | "press_key" | "paste_text" | "send_keys" => reply(()),
                    other => panic!("unexpected {other}"),
                }
            });
            let recipient = recipient_at_rest(
                &mut runtime.lock().unwrap(),
                "recipient-native",
                &fake,
                kind,
            );
            let (worker, client) = crate::delivery::worker::Worker::store(
                Arc::downgrade(&runtime),
                crate::handle::ChangeNotifier::noop(),
                path,
            )
            .unwrap();
            // A timed producer, the doorbell's own loop above all, would
            // pass on the real clock beside the test's passes and add a
            // question or a bell whenever a test outlives its cadence
            // (issues 798, 802, 809, 814, 831).
            assert_eq!(
                worker.producers(),
                0,
                "a second doorbell would race the test's passes"
            );
            let sent = client
                .submit(
                    Effect::Command {
                        authority: authority(&sender),
                        actor: sender.clone(),
                        target: Some(Box::new(recipient)),
                        command: Box::new(Command::Send {
                            target: "recipient".into(),
                            intent: "report".into(),
                            body: "private".into(),
                            kind: "report".into(),
                            now: false,
                            force: false,
                        }),
                        language: crate::model::InterfaceLanguage::English,
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
            Self {
                runtime,
                client,
                fake,
                flags,
                screen,
                typed_screen,
                read_answer,
                key_during_read,
                key_after_reservation,
                letter: sent["id"].as_str().unwrap().to_owned(),
                _worker: worker,
                _root: root,
            }
        }

        /// One doorbell pass at `at`, and the reasons it logged.
        fn pass(&self, doorbell: &mut Doorbell, at: u64) -> Vec<Value> {
            let stop = AtomicBool::new(false);
            let ((), records) = crate::diagnostics::capture(|| {
                doorbell.pass(&self.runtime, &self.client, &stop, at)
            });
            records
                .into_iter()
                .filter(|record| record["letter_id"] == self.letter.as_str())
                .collect()
        }

        /// The recipient acknowledges letter `id`, its receipt.
        fn ack(&self, id: &str) {
            use crate::delivery::Command;
            use crate::runtime::delivery::tests::{authority, observed};
            let recipient = observed(&self.runtime.lock().unwrap(), "recipient").actor;
            self.client
                .submit(
                    Effect::Command {
                        authority: authority(&recipient),
                        actor: recipient,
                        target: None,
                        command: Box::new(Command::Ack { id: id.into() }),
                        language: crate::model::InterfaceLanguage::English,
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
        }

        /// Another letter from the same sender to the same pane, pending.
        fn send_another(&self, intent: &str, now: bool) -> String {
            self.send_with(intent, "report", now, false)
        }

        /// Another letter of `kind` from the same sender to the same pane.
        fn send_kind(&self, intent: &str, kind: &str, now: bool, force: bool) -> String {
            self.send_with(intent, kind, now, force)
        }

        /// Another letter as `--force` records it, its composer already read
        /// empty when it was sent.
        fn send_forced(&self, intent: &str) -> String {
            self.send_with(intent, "report", false, true)
        }

        fn letter_forced(&self, id: &str) -> bool {
            let guard = self.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == id)
                .unwrap()
                .forced
        }

        fn send_with(&self, intent: &str, kind: &str, now: bool, force: bool) -> String {
            use crate::delivery::Command;
            use crate::runtime::delivery::tests::authority;
            let (sender, recipient) = {
                use crate::runtime::delivery::tests::observed;
                let guard = self.runtime.lock().unwrap();
                (
                    observed(&guard, "sender").actor,
                    observed(&guard, "recipient"),
                )
            };
            let sent = self
                .client
                .submit(
                    Effect::Command {
                        authority: authority(&sender),
                        actor: sender,
                        target: Some(Box::new(recipient)),
                        command: Box::new(Command::Send {
                            target: "recipient".into(),
                            intent: intent.into(),
                            body: "private".into(),
                            kind: kind.into(),
                            now,
                            force,
                        }),
                        language: crate::model::InterfaceLanguage::English,
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
            sent["id"].as_str().unwrap().to_owned()
        }

        /// The pane as the core observes it: working since `since`, confirmed
        /// by the engine, with no key typed since.
        fn working_since(&self, since: u64) {
            crate::runtime::delivery::tests::observe_working_since(
                &mut self.runtime.lock().unwrap(),
                "recipient",
                since,
            );
            *self.flags.lock().unwrap() = json!({"agent_status": "working"});
        }

        /// What the pane was typed, in order.
        fn typed(&self) -> Vec<Value> {
            self.fake.calls_of("prompt_agent")
        }

        /// How many times the pane's screen was read.
        fn reads(&self) -> usize {
            self.fake.calls_of("read_screen").len()
        }

        /// Hide knows the recipient's Codex as `0.163.0`, as the hook
        /// diagnosis reads it, and that version's composer check passed or
        /// failed, or has not run.
        fn know_version(&self, checked: Option<bool>) {
            use hide_agent_hooks::{
                AgentRuntime, Diagnosis, HOOK_ENTRY_VERSION, HookStatus, MemoryCompatibility,
                RuntimeDiagnosis,
            };
            let mut guard = self.runtime.lock().unwrap();
            guard.ingest_hook_diagnosis(Diagnosis {
                runtimes: vec![RuntimeDiagnosis {
                    runtime: AgentRuntime::Codex,
                    label: "Codex".into(),
                    path: String::new(),
                    status: HookStatus::Installed {
                        version: HOOK_ENTRY_VERSION,
                    },
                    current_version: HOOK_ENTRY_VERSION,
                    memory_compatibility: MemoryCompatibility::Supported {
                        version: "0.163.0".into(),
                    },
                }],
                last_report_failure: None,
                versions: Default::default(),
                records_error: None,
            });
            if let Some(passed) = checked {
                let miss = (!passed).then_some("not_placeholder");
                guard.record_composer_check("codex", "0.163.0", miss, now());
            }
        }

        fn asked(&self) -> usize {
            self.fake.calls_of("delivery_agent").len()
        }

        fn line(&self) -> Option<String> {
            let guard = self.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == self.letter)
                .unwrap()
                .bell_line
                .clone()
        }

        fn attempts(&self) -> u8 {
            let guard = self.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == self.letter)
                .unwrap()
                .attempts()
        }
    }

    /// A bell typed into an agent that rests without its prompt hook ever
    /// recording it (a screen of its own took the line) is unconfirmed once
    /// the record wait passed: its sender is told once, by Hide's own
    /// `hide:input`, with the recipient's pane and how to read and answer it,
    /// and the recipient's row shows it to the operator only after the
    /// sender's grace (`docs/delivery.md`, Input an agent did not take).
    #[test]
    fn a_bell_the_agent_never_recorded_tells_its_sender_then_the_operator() {
        use crate::delivery::typed::{PARENT_GRACE_MS, RECORD_WAIT_MS, REREAD_WAIT_MS};
        let bell = Bell::start(json!({}));
        // The daemon's store, which Hide's own notices go through.
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let notices = input_notices;
        // Within the record wait nothing is owed yet.
        bell.pass(&mut doorbell, start + RECORD_WAIT_MS / 2);
        assert!(notices(&bell).is_empty());
        // Past it, the recipient's session is read once more first.
        bell.pass(&mut doorbell, start + RECORD_WAIT_MS + 1_000);
        assert!(
            notices(&bell).is_empty(),
            "nothing is told before the fresh read"
        );
        let late = start + RECORD_WAIT_MS + 1_000 + REREAD_WAIT_MS;
        bell.pass(&mut doorbell, late);
        let sent = notices(&bell);
        assert_eq!(sent.len(), 1, "the sender is told once");
        let notice = &sent[0];
        assert_eq!(notice.subject, format!("letter:{}", bell.letter));
        assert!(notice.news, "the sender reads it once");
        let first_line = notice.line.lines().next().unwrap();
        assert!(
            first_line.contains(&format!("your letter {}", bell.letter))
                && first_line.contains("hide pane read recipient"),
            "{first_line}"
        );
        assert!(notice.line.contains("Hide does not check consent"));
        bell.pass(&mut doorbell, late + 1_000);
        assert_eq!(notices(&bell).len(), 1, "a later pass tells nothing more");
        assert_eq!(bell.typed().len(), 1, "nothing is typed again unasked");
        // The recipient's row shows it once the sender's grace passed.
        let asks = |at: u64| bell.runtime.lock().unwrap().input_asks(at);
        assert!(asks(late + PARENT_GRACE_MS / 2).is_empty());
        let shown = asks(late + PARENT_GRACE_MS);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].0, "recipient");
        assert_eq!(
            shown[0].2,
            crate::model::AskSubject::InputUnconfirmed {
                input: crate::delivery::typed::InputKind::Letter,
                spent: false,
                held: false,
            }
        );
    }

    /// B4: a letter to a recipient in its pane is never ended by time: a
    /// doorbell pass long after what was once its hour leaves it pending.
    #[test]
    fn a_letter_past_the_old_hour_stays_pending() {
        let bell = Bell::start(json!({"agent_status": "working", "state_change_seq": null}));
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        bell.pass(&mut doorbell, start + 2 * 60 * 60 * 1_000);
        let ledger = bell.runtime.lock().unwrap().delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == bell.letter)
            .unwrap();
        assert_eq!(letter.state, State::Pending);
    }

    /// What Hide's own `hide:input` told senders about bells not taken.
    /// The status cells Hide holds for the letter's sender: the notices that
    /// were letters before (PRD letters-missions-simplify D-16).
    fn input_notices(bell: &Bell) -> Vec<crate::runtime::StatusCell> {
        let guard = bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().ok();
        let sender = crate::runtime::delivery::tests::observed(&guard, "sender").actor;
        let key = crate::runtime::status_recipient(ledger.as_deref(), &sender);
        guard.cells_of(&key)
    }

    /// Whether `cell` tells its sender the letter's bells are spent.
    fn spent(cell: &crate::runtime::StatusCell) -> bool {
        cell.line.contains("bells are spent")
    }

    /// The recipient's own prompt hook asks with `prompt`'s digest.
    fn prompt_pull(bell: &Bell, prompt: &str) -> Value {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let recipient = observed(&bell.runtime.lock().unwrap(), "recipient").actor;
        bell.client
            .submit(
                Effect::Command {
                    authority: authority(&recipient),
                    actor: recipient,
                    target: None,
                    command: Box::new(Command::Pull {
                        prompt_digest: Some(hide_agent_hooks::delivery::prompt_digest(prompt)),
                        session: Some("recipient-native".into()),
                        point: hide_node_link::panes::PullPoint::Prompt,
                        bundle: true,
                    }),
                    language: crate::model::InterfaceLanguage::English,
                },
                Duration::from_secs(5),
            )
            .unwrap()
    }

    /// The passes a resting pane gets after its bell's turn ended, through
    /// the record wait and the fresh read and past the retry timer.
    fn passes_after_the_turn(bell: &Bell, doorbell: &mut Doorbell, start: u64) {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start + 10,
        );
        let late = start + RECORD_WAIT_MS + 1_000;
        for at in [
            late,
            late + REREAD_WAIT_MS,
            late + REREAD_WAIT_MS + RETRY_LIMIT_MS,
        ] {
            bell.pass(doorbell, at);
        }
    }

    /// Confirms `ids` for `bell`'s recipient, as a prompt hook does after
    /// flushing the letter bodies to stdout.
    fn prompt_confirm(bell: &Bell, ids: Vec<String>) -> Value {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let recipient = observed(&bell.runtime.lock().unwrap(), "recipient").actor;
        bell.client
            .submit(
                Effect::Command {
                    authority: authority(&recipient),
                    actor: recipient,
                    target: None,
                    command: Box::new(Command::Confirm { ids }),
                    language: crate::model::InterfaceLanguage::English,
                },
                Duration::from_secs(5),
            )
            .unwrap()
    }

    #[test]
    fn a_panic_elsewhere_under_the_core_lock_costs_no_bell() {
        let bell = Bell::start(json!({}));
        crate::recover::tests::panic_under(&bell.runtime);
        bell.pass(&mut Doorbell::default(), now());
        assert_eq!(bell.typed().len(), 1);
    }

    /// A timely prompt hook pulls the letter, prints it, and confirms it: the
    /// letter is delivered once, never belled again, tells its sender nothing,
    /// and the operator's next prompt promises no waiting letter.
    #[test]
    fn a_confirmed_bell_is_delivered_once_and_never_typed_again() {
        let bell = Bell::start(json!({}));
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let pulled = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(pulled["ids"], json!([bell.letter]));
        prompt_confirm(&bell, vec![bell.letter.clone()]);
        assert_eq!(letter_state(&bell), (State::Delivered, Some(true)));
        passes_after_the_turn(&bell, &mut doorbell, start);
        assert_eq!(bell.typed().len(), 1, "no second bell");
        assert!(input_notices(&bell).is_empty(), "no sender is told");
        // The operator's own prompt brings no letter body and promises none.
        let operator = prompt_pull(&bell, "the operator's own prompt");
        assert_eq!(operator["ids"], json!([]));
        assert_eq!(operator["context"], "");
    }

    /// When the store processes a prompt hook's pull after the hook timed out,
    /// was killed, or lost its connection before printing the letter (so no
    /// `Command::Confirm` and no owed confirmation file exists), the letter
    /// stays pending and unconfirmed and is belled again without `hide inbox`,
    /// then delivered once when the retry bell's hook confirms.
    #[test]
    fn an_unconfirmed_pull_does_not_mark_the_letter_delivered_and_rings_again() {
        let bell = Bell::start(json!({}));
        let home = tempfile::tempdir().unwrap();
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                home.path().to_path_buf(),
            ))));
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        // The store processes the prompt hook's pull, while the hook itself
        // gave up before printing (no Command::Confirm and no owed record).
        let pulled = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(pulled["ids"], json!([bell.letter]));
        assert_eq!(letter_state(&bell), (State::Pending, Some(false)));
        // The bell's turn ends and the quiet period has settled (dated in the
        // past so the store's wall clock also reads the pane quiet when
        // reserving bell #2).
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        let settled = start + crate::delivery::INPUT_QUIET_MS + 1_000;
        bell.pass(&mut doorbell, settled);
        assert_eq!(
            bell.typed().len(),
            2,
            "an unconfirmed pull must not suppress the next bell"
        );
        assert_eq!(letter_state(&bell), (State::Pending, Some(false)));
        // The retry bell's hook succeeds and confirms: no third bell ever rings.
        let retry_pull = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(retry_pull["ids"], json!([bell.letter]));
        prompt_confirm(&bell, vec![bell.letter.clone()]);
        assert_eq!(letter_state(&bell), (State::Delivered, Some(true)));
        passes_after_the_turn(&bell, &mut doorbell, settled);
        assert_eq!(bell.typed().len(), 2, "delivered once after retry");
    }

    /// The same rule holds for a `reply` letter (the exact case reported in
    /// review-4257-r2.md): an unconfirmed pull leaves the reply pending and
    /// rings again without `hide inbox`.
    #[test]
    fn an_unconfirmed_pull_for_a_reply_rings_again_until_confirmed() {
        let bell = Bell::start(json!({}));
        let home = tempfile::tempdir().unwrap();
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                home.path().to_path_buf(),
            ))));
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger
                .letters
                .iter_mut()
                .find(|letter| letter.id == bell.letter)
                .unwrap()
                .kind = "reply".into();
            guard.publish_delivery(Arc::new(ledger), false);
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let pulled = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(pulled["ids"], json!([bell.letter]));
        assert_eq!(letter_state(&bell), (State::Pending, Some(false)));
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        let settled = start + crate::delivery::INPUT_QUIET_MS + 1_000;
        bell.pass(&mut doorbell, settled);
        assert_eq!(bell.typed().len(), 2, "unconfirmed reply rings again");
        let retry_pull = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(retry_pull["ids"], json!([bell.letter]));
        prompt_confirm(&bell, vec![bell.letter.clone()]);
        assert_eq!(letter_state(&bell), (State::Delivered, Some(true)));
    }

    /// The bell opened a turn whose prompt hook ended before it could ask for
    /// the letter, as on a loaded machine, and the agent's session file says
    /// the agent took the line. While that turn works the line is not typed a
    /// second time, `--now` letter or not: the turn's own hooks ask again. It
    /// is typed again once that turn rests without the letter, once it worked a
    /// bell round without it, and into the work of a prompt that came after it;
    /// a line the agent never took is typed again into the same work.
    #[test]
    fn a_bell_the_agent_took_is_not_typed_again_while_its_turn_works() {
        // What the session file holds after the bell, and the typings after a
        // look inside the round, and after one past it.
        for (recorded, inside, past) in [
            (&["bell"][..], 1, 2),
            (&["another prompt"][..], 2, 2),
            (&["bell", "another prompt"][..], 2, 2),
        ] {
            let bell = Bell::start(json!({}));
            bell.runtime
                .lock()
                .unwrap()
                .install_delivery_client(bell.client.clone());
            bell.ack(&bell.letter);
            let urgent = bell.send_another("urgent", true);
            let mut doorbell = Doorbell::default();
            let start = now();
            bell.pass(&mut doorbell, start);
            assert_eq!(bell.typed().len(), 1);
            let line = {
                let guard = bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                let letter = ledger.letters.iter().find(|letter| letter.id == urgent);
                letter.unwrap().bell_line.clone().unwrap()
            };
            crate::runtime::typed_input::tests::record_requests(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                "codex",
                recorded.iter().map(|text| {
                    if *text == "bell" {
                        line.as_str()
                    } else {
                        *text
                    }
                }),
                now(),
            );
            // Its turn has worked past the quiet period, dated in the past so
            // the store's own clock reads it so too.
            bell.working_since(start - 60_000);
            bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
            assert_eq!(bell.typed().len(), inside, "{recorded:?}");
            bell.pass(&mut doorbell, start + BELL_ROUND_MS + 60_000);
            assert!(bell.typed().len() >= past, "{recorded:?}: a round later");
        }
        let bell = Bell::start(json!({}));
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        let line = bell.line().unwrap();
        crate::runtime::typed_input::tests::record_requests(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            "codex",
            [line.as_str()].into_iter(),
            now(),
        );
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
        assert_eq!(bell.typed().len(), 2, "the turn rested without the letter");
    }

    /// Even if the recipient's pane never changes episode after an unconfirmed
    /// pull (as in the reviewer's probe), the letter still rings again after
    /// `BELL_ROUND_MS` instead of staying silent forever.
    #[test]
    fn an_unconfirmed_pull_in_an_unchanged_episode_rings_again_after_a_round() {
        let bell = Bell::start(json!({}));
        let home = tempfile::tempdir().unwrap();
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                home.path().to_path_buf(),
            ))));
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let pulled = prompt_pull(&bell, &bell.line().unwrap());
        assert_eq!(pulled["ids"], json!([bell.letter]));
        bell.pass(&mut doorbell, start + BELL_ROUND_MS - 1);
        assert_eq!(bell.typed().len(), 1, "still announced within the round");
        bell.pass(&mut doorbell, start + BELL_ROUND_MS);
        assert_eq!(
            bell.typed().len(),
            2,
            "rings again after a round when the pull was never confirmed"
        );
    }

    /// An older hook that sends `bundle: false` works both ways with the new
    /// core: timely confirmation delivers once, while a pull that never
    /// confirms stays pending and rings again.
    #[test]
    fn a_legacy_hook_pull_rings_again_when_unconfirmed_and_delivers_once_when_confirmed() {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let bell = Bell::start(json!({}));
        let home = tempfile::tempdir().unwrap();
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                home.path().to_path_buf(),
            ))));
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let legacy_pull = |prompt: &str| {
            let recipient = observed(&bell.runtime.lock().unwrap(), "recipient").actor;
            bell.client
                .submit(
                    Effect::Command {
                        authority: authority(&recipient),
                        actor: recipient,
                        target: None,
                        command: Box::new(Command::Pull {
                            prompt_digest: Some(hide_agent_hooks::delivery::prompt_digest(prompt)),
                            session: Some("recipient-native".into()),
                            point: hide_node_link::panes::PullPoint::Prompt,
                            bundle: false,
                        }),
                        language: crate::model::InterfaceLanguage::English,
                    },
                    Duration::from_secs(5),
                )
                .unwrap()
        };
        assert_eq!(
            legacy_pull(&bell.line().unwrap())["ids"],
            json!([bell.letter])
        );
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        let settled = start + crate::delivery::INPUT_QUIET_MS + 1_000;
        bell.pass(&mut doorbell, settled);
        assert_eq!(bell.typed().len(), 2, "unconfirmed legacy pull rings again");
        assert_eq!(
            legacy_pull(&bell.line().unwrap())["ids"],
            json!([bell.letter])
        );
        prompt_confirm(&bell, vec![bell.letter.clone()]);
        assert_eq!(letter_state(&bell), (State::Delivered, Some(true)));
        passes_after_the_turn(&bell, &mut doorbell, settled);
        assert_eq!(bell.typed().len(), 2, "no third bell after legacy confirm");
    }

    /// After an upgrade from an earlier build that persisted `handed: true`
    /// without confirmation: if an owed confirmation file exists on disk, the
    /// doorbell settles it to `delivered` without ringing again; if none
    /// exists, the doorbell rescues the letter and rings again.
    #[test]
    fn a_legacy_handed_pending_letter_is_settled_if_owed_and_rescued_otherwise() {
        for with_owed in [true, false] {
            let bell = Bell::start(json!({}));
            let home = tempfile::tempdir().unwrap();
            {
                let mut guard = bell.runtime.lock().unwrap();
                guard.install_delivery_client(bell.client.clone());
                guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                    home.path().to_path_buf(),
                ))));
            }
            let start = now();
            // Simulate a ledger upgraded from an earlier build where a bell
            // pull set `handed: true` while `hook_confirmed` remained false.
            bell.pass(&mut Doorbell::default(), start);
            assert_eq!(bell.typed().len(), 1);
            {
                let mut guard = bell.runtime.lock().unwrap();
                let mut ledger = (*guard.delivery_state().unwrap()).clone();
                let letter = ledger
                    .letters
                    .iter_mut()
                    .find(|letter| letter.id == bell.letter)
                    .unwrap();
                letter.handed = true;
                letter.handed_at_unix_ms = Some(start);
                guard.publish_delivery(Arc::new(ledger), false);
            }
            if with_owed {
                let records =
                    hide_agent_hooks::route::records_of_state(home.path(), None, None).unwrap();
                let folder = hide_agent_hooks::owed::folder_in(&records);
                hide_agent_hooks::owed::owe_in(
                    &folder,
                    "recipient",
                    "recipient-native",
                    std::slice::from_ref(&bell.letter),
                    start,
                )
                .unwrap();
            }
            let mut restarted = Doorbell::default();
            bell.pass(&mut restarted, start + OWED_SETTLE_MS + 1);
            if with_owed {
                assert_eq!(
                    letter_state(&bell),
                    (State::Delivered, Some(true)),
                    "owed confirmation settles legacy handed letter"
                );
                assert_eq!(bell.typed().len(), 1, "no duplicate bell");
            } else {
                assert_eq!(
                    bell.typed().len(),
                    2,
                    "legacy handed letter without owed confirmation is rescued"
                );
            }
        }
    }

    /// If Hide restarts right after a prompt pull: within `OWED_SETTLE_MS` the
    /// doorbell waits for the hook to finish confirming or writing its owed
    /// record; once past `OWED_SETTLE_MS`, it settles an owed record without
    /// ringing again, and rings again when no owed record exists (e.g. Hide
    /// exited before the reply reached the hook).
    #[test]
    fn a_restarted_doorbell_waits_then_settles_owed_or_rings_if_unowed() {
        for with_owed in [true, false] {
            let owing = Owing::start(Vec::new());
            if !with_owed {
                let folder = hide_agent_hooks::owed::folder_in(&owing.records);
                std::fs::remove_file(folder.join("recipient.json")).unwrap();
            }
            let handed_at = {
                let guard = owing.bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                ledger
                    .letters
                    .iter()
                    .find(|letter| letter.id == owing.bell.letter)
                    .unwrap()
                    .handed_at_unix_ms
                    .unwrap()
            };
            let mut restarted = Doorbell::default();
            // Inside OWED_SETTLE_MS, the restarted doorbell neither rings nor
            // assumes the hook failed.
            owing
                .bell
                .pass(&mut restarted, handed_at + OWED_SETTLE_MS - 1);
            assert_eq!(owing.bell.typed().len(), 1, "waits for hook budget");
            // Past OWED_SETTLE_MS, it checks OwedConfirmations first.
            owing.bell.pass(&mut restarted, handed_at + OWED_SETTLE_MS);
            if with_owed {
                assert_eq!(
                    letter_state(&owing.bell),
                    (State::Delivered, Some(true)),
                    "settled from owed confirmation after restart"
                );
                assert!(!owing.kept());
                assert_eq!(owing.bell.typed().len(), 1, "no duplicate bell");
            } else {
                assert_eq!(
                    owing.bell.typed().len(),
                    2,
                    "rings again when nothing was owed after restart"
                );
            }
        }
    }

    /// A `--now` letter whose prompt hook printed it and missed `LetterConfirm`
    /// (writing an owed confirmation) is settled before a mid-turn retry bell
    /// can ring while the recipient keeps working past the quiet period.
    #[test]
    fn a_working_now_letter_with_an_owed_confirmation_is_settled_before_ringing_again() {
        let mut owing = Owing::start(Vec::new());
        // Mark the letter immediate (`--now`), as letters to a mission
        // Conductor are, and move the recipient into a long working turn.
        {
            let mut guard = owing.bell.runtime.lock().unwrap();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger
                .letters
                .iter_mut()
                .find(|letter| letter.id == owing.bell.letter)
                .unwrap()
                .immediate = true;
            guard.publish_delivery(Arc::new(ledger), false);
        }
        owing.bell.working_since(owing.later);
        // Past the 30s quiet period while still working, the doorbell checks
        // OwedConfirmations before ringing mid-turn and confirms the letter.
        owing.bell.pass(
            &mut owing.doorbell,
            owing.later + crate::delivery::INPUT_QUIET_MS + 1_000,
        );
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
        assert!(!owing.kept());
        assert_eq!(owing.bell.typed().len(), 1, "no mid-turn duplicate bell");
    }

    /// When all three bells fail to confirm (even if the agent's session file
    /// recorded the bell line each time), the doorbell stops ringing for the
    /// round and notifies the sender once via the existing unconfirmed-input
    /// status cell.
    #[test]
    fn three_unconfirmed_bells_notify_the_sender_once_even_when_bell_lines_are_recorded() {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        let bell = Bell::start(json!({}));
        let home = tempfile::tempdir().unwrap();
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.install_worker_context(
                Arc::downgrade(&bell.runtime),
                crate::handle::ChangeNotifier::noop(),
            );
            guard.use_own_node(Arc::new(hide_node::Local::new(Some(
                home.path().to_path_buf(),
            ))));
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        let mut at = start;
        for expected in 1..=3 {
            bell.pass(&mut doorbell, at);
            assert_eq!(bell.typed().len(), expected);
            let line = bell.line().unwrap();
            let pulled = prompt_pull(&bell, &line);
            assert_eq!(pulled["ids"], json!([bell.letter]));
            let typed_at = {
                let guard = bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                ledger
                    .letters
                    .iter()
                    .find(|letter| letter.id == bell.letter)
                    .unwrap()
                    .bell_typed_at_unix_ms
                    .unwrap()
            };
            crate::runtime::typed_input::tests::record_request(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                "codex",
                &line,
                typed_at + 500,
            );
            crate::runtime::delivery::tests::observe_turn_ended(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                start - 60_000 + (expected as u64) * 100,
            );
            at += crate::delivery::INPUT_QUIET_MS + 1_000;
        }
        // Exhausted: no 4th bell rings before BELL_ROUND_MS, and the sender is
        // told once after the record wait and reread settle.
        bell.pass(&mut doorbell, at);
        assert_eq!(bell.typed().len(), 3, "bounded at 3 bells per round");
        let after_reread = at + RECORD_WAIT_MS + REREAD_WAIT_MS + 1_000;
        bell.pass(&mut doorbell, after_reread);
        until(|| !input_notices(&bell).is_empty());
        assert_eq!(input_notices(&bell).len(), 1, "sender notified once");
        bell.pass(&mut doorbell, after_reread + RETRY_LIMIT_MS);
        assert_eq!(bell.typed().len(), 3, "no endless ringing");
        assert_eq!(input_notices(&bell).len(), 1, "not spammed");
    }

    /// The state of `bell`'s letter and whether its receipt came.
    fn letter_state(bell: &Bell) -> (State, Option<bool>) {
        let guard = bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == bell.letter)
            .unwrap();
        (letter.state, letter.hook_confirmed)
    }

    /// This machine's node, which fails the asks the test lets it fail, the
    /// last of `failures` first, and answers as `hide_node::Local` otherwise.
    struct FailingNode {
        node: hide_node::Local,
        failures: Mutex<Vec<hide_node_link::LinkError>>,
    }

    impl crate::node_access::NodeLink for FailingNode {
        fn call(
            &self,
            call: hide_node_link::protocol::Call,
            timeout: Duration,
        ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
            if matches!(
                call,
                hide_node_link::protocol::Call::OwedConfirmations { .. }
            ) && let Some(failure) = self.failures.lock().unwrap().pop()
            {
                return Err(failure);
            }
            self.node.call(call, timeout)
        }
    }

    /// A letter whose bell its recipient's prompt hook took and printed and
    /// could not confirm, and which kept the confirmation on the pane's
    /// machine (`hide_agent_hooks::owed`), as on a device whose helper was
    /// just placed (2026-11-08), with `failures` its node answers the asks
    /// with first.
    struct Owing {
        bell: Bell,
        /// The doorbell that typed the first bell (running daemon, not restarted).
        doorbell: Doorbell,
        /// The account the node answers for, kept alive for the folder below.
        _home: tempfile::TempDir,
        /// The records folder this machine's node reads: it answers for the
        /// home above with no state folder of its own and belongs to no
        /// installation, so the route names the account's own folder, once
        /// (`hide_agent_hooks::route::records_of_state`).
        records: std::path::PathBuf,
        /// A minute after the handover, well after the hook ended.
        later: u64,
    }

    impl Owing {
        fn start(failures: Vec<hide_node_link::LinkError>) -> Self {
            let bell = Bell::start(json!({}));
            bell.runtime
                .lock()
                .unwrap()
                .install_delivery_client(bell.client.clone());
            let home = tempfile::tempdir().unwrap();
            bell.runtime
                .lock()
                .unwrap()
                .use_own_node(Arc::new(FailingNode {
                    node: hide_node::Local::new(Some(home.path().to_path_buf())),
                    failures: Mutex::new(failures),
                }));
            let start = now();
            let mut doorbell = Doorbell::default();
            bell.pass(&mut doorbell, start);
            let handed = prompt_pull(&bell, &bell.line().unwrap());
            assert_eq!(handed["ids"], json!([bell.letter]));
            // The hook writes where its own daemon reads: it names no state
            // folder and no installation of its own, and the route names the
            // account's folder for both the writer and the node.
            let records =
                hide_agent_hooks::route::records_of_state(home.path(), None, None).unwrap();
            let folder = hide_agent_hooks::owed::folder_in(&records);
            hide_agent_hooks::owed::owe_in(
                &folder,
                "recipient",
                "recipient-native",
                std::slice::from_ref(&bell.letter),
                start,
            )
            .unwrap();
            Self {
                bell,
                doorbell,
                _home: home,
                records,
                later: now() + 60_000,
            }
        }

        /// Whether the pane's machine still keeps the confirmation.
        fn kept(&self) -> bool {
            hide_agent_hooks::owed::folder_in(&self.records)
                .join("recipient.json")
                .exists()
        }

        /// The engine's state of the pane moves to `status` at `at`.
        fn moves(&self, status: &str, at: u64) {
            crate::runtime::delivery::tests::state_moved(
                &mut self.bell.runtime.lock().unwrap(),
                "recipient",
                status,
                at,
            );
        }
    }

    /// The letter is delivered with its receipt once its pane rests after
    /// the handover, with no prompt after it, and the pane's machine keeps
    /// nothing; not while the pane works, nor in the rest it was handed in.
    #[test]
    fn a_handed_letter_no_hook_confirmed_is_delivered_when_its_pane_rests() {
        let mut owing = Owing::start(Vec::new());
        owing.bell.pass(&mut owing.doorbell, owing.later);
        assert!(owing.kept(), "the rest the letter was handed in");
        owing.bell.working_since(owing.later);
        owing.bell.pass(&mut owing.doorbell, owing.later + 1);
        assert!(owing.kept(), "the pane works");
        assert_eq!(letter_state(&owing.bell), (State::Pending, Some(false)));
        crate::runtime::delivery::tests::end_turn(
            &mut owing.bell.runtime.lock().unwrap(),
            "recipient",
            owing.later + 2,
        );
        *owing.bell.flags.lock().unwrap() = json!({"agent_status": "idle"});
        owing.bell.pass(&mut owing.doorbell, owing.later + 3);
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
        assert!(!owing.kept());
        assert_eq!(owing.bell.typed().len(), 1, "no second bell");
    }

    /// A turn no read saw working, one that began and ended between two
    /// reads as a short device turn does, is a rest after the handover; a
    /// state the engine does not know is not a rest.
    #[test]
    fn a_handed_letter_is_asked_for_after_a_short_turn_and_not_in_an_unknown_state() {
        let owing = Owing::start(Vec::new());
        let mut doorbell = Doorbell::default();
        owing.moves("unknown", owing.later);
        owing.bell.pass(&mut doorbell, owing.later + 1);
        assert!(owing.kept());
        owing.moves("idle", owing.later + 2);
        owing.bell.pass(&mut doorbell, owing.later + 3);
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
        assert!(!owing.kept());
    }

    /// A node that answered nothing is owed is not asked again while the
    /// pane stays in the same state, and is asked once more when its state
    /// moves again, so a confirmation a later hook kept is still taken in.
    #[test]
    fn a_handed_letter_is_asked_about_again_once_its_pane_state_moves() {
        let owing = Owing::start(Vec::new());
        let folder = hide_agent_hooks::owed::folder_in(&owing.records);
        let record = std::fs::read(folder.join("recipient.json")).unwrap();
        std::fs::remove_file(folder.join("recipient.json")).unwrap();
        let mut doorbell = Doorbell::default();
        owing.moves("idle", owing.later);
        owing.bell.pass(&mut doorbell, owing.later + 1);
        std::fs::write(folder.join("recipient.json"), record).unwrap();
        owing.bell.pass(&mut doorbell, owing.later + 2);
        assert!(owing.kept(), "not asked again in the same state");
        assert_eq!(letter_state(&owing.bell), (State::Pending, Some(false)));
        owing.moves("idle", owing.later + 3);
        owing.bell.pass(&mut doorbell, owing.later + 4);
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
        assert!(!owing.kept());
    }

    /// An ask the link did not carry is made again once the bell's first
    /// retry delay has passed, not before.
    #[test]
    fn an_owed_ask_that_did_not_get_through_is_made_again_after_the_retry_delay() {
        let owing = Owing::start(vec![hide_node_link::LinkError::NotConnected(
            "link down".into(),
        )]);
        let mut doorbell = Doorbell::default();
        owing.moves("idle", owing.later);
        owing.bell.pass(&mut doorbell, owing.later + 1);
        owing.bell.pass(&mut doorbell, owing.later + RETRY_FIRST_MS);
        assert!(owing.kept(), "not before the delay");
        owing
            .bell
            .pass(&mut doorbell, owing.later + 1 + RETRY_FIRST_MS);
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
        assert!(!owing.kept());
    }

    /// A node that refused the ask, as one that does not know it does, is
    /// not asked about the letter again.
    #[test]
    fn an_owed_ask_the_node_refused_is_not_made_again() {
        let owing = Owing::start(vec![hide_node_link::LinkError::Refused(
            hide_node_link::HostError::new(hide_node_link::ErrorCode::InvalidRequest, "unknown"),
        )]);
        let mut doorbell = Doorbell::default();
        owing.moves("idle", owing.later);
        owing.bell.pass(&mut doorbell, owing.later + 1);
        owing
            .bell
            .pass(&mut doorbell, owing.later + 1 + RETRY_LIMIT_MS);
        assert!(owing.kept());
        assert_eq!(letter_state(&owing.bell), (State::Pending, Some(false)));
    }

    /// What the node handed over, and so forgot, is submitted again when
    /// the store did not take it, without asking the node again.
    #[test]
    fn an_owed_confirmation_the_store_did_not_take_is_submitted_again() {
        let owing = Owing::start(Vec::new());
        let mut doorbell = Doorbell::default();
        owing.moves("idle", owing.later);
        let stop = AtomicBool::new(false);
        doorbell.pass(
            &owing.bell.runtime,
            &owing.bell.client.stopped(),
            &stop,
            owing.later + 1,
        );
        assert!(!owing.kept(), "the node handed it over");
        assert_eq!(letter_state(&owing.bell), (State::Pending, Some(false)));
        owing.bell.pass(&mut doorbell, owing.later + 2);
        assert_eq!(letter_state(&owing.bell), (State::Delivered, Some(true)));
    }

    /// A bell line its recipient's session file records after that bell was
    /// typed proves only that the line was submitted (letter-19699,
    /// 2026-11-01): its sender is told nothing, and the letter is not taken
    /// in or marked handed, so the next bell, whose hook prints the body,
    /// still rings. The same line recorded before the bell, such as an
    /// earlier letter's, is not this bell's record and the sender is told.
    #[test]
    fn a_bell_line_the_session_file_records_after_the_bell_owes_no_notice_and_takes_nothing() {
        for (after_the_bell, told) in [(true, false), (false, true)] {
            let bell = Bell::start(json!({}));
            bell.runtime
                .lock()
                .unwrap()
                .install_delivery_client(bell.client.clone());
            let mut doorbell = Doorbell::default();
            let start = now();
            bell.pass(&mut doorbell, start);
            assert_eq!(bell.typed().len(), 1);
            let (line, typed_at) = {
                let guard = bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                let letter = ledger
                    .letters
                    .iter()
                    .find(|letter| letter.id == bell.letter)
                    .unwrap();
                (
                    letter.bell_line.clone().unwrap(),
                    letter.bell_typed_at_unix_ms.unwrap(),
                )
            };
            let at = if after_the_bell {
                typed_at + 1_000
            } else {
                typed_at - 60_000
            };
            crate::runtime::typed_input::tests::record_request(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                "codex",
                &line,
                at,
            );
            passes_after_the_turn(&bell, &mut doorbell, start);
            assert_eq!(!input_notices(&bell).is_empty(), told, "{after_the_bell}");
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let letter = ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap();
            assert!(!letter.handed, "the session file shows no body");
            assert_eq!(letter.state, State::Pending);
        }
    }

    /// PRD letters-to-busy-agents D-01, D-04, D-05, D-10: a working pane is
    /// belled for a `--now` letter at its next pass while a letter still
    /// waiting stays held as `working`; a pane belled while working takes
    /// no second bell until the letter it rang for has left `pending`, so
    /// one bell line stands for one letter and the agent is never typed
    /// into twice for the same work. (The five-minute wait itself is judged
    /// in `a_working_pane_is_belled_after_the_wait_or_at_once_for_a_now_letter_and_never_over_a_draft`;
    /// the reservation reads the real clock, so a pass cannot stand five
    /// minutes ahead of it.)
    #[test]
    fn a_working_pane_is_belled_for_a_now_letter_and_once_per_pending_letter() {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.working_since(start - 60_000);
        assert_eq!(held(&bell.pass(&mut doorbell, start)), ["working"]);
        assert!(bell.typed().is_empty());
        let urgent = bell.send_another("urgent", true);
        bell.pass(&mut doorbell, start + 1);
        assert_eq!(bell.typed().len(), 1, "the --now letter is typed at once");
        let attempts = |id: &str| {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let letter = ledger
                .letters
                .iter()
                .find(|letter| letter.id == id)
                .unwrap();
            (letter.attempts(), letter.immediate)
        };
        assert_eq!(attempts(&urgent), (1, true));
        assert_eq!(attempts(&bell.letter), (0, false));
        // Another --now letter to the same work waits for the first to be
        // taken up: the pane is not typed into again.
        let third = bell.send_another("third", true);
        bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
        assert_eq!(bell.typed().len(), 1);
        assert_eq!(attempts(&third), (0, true));
        // The first is cancelled while the pane has not moved: the next one
        // gets its own bell, and the letter still waiting stays held.
        let sender = observed(&bell.runtime.lock().unwrap(), "sender").actor;
        bell.client
            .submit(
                Effect::Command {
                    authority: authority(&sender),
                    actor: sender,
                    target: None,
                    command: Box::new(Command::Cancel { id: urgent }),
                    language: crate::model::InterfaceLanguage::English,
                },
                Duration::from_secs(5),
            )
            .unwrap();
        bell.pass(&mut doorbell, start + RETRY_LIMIT_MS + 1);
        assert_eq!(bell.typed().len(), 2);
        assert_eq!(attempts(&third), (1, true));
        assert_eq!(attempts(&bell.letter), (0, false));
    }

    /// PRD engine-bundle-1 D-14, B4: a forced letter goes into a working
    /// agent's input at the next pass, past the mid-turn wait, the quiet
    /// period and Hide's draft record, once the composer reads empty right
    /// then; a letter sent without --force beside it stays held.
    #[test]
    fn a_forced_letter_is_typed_into_a_working_agent_over_an_empty_composer() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.working_since(start - 1_000);
        // A key routed a moment ago, which would hold an ordinary letter as
        // a draft and in the quiet period.
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 500);
        let forced = bell.send_forced("forced");
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1, "the forced letter is typed at once");
        assert_eq!(bell.reads(), 1, "its composer is read right before");
        assert_eq!(bell.attempts(), 0, "the ordinary letter still waits");
        assert!(bell.letter_forced(&forced));
    }

    /// with-hide/hide#3144: the next prompt Claude Code suggests after a
    /// turn stands dim in its empty composer and nobody typed it, so a
    /// forced letter is typed over it, as over an empty composer; the same
    /// words once Tab took them are the operator's text, and the letter
    /// waits as an ordinary one.
    #[test]
    fn a_forced_letter_is_typed_over_claude_codes_suggestion_but_not_over_a_taken_one() {
        for (name, screen, typed) in [
            ("suggested", CLAUDE_SUGGESTED, 1),
            ("taken", CLAUDE_TAKEN, 0),
        ] {
            let bell = Bell::of_kind("claude", screen);
            let mut doorbell = Doorbell::default();
            let start = now();
            bell.working_since(start - 1_000);
            let forced = bell.send_forced("forced");
            bell.pass(&mut doorbell, start);
            assert_eq!(bell.typed().len(), typed, "{name}");
            assert_eq!(bell.reads(), 1, "{name}: its composer is read right before");
            assert_eq!(bell.letter_forced(&forced), typed == 1, "{name}");
        }
    }

    /// PRD engine-bundle-1 D-14: someone starts typing between the send
    /// and the doorbell's turn. The composer read right before typing shows
    /// their text, so nothing is typed, `delivery.forced_deferred` is
    /// logged, and the letter stays as an ordinary letter that waits like
    /// any other.
    #[test]
    fn a_forced_letter_meeting_text_in_the_composer_is_not_typed_and_waits_as_a_letter() {
        // Someone's text, and a screen that cannot be read as an empty
        // composer, each held for its own reason until the next pass.
        for (screen, reason, hold) in [
            (CODEX_DRAFT, "composer_not_empty", "draft"),
            (
                "$ ls\r\nREADME.md\r\n",
                "composer_unreadable",
                "composer_unreadable",
            ),
        ] {
            let bell = Bell::start(json!({}));
            *bell.screen.lock().unwrap() = screen.into();
            let mut doorbell = Doorbell::default();
            let start = now();
            bell.working_since(start - 1_000);
            let forced = bell.send_forced("forced");
            let ((), logged) = crate::diagnostics::capture(|| {
                doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), start)
            });
            let deferred: Vec<_> = logged
                .iter()
                .filter(|record| record["kind"] == "delivery.forced_deferred")
                .collect();
            assert_eq!(deferred.len(), 1, "{reason}");
            assert_eq!(deferred[0]["letter_id"], forced.as_str());
            assert_eq!(deferred[0]["reason"], reason);
            assert!(
                deferred[0].get("text").is_none(),
                "no screen text is logged"
            );
            assert!(
                logged
                    .iter()
                    .any(|record| record["letter_id"] == forced.as_str()
                        && record["kind"] == "doorbell.held"
                        && record["reason"] == hold)
            );
            assert!(bell.typed().is_empty(), "nothing is typed: {reason}");
            assert!(!bell.letter_forced(&forced), "it is an ordinary letter now");
            // The screen clears, but the letter no longer forces its way in:
            // it keeps the urgency of --now and waits behind every ordinary
            // guard, here the quiet period after the pane's last change.
            *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
            let ((), later) = crate::diagnostics::capture(|| {
                doorbell.pass(
                    &bell.runtime,
                    &bell.client,
                    &AtomicBool::new(false),
                    start + 250,
                )
            });
            assert!(bell.typed().is_empty());
            assert!(
                later
                    .iter()
                    .any(|record| record["letter_id"] == forced.as_str()
                        && record["kind"] == "doorbell.held"
                        && record["reason"] == "quiet_period")
            );
        }
    }

    /// A `--force` progress letter whose forced bell was refused, here over
    /// someone's text in the composer, is an ordinary progress letter after
    /// it: once the composer clears it rings no bell and rides the next
    /// handover like any other.
    #[test]
    fn a_forced_progress_letter_refused_its_bell_then_rides_like_any_other() {
        let bell = Bell::start(json!({}));
        bell.ack(&bell.letter);
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.working_since(start - 1_000);
        let forced = bell.send_kind("forced", "progress", false, true);
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty());
        assert!(!bell.letter_forced(&forced), "its forced bell was refused");
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + 250);
        assert!(bell.typed().is_empty());
        assert_eq!(doorbell.held.get(&forced), Some(&Hold::Rides));
    }

    /// PRD engine-bundle-1 B4: a `--force` send reads the recipient's
    /// composer first, and while it shows someone's text, or cannot be read
    /// empty, the send is refused with nothing recorded and nothing typed.
    #[test]
    fn a_forced_send_is_refused_over_text_in_the_composer_and_records_nothing() {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        for (screen, code) in [
            (CODEX_DRAFT, "composer_not_empty"),
            ("$ ls\r\nREADME.md\r\n", "composer_unconfirmed"),
        ] {
            let bell = Bell::start(json!({}));
            *bell.screen.lock().unwrap() = screen.into();
            let (sender, recipient, engine, letters) = {
                let guard = bell.runtime.lock().unwrap();
                let recipient = observed(&guard, "recipient");
                let engine = guard.delivery_engine(&recipient.actor.device_id).unwrap();
                let letters = guard.delivery_state().unwrap().letters.len();
                (observed(&guard, "sender").actor, recipient, engine, letters)
            };
            let prepared = crate::delivery::worker::Prepared::new(
                bell.client.clone(),
                authority(&sender),
                sender,
                Some(recipient),
                Command::Send {
                    target: "recipient".into(),
                    intent: "forced".into(),
                    body: "now".into(),
                    kind: "request".into(),
                    now: false,
                    force: true,
                },
            )
            .forced_through(engine);
            assert_eq!(prepared.run(Duration::from_secs(5)), Err(code.to_owned()));
            let guard = bell.runtime.lock().unwrap();
            assert_eq!(
                guard.delivery_state().unwrap().letters.len(),
                letters,
                "{code}"
            );
            drop(guard);
            assert!(bell.typed().is_empty(), "{code}");
        }
    }

    /// with-hide/hide#3967, as the operator approved it on 2026-12-15:
    /// omp 19 draws its guess at the next prompt in its empty composer in a
    /// pen typed text can take (`Composer::unmarked_suggestion`), so the
    /// screen cannot say who wrote it. While nothing reached the pane since
    /// a prompt hook of its own session took the composer, no one did, and
    /// `--force` is taken and typed over it, as `hide pane send` takes text
    /// no person can have typed.
    #[test]
    fn a_forced_letter_is_typed_over_omps_prediction_while_nothing_reached_the_pane_since_its_prompt()
     {
        use crate::runtime::delivery::tests::observe_turn_ended;
        let bell = Bell::of_kind("omp", OMP_PREDICTED);
        let start = now();
        observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 5_000,
        );
        let ((), logged) = crate::diagnostics::capture(|| {
            let answer = send_through_core(&bell, "recipient", "forced", true).unwrap();
            assert_eq!(answer["forced"], true);
        });
        assert_eq!(bell.reads(), 1, "its composer is read first");
        assert!(
            logged
                .iter()
                .any(|record| record["kind"] == "composer.agents_own"
                    && record["pane_id"] == "recipient"
                    && record.get("text").is_none()),
            "the text taken as omp's own is logged, without its words"
        );
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1, "it is typed at the next pass");
        assert_eq!(bell.reads(), 2, "after its composer is read again");
    }

    /// The same text refuses `--force` wherever its author cannot be known:
    /// a key, a `hide pane send` or Hide's own typing reached the pane since
    /// its last submission, or no prompt hook ran in this core's life, as
    /// after a restart. For omp's prediction, and for Claude Code's
    /// suggestion drawn with no dim cell, the screen with-hide/hide#4054
    /// reported, which the composer reads as text.
    #[test]
    fn a_forced_letter_over_text_whose_author_cannot_be_known_is_refused() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        for (kind, screen) in [("omp", OMP_PREDICTED), ("claude", CLAUDE_TAKEN)] {
            for (name, since) in someone_may_have_typed() {
                let bell = Bell::of_kind(kind, screen);
                let hook = now() - 5_000;
                {
                    let mut guard = bell.runtime.lock().unwrap();
                    observe_turn_ended(&mut guard, "recipient", hook);
                    since(&mut guard, hook);
                }
                let before = letters(&bell);
                assert_eq!(
                    send_through_core(&bell, "recipient", "forced", true),
                    Err("composer_not_empty".to_owned()),
                    "{kind}: {name}"
                );
                assert_eq!(
                    letters(&bell),
                    before,
                    "{kind}: {name}: nothing is recorded"
                );
                assert!(bell.typed().is_empty(), "{kind}: {name}: nothing is typed");
            }
        }
    }

    /// Lays on a pane something that reached it after its last prompt hook,
    /// which ran at the time given.
    type Since = fn(&mut Runtime, u64);

    /// What can have put text in a pane's composer since a prompt hook of
    /// its own session took it, each laid on a pane whose last such hook ran
    /// at the time given.
    fn someone_may_have_typed() -> [(&'static str, Since); 4] {
        [
            ("a key", |runtime, hook| {
                runtime.note_delivery_key_at("recipient", hook + 10);
            }),
            ("a pane send", |runtime, _| {
                let fence = runtime.input_fence("recipient").unwrap();
                runtime.note_pane_send_write("recipient", fence);
            }),
            ("Hide's typing", |runtime, _| {
                runtime.note_hide_typing("recipient");
            }),
            ("a restart", |runtime, _| {
                crate::runtime::delivery::tests::observe_after_restart(runtime, "recipient");
            }),
        ]
    }

    /// with-hide/hide#4054, as the operator decided on 2026-12-16: text in
    /// the composer of an agent at rest is the agent's own while nothing
    /// reached its pane since a prompt hook of its own session took the
    /// composer, however the screen draws it, and an ordinary letter's bell
    /// is typed over it, as a forced one is. The report's screen, Claude
    /// Code's suggestion with no dim cell, held such a letter for 80
    /// minutes; a Codex composer holding text goes the same way.
    #[test]
    fn a_letter_is_typed_over_text_no_one_can_have_typed_since_the_agents_last_prompt() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        for (kind, screen) in [("claude", CLAUDE_TAKEN), ("codex", CODEX_DRAFT)] {
            let bell = Bell::of_kind(kind, screen);
            let start = now();
            observe_turn_ended(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                start - 60_000,
            );
            let mut doorbell = Doorbell::default();
            let ((), logged) = crate::diagnostics::capture(|| {
                doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), start)
            });
            assert_eq!(bell.typed().len(), 1, "{kind}: the bell is typed");
            assert_eq!(bell.reads(), 1, "{kind}: right after its composer is read");
            assert!(
                logged
                    .iter()
                    .any(|record| record["kind"] == "composer.agents_own"
                        && record["pane_id"] == "recipient"
                        && record.get("text").is_none()),
                "{kind}: the text taken as the agent's own is logged, without its words"
            );
        }
    }

    /// The safety side of the same rule: wherever someone may have typed the
    /// text, an ordinary letter waits and nothing is typed over it.
    #[test]
    fn a_letter_waits_over_text_someone_may_have_typed() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        for (name, since) in someone_may_have_typed() {
            let bell = Bell::of_kind("claude", CLAUDE_TAKEN);
            let start = now();
            {
                let mut guard = bell.runtime.lock().unwrap();
                observe_turn_ended(&mut guard, "recipient", start - 60_000);
                since(&mut guard, start - 60_000);
            }
            let mut doorbell = Doorbell::default();
            bell.pass(&mut doorbell, start);
            assert!(bell.typed().is_empty(), "{name}: nothing is typed");
            assert!(
                doorbell.held.contains_key(&bell.letter),
                "{name}: the letter waits"
            );
        }
    }

    /// #4077 review, finding 1: a key the core saw after the agent's last
    /// prompt counts as input whatever time its screen or device stamped it
    /// with. One stamped before the prompt by a clock that runs behind the
    /// core's still holds the letter, and nothing is typed over the text.
    #[test]
    fn a_key_seen_after_the_prompt_holds_the_letter_whatever_its_clock_says() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        let bell = Bell::of_kind("claude", CLAUDE_TAKEN);
        let start = now();
        {
            let mut guard = bell.runtime.lock().unwrap();
            observe_turn_ended(&mut guard, "recipient", start - 120_000);
            // Reported after the prompt, stamped a minute before it.
            guard.note_delivery_key_at("recipient", start - 180_000);
        }
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty(), "nothing is typed over the text");
        assert!(doorbell.held.contains_key(&bell.letter), "the letter waits");
    }

    /// #4077 review, finding 2: a `hide pane send` notes its write as input
    /// only once the engine answers, while its text may stand in the
    /// composer from the moment it is written. A letter's bell is never
    /// typed into that pane meanwhile, and the write counts as input after
    /// it, also when the engine call unwinds instead of answering.
    #[test]
    fn a_letter_waits_while_a_pane_send_is_writing_into_its_pane() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        use std::sync::mpsc;
        for unwinds in [false, true] {
            let bell = Bell::of_kind("claude", CLAUDE_SUGGESTED);
            let start = now();
            observe_turn_ended(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                start - 120_000,
            );
            let (placed, landed) = mpsc::channel::<()>();
            let (release, released) = mpsc::channel::<()>();
            let released = Mutex::new(released);
            let screen = Arc::clone(&bell.screen);
            // The send's own engine: the text is on the pane's screen before
            // the engine answers, and the answer waits for the test.
            let writer = crate::engine::fake::FakeEngine::start(move |method, _| match method {
                "send_text" => {
                    *screen.lock().unwrap() = CLAUDE_TAKEN.into();
                    placed.send(()).unwrap();
                    // Bounded, so a test that failed before the release
                    // ends instead of holding its thread.
                    let _ = released
                        .lock()
                        .unwrap()
                        .recv_timeout(Duration::from_secs(30));
                    assert!(!unwinds, "the engine call unwinds after the text landed");
                    crate::engine::fake::reply(())
                }
                other => panic!("a send only writes its text, got {other}"),
            });
            let mut prepared = {
                let guard = bell.runtime.lock().unwrap();
                let context = guard
                    .workspace_control_query(
                        crate::node::TEST_NODE,
                        "sender",
                        crate::workspace_control::Query::Info,
                    )
                    .unwrap()
                    .context;
                guard
                    .prepare_pane_command(
                        crate::node::TEST_NODE,
                        "sender",
                        &context,
                        crate::pane_command::PaneCommand::Send {
                            pane: "recipient".into(),
                            text: Some("half a line".into()),
                            keys: Vec::new(),
                            enter: false,
                            paste: false,
                        },
                    )
                    .unwrap()
            };
            prepared.engine = Some(writer.engine());
            prepared.runtime = Arc::downgrade(&bell.runtime);
            let mut doorbell = Doorbell::default();
            std::thread::scope(|scope| {
                let sending = scope.spawn(move || prepared.run());
                landed
                    .recv_timeout(Duration::from_secs(30))
                    .expect("the send's text reaches the pane");
                bell.pass(&mut doorbell, start);
                assert!(
                    bell.typed().is_empty(),
                    "unwinds {unwinds}: while it writes"
                );
                release.send(()).unwrap();
                assert_eq!(sending.join().is_err(), unwinds);
            });
            bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
            assert!(bell.typed().is_empty(), "unwinds {unwinds}: after it");
        }
    }

    /// with-hide/hide#4054: a letter its recipient's input box holds is never
    /// silent. Once it has waited the two minutes a pane's waiting mark
    /// rests, its sender is given the letter's cell saying why, standing
    /// while the letter waits.
    #[test]
    fn a_letter_held_by_its_recipients_input_box_is_told_to_its_sender() {
        use crate::runtime::delivery::tests::{observe_turn_ended, observed};
        let bell = Bell::of_kind("claude", CLAUDE_TAKEN);
        let start = now();
        {
            let mut guard = bell.runtime.lock().unwrap();
            observe_turn_ended(&mut guard, "recipient", start - 60_000);
            // Someone typed into the pane after its last prompt.
            guard.note_delivery_key_at("recipient", start - 50_000);
        }
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty());
        assert_eq!(doorbell.held.get(&bell.letter), Some(&Hold::Draft));
        let told = |guard: &mut Runtime| {
            let ledger = guard.delivery_state().unwrap();
            let sender = observed(guard, "sender").actor;
            let key = crate::runtime::status_recipient(Some(&*ledger), &sender);
            let subject = format!("letter:{}", bell.letter);
            guard
                .take_status_of(&key, Some(&*ledger), None)
                .into_iter()
                .filter(|cell| cell.subject == subject)
                .collect::<Vec<_>>()
        };
        let mut guard = bell.runtime.lock().unwrap();
        guard.drive_held_letters(start);
        assert!(
            told(&mut guard).is_empty(),
            "not before the waiting mark's rest"
        );
        guard.drive_held_letters(start + WAITING_MARK_REST_MS);
        let cells = told(&mut guard);
        assert_eq!(cells.len(), 1);
        assert!(
            cells[0].line.starts_with("Your report letter")
                && cells[0].line.contains("input box holds text"),
            "{}",
            cells[0].line
        );
        assert!(!cells[0].news, "it stands while the letter waits");
    }

    /// A key that reaches omp's pane between the send and the doorbell's
    /// last read, here while the engine answers that read, makes the text
    /// there someone's: the forced letter is not typed and waits as an
    /// ordinary letter (`delivery.forced_deferred`).
    #[test]
    fn a_key_after_a_forced_send_to_omp_defers_its_letter() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        let bell = Bell::of_kind("omp", OMP_PREDICTED);
        let start = now();
        observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 5_000,
        );
        let forced = send_through_core(&bell, "recipient", "forced", true).unwrap();
        let forced = forced["id"].as_str().unwrap().to_owned();
        *bell.key_during_read.lock().unwrap() = Some(start - 100);
        let mut doorbell = Doorbell::default();
        let ((), logged) = crate::diagnostics::capture(|| {
            doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), start)
        });
        assert!(bell.typed().is_empty(), "nothing is typed");
        assert!(!bell.letter_forced(&forced), "it is an ordinary letter now");
        assert!(
            logged
                .iter()
                .any(|record| record["kind"] == "delivery.forced_deferred"
                    && record["letter_id"] == forced.as_str()
                    && record["reason"] == "composer_not_empty")
        );
    }

    /// `hide letter send` of the fixture's pending letter again, through the
    /// core as its sender's pane asks it.
    fn send_again(bell: &Bell, force: bool) -> Result<Value, String> {
        send_through_core(bell, "recipient", "report", force)
    }

    /// `hide letter send <target> --intent <intent>` of the fixture's words,
    /// through the core.
    fn send_through_core(
        bell: &Bell,
        target: &str,
        intent: &str,
        force: bool,
    ) -> Result<Value, String> {
        prepare_through_core(bell, target, intent, force)?.run(Duration::from_secs(5))
    }

    /// The same send as the core prepared it, not run yet.
    fn prepare_through_core(
        bell: &Bell,
        target: &str,
        intent: &str,
        force: bool,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let sender = observed(&bell.runtime.lock().unwrap(), "sender").actor;
        let authority = authority(&sender);
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        bell.runtime.lock().unwrap().prepare_delivery(
            &sender.device_id,
            &authority.caller,
            &authority.context,
            None,
            Command::Send {
                target: target.into(),
                intent: intent.into(),
                body: "private".into(),
                kind: "report".into(),
                now: false,
                force,
            },
        )
    }

    fn letters(bell: &Bell) -> usize {
        let guard = bell.runtime.lock().unwrap();
        guard.delivery_state().unwrap().letters.len()
    }

    /// with-hide/hide#3760: `--force` on the retry of a waiting letter reads
    /// the composer as a new forced send does and forces that letter, which
    /// the doorbell then types into a working agent; no second letter is made.
    #[test]
    fn a_forced_retry_of_a_waiting_letter_forces_that_letter_over_an_empty_composer() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.working_since(start - 1_000);
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty(), "the ordinary letter waits");
        let before = letters(&bell);

        let plain = send_again(&bell, false).unwrap();
        assert_eq!(plain["forced"], false, "a retry without --force");
        assert_eq!(bell.reads(), 0);

        let answer = send_again(&bell, true).unwrap();
        assert_eq!(answer["id"], bell.letter.as_str());
        assert_eq!(answer["forced"], true);
        assert_eq!(bell.reads(), 1, "its composer is read first");
        assert_eq!(letters(&bell), before);

        assert_eq!(send_again(&bell, true).unwrap()["forced"], true);
        assert_eq!(bell.reads(), 2, "every forced retry reads the composer");
        assert_eq!(letters(&bell), before);

        bell.pass(&mut doorbell, start + 250);
        assert_eq!(bell.typed().len(), 1, "it is typed at the next pass");
    }

    /// with-hide/hide#3760: the same retry over text in the composer, or a
    /// screen not read empty, is refused with the check's code, and the
    /// letter keeps waiting as it was.
    #[test]
    fn a_forced_retry_is_refused_over_a_composer_not_read_empty() {
        for (screen, code) in [
            (CODEX_DRAFT, "composer_not_empty"),
            ("$ ls\r\nREADME.md\r\n", "composer_unconfirmed"),
        ] {
            let bell = Bell::start(json!({}));
            *bell.screen.lock().unwrap() = screen.into();
            let before = letters(&bell);
            assert_eq!(send_again(&bell, true), Err(code.to_owned()));
            assert!(!bell.letter_forced(&bell.letter), "{code}");
            assert_eq!(letters(&bell), before, "{code}");
            assert!(bell.typed().is_empty(), "{code}");
        }
    }

    /// A letter under `intent` whose recipient the store registers with it.
    fn send_to_registered_recipient(bell: &Bell, intent: &str) -> Value {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed};
        let (sender, recipient) = {
            let guard = bell.runtime.lock().unwrap();
            (
                observed(&guard, "sender").actor,
                observed(&guard, "recipient"),
            )
        };
        let actor = recipient.actor.clone();
        let mut authority = authority(&sender);
        authority.registers = vec![crate::coordination::AgentRecord {
            id: String::new(),
            name: Some("registered".into()),
            machine: actor.device_id.clone(),
            host_scope: "scope".into(),
            native_machine: "fixture-machine".into(),
            session: "recipient-native".into(),
            instance: actor.pane_id.clone(),
            pane: actor.pane_id.clone(),
            parent: None,
            origin: None,
            project: None,
            actor,
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        }];
        bell.client
            .submit(
                Effect::Command {
                    authority,
                    actor: sender,
                    target: Some(Box::new(recipient)),
                    command: Box::new(Command::Send {
                        target: "recipient".into(),
                        intent: intent.into(),
                        body: "private".into(),
                        kind: "report".into(),
                        now: false,
                        force: false,
                    }),
                    language: crate::model::InterfaceLanguage::English,
                },
                Duration::from_secs(5),
            )
            .unwrap()
    }

    /// The doorbell defers a forced letter between the core's preparing a
    /// forced retry of it and the store's applying it: the retry still reads
    /// the composer, and is refused over the text that deferred the letter.
    #[test]
    fn a_forced_retry_of_a_letter_deferred_before_it_runs_does_not_force_it_unread() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.working_since(start - 1_000);
        assert_eq!(send_again(&bell, true).unwrap()["forced"], true);
        let retry = prepare_through_core(&bell, "recipient", "report", true).unwrap();
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        bell.pass(&mut doorbell, start);
        assert!(
            !bell.letter_forced(&bell.letter),
            "the doorbell deferred it"
        );
        assert_eq!(
            retry.run(Duration::from_secs(5)),
            Err("composer_not_empty".to_owned())
        );
        assert!(!bell.letter_forced(&bell.letter));
        assert!(bell.typed().is_empty());
    }

    /// A forced letter whose three bells are spent is read for again by the
    /// same forced retry and gets no more bells from it.
    #[test]
    fn a_forced_retry_of_a_forced_letter_adds_no_bell() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let mut doorbell = Doorbell::default();
        let start = now();
        assert_eq!(send_again(&bell, true).unwrap()["forced"], true);
        for round in 0..u64::from(BELLS) {
            bell.pass(&mut doorbell, start + round * BELL_ROUND_MS);
        }
        assert_eq!(bell.attempts(), BELLS);
        let typed = bell.typed().len();
        let answer = send_again(&bell, true).unwrap();
        assert_eq!(answer["forced"], true);
        assert_eq!(answer["bell_attempts"], BELLS);
        // On the real clock no next round is due yet.
        bell.pass(&mut doorbell, now());
        assert_eq!(bell.attempts(), BELLS);
        assert_eq!(bell.typed().len(), typed);
    }

    /// A recipient with no running pane has no composer to read, so the
    /// forced retry is refused as a new forced send is and the letter waits.
    #[test]
    fn a_forced_retry_to_a_recipient_with_no_running_pane_is_refused() {
        let bell = Bell::start(json!({}));
        // A letter to a registered recipient, whose registration still names
        // it once its pane is gone.
        let sent = send_to_registered_recipient(&bell, "asleep");
        let recipient = sent["to"].as_str().unwrap().to_owned();
        crate::runtime::delivery::tests::forget_pane(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
        );
        assert_eq!(
            send_through_core(&bell, &recipient, "asleep", true),
            Err("force_target_asleep".to_owned())
        );
        assert!(!bell.letter_forced(sent["id"].as_str().unwrap()));
        assert_eq!(bell.reads(), 0);
    }

    /// A retry of a letter its recipient already took answers it as it
    /// stands, `--force` or not, with nothing read or typed.
    #[test]
    fn a_forced_retry_of_a_taken_letter_answers_it_as_it_stands() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        bell.ack(&bell.letter);
        let answer = send_again(&bell, true).unwrap();
        assert_eq!(answer["id"], bell.letter.as_str());
        assert_eq!(answer["forced"], false);
        assert_eq!(bell.reads(), 0);
        assert!(bell.typed().is_empty());
    }

    /// A letter whose ordinary bell was just held, here over a screen with no
    /// composer, and then forced by a retry is tried at the next pass rather
    /// than after the ordinary try's backoff.
    #[test]
    fn a_forced_retry_does_not_wait_out_an_ordinary_bells_backoff() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = "$ ls\r\nREADME.md\r\n".into();
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty());
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        assert_eq!(send_again(&bell, true).unwrap()["forced"], true);
        bell.pass(&mut doorbell, start + 250);
        assert_eq!(bell.typed().len(), 1);
    }

    /// A ring whose engine call failed as the device's link went away is
    /// tried again once the link is back, though the pane did not move.
    #[test]
    fn a_ring_lost_with_the_link_rings_once_the_link_returns() {
        use crate::runtime::delivery::tests::set_live;
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let gone = crate::engine::fake::FakeEngine::start(|_, _| {
            Err(crate::engine::EngineError::NotRunning(
                "the link is gone".into(),
            ))
        });
        set_live(&mut bell.runtime.lock().unwrap(), Some(&gone));
        drop(gone);
        let records = bell.pass(&mut doorbell, now());
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.failed"),
            "{records:?}"
        );
        assert!(
            bell.pass(&mut doorbell, now()).is_empty(),
            "a failure waits"
        );
        set_live(&mut bell.runtime.lock().unwrap(), None);
        assert_eq!(held(&bell.pass(&mut doorbell, now())), ["pane_unavailable"]);
        set_live(&mut bell.runtime.lock().unwrap(), Some(&bell.fake));
        bell.pass(&mut doorbell, now());
        assert_eq!(bell.typed().len(), 1);
        assert!(bell.line().is_some());
    }

    fn held(records: &[Value]) -> Vec<&str> {
        records
            .iter()
            .filter(|record| record["kind"] == "doorbell.held")
            .filter_map(|record| record["reason"].as_str())
            .collect()
    }

    /// Review of #1954, P2: whether a pane rung in a turn may be rung again
    /// is the core's turn, never the engine's status. The engine reads the pane idle at
    /// one sequence throughout. Within one turn at rest the pane names why
    /// the next letter waits; a turn the hook alone runs and ends rings it;
    /// and in a turn the hook alone runs, the next letter rings once the
    /// agent has taken the one the last bell was typed for.
    #[test]
    fn a_turn_the_hook_alone_moves_decides_the_next_bell_while_the_engine_stays_idle() {
        use crate::runtime::delivery::tests::lay_hook;
        use hide_node_link::panes::HookTurn;
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let pass = |doorbell: &mut Doorbell| {
            let stop = AtomicBool::new(false);
            crate::diagnostics::capture(|| doorbell.pass(&bell.runtime, &bell.client, &stop, now()))
                .1
        };
        let hook = |turn: HookTurn, ago: u64| {
            lay_hook(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                turn,
                now() - ago,
            );
        };
        pass(&mut doorbell);
        assert_eq!(bell.typed().len(), 1, "the first letter rings at rest");
        let second = bell.send_another("second", false);
        let records = pass(&mut doorbell);
        assert_eq!(bell.typed().len(), 1, "the bell at rest named both");
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.held"
                    && record["letter_id"] == bell.letter.as_str()
                    && record["reason"] == "announced"),
            "{records:?}"
        );
        // A turn the hook alone runs and ends, past the quiet period.
        hook(HookTurn::Working, 3 * 60_000);
        hook(HookTurn::Done, 2 * 60_000);
        pass(&mut doorbell);
        assert_eq!(
            bell.typed().len(),
            2,
            "a new turn rings the waiting letters"
        );
        // A turn the hook alone runs: a due letter rings the working agent.
        hook(HookTurn::Working, 60_000);
        bell.ack(&bell.letter);
        bell.ack(&second);
        let third = bell.send_another("third", true);
        pass(&mut doorbell);
        assert_eq!(bell.typed().len(), 3);
        bell.ack(&third);
        bell.send_another("fourth", true);
        let records = pass(&mut doorbell);
        assert_eq!(
            bell.typed().len(),
            4,
            "the agent took the third, so the fourth rings in the same turn: {records:?}"
        );
        let guard = bell.runtime.lock().unwrap();
        let observed = crate::runtime::delivery::tests::observed(&guard, "recipient");
        assert_eq!(
            (observed.status.clone(), observed.state_change_seq),
            ("idle".into(), Some(2))
        );
    }

    #[test]
    fn the_bell_is_worded_in_the_operators_interface_language() {
        let bell = Bell::start(json!({"interactive_ready": true}));
        let language = serde_json::to_vec(&json!({
            "schema_version": crate::model::SCHEMA_VERSION,
            "kind": "interface_language_set",
            "payload": {"language": "ko"},
        }))
        .unwrap();
        assert!(bell.runtime.lock().unwrap().dispatch_json(&language));
        bell.pass(&mut Doorbell::default(), now());
        assert_eq!(
            bell.typed()[0]["text"],
            "🦉 Codex 보고: private · hide inbox"
        );
    }

    #[test]
    fn a_pane_the_engine_reports_no_readiness_for_is_belled_at_rest_like_a_started_one() {
        // A pane the operator started by typing `codex` carries neither flag;
        // one the engine started reports itself ready.
        for flags in [json!({}), json!({"interactive_ready": true})] {
            let bell = Bell::start(flags.clone());
            let records = bell.pass(&mut Doorbell::default(), now());
            assert_eq!(held(&records), Vec::<&str>::new(), "{flags}");
            let typed = bell.typed();
            assert_eq!(typed.len(), 1, "{flags}");
            assert_eq!(typed[0]["target"], "recipient");
            // The recipient is a Codex, so the line names where the letter is.
            assert_eq!(
                typed[0]["text"], "🦉 Codex report: private · hide inbox",
                "{flags}"
            );
            // The engine owns each input reader's submission: one prompt is
            // never also sent as raw input.
            assert!(
                !bell.fake.methods().iter().any(|method| [
                    "submit_text",
                    "press_key",
                    "paste_text"
                ]
                .contains(method)),
                "one prompt must not also be sent as raw input"
            );
            assert_eq!(bell.attempts(), 1, "{flags}");
            // The letter keeps the line it was rung with, which is what
            // recognizes the turn the bell opens.
            assert_eq!(
                bell.line().as_deref(),
                Some("🦉 Codex report: private · hide inbox")
            );
        }
    }

    /// A key can reach the pane while the bell's reservation is being saved.
    /// Rejecting that stale observation must finish its durable receipt
    /// without blocking the mailbox writer behind the runtime lock
    /// (with-hide/hide-private#173).
    #[test]
    fn a_key_after_reservation_records_the_hold_without_blocking_the_mailbox() {
        let bell = Bell::start(json!({}));
        let at = now();
        *bell.key_after_reservation.lock().unwrap() = Some(at);
        let records = bell.pass(&mut Doorbell::default(), at);
        assert!(
            bell.key_after_reservation.lock().unwrap().is_none(),
            "the key arrived after a durable reservation"
        );
        assert!(bell.typed().is_empty(), "the stale bell typed nothing");
        assert!(
            !records
                .iter()
                .any(|record| record["kind"] == "doorbell.transaction_failed"),
            "the refusal must be saved before the pass returns: {records:?}"
        );
        let guard = bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == bell.letter)
            .unwrap();
        assert_eq!(letter.bell_ended, Some(1));
        assert_eq!(letter.state, State::Pending);
        let failure = letter.bell_failure.as_ref().unwrap();
        assert_eq!(failure.code, "input_after_verdict");
        assert!(!failure.maybe_typed);
    }

    /// A bell whose reservation the store did not answer typed nothing, so
    /// a pane at rest, which has no reason to move, is rung again on the
    /// retry timer instead of waiting for it until the letter expires
    /// (with-hide/hide-private#307: a resting Codex CLI kept a letter pending).
    #[test]
    fn a_bell_whose_reservation_failed_rings_again_on_the_timer() {
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let at = now();
        let stop = AtomicBool::new(false);
        let ((), records) = crate::diagnostics::capture(|| {
            doorbell.pass(&bell.runtime, &bell.client.stopped(), &stop, at)
        });
        let failed = records
            .iter()
            .find(|record| record["kind"] == "doorbell.failed")
            .unwrap_or_else(|| panic!("{records:?}"));
        assert_eq!(failed["code"], "doorbell_reservation_failed");
        assert_eq!(failed["maybe_typed"], false);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.reservation_failed"
                    && record["cause"] == "delivery_unavailable"),
            "the store's own answer is kept: {records:?}"
        );
        assert!(bell.typed().is_empty());
        bell.pass(&mut doorbell, at + 1);
        assert!(bell.typed().is_empty(), "the retry waits for its timer");
        bell.pass(&mut doorbell, at + RETRY_FIRST_MS);
        assert_eq!(
            bell.typed().len(),
            1,
            "the pane did not move, the timer rang"
        );
        assert_eq!(bell.attempts(), 1);
    }

    /// The operator's answer to a mission's decision whose prompt the engine
    /// refused or timed out may already be in the conversation: a later
    /// pass never types it again, and it waits for the operator to send it
    /// again (mission-plan-visibility B26).
    #[test]
    fn an_answer_whose_prompt_failed_is_not_typed_again_by_a_later_pass() {
        use crate::runtime::delivery::tests::{answered_mission, mission_answer};
        let bell = Bell::with_submission_error(json!({}), Some("timeout"));
        answered_mission(&mut bell.runtime.lock().unwrap(), "recipient");
        let answers = || {
            bell.typed()
                .into_iter()
                .filter(|params| params.to_string().contains("Which base?"))
                .count()
        };
        let mut doorbell = Doorbell::default();
        let at = now();
        for pass in 0..4 {
            bell.pass(&mut doorbell, at + pass * RETRY_LIMIT_MS);
        }
        assert_eq!(
            answers(),
            1,
            "a timer must not type an uncertain answer again"
        );
        let answer = mission_answer(&bell.runtime.lock().unwrap()).unwrap();
        assert!(answer.unconfirmed);
    }

    /// A submission the engine refused typed nothing, whichever refusal it
    /// was: the agent's (`agent_blocked`) or a node's for a device pane it
    /// had no session for (`pane_input_unavailable`,
    /// with-hide/hide-private#677), so its timer rings the bell again and
    /// the refusal is kept on the letter.
    #[test]
    fn a_prompt_refused_before_typing_is_rung_again_by_its_timer() {
        for code in [
            "agent_blocked",
            "pane_input_unavailable",
            "pane_input_cancelled",
            "node_busy",
        ] {
            let bell = Bell::with_submission_error(json!({}), Some(code));
            let mut doorbell = Doorbell::default();
            let at = now();
            let records = bell.pass(&mut doorbell, at);
            let failed = records
                .iter()
                .find(|record| record["kind"] == "doorbell.failed")
                .unwrap_or_else(|| panic!("{code}: {records:?}"));
            assert_eq!(failed["code"], "engine_refused", "{code}");
            assert_eq!(failed["maybe_typed"], false, "{code}");
            assert_eq!(bell.typed().len(), 1);
            bell.pass(&mut doorbell, at + RETRY_FIRST_MS);
            assert_eq!(bell.typed().len(), 2, "{code}: the timer rang again");
        }
    }

    /// A failed submission may have written input before its answer was
    /// lost (with-hide/hide#2180). No timer types it again before the record
    /// wait passed, and the try after it reads the composer first: the bell's
    /// line alone there gets its Enter and is not typed again; an empty
    /// composer is rung again; the operator's words there are never typed
    /// into or submitted, and the letter holds as on a draft.
    #[test]
    fn a_bell_whose_answer_was_lost_is_decided_by_the_composer_after_the_record_wait() {
        let line_shown = |line: &str| format!("\x1b[0m\x1b[1m› \x1b[0m{line}\r\n\r\n  footer\r\n");
        for shown in ["bell", "empty", "other"] {
            let bell = Bell::with_submission_error(json!({}), Some("timeout"));
            let mut doorbell = Doorbell::default();
            let at = now();
            let records = bell.pass(&mut doorbell, at);
            let failed = records
                .iter()
                .find(|record| record["kind"] == "doorbell.failed")
                .unwrap_or_else(|| panic!("{records:?}"));
            assert_eq!(failed["maybe_typed"], true);
            assert_eq!(bell.typed().len(), 1);
            {
                let guard = bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                let letter = ledger
                    .letters
                    .iter()
                    .find(|letter| letter.id == bell.letter)
                    .unwrap();
                assert_eq!(letter.state, State::Pending);
                assert!(!letter.bell_sent);
                let failure = letter.bell_failure.as_ref().expect("the failure is kept");
                assert_eq!(failure.code, "engine_call_failed");
                assert!(failure.maybe_typed);
            }
            *bell.screen.lock().unwrap() = match shown {
                "bell" => line_shown(&bell.line().unwrap()),
                "empty" => CODEX_EMPTY.into(),
                _ => CODEX_DRAFT.into(),
            };
            let reads = bell.reads();
            bell.pass(
                &mut doorbell,
                at + crate::delivery::typed::RECORD_WAIT_MS - 1,
            );
            assert_eq!(
                bell.reads(),
                reads,
                "{shown}: nothing before the record wait"
            );
            assert_eq!(bell.typed().len(), 1, "{shown}");
            let records = bell.pass(&mut doorbell, at + crate::delivery::typed::RECORD_WAIT_MS);
            let read = records
                .iter()
                .find(|record| record["kind"] == "doorbell.composer_after_lost")
                .unwrap_or_else(|| panic!("{shown}: {records:?}"));
            assert_eq!(read["shows"], shown);
            let entered = bell.fake.calls_of("send_keys");
            match shown {
                "bell" => {
                    assert_eq!(bell.typed().len(), 1, "the line is not typed again");
                    assert_eq!(entered.len(), 1);
                    assert!(entered[0].to_string().contains("Enter"), "{entered:?}");
                    assert_eq!(bell.attempts(), 2, "the Enter spends a bell");
                }
                "empty" => {
                    assert_eq!(bell.typed().len(), 2, "rung again");
                    assert!(entered.is_empty());
                    assert_eq!(bell.attempts(), 2);
                }
                _ => {
                    assert_eq!(held(&records), ["draft"]);
                    assert_eq!(
                        bell.typed().len(),
                        1,
                        "the operator's words are not typed into"
                    );
                    assert!(entered.is_empty(), "nor submitted");
                    assert_eq!(bell.attempts(), 1);
                }
            }
        }
    }

    /// B6: a letter whose three bells are spent and none taken stays pending
    /// for its agent's own hooks or `hide inbox`, rung no more until a round
    /// after the last, with the last bell's failure recorded; whether a
    /// device's node refused each bell before typing it
    /// (with-hide/hide-private#677) or each answer was lost, so no bell has a
    /// typed time to count the round from.
    #[test]
    fn a_letter_whose_bells_are_spent_stays_pending_and_is_rung_again_a_round_later() {
        for (error, reason) in [
            ("pane_input_unavailable", "engine_refused"),
            ("timeout", "engine_call_failed"),
        ] {
            let bell = Bell::with_submission_error(json!({}), Some(error));
            {
                let mut guard = bell.runtime.lock().unwrap();
                guard.install_delivery_client(bell.client.clone());
                guard.install_worker_context(
                    Arc::downgrade(&bell.runtime),
                    crate::handle::ChangeNotifier::noop(),
                );
            }
            let mut doorbell = Doorbell::default();
            let start = now();
            let mut at = start;
            for _ in 0..3 {
                bell.pass(&mut doorbell, at);
                at += RETRY_LIMIT_MS;
            }
            assert_eq!(bell.typed().len(), 3, "{error}");
            assert_eq!(bell.attempts(), 3, "{error}");
            bell.pass(&mut doorbell, at);
            assert_eq!(bell.typed().len(), 3, "{error}: a spent letter is not rung");
            // The pane moves on to a rest that began a while ago, so the
            // store's own clock reads it settled when the round's bell is
            // reserved.
            crate::runtime::delivery::tests::observe_turn_ended(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                start - 60_000,
            );
            let letter = || {
                let guard = bell.runtime.lock().unwrap();
                let ledger = guard.delivery_state().unwrap();
                ledger
                    .letters
                    .iter()
                    .find(|letter| letter.id == bell.letter)
                    .unwrap()
                    .clone()
            };
            assert_eq!(letter().state, State::Pending, "{error}");
            until(|| letter().bell_failure.is_some());
            assert_eq!(
                letter().bell_failure.map(|failure| failure.code),
                Some(reason.to_owned()),
                "{error}"
            );
            bell.pass(&mut doorbell, at + RETRY_LIMIT_MS);
            assert_eq!(bell.typed().len(), 3, "{error}: still not rung");
            assert_eq!(letter().state, State::Pending, "{error}");
            let round = letter().last_bell_at() + BELL_ROUND_MS;
            bell.pass(&mut doorbell, round);
            until(|| bell.attempts() == 0);
            let records = bell.pass(&mut doorbell, round + RETRY_LIMIT_MS);
            assert_eq!(bell.typed().len(), 4, "{error}: a round later {records:?}");
            assert_eq!(letter().state, State::Pending, "{error}");
        }
    }

    /// B6: a live agent at rest that takes none of its letter's bells is
    /// woken again a round later, with its pane, turn and session as they
    /// were: a bell it did not take is announced for a round only, and once
    /// its three are spent the letter gets three more. Nothing but time
    /// passes between the bells.
    #[test]
    fn a_resting_agent_that_takes_no_bell_is_rung_again_each_round() {
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        bell.pass(&mut doorbell, start + BELL_ROUND_MS - 1);
        assert_eq!(bell.typed().len(), 1, "announced for a round");
        for round in 1..=2 {
            bell.pass(&mut doorbell, start + round * BELL_ROUND_MS);
            assert_eq!(bell.typed().len() as u64, round + 1, "round {round}");
        }
        assert_eq!(bell.attempts(), BELLS);
        // Spent: the next round asks the store for three more bells, and
        // the pass after it rings the first of them.
        let spent = start + 3 * BELL_ROUND_MS;
        let records = bell.pass(&mut doorbell, spent);
        assert_eq!(bell.typed().len(), 3, "{records:?}");
        until(|| bell.attempts() == 0);
        bell.pass(&mut doorbell, spent + 1);
        assert_eq!(bell.typed().len(), 4);
        assert_eq!(bell.attempts(), 1);
        let guard = bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == bell.letter)
            .unwrap();
        assert_eq!(letter.state, State::Pending, "it waits all the while");
    }

    /// Two lost answers, then the third bell reserved and still on its way:
    /// that bell typed brings the letter at its recipient's prompt.
    #[test]
    fn a_letter_whose_last_bell_is_on_its_way_is_brought_by_that_bell() {
        let bell = Bell::with_submission_error(json!({}), Some("timeout"));
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.install_worker_context(
                Arc::downgrade(&bell.runtime),
                crate::handle::ChangeNotifier::noop(),
            );
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
        assert_eq!(bell.attempts(), 2, "two answers lost");
        // The third bell, reserved as the doorbell reserves it, and typing.
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        let line = bell.line().unwrap();
        bell.client
            .submit(
                Effect::BellAttempt {
                    id: bell.letter.clone(),
                    observed: Box::new(observed.clone()),
                    line: line.clone(),
                },
                Duration::from_secs(5),
            )
            .unwrap();
        assert_eq!(bell.attempts(), 3);
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start + 10,
        );
        record(
            &bell.client,
            &bell.letter,
            &observed,
            Rang::Sent(Default::default()),
        );
        let handed = prompt_pull(&bell, &line);
        assert_eq!(handed["ids"], json!([bell.letter]), "the bell brought it");
    }

    /// A core that stops or dies between a bell's reservation and its result
    /// leaves that bell on its way. The next core's doorbell ends it as one
    /// that may have been typed before it rings anything, so a letter whose
    /// third bell it was waits no longer on a bell that will never answer.
    #[test]
    fn a_bell_a_stopped_core_left_on_its_way_is_ended_by_the_next_doorbell() {
        let bell = Bell::with_submission_error(json!({}), Some("pane_input_unavailable"));
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.install_worker_context(
                Arc::downgrade(&bell.runtime),
                crate::handle::ChangeNotifier::noop(),
            );
        }
        let mut stopped = Doorbell::default();
        let start = now();
        bell.pass(&mut stopped, start);
        bell.pass(&mut stopped, start + RETRY_LIMIT_MS);
        assert_eq!(bell.attempts(), 2, "two bells refused");
        // The third bell is reserved, and the core stops before its result.
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        bell.client
            .submit(
                Effect::BellAttempt {
                    id: bell.letter.clone(),
                    observed: Box::new(observed),
                    line: bell.line().unwrap(),
                },
                Duration::from_secs(5),
            )
            .unwrap();
        drop(stopped);
        let letter = || {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap()
                .clone()
        };
        assert!(letter().bell_in_flight());
        let mut next = Doorbell::default();
        let records = bell.pass(&mut next, start + 2 * RETRY_LIMIT_MS);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.interrupted"),
            "{records:?}"
        );
        assert_eq!(bell.typed().len(), 2, "nothing is typed for it");
        let failure = letter().bell_failure.expect("its end is recorded");
        assert_eq!(failure.code, INTERRUPTED);
        assert!(failure.maybe_typed, "it may have been typed");
        assert!(!letter().bell_in_flight());
        assert_eq!(letter().state, State::Pending);
    }

    /// A first bell a stopped core left on its way may sit typed in the
    /// composer. The next core's doorbell ends it and types nothing in that
    /// pass; its next pass reads the composer for the line before it rings.
    #[test]
    fn a_first_bell_a_stopped_core_left_on_its_way_is_read_in_the_composer_first() {
        let bell = Bell::start(json!({}));
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        let line = {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let letter = ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap();
            bell_line(
                "sender",
                letter,
                0,
                crate::model::InterfaceLanguage::English,
            )
        };
        // The first bell is reserved, and the core stops before its result.
        bell.client
            .submit(
                Effect::BellAttempt {
                    id: bell.letter.clone(),
                    observed: Box::new(observed),
                    line,
                },
                Duration::from_secs(5),
            )
            .unwrap();
        let mut next = Doorbell::default();
        let start = now();
        let records = bell.pass(&mut next, start);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.interrupted"),
            "{records:?}"
        );
        assert!(bell.typed().is_empty(), "nothing is typed in that pass");
        assert_eq!(bell.attempts(), 1);
        let records = bell.pass(&mut next, start + 1_000);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.composer_after_lost"),
            "{records:?}"
        );
    }

    /// A bell whose result the store did not take is left on its way in a
    /// doorbell that keeps running. Its next pass ends it as one that may
    /// have been typed, as after a restart, and the pass after reads the
    /// composer for the line before it rings.
    #[test]
    fn a_bell_whose_result_was_not_recorded_is_ended_by_the_next_pass() {
        let bell = Bell::start(json!({}));
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        // The second bell is reserved and typed, and its result is lost
        // on the way to the store.
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        bell.client
            .submit(
                Effect::BellAttempt {
                    id: bell.letter.clone(),
                    observed: Box::new(observed),
                    line: bell.line().unwrap(),
                },
                Duration::from_secs(5),
            )
            .unwrap();
        let records = bell.pass(&mut doorbell, start + 1_000);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.interrupted"),
            "{records:?}"
        );
        assert_eq!(bell.typed().len(), 1, "nothing is typed in that pass");
        let failure = {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let letter = ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap();
            assert!(!letter.bell_in_flight());
            letter.bell_failure.clone().expect("its end is recorded")
        };
        assert_eq!(failure.code, INTERRUPTED);
        assert!(failure.maybe_typed);
        // Once the pane moves on from the turn its first bell was rung in,
        // the next bell reads the composer for the line first.
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start + 1_500,
        );
        let records = bell.pass(&mut doorbell, start + RETRY_LIMIT_MS);
        assert!(
            records
                .iter()
                .any(|record| record["kind"] == "doorbell.composer_after_lost"),
            "{records:?}"
        );
    }

    /// An agent whose prompt hook takes nothing (not set up, or answering
    /// nothing) records each bell line as a plain prompt and never gets the
    /// letter. A recorded line leaves a letter to its next bell; once its
    /// three are spent, it stays pending for `hide inbox` (B6), rung no
    /// more and never handed.
    #[test]
    fn a_spent_letter_whose_bell_lines_were_recorded_but_not_taken_stays_pending() {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        let bell = Bell::start(json!({}));
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.install_worker_context(
                Arc::downgrade(&bell.runtime),
                crate::handle::ChangeNotifier::noop(),
            );
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        let line = bell.line().unwrap();
        for _ in 0..2 {
            bell.client
                .submit(
                    Effect::BellAttempt {
                        id: bell.letter.clone(),
                        observed: Box::new(observed.clone()),
                        line: line.clone(),
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
            record(
                &bell.client,
                &bell.letter,
                &observed,
                Rang::Sent(Default::default()),
            );
        }
        let letter = || {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap()
                .clone()
        };
        // The agent's session records the last bell's line as its prompt.
        let typed_at = letter().bell_typed_at_unix_ms.unwrap();
        crate::runtime::typed_input::tests::record_request(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            "codex",
            &line,
            typed_at + 1_000,
        );
        passes_after_the_turn(&bell, &mut doorbell, start);
        let judged = start + RECORD_WAIT_MS + 1_000 + REREAD_WAIT_MS;
        passes_after_the_turn(&bell, &mut doorbell, judged);
        assert_eq!(letter().state, State::Pending);
        assert!(!letter().handed);
        assert_eq!(bell.typed().len(), 1, "nothing is typed again");
    }

    /// A letter whose three bells were typed and none recorded stays
    /// pending, and its sender is told once, by the unconfirmed-input notice
    /// of its last bell (B6).
    #[test]
    fn a_letter_whose_typed_bells_went_unrecorded_stays_pending_and_tells_its_sender_once() {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        let bell = Bell::start(json!({}));
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.install_delivery_client(bell.client.clone());
            guard.install_worker_context(
                Arc::downgrade(&bell.runtime),
                crate::handle::ChangeNotifier::noop(),
            );
        }
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.pass(&mut doorbell, start);
        assert_eq!(bell.typed().len(), 1);
        // Two more bells typed, as a doorbell after a restart types them.
        let observed =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient");
        let line = bell.line().unwrap();
        for _ in 0..2 {
            bell.client
                .submit(
                    Effect::BellAttempt {
                        id: bell.letter.clone(),
                        observed: Box::new(observed.clone()),
                        line: line.clone(),
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
            record(
                &bell.client,
                &bell.letter,
                &observed,
                Rang::Sent(Default::default()),
            );
        }
        assert_eq!(bell.attempts(), 3);
        let letter = || {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            ledger
                .letters
                .iter()
                .find(|letter| letter.id == bell.letter)
                .unwrap()
                .clone()
        };
        let told = |bell: &Bell| -> Vec<&'static str> {
            input_notices(bell)
                .iter()
                .map(|notice| {
                    if spent(notice) {
                        "undelivered"
                    } else {
                        "unconfirmed"
                    }
                })
                .collect()
        };
        passes_after_the_turn(&bell, &mut doorbell, start);
        let judged = start + RECORD_WAIT_MS + 1_000 + REREAD_WAIT_MS;
        passes_after_the_turn(&bell, &mut doorbell, judged);
        until(|| !told(&bell).is_empty());
        assert_eq!(told(&bell), ["unconfirmed"]);
        passes_after_the_turn(&bell, &mut doorbell, judged + RETRY_LIMIT_MS);
        assert_eq!(told(&bell), ["unconfirmed"], "one cell for its last bell");
        assert_eq!(letter().state, State::Pending);
        assert!(letter().bell_failure.is_none());
        assert_eq!(bell.typed().len(), 1, "nothing is typed again");
    }

    /// Waits for the delivery store's own pass, which runs on its thread.
    #[allow(clippy::disallowed_methods)] // a polling helper, bounded by a deadline
    fn until(ready: impl Fn() -> bool) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while !ready() {
            assert!(std::time::Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// B3, B4: while the recipient's session waits for the operator to
    /// approve a plan, nothing is typed, the letter keeps its attempts, and
    /// the reason is logged once with the letter and pane; once the session
    /// says nothing waits, the same letter is belled.
    #[test]
    fn a_plan_waiting_for_approval_holds_the_letter_until_the_session_moves_on() {
        let bell = Bell::start(json!({}));
        let turn = |value: Option<Waiting>| {
            crate::runtime::delivery::tests::recipient_reads(
                &mut bell.runtime.lock().unwrap(),
                value,
            );
        };
        turn(Some(Waiting::PlanApproval));
        let mut doorbell = Doorbell::default();
        let start = now();
        let records = bell.pass(&mut doorbell, start);
        assert_eq!(held(&records), ["awaiting_operator"]);
        let logged = records
            .iter()
            .find(|record| record["kind"] == "doorbell.held")
            .unwrap();
        assert_eq!(logged["pane_id"], "recipient");
        assert!(held(&bell.pass(&mut doorbell, start + 1_000)).is_empty());
        assert!(bell.typed().is_empty());
        assert_eq!(bell.asked(), 0, "a held verdict asks the engine nothing");
        assert_eq!(bell.attempts(), 0);

        turn(Some(Waiting::Nothing));
        bell.pass(&mut doorbell, start + 2_000);
        assert_eq!(bell.typed().len(), 1);
        assert_eq!(bell.attempts(), 1);
    }

    #[test]
    fn the_engine_reporting_an_agent_not_ready_holds_the_letter_for_that_reason_and_reserves_nothing()
     {
        for (flags, reason) in [
            (json!({"interactive_ready": false}), "not_ready"),
            (json!({"launch_pending": true}), "launch_pending"),
            (
                json!({"interactive_ready": true, "launch_pending": true}),
                "launch_pending",
            ),
        ] {
            let bell = Bell::start(flags.clone());
            let mut doorbell = Doorbell::default();
            let records = bell.pass(&mut doorbell, now());
            assert_eq!(held(&records), [reason], "{flags}");
            assert!(bell.typed().is_empty(), "{flags}");
            assert_eq!(bell.attempts(), 0, "{flags}");
            // Much later it still waits, for the same reason.
            let records = bell.pass(&mut doorbell, now() + 2 * 60 * 60 * 1_000);
            assert_eq!(held(&records), Vec::<&str>::new(), "logged once: {flags}");
            assert!(bell.typed().is_empty(), "{flags}");
        }
    }

    #[test]
    fn a_letter_held_by_the_engine_is_belled_once_the_cause_clears_while_the_pane_stays_put() {
        let bell = Bell::start(json!({"launch_pending": true}));
        let mut doorbell = Doorbell::default();
        let start = now();
        assert_eq!(held(&bell.pass(&mut doorbell, start)), ["launch_pending"]);
        // The launch settles without the pane changing status or sequence.
        *bell.flags.lock().unwrap() = json!({"interactive_ready": true});
        // Before the retry is due the engine is not asked again.
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS - 1);
        assert_eq!(bell.asked(), 1);
        assert!(bell.typed().is_empty());
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS);
        assert_eq!(bell.typed().len(), 1);
        assert_eq!(bell.attempts(), 1);
    }

    #[test]
    fn a_letter_the_engine_keeps_refusing_is_asked_about_less_often_and_never_reserves() {
        let bell = Bell::start(json!({"interactive_ready": false}));
        let mut doorbell = Doorbell::default();
        let start = now();
        let mut at = start;
        let mut logged = Vec::new();
        // Twenty minutes of passes, four a second would be 4800 questions.
        while at < start + 20 * 60_000 {
            logged.extend(bell.pass(&mut doorbell, at));
            at += 250;
        }
        // At 0, 5, 15, 35, 75 and 155 s, then every two minutes.
        assert_eq!(bell.asked(), 14);
        assert_eq!(held(&logged), ["not_ready"], "logged once, not per retry");
        assert!(bell.typed().is_empty());
        assert_eq!(bell.attempts(), 0);
    }

    #[test]
    fn the_bell_names_a_bot_thread_and_an_external_tool_by_their_own_names() {
        use crate::delivery::{ledger::Ledger, mailbox};
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, recipient, _) = crate::runtime::delivery::tests::fixture(root.path());
        let ledger = Ledger::default();
        let letter = mailbox::send(
            &mut Ledger::default(),
            &sender,
            &recipient.actor,
            "summary",
            "\n첫 줄을 한 번 더 알려 줘",
            "request",
            None,
            1,
        )
        .unwrap();
        let from = |writer: crate::delivery::Actor| {
            let mut letter = letter.clone();
            letter.sender = writer;
            bell_line(
                &bell_sender(&runtime, &ledger, &letter),
                &letter,
                0,
                crate::model::InterfaceLanguage::Korean,
            )
        };
        let node = &sender.device_id;
        assert_eq!(
            from(crate::delivery::Actor::desk_thread(15, node)),
            "🦉 hide:thread:15 요청: 첫 줄을 한 번 더 알려 줘 · hide inbox"
        );
        assert_eq!(
            from(crate::delivery::Actor::access("conn-1", "Cursor", node)),
            "🦉 hide:access:Cursor 요청: 첫 줄을 한 번 더 알려 줘 · hide inbox"
        );
        // The line reads back as that sender, which a session's conversation names.
        let thread = from(crate::delivery::Actor::desk_thread(15, node));
        assert_eq!(
            hide_session::bell_line::bell_sender(&thread),
            Some("hide:thread:15")
        );
    }

    #[test]
    fn the_bell_names_the_writer_by_registration_then_title_then_runtime() {
        use crate::delivery::{ledger::Ledger, mailbox};
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, recipient, _) = crate::runtime::delivery::tests::fixture(root.path());
        let mut ledger = Ledger::default();
        let letter = mailbox::send(
            &mut ledger,
            &sender,
            &recipient.actor,
            "summary",
            "\n리뷰 끝났습니다\n자세한 내용",
            "report",
            None,
            1,
        )
        .unwrap();
        let line = |ledger: &Ledger, letter: &Letter| {
            bell_line(
                &bell_sender(&runtime, ledger, letter),
                letter,
                1,
                crate::model::InterfaceLanguage::Korean,
            )
        };
        // No registration and no row: the runtime's name, never an id.
        assert_eq!(
            line(&ledger, &letter),
            "🦉 Codex 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // A row with no title is called by its runtime too.
        let untitled: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id":"sender","pane_id":"sender","agent":"codex",
                "agent_status":"working","state_change_seq":1}]
        }))
        .unwrap();
        crate::runtime::delivery::tests::show_agents(&mut runtime.lock().unwrap(), untitled);
        assert_eq!(
            line(&ledger, &letter),
            "🦉 Codex 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // The sidebar's title for the pane, while the pane still hosts it.
        let titled: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id":"sender","pane_id":"sender","agent":"codex",
                "agent_status":"working","state_change_seq":1,
                "label":{"task":"라벨 제목"}}]
        }))
        .unwrap();
        crate::runtime::delivery::tests::show_agents(&mut runtime.lock().unwrap(), titled);
        assert_eq!(
            line(&ledger, &letter),
            "🦉 라벨 제목 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        let mut moved_on = letter.clone();
        moved_on.sender.session = Some("an-earlier-session".into());
        assert_eq!(
            line(&ledger, &moved_on),
            "🦉 Codex 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // The name it registered under comes first.
        ledger.agents.push(crate::coordination::AgentRecord {
            id: "agent-1".into(),
            name: Some("label-end-fix".into()),
            machine: "local".into(),
            host_scope: "scope".into(),
            native_machine: "local".into(),
            session: "sender-native".into(),
            instance: "sender".into(),
            pane: "sender".into(),
            parent: None,
            origin: None,
            project: None,
            actor: sender.clone(),
            ended: false,
            ended_explicitly: false,
            terminal_id: None,
            forked: false,
            successor: None,
            end: None,
            said_at: None,
            child_turn: None,
        });
        assert_eq!(
            line(&ledger, &letter),
            "🦉 label-end-fix 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // A registration with no name of its own is called by the title, not
        // by its registration id, which the letter's envelope carries.
        ledger.agents[0].name = None;
        assert_eq!(
            line(&ledger, &letter),
            "🦉 라벨 제목 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // A name Hide made up for the pane only spells it: the title again.
        ledger.agents[0].name = Some(crate::fork::task_agent_name("codex", "sender"));
        assert_eq!(
            line(&ledger, &letter),
            "🦉 라벨 제목 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // A free-form title that would read as Hide's notice uses the agent's address.
        let titled_hide: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working",
                "state_change_seq":1,"label":{"task":"Hide"}}]
        }))
        .unwrap();
        crate::runtime::delivery::tests::show_agents(&mut runtime.lock().unwrap(), titled_hide);
        assert_eq!(
            line(&ledger, &letter),
            "🦉 agent-1 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        // A sender registered under the old naming rule still rings as that agent.
        ledger.agents[0].name = Some("hide".into());
        assert_eq!(
            line(&ledger, &letter),
            "🦉 agent-1 보고: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
        ledger.agents[0].name = Some("label-end-fix".into());
        // A watch warning is about the agent it watches, not its parent.
        let mut warning = letter.clone();
        warning.kind = "watch".into();
        warning.sender = recipient.actor.clone();
        warning.watch_warning = Some(crate::delivery::watch::WarningReceipt {
            target: sender.clone(),
            activity_at_unix_ms: 0,
            ordinal: 1,
            parent_notified: false,
        });
        assert_eq!(
            line(&ledger, &warning),
            "🦉 label-end-fix 감시: 리뷰 끝났습니다 · 외 1통 · hide inbox"
        );
    }

    /// docs/delivery.md, Delivering a held letter now: the operator is shown
    /// a pane's letters only while they wait on a possible draft and the pane
    /// has rested two minutes, counted from its last key or change of status.
    #[test]
    fn letters_wait_visibly_only_on_a_draft_in_a_pane_rested_two_minutes() {
        use crate::delivery::{ledger::Ledger, mailbox};
        let root = tempfile::tempdir().unwrap();
        let (_runtime, sender, recipient, _) =
            crate::runtime::delivery::tests::fixture(root.path());
        let mut ledger = Ledger::default();
        let send = |ledger: &mut Ledger, intent: &str| {
            mailbox::send(
                ledger,
                &sender,
                &recipient.actor,
                intent,
                "body",
                "report",
                None,
                1,
            )
            .unwrap()
            .id
        };
        let first = send(&mut ledger, "first");
        let second = send(&mut ledger, "second");
        let mut pane = recipient.clone();
        pane.status = "idle".into();
        pane.last_submit_at_unix_ms = NOW - 600_000;
        pane.turn_started(NOW - 600_000);
        pane.status_changed_at_unix_ms = NOW - 500_000;
        pane.last_input_at_unix_ms = NOW - WAITING_MARK_REST_MS;
        let pane_id = pane.actor.pane_id.clone();
        let observed = |pane: &Observation| HashMap::from([(pane_id.clone(), pane.clone())]);
        let draft = BTreeMap::from([(first.clone(), Hold::Draft), (second.clone(), Hold::Draft)]);
        let waiting = |ledger: &Ledger, holds: &BTreeMap<String, Hold>, pane: &Observation, at| {
            letters_waiting(ledger, &holds.clone().into(), &observed(pane), at)
                .into_iter()
                .map(|(pane, shown)| {
                    assert_eq!(shown.reason, crate::delivery::held::HeldFor::Draft);
                    assert_eq!(shown.notices, 0);
                    (pane, shown.letters)
                })
                .collect::<BTreeMap<_, _>>()
        };

        assert_eq!(
            waiting(&ledger, &draft, &pane, NOW),
            BTreeMap::from([(pane_id.clone(), 2)]),
            "both letters held there, from the first moment of the two minutes"
        );
        assert!(
            waiting(&ledger, &draft, &pane, NOW - 1).is_empty(),
            "a key 1 ms short of it"
        );
        let mut moved = pane.clone();
        moved.last_input_at_unix_ms = NOW - 600_000;
        moved.last_submit_at_unix_ms = NOW - 700_000;
        moved.status_changed_at_unix_ms = NOW - 60_000;
        assert!(
            waiting(&ledger, &draft, &moved, NOW).is_empty(),
            "a status change a minute ago"
        );

        for hold in [
            Hold::Quiet,
            Hold::Working,
            Hold::Launching,
            Hold::NotReady,
            Hold::Exhausted,
        ] {
            let other = BTreeMap::from([(first.clone(), hold), (second.clone(), hold)]);
            assert!(
                waiting(&ledger, &other, &pane, NOW).is_empty(),
                "{hold:?} resolves itself"
            );
        }
        let mixed = BTreeMap::from([(first.clone(), Hold::Draft), (second.clone(), Hold::Quiet)]);
        assert_eq!(
            waiting(&ledger, &mixed, &pane, NOW),
            BTreeMap::from([(pane_id.clone(), 1)])
        );

        let mut released = pane.clone();
        released.released_input_at_unix_ms = released.last_input_at_unix_ms;
        assert!(
            waiting(&ledger, &draft, &released, NOW).is_empty(),
            "no draft stands"
        );
        let mut moved_on = pane.clone();
        moved_on.actor.session = Some("another-session".into());
        assert!(
            waiting(&ledger, &draft, &moved_on, NOW).is_empty(),
            "another session"
        );

        // A letter whose three bells are spent comes with a ringable one, and
        // alone shows nothing, since pressing could ring nothing.
        ledger.letters[1].bell_attempts = Some(3);
        assert_eq!(
            waiting(&ledger, &draft, &pane, NOW),
            BTreeMap::from([(pane_id.clone(), 2)])
        );
        ledger.letters[0].bell_attempts = Some(3);
        assert!(waiting(&ledger, &draft, &pane, NOW).is_empty());
        ledger.letters[0].bell_attempts = None;
        ledger.letters[0].state = State::Delivered;
        ledger.letters[1].bell_attempts = None;
        assert_eq!(
            waiting(&ledger, &draft, &pane, NOW),
            BTreeMap::from([(pane_id, 1)])
        );
    }

    /// mission-108: a pane whose screen shows no composer to read shows its
    /// letters waiting as a draft's do, after the same two minutes of rest,
    /// with or without a draft, and says that it cannot be read.
    #[test]
    fn letters_wait_visibly_on_a_composer_no_read_finds() {
        use crate::delivery::held::{HeldFor, Waiting};
        use crate::delivery::{ledger::Ledger, mailbox};
        let root = tempfile::tempdir().unwrap();
        let (_runtime, sender, recipient, _) =
            crate::runtime::delivery::tests::fixture(root.path());
        let mut ledger = Ledger::default();
        let id = mailbox::send(
            &mut ledger,
            &sender,
            &recipient.actor,
            "report",
            "body",
            "report",
            None,
            1,
        )
        .unwrap()
        .id;
        let mut pane = recipient.clone();
        pane.status = "idle".into();
        pane.last_submit_at_unix_ms = NOW - 600_000;
        pane.turn_started(NOW - 600_000);
        pane.status_changed_at_unix_ms = NOW - 500_000;
        pane.last_input_at_unix_ms = NOW - 700_000;
        assert!(!pane.unsent_draft());
        let pane_id = pane.actor.pane_id.clone();
        let holds = BTreeMap::from([(id, Hold::ComposerUnreadable)]).into();
        let waiting = |pane: &Observation, at| {
            letters_waiting(
                &ledger,
                &holds,
                &HashMap::from([(pane_id.clone(), pane.clone())]),
                at,
            )
        };
        let shown = BTreeMap::from([(
            pane_id.clone(),
            Waiting {
                letters: 1,
                notices: 0,
                reason: HeldFor::Unreadable,
            },
        )]);
        assert_eq!(waiting(&pane, NOW), shown, "no draft stands");
        let mut drafted = pane.clone();
        drafted.last_input_at_unix_ms = NOW - WAITING_MARK_REST_MS;
        assert!(drafted.unsent_draft());
        assert_eq!(
            waiting(&drafted, NOW),
            shown,
            "a draft whose read found none"
        );
        assert!(
            waiting(&drafted, NOW - 1).is_empty(),
            "a key 1 ms short of two minutes"
        );
    }

    /// The press in the pane header rings the held letters with the line the
    /// doorbell types, once, and the mark shows and goes as one change each.
    #[test]
    fn deliver_now_rings_a_letter_held_by_a_draft_with_the_doorbell_line() {
        let bell = Bell::start(json!({}));
        let rows: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"id":"recipient","pane_id":"recipient","agent":"codex",
                "agent_status":"idle","state_change_seq":2}]
        }))
        .unwrap();
        crate::runtime::delivery::tests::show_agents(&mut bell.runtime.lock().unwrap(), rows);
        let start = now();
        // The operator typed into the pane long ago and never sent it.
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - WAITING_MARK_REST_MS - 10_000);
        let mark = || {
            let guard = bell.runtime.lock().unwrap();
            guard
                .snapshot()
                .navigator
                .agents
                .iter()
                .find(|row| row.pane_id == "recipient")
                .unwrap()
                .letters_waiting
        };
        let press = || {
            crate::diagnostics::capture(|| {
                bell.runtime.lock().unwrap().dispatch_json(
                    &serde_json::to_vec(&json!({"schema_version": crate::model::SCHEMA_VERSION,
                        "kind": "deliver_letters_now", "payload": {"pane_id": "recipient"}}))
                    .unwrap(),
                )
            })
            .1
        };
        let kinds = |records: &[Value]| -> Vec<String> {
            records
                .iter()
                .filter(|record| record["pane_id"] == "recipient")
                .filter_map(|record| record["kind"].as_str().map(str::to_owned))
                .filter(|kind| !kind.starts_with("doorbell."))
                .collect()
        };
        let mut doorbell = Doorbell::default();

        // Before the doorbell has said the draft holds it, a press is refused.
        let refused = press();
        assert_eq!(kinds(&refused), ["deliver_now.refused"]);
        assert_eq!(refused[0]["reason"], "no_letter_waiting");

        let passes = crate::diagnostics::capture(|| {
            for at in [start, start + 250, start + 500] {
                doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), at);
            }
        })
        .1;
        assert_eq!(held(&passes), ["draft"]);
        // The doorbell knows no version of this Codex, so its composer is
        // not read (docs/delivery.md, Reading the composer).
        assert_eq!(
            kinds(&passes),
            ["composer.not_read", "letter_mark.shown"],
            "one change, not one per pass"
        );
        assert_eq!(mark(), Some(1));
        assert!(bell.typed().is_empty());

        // The press clears the mark at once, and the next pass rings.
        assert_eq!(
            kinds(&press()),
            ["deliver_now.released", "letter_mark.cleared"]
        );
        assert_eq!(mark(), None);
        let rung = crate::diagnostics::capture(|| {
            doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), now())
        })
        .1;
        assert_eq!(
            kinds(&rung),
            ["input.rung"],
            "the mark stays gone, and the bell's rung is logged: {rung:?}"
        );
        assert_eq!(
            rung.iter()
                .find(|record| record["kind"] == "input.rung")
                .unwrap()["rung"],
            "typed"
        );
        // The press types nothing itself: the pass rings through the
        // doorbell's own line, naming the unregistered sender by its runtime
        // as a ring at rest does, and the letter keeps that line.
        let typed = bell.typed();
        assert_eq!(typed.len(), 1);
        assert_eq!(typed[0]["text"], "🦉 Codex report: private · hide inbox");
        assert_eq!(typed[0]["target"], "recipient");
        assert!(typed[0].get("wait").is_none());
        assert_eq!(
            bell.line().as_deref(),
            Some("🦉 Codex report: private · hide inbox")
        );
        assert_eq!(bell.attempts(), 1);
    }

    /// A key that reaches the pane after the press is a draft again, so the
    /// letter waits for it as before and nothing is typed over it.
    #[test]
    fn a_key_after_deliver_now_holds_the_letter_again() {
        let bell = Bell::start(json!({}));
        let start = now();
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - WAITING_MARK_REST_MS - 10_000);
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        bell.runtime.lock().unwrap().dispatch_json(
            &serde_json::to_vec(&json!({"schema_version": crate::model::SCHEMA_VERSION,
                "kind": "deliver_letters_now", "payload": {"pane_id": "recipient"}}))
            .unwrap(),
        );
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", now());
        let at = now();
        for pass in [at, at + 250, at + 1_000] {
            bell.pass(&mut doorbell, pass);
        }
        assert!(bell.typed().is_empty());
        assert_eq!(
            bell.asked(),
            0,
            "a draft holds the letter before the engine is asked"
        );
        assert_eq!(bell.attempts(), 0);
    }

    /// Codex's composer as the screen shows it empty and holding a draft,
    /// cut from captures of Codex 0.163.0 (`hide-agent-adapter`'s
    /// `tests/fixtures/composer`).
    const CODEX_EMPTY: &str =
        "\x1b[0m\x1b[1m› \x1b[0m\x1b[2mAsk Codex to do anything\x1b[0m\r\n\r\n  footer\r\n";
    /// How the fake engine answers `pane.read`.
    #[derive(Clone, Copy)]
    enum ReadAnswer {
        Screen,
        /// The screen, marked cut.
        Truncated,
        /// An error with this code, as a refusal or the engine's own timeout.
        Refused(&'static str),
    }

    const CODEX_DRAFT: &str = "\x1b[0m\x1b[1m› \x1b[0mhello 안녕하세요\r\n\r\n  footer\r\n";

    /// Claude Code 2.1.332's composer after a turn, showing the next prompt
    /// it suggests, and the same words once Tab took them
    /// (`hide-agent-adapter`'s `tests/fixtures/composer`, 2026-11-29).
    const CLAUDE_SUGGESTED: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/claude-2.1.332-suggest-0-suggested.ansi"
    );
    const CLAUDE_TAKEN: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/claude-2.1.332-suggest-6-taken.ansi"
    );

    /// omp 19.2.1's composer after a turn, showing the next prompt it
    /// predicts in its theme's `dim` colour (`hide-agent-adapter`'s
    /// `tests/fixtures/composer`, 2026-11-28).
    const OMP_PREDICTED: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/omp-19.2.1-predicted.ansi"
    );

    /// Antigravity 1.5.11's screens as an isolated Hide read them
    /// (`hide-agent-adapter`'s `tests/fixtures/composer`, 2026-11-19).
    const AGY_EMPTY: &str =
        include_str!("../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-0-empty.ansi");
    const AGY_MODE_HINT: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-plan-hint.ansi"
    );
    const AGY_TRUST: &str =
        include_str!("../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-trust.ansi");
    const AGY_PERMISSION: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-permission.ansi"
    );
    const AGY_QUESTION: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-question.ansi"
    );
    const AGY_SESSION_PICKER: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-session-picker.ansi"
    );
    const AGY_INTERRUPTED: &str = include_str!(
        "../../../hide-agent-adapter/tests/fixtures/composer/agy-1.5.11-interrupted.ansi"
    );

    /// with-hide/hide#2580: an Antigravity agent resting at its empty prompt,
    /// with no mode or with a mode's hint standing in its composer, is rung
    /// for an ordinary letter, as Claude Code is: its composer is read right
    /// before the bell, and the line is typed once.
    #[test]
    fn an_antigravity_agent_at_its_empty_prompt_is_rung_without_force() {
        for screen in [AGY_EMPTY, AGY_MODE_HINT] {
            let bell = Bell::of_kind("agy", screen);
            let mut doorbell = Doorbell::default();
            bell.pass(&mut doorbell, now());
            assert_eq!(bell.typed().len(), 1, "the letter's bell is typed");
            assert_eq!(bell.reads(), 1, "its composer is read right before");
            assert_eq!(bell.attempts(), 1);
        }
    }

    /// with-hide/hide#2580: an Antigravity agent showing the folder-trust
    /// question, a permission question, its own question or its session
    /// picker is never typed into. Read `blocked`, as the engine reads the
    /// trust and permission questions, the turn holds the letter before the
    /// screen is read; read `idle`, as the engine read some of agy's
    /// questions on 1.5.6, the composer read right before the bell finds no
    /// empty prompt and holds it.
    /// A notice drawn in place of its status line, as an update notice or a
    /// plan approval no capture showed might be, reads the same way.
    #[test]
    fn an_antigravity_agent_showing_a_question_or_a_picker_is_never_rung() {
        assert!(AGY_EMPTY.contains("? for shortcuts"));
        let notice = AGY_EMPTY.replace("? for shortcuts", "Update available: agy update");
        for (name, screen) in [
            ("trust", AGY_TRUST),
            ("permission", AGY_PERMISSION),
            ("question", AGY_QUESTION),
            ("session picker", AGY_SESSION_PICKER),
            ("notice", notice.as_str()),
        ] {
            for status in ["idle", "blocked"] {
                let bell = Bell::of_kind("agy", screen);
                if status == "blocked" {
                    crate::runtime::delivery::tests::state_moved(
                        &mut bell.runtime.lock().unwrap(),
                        "recipient",
                        "blocked",
                        0,
                    );
                    *bell.flags.lock().unwrap() =
                        json!({"agent_status": "blocked", "state_change_seq": 4});
                }
                let mut doorbell = Doorbell::default();
                let start = now();
                let mut reasons = Vec::new();
                for at in [start, start + RETRY_LIMIT_MS, start + 2 * RETRY_LIMIT_MS] {
                    reasons.extend(
                        held(&bell.pass(&mut doorbell, at))
                            .into_iter()
                            .map(str::to_owned),
                    );
                }
                assert!(bell.typed().is_empty(), "{name}, {status}: nothing typed");
                assert_eq!(bell.attempts(), 0, "{name}, {status}: no bell spent");
                if status == "blocked" {
                    assert_eq!(bell.reads(), 0, "{name}: held before any screen read");
                } else {
                    assert!(bell.reads() >= 1, "{name}: the composer was read");
                    assert!(
                        reasons.iter().all(|reason| reason == "composer_unreadable"),
                        "{name}: {reasons:?}"
                    );
                }
            }
        }
    }

    /// An interrupted agy turn shows its ordinary prompt with "What should
    /// Antigravity CLI do instead?" above it, which the composer reads as
    /// empty; the engine still reads the turn `working` after the Esc, and
    /// agy takes letters at its tools while it works, so no bell is typed
    /// there and the screen is not read, even past the mid-turn wait after
    /// which an agent that takes no letters at its tools is rung.
    #[test]
    fn an_interrupted_antigravity_turn_the_engine_reads_working_is_not_rung() {
        let bell = Bell::of_kind("agy", AGY_INTERRUPTED);
        crate::runtime::delivery::tests::state_moved(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            "working",
            0,
        );
        *bell.flags.lock().unwrap() = json!({"agent_status": "working", "state_change_seq": 4});
        let mut doorbell = Doorbell::default();
        let start = now();
        for at in [
            start,
            start + RETRY_LIMIT_MS,
            start + MID_TURN_WAIT_MS + RETRY_LIMIT_MS,
            start + 2 * MID_TURN_WAIT_MS,
        ] {
            bell.pass(&mut doorbell, at);
        }
        assert!(bell.typed().is_empty());
        assert_eq!(bell.attempts(), 0);
        assert_eq!(bell.reads(), 0, "held before any screen read");
    }

    fn kinds_of(records: &[Value]) -> Vec<String> {
        records
            .iter()
            .filter(|record| record["pane_id"] == "recipient")
            .filter_map(|record| record["kind"].as_str())
            .filter(|kind| kind.starts_with("composer."))
            .map(str::to_owned)
            .collect()
    }

    fn pass_logged(bell: &Bell, doorbell: &mut Doorbell, at: u64) -> Vec<Value> {
        crate::diagnostics::capture(|| {
            doorbell.pass(&bell.runtime, &bell.client, &AtomicBool::new(false), at)
        })
        .1
    }

    /// docs/delivery.md, Reading the composer: the operator typed and erased
    /// with Backspace, so a key holds the letter as a draft; once the pane
    /// rests the screen is read, shows the composer empty, and the letter
    /// rings with the doorbell's line, with no Deliver now.
    #[test]
    fn a_draft_the_screen_shows_empty_is_released_and_rung() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let start = now();
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 40_000);
        let mut doorbell = Doorbell::default();
        let first = pass_logged(&bell, &mut doorbell, start);
        assert_eq!(kinds_of(&first), ["composer.read", "composer.released"]);
        let read = first
            .iter()
            .find(|record| record["kind"] == "composer.read")
            .unwrap();
        assert_eq!(read["verdict"], "empty");
        assert_eq!(read["agent"], "codex");
        assert!(read.get("text").is_none(), "no screen text is logged");
        assert_eq!(bell.reads(), 1);
        pass_logged(&bell, &mut doorbell, start + 250);
        let typed = bell.typed();
        assert_eq!(typed.len(), 1);
        assert_eq!(typed[0]["text"], "🦉 Codex report: private · hide inbox");
        assert_eq!(
            bell.reads(),
            2,
            "one draft release and one final input guard"
        );
    }

    /// The words of the one status cell `only_a_status_cell` posts.
    const CELL_LINE: &str = "Child worker stopped on an API error";

    /// Only a status cell waits for the recipient: the fixture's letter is
    /// taken, and Hide posts one notice about a child of its.
    fn only_a_status_cell(bell: &Bell) {
        bell.ack(&bell.letter);
        let mut guard = bell.runtime.lock().unwrap();
        let recipient = crate::runtime::delivery::tests::observed(&guard, "recipient").actor;
        guard
            .post_status(
                &recipient,
                "child:worker".into(),
                CELL_LINE.into(),
                false,
                1,
            )
            .unwrap();
    }

    /// The status rings typed into the recipient, by the cell's words.
    fn rings_typed(bell: &Bell) -> Vec<String> {
        bell.typed()
            .iter()
            .filter_map(|call| call["text"].as_str())
            .filter(|text| text.contains(CELL_LINE))
            .map(str::to_owned)
            .collect()
    }

    /// docs/delivery/notices-persistence-watch.md, Hide's notices are status
    /// cells: a key the operator typed and erased holds a status ring as a
    /// draft, as it holds a letter; the screen is read, shows the composer
    /// empty, and the next pass types the ring. Before, the ring waited on
    /// the draft record with no read and no log, and a mission's Conductor
    /// was never told its worker stopped (mission-124, 2026-12-03).
    #[test]
    fn a_status_ring_held_on_an_erased_draft_reads_the_composer_and_rings() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let start = now();
        only_a_status_cell(&bell);
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 40_000);
        let mut doorbell = Doorbell::default();
        let first = pass_logged(&bell, &mut doorbell, start);
        assert_eq!(kinds_of(&first), ["composer.read", "composer.released"]);
        assert!(rings_typed(&bell).is_empty(), "the next pass rings");
        pass_logged(&bell, &mut doorbell, start + 250);
        assert_eq!(
            rings_typed(&bell),
            [format!("🦉 Hide progress: {CELL_LINE} · hide inbox")]
        );
    }

    /// Text in the composer keeps holding the ring, nothing is typed over
    /// it, its screen is read once rather than every pass, and why the ring
    /// waits is logged once.
    #[test]
    fn a_status_ring_over_a_real_draft_holds_and_logs_why_once() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        let start = now();
        only_a_status_cell(&bell);
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 40_000);
        let mut doorbell = Doorbell::default();
        let logged: Vec<Value> = [start, start + 250, start + 500]
            .into_iter()
            .flat_map(|at| pass_logged(&bell, &mut doorbell, at))
            .collect();
        assert!(rings_typed(&bell).is_empty());
        assert_eq!(bell.reads(), 1, "the draft is read once, not every pass");
        let held: Vec<_> = logged
            .iter()
            .filter(|record| {
                record["kind"] == "status.ring_held" && record["pane_id"] == "recipient"
            })
            .map(|record| record["reason"].as_str().unwrap())
            .collect();
        assert_eq!(held, ["draft"]);
    }

    /// B2 (mission-124, 2026-12-03): Hide's notice held behind a possible
    /// draft shows on the pane's mark as a notice once the pane rested two
    /// minutes, and Deliver now lets it through as it lets a letter through:
    /// the next pass reads the composer right before typing and rings only
    /// when it reads empty; text there, or a screen whose composer no read
    /// finds, gets no input at all. Before, a held notice showed nothing and
    /// the press refused it.
    #[test]
    fn deliver_now_lets_a_held_notice_through_only_into_an_empty_composer() {
        for (screen, rung) in [(CODEX_EMPTY, 1), (CODEX_DRAFT, 0), ("model picker", 0)] {
            let bell = Bell::start(json!({}));
            let rows: crate::sidebar::SessionSnapshotPayload = serde_json::from_value(json!({
                "agents": [{"id":"recipient","pane_id":"recipient","agent":"codex",
                    "agent_status":"idle","state_change_seq":2}]
            }))
            .unwrap();
            crate::runtime::delivery::tests::show_agents(&mut bell.runtime.lock().unwrap(), rows);
            let start = now();
            only_a_status_cell(&bell);
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - WAITING_MARK_REST_MS - 10_000);
            let marks = || {
                let guard = bell.runtime.lock().unwrap();
                let row = guard
                    .snapshot()
                    .navigator
                    .agents
                    .iter()
                    .find(|row| row.pane_id == "recipient")
                    .unwrap();
                (row.letters_waiting, row.notices_waiting, row.letters_reason)
            };
            let mut doorbell = Doorbell::default();
            for at in [start, start + 250, start + 500] {
                bell.pass(&mut doorbell, at);
            }
            assert!(rings_typed(&bell).is_empty());
            assert_eq!(
                marks(),
                (None, Some(1), Some(crate::delivery::held::HeldFor::Draft)),
                "one notice, no letter"
            );

            *bell.screen.lock().unwrap() = screen.into();
            let typed_before = bell.typed().len();
            let reads_before = bell.reads();
            let pressed = crate::diagnostics::capture(|| {
                bell.runtime.lock().unwrap().dispatch_json(
                    &serde_json::to_vec(&json!({"schema_version": crate::model::SCHEMA_VERSION,
                        "kind": "deliver_letters_now", "payload": {"pane_id": "recipient"}}))
                    .unwrap(),
                )
            })
            .1;
            let released = pressed
                .iter()
                .find(|record| record["kind"] == "deliver_now.released")
                .expect("the press stands for the held notice");
            assert_eq!(
                (&released["letters"], &released["notices"]),
                (&json!(0), &json!(1))
            );
            assert_eq!(marks(), (None, None, None));
            assert_eq!(typed_before, 0, "nothing was typed before the press");
            let at = now();
            bell.pass(&mut doorbell, at);
            assert_eq!(
                bell.reads() - reads_before,
                1,
                "the pass after the press reads the composer once, right before typing: {screen:?}"
            );
            bell.pass(&mut doorbell, at + RETRY_FIRST_MS);
            assert_eq!(rings_typed(&bell).len(), rung, "{screen:?}");
            assert_eq!(
                bell.typed().len(),
                rung,
                "no input but the one ring, and none over text or a menu: {screen:?}"
            );
        }
    }

    /// A key that reaches the pane while the screen is read right before the
    /// ring is typed stops it: the memory is checked again after that read,
    /// as for a letter's bell.
    #[test]
    fn a_key_during_a_status_rings_last_read_types_nothing() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let start = now();
        only_a_status_cell(&bell);
        *bell.key_during_read.lock().unwrap() = Some(start);
        let mut doorbell = Doorbell::default();
        let logged = pass_logged(&bell, &mut doorbell, start);
        assert_eq!(bell.reads(), 1, "the read right before typing");
        assert!(rings_typed(&bell).is_empty());
        assert!(
            logged
                .iter()
                .any(|record| record["kind"] == "status.ring_held"
                    && record["pane_id"] == "recipient"
                    && record["reason"] == "input_after_verdict"),
            "{logged:?}"
        );
    }

    /// An erased draft must not wait for the long-running turn to end.
    /// A real draft or picker keeps the same protection during that turn.
    #[test]
    fn a_working_panes_empty_composer_releases_its_draft_but_text_and_menus_hold() {
        for (screen, sent) in [(CODEX_EMPTY, 1), (CODEX_DRAFT, 0), ("model picker", 0)] {
            let bell = Bell::start(json!({}));
            bell.know_version(Some(true));
            *bell.screen.lock().unwrap() = screen.into();
            let start = now();
            bell.working_since(start - 60_000);
            bell.send_another("urgent", true);
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - 40_000);
            let mut doorbell = Doorbell::default();
            for at in [start, start + 250, start + 1_000] {
                bell.pass(&mut doorbell, at);
            }
            assert_eq!(bell.typed().len(), sent, "{screen:?}");
            assert_eq!(
                bell.reads(),
                1 + sent,
                "one draft read, then a final guard only for a send"
            );
            assert_eq!(
                bell.attempts(),
                0,
                "the ordinary letter retains its five-minute wait"
            );
        }
    }

    #[test]
    fn a_letter_checks_the_actual_composer_even_when_the_draft_record_is_clear() {
        let bell = Bell::start(json!({}));
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        let start = now();
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert!(
            bell.typed().is_empty(),
            "a late state update cannot lend a draft to the bell"
        );
        assert_eq!(bell.attempts(), 0, "no reservation before a clear composer");
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS - 1);
        assert_eq!(
            bell.reads(),
            1,
            "the refused read uses the existing retry bound"
        );
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS);
        assert_eq!(bell.typed().len(), 1);
        assert_eq!(bell.attempts(), 1);
    }

    /// What an answer says it waits for: the quiet period after work is not
    /// "something is typed", so the banner never claims text the input lacks.
    #[test]
    fn an_answers_hold_names_what_the_operator_can_see_or_lift() {
        use crate::runtime::missions::AnswerHold;
        for (hold, shown) in [
            (Hold::Working, AnswerHold::Working),
            (Hold::Draft, AnswerHold::Typing),
            (Hold::ComposerUnread, AnswerHold::Typing),
            // No press types into a composer no read finds: the pane is
            // widened, and 내 차례 says so.
            (Hold::ComposerUnreadable, AnswerHold::Other),
            (Hold::Quiet, AnswerHold::Recent),
            (Hold::Blocked, AnswerHold::Approval),
            (Hold::AwaitingOperator, AnswerHold::Approval),
            (Hold::Halted, AnswerHold::Halted),
            (Hold::NotReady, AnswerHold::Other),
        ] {
            assert_eq!(hold.answer_hold(), shown, "{hold:?}");
        }
    }

    /// A Bell whose only pending input is the operator's answer to a
    /// mission its recipient conducts: the fixture's letter is taken in.
    fn conductor_with_answer() -> Bell {
        let bell = Bell::start(json!({}));
        bell.ack(&bell.letter);
        crate::runtime::delivery::tests::answered_mission(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
        );
        bell
    }

    /// How many times the operator's answer was typed into the Conductor.
    fn answers_typed(bell: &Bell) -> usize {
        bell.typed()
            .into_iter()
            .filter(|params| params.to_string().contains("Which base?"))
            .count()
    }

    /// docs/delivery.md, Reading the composer: the operator typed into the
    /// Conductor and erased it, then answered the mission's decision. The
    /// answer is held on the draft as a letter is, and released the same
    /// way once the screen shows the composer empty; a composer that still
    /// holds text keeps it held and is not read again while nothing moves.
    #[test]
    fn an_answer_held_on_a_draft_is_typed_once_the_screen_shows_the_composer_empty() {
        for (screen, typed) in [(CODEX_EMPTY, 1), (CODEX_DRAFT, 0)] {
            let bell = conductor_with_answer();
            bell.know_version(Some(true));
            *bell.screen.lock().unwrap() = screen.into();
            let start = now();
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - 40_000);
            let mut doorbell = Doorbell::default();
            for at in [start, start + 250, start + 1_000, start + 2_000] {
                bell.pass(&mut doorbell, at);
            }
            assert_eq!(answers_typed(&bell), typed, "{screen:?}");
            assert_eq!(
                bell.reads(),
                1 + typed,
                "{screen:?}: one draft read, then a final guard only for a send"
            );
            // A typed answer takes its decision away with it.
            assert_eq!(mission_answer(&bell).is_none(), typed == 1, "{screen:?}");
        }
    }

    /// The answer is typed only over a composer read empty right before
    /// it, as a letter's bell is: text a late state update has not reported
    /// holds the answer, which stays the operator's to wait on (not
    /// `unconfirmed`), and is typed once the composer empties.
    #[test]
    fn an_answer_is_never_typed_over_text_in_the_conductors_composer() {
        let bell = conductor_with_answer();
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        let start = now();
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert_eq!(answers_typed(&bell), 0);
        let answer = mission_answer(&bell).unwrap();
        assert!(!answer.unconfirmed);
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS);
        assert_eq!(answers_typed(&bell), 1);
        assert!(mission_answer(&bell).is_none());
    }

    fn mission_answer(bell: &Bell) -> Option<crate::missions::Answer> {
        crate::runtime::delivery::tests::mission_answer(&bell.runtime.lock().unwrap())
    }

    #[test]
    fn a_status_change_or_same_timestamp_key_invalidates_an_empty_composer_read() {
        use crate::runtime::delivery::tests::{end_turn, observed};
        for new_key in [false, true] {
            let bell = Bell::start(json!({}));
            let start = now();
            bell.working_since(start - 60_000);
            let mut guard = bell.runtime.lock().unwrap();
            let key = start - 40_000;
            guard.note_delivery_key_at("recipient", key);
            let read_for = observed(&guard, "recipient");
            if new_key {
                guard.note_delivery_key_at("recipient", key);
            } else {
                end_turn(&mut guard, "recipient", start - 35_000);
            }
            assert!(!guard.release_empty_composer(&read_for, start));
            assert!(observed(&guard, "recipient").unsent_draft());
        }
    }

    /// A pane too narrow for its agent to draw a composer: what a read of it
    /// shows, with no rule, no marker and no box.
    const NO_COMPOSER: &str = "wo\r\nrk\r\ning\r\n";

    impl Bell {
        /// The pane's view reports its grid, as the shell does on a resize.
        fn resize(&self, rows: u16, cols: u16) {
            self.runtime.lock().unwrap().dispatch_json(
                &serde_json::to_vec(&json!({"schema_version": crate::model::SCHEMA_VERSION,
                    "kind": "terminal_resize",
                    "payload": {"pane_id": "recipient", "rows": rows, "cols": cols}}))
                .unwrap(),
            );
        }
    }

    /// mission-108: a Conductor's pane stood six columns wide all night, so
    /// the read of its draft found no composer and was never made again.
    /// Such a read holds the letter for that, not as a draft, and is made
    /// again on the bell's backoff, so the agent's redraw after the pane is
    /// widened is read even when the read right after the resize still saw
    /// the narrow frame: with no key, no change of state and no further
    /// resize, the screen shows the composer empty and the letter rings.
    #[test]
    fn a_draft_read_with_no_composer_is_read_again_and_rung_once_the_pane_widens() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        bell.resize(26, 6);
        *bell.screen.lock().unwrap() = NO_COMPOSER.into();
        let start = now();
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 40_000);
        let mut doorbell = Doorbell::default();
        let mut narrow = Vec::new();
        for at in [start, start + 250, start + 1_000] {
            narrow.extend(pass_logged(&bell, &mut doorbell, at));
        }
        assert_eq!(kinds_of(&narrow), ["composer.read"]);
        let read = narrow
            .iter()
            .find(|record| record["kind"] == "composer.read")
            .unwrap();
        assert_eq!(read["verdict"], "not_found");
        assert_eq!(read["size"], json!({"rows": 26, "cols": 6}));
        assert_eq!(held(&narrow), ["composer_unreadable"]);
        assert_eq!(bell.reads(), 1, "not read again inside the backoff");
        assert!(bell.typed().is_empty());

        // The view reports the wider grid, and the read made for it still
        // sees the frame the agent drew for six columns.
        bell.resize(26, 80);
        let stale = pass_logged(&bell, &mut doorbell, start + 1_250);
        assert_eq!(kinds_of(&stale), ["composer.read"]);
        assert_eq!(bell.reads(), 2);
        // The agent redraws; nothing Hide observes moves.
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        pass_logged(&bell, &mut doorbell, start + 1_250 + RETRY_FIRST_MS - 1);
        assert_eq!(bell.reads(), 2, "the backoff holds");
        let redrawn = pass_logged(&bell, &mut doorbell, start + 1_250 + RETRY_FIRST_MS);
        assert_eq!(kinds_of(&redrawn), ["composer.read", "composer.released"]);
        pass_logged(&bell, &mut doorbell, start + 1_500 + RETRY_FIRST_MS);
        let typed = bell.typed();
        assert_eq!(typed.len(), 1);
        assert_eq!(typed[0]["text"], "🦉 Codex report: private · hide inbox");
    }

    /// The read right before typing finds no composer in a narrow pane: the
    /// bell is held for that (`composer_unreadable`), and it is tried again
    /// at once when the pane is resized; a read that still sees the narrow
    /// frame then is tried again on the backoff, which reads the agent's
    /// redraw with no key, no change of state and no further resize.
    #[test]
    fn a_bell_whose_read_finds_no_composer_is_tried_again_when_the_pane_is_resized() {
        let bell = Bell::start(json!({}));
        bell.resize(26, 6);
        *bell.screen.lock().unwrap() = NO_COMPOSER.into();
        let start = now();
        let mut doorbell = Doorbell::default();
        assert_eq!(
            held(&bell.pass(&mut doorbell, start)),
            ["composer_unreadable"]
        );
        let reads = bell.reads();
        bell.pass(&mut doorbell, start + 250);
        assert_eq!(bell.reads(), reads, "the same screen waits its backoff");
        assert!(bell.typed().is_empty());

        bell.resize(26, 80);
        bell.pass(&mut doorbell, start + 500);
        assert_eq!(bell.reads(), reads + 1, "the resize is read at once");
        assert!(bell.typed().is_empty(), "the narrow frame still shows");
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + 500 + RETRY_FIRST_MS - 1);
        assert!(bell.typed().is_empty(), "the backoff holds");
        bell.pass(&mut doorbell, start + 500 + RETRY_FIRST_MS);
        assert_eq!(bell.typed().len(), 1);
    }

    /// A letter that answers its recipient's wait is let past the plan
    /// approval its recipient waits at, and yet the menu that covers the
    /// composer is never typed into: the composer read right before the bell
    /// finds no composer and holds it, and the bell goes once the composer
    /// shows again (docs/delivery/letters-while-working.md, A letter from the
    /// agent it waits on).
    #[test]
    fn an_answer_over_a_menu_is_held_by_the_composer_read_and_typed_once_the_composer_shows() {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observed, recipient_reads};
        let bell = Bell::start(json!({}));
        bell.ack(&bell.letter);
        // The recipient asks the sender, so the sender's next letter is the
        // answer it waits on.
        let (sender, recipient) = {
            let guard = bell.runtime.lock().unwrap();
            (
                observed(&guard, "sender"),
                observed(&guard, "recipient").actor,
            )
        };
        bell.client
            .submit(
                Effect::Command {
                    authority: authority(&recipient),
                    actor: recipient,
                    target: Some(Box::new(sender)),
                    command: Box::new(Command::Send {
                        target: "sender".into(),
                        intent: "ask".into(),
                        body: "which file?".into(),
                        kind: "request".into(),
                        now: false,
                        force: false,
                    }),
                    language: crate::model::InterfaceLanguage::English,
                },
                Duration::from_secs(5),
            )
            .unwrap();
        let answer = bell.send_kind("answer", "progress", false, false);
        recipient_reads(
            &mut bell.runtime.lock().unwrap(),
            Some(Waiting::PlanApproval),
        );
        *bell.screen.lock().unwrap() = PLAN_MENU.into();
        let start = now();
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty(), "nothing is typed into the menu");
        assert_eq!(doorbell.held.get(&answer), Some(&Hold::ComposerUnreadable));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + RETRY_FIRST_MS);
        let typed = bell.typed();
        assert_eq!(typed.len(), 1);
        assert_eq!(typed[0]["text"], "🦉 Codex progress: private · hide inbox");
    }

    /// A plan approval's menu as it covers the composer.
    const PLAN_MENU: &str = "  Implement this plan?\r\n\r\n  1. Yes, implement this plan\r\n  2. No, stay in Plan mode\r\n";

    /// One bell names every letter waiting at its recipient, so letters
    /// behind the one the bell was tried for are held for the screen that
    /// held it, also a letter that arrives while that bell sits out its
    /// backoff, and none is left held for it once the bell rings.
    #[test]
    fn every_letter_behind_a_bell_held_on_an_unreadable_composer_is_held_for_it() {
        let bell = Bell::start(json!({}));
        let second = bell.send_another("second", false);
        bell.resize(26, 6);
        *bell.screen.lock().unwrap() = NO_COMPOSER.into();
        let start = now();
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        let third = bell.send_another("third", false);
        bell.pass(&mut doorbell, start + 250);
        let reads = bell.reads();
        for letter in [&bell.letter, &second, &third] {
            assert_eq!(
                doorbell.held.get(letter),
                Some(&Hold::ComposerUnreadable),
                "{letter}"
            );
        }
        // What the pass publishes (`Runtime::publish_delivery_holds`).
        let holds = doorbell
            .held
            .iter()
            .map(|(id, hold)| (id.clone(), *hold))
            .collect::<BTreeMap<_, _>>()
            .into();
        let recipient =
            crate::runtime::delivery::tests::observed(&bell.runtime.lock().unwrap(), "recipient")
                .actor;
        let at_rest = start + WAITING_MARK_REST_MS + 60_000;
        {
            let guard = bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let (held, _) =
                crate::delivery::held::letters_held(&ledger, &holds, &recipient, at_rest);
            let held = held.unwrap();
            assert_eq!(
                (held.count, held.reason),
                (3, crate::delivery::held::HeldFor::Unreadable)
            );
        }
        assert_eq!(bell.reads(), reads, "counting them read nothing more");

        bell.resize(26, 80);
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        bell.pass(&mut doorbell, start + 500);
        assert_eq!(bell.typed().len(), 1);
        bell.pass(&mut doorbell, start + 750);
        for letter in [&bell.letter, &second, &third] {
            assert_ne!(
                doorbell.held.get(letter),
                Some(&Hold::ComposerUnreadable),
                "{letter}"
            );
        }
    }

    /// A composer that shows text keeps the hold, and the screen is read
    /// once per draft: passes over the same draft read nothing more, and the
    /// next key makes a new draft, read once the pane rests again.
    #[test]
    fn a_draft_the_screen_shows_is_held_and_read_once_per_draft() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_DRAFT.into();
        let start = now();
        let key = |at: u64| {
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", at)
        };
        key(start - 40_000);
        let mut doorbell = Doorbell::default();
        let mut logged = Vec::new();
        for at in [start, start + 250, start + 1_000] {
            logged.extend(pass_logged(&bell, &mut doorbell, at));
        }
        assert_eq!(kinds_of(&logged), ["composer.read"]);
        assert_eq!(
            logged
                .iter()
                .find(|r| r["kind"] == "composer.read")
                .unwrap()["verdict"],
            "not_empty"
        );
        assert_eq!(bell.reads(), 1);
        // A key in the quiet period is no rest yet.
        key(start - 10_000);
        pass_logged(&bell, &mut doorbell, start + 2_000);
        assert_eq!(bell.reads(), 1);
        // Once it rests, the new draft is read: now the operator erased it.
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let rested = pass_logged(&bell, &mut doorbell, start + 20_000);
        assert_eq!(kinds_of(&rested), ["composer.read", "composer.released"]);
        assert_eq!(bell.reads(), 2);
    }

    /// The screen is judged only for a version whose composer check passed:
    /// a version Hide does not know, has not checked or saw fail keeps
    /// today's hold, and says why once per draft.
    #[test]
    fn a_version_not_known_checked_or_passed_holds_without_reading() {
        for (known, checked, reason) in [
            (false, None, "version_unknown"),
            (true, None, "version_unchecked"),
            (true, Some(false), "version_unconfirmed"),
        ] {
            let bell = Bell::start(json!({}));
            if known {
                bell.know_version(checked);
            }
            *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
            let start = now();
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - 40_000);
            let mut doorbell = Doorbell::default();
            let mut logged = Vec::new();
            for at in [start, start + 250] {
                logged.extend(pass_logged(&bell, &mut doorbell, at));
            }
            let skipped: Vec<_> = logged
                .iter()
                .filter(|record| record["kind"] == "composer.not_read")
                .collect();
            assert_eq!(skipped.len(), 1, "{reason}: logged once");
            assert_eq!(skipped[0]["reason"], reason);
            assert_eq!(bell.reads(), 0, "{reason}");
            assert!(bell.typed().is_empty(), "{reason}");
        }
    }

    /// docs/delivery.md, Catching an agent's screen change: the first time
    /// Hide sees a version, at a moment its composer is known empty (a turn a
    /// prompt hook started has ended, no key since), the screen is read
    /// once. An empty screen passes the version, and its drafts are read; a
    /// screen that does not read empty is a miss, and its drafts hold.
    #[test]
    fn a_new_version_is_checked_once_at_a_known_empty_moment() {
        for (screen, verdict, then) in [
            (CODEX_EMPTY, "empty", "composer.read"),
            (CODEX_DRAFT, "not_empty", "composer.not_read"),
        ] {
            let bell = Bell::start(json!({}));
            bell.know_version(None);
            // No bell is typed at the moment: one Hide typed would stand in
            // the composer (`a_bell_hide_typed_is_never_read_as_a_known_empty_composer`).
            bell.ack(&bell.letter);
            *bell.screen.lock().unwrap() = screen.into();
            let start = now();
            crate::runtime::delivery::tests::observe_turn_ended(
                &mut bell.runtime.lock().unwrap(),
                "recipient",
                start - 60_000,
            );
            let mut doorbell = Doorbell::default();
            let logged = pass_logged(&bell, &mut doorbell, start);
            let checked: Vec<_> = logged
                .iter()
                .filter(|record| record["kind"] == "composer.version_checked")
                .collect();
            assert_eq!(checked.len(), 1, "{verdict}");
            assert_eq!(checked[0]["verdict"], verdict);
            assert_eq!(checked[0]["version"], "0.163.0");
            if verdict == "empty" {
                assert!(checked[0]["reason"].is_null());
                assert!(checked[0]["retry_after_ms"].is_null());
            } else {
                assert_eq!(checked[0]["reason"], "not_placeholder");
                assert_eq!(checked[0]["misses"], 1);
                assert_eq!(
                    checked[0]["retry_after_ms"],
                    crate::composer_checks::RETRY_FIRST_MS
                );
            }
            // The same moment is not checked again, nor is a checked version.
            let again = pass_logged(
                &bell,
                &mut doorbell,
                start + super::super::composer::CHECK_EVERY_MS,
            );
            assert!(
                again
                    .iter()
                    .all(|record| record["kind"] != "composer.version_checked"),
                "{verdict}"
            );
            // A draft after the check is read only when the version passed.
            *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
            bell.send_another("after the check", false);
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - 40_000);
            let later = pass_logged(&bell, &mut doorbell, start + 20_000);
            assert!(
                kinds_of(&later).contains(&then.to_owned()),
                "{verdict}: {later:?}"
            );
        }
    }

    /// One odd screen does not decide a version (seen live: a Claude Code
    /// 2.1.314 pane whose top rule carried the session's name failed the
    /// version and held letters all day). A miss waits `RETRY_FIRST_MS`, and
    /// a later known-empty moment past it checks the version again; a
    /// screen read empty there passes it, and its drafts are read.
    #[test]
    fn a_missed_version_is_checked_again_at_a_later_known_empty_moment() {
        use crate::composer_checks::RETRY_FIRST_MS;
        use crate::runtime::delivery::tests::observe_turn_ended;
        let bell = Bell::start(json!({}));
        bell.know_version(None);
        *bell.screen.lock().unwrap() = "$ ls\r\nREADME.md\r\n".into();
        let start = now();
        observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        let mut doorbell = Doorbell::default();
        let checks = |logged: &[Value]| -> Vec<Value> {
            logged
                .iter()
                .filter(|record| record["kind"] == "composer.version_checked")
                .cloned()
                .collect()
        };
        let missed = checks(&pass_logged(&bell, &mut doorbell, start));
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0]["verdict"], "not_found");
        assert_eq!(missed[0]["reason"], "no_region");
        // The next turn ends before the wait is over: not checked yet.
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        observe_turn_ended(&mut bell.runtime.lock().unwrap(), "recipient", start);
        let waiting = pass_logged(&bell, &mut doorbell, start + 40_000);
        assert!(checks(&waiting).is_empty(), "{waiting:?}");
        // Past the wait, the same moment is checked and passes the version.
        let passed = checks(&pass_logged(&bell, &mut doorbell, start + RETRY_FIRST_MS));
        assert_eq!(passed.len(), 1);
        assert_eq!(passed[0]["verdict"], "empty");
        assert_eq!(passed[0]["misses"], 1);
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start + RETRY_FIRST_MS);
        let later = pass_logged(&bell, &mut doorbell, start + RETRY_FIRST_MS + 40_000);
        assert!(
            kinds_of(&later).contains(&"composer.released".to_owned()),
            "{later:?}"
        );
    }

    /// The engine reported the turn `working` before its prompt hook reached the
    /// core (seen live on Codex 0.163.0's first turn, 2026-10-21): the hook
    /// still marks the moment, so the version is checked once the turn ends.
    /// A hook after a key typed during the work is a queued prompt, and the
    /// composer may hold the operator's newer draft, so it marks nothing.
    #[test]
    fn a_hook_after_the_engine_reports_work_still_marks_the_check_moment() {
        use crate::runtime::delivery::tests::{observe_working_since, submit_prompt};
        for (key_during_work, checked) in [(false, 1), (true, 0)] {
            let bell = Bell::start(json!({}));
            bell.know_version(None);
            *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
            let start = now();
            {
                let mut guard = bell.runtime.lock().unwrap();
                observe_working_since(&mut guard, "recipient", start - 1_000);
                if key_during_work {
                    guard.note_delivery_key_at("recipient", start - 500);
                }
                submit_prompt(&mut guard, "recipient");
                crate::runtime::delivery::tests::end_turn(&mut guard, "recipient", start);
            }
            let logged = pass_logged(&bell, &mut Doorbell::default(), start + 60_000);
            let count = logged
                .iter()
                .filter(|record| record["kind"] == "composer.version_checked")
                .count();
            assert_eq!(count, checked, "key during work: {key_during_work}");
        }
    }

    /// with-hide/hide-private#600: a bell Hide types into a resting Codex
    /// stands in its composer, drawn as Codex draws typed text, until Codex
    /// takes it. The turn before it ended with no key since, but Hide's own
    /// typing came after that moment, so the moment is no known-empty one:
    /// no pass reads the version there, where it would read `not_empty`
    /// and wait a minute. Codex taking the bell starts a turn whose end is
    /// the next known-empty moment, where the empty composer passes it.
    #[test]
    fn a_bell_hide_typed_is_never_read_as_a_known_empty_composer() {
        use crate::runtime::delivery::tests::observe_turn_ended;
        const EMPTY: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/codex-0-empty.ansi");
        const TYPED: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/codex-1-typed.ansi");
        let checks = |logged: &[Value]| -> Vec<Value> {
            logged
                .iter()
                .filter(|record| record["kind"] == "composer.version_checked")
                .cloned()
                .collect()
        };
        let bell = Bell::start(json!({}));
        bell.know_version(None);
        *bell.screen.lock().unwrap() = EMPTY.into();
        *bell.typed_screen.lock().unwrap() = Some(TYPED.into());
        let start = now();
        observe_turn_ended(
            &mut bell.runtime.lock().unwrap(),
            "recipient",
            start - 60_000,
        );
        let mut doorbell = Doorbell::default();
        let rung = pass_logged(&bell, &mut doorbell, start);
        assert_eq!(bell.typed().len(), 1, "{rung:?}");
        assert!(checks(&rung).is_empty(), "{rung:?}");
        let reads = bell.reads();
        // Every later pass before Codex takes it reads the same screen.
        for later in 1..=3 {
            let logged = pass_logged(
                &bell,
                &mut doorbell,
                start + later * super::super::composer::CHECK_EVERY_MS,
            );
            assert!(checks(&logged).is_empty(), "{logged:?}");
        }
        assert_eq!(bell.reads(), reads, "the typed composer was never read");
        // Codex takes the bell: its prompt hook starts a turn, which ends
        // with the composer empty.
        bell.ack(&bell.letter);
        *bell.screen.lock().unwrap() = EMPTY.into();
        let hook = now();
        observe_turn_ended(&mut bell.runtime.lock().unwrap(), "recipient", hook);
        let checked = checks(&pass_logged(&bell, &mut doorbell, hook + 60_000));
        assert_eq!(checked.len(), 1);
        assert_eq!(checked[0]["verdict"], "empty");
        assert!(checked[0]["retry_after_ms"].is_null());
        assert_eq!(bell.typed().len(), 1);
    }

    /// A key that reaches the pane after the screen was read but before the
    /// release applies may start the operator's newer draft, which the read
    /// never saw: the release is refused, the letter stays held and nothing
    /// is typed over it.
    #[test]
    fn a_key_after_the_read_refuses_the_release() {
        let bell = Bell::start(json!({}));
        bell.know_version(Some(true));
        *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
        let start = now();
        bell.runtime
            .lock()
            .unwrap()
            .note_delivery_key_at("recipient", start - 40_000);
        // The new key starts a draft of its own, which waits for its own rest
        // and its own read.
        *bell.key_during_read.lock().unwrap() = Some(start);
        let mut doorbell = Doorbell::default();
        let mut logged = Vec::new();
        for at in [start, start + 250, start + 1_000] {
            logged.extend(pass_logged(&bell, &mut doorbell, at));
        }
        assert_eq!(
            kinds_of(&logged),
            ["composer.read", "composer.release_refused"]
        );
        let refused = logged
            .iter()
            .find(|record| record["kind"] == "composer.release_refused")
            .unwrap();
        assert_eq!(refused["reason"], "input_after_read");
        assert_eq!(held(&logged), ["draft"]);
        assert!(bell.typed().is_empty());
        assert_eq!(bell.attempts(), 0);
    }

    /// Nothing but a screen read empty releases a draft: a refused or
    /// timed-out read, a cut screen and a pane with no engine link each keep
    /// the hold, type nothing and are logged once for the draft. A screen
    /// with no composer where the declaration puts it is held for that
    /// instead (`a_draft_read_with_no_composer_is_read_again_and_rung_once_the_pane_widens`).
    #[test]
    fn a_read_that_shows_no_empty_composer_keeps_the_draft_hold() {
        for (answer, screen, live, verdict) in [
            (
                ReadAnswer::Refused("timeout"),
                CODEX_EMPTY,
                true,
                "read_failed",
            ),
            (
                ReadAnswer::Refused("pane_not_found"),
                CODEX_EMPTY,
                true,
                "read_failed",
            ),
            (ReadAnswer::Truncated, CODEX_EMPTY, true, "read_truncated"),
            (ReadAnswer::Screen, CODEX_EMPTY, false, "pane_unavailable"),
        ] {
            let bell = Bell::start(json!({}));
            bell.know_version(Some(true));
            *bell.screen.lock().unwrap() = screen.into();
            *bell.read_answer.lock().unwrap() = answer;
            let start = now();
            {
                let mut guard = bell.runtime.lock().unwrap();
                guard.note_delivery_key_at("recipient", start - 40_000);
                if !live {
                    crate::runtime::delivery::tests::set_live(&mut guard, None);
                }
            }
            let mut doorbell = Doorbell::default();
            let mut logged = Vec::new();
            for at in [start, start + 250, start + 1_000] {
                logged.extend(pass_logged(&bell, &mut doorbell, at));
            }
            assert_eq!(kinds_of(&logged), ["composer.read"], "{verdict}");
            let read = logged
                .iter()
                .find(|record| record["kind"] == "composer.read")
                .unwrap();
            assert_eq!(read["verdict"], verdict);
            assert_eq!(held(&logged), ["draft"], "{verdict}");
            assert!(bell.typed().is_empty(), "{verdict}");
            assert_eq!(bell.attempts(), 0, "{verdict}");
        }
    }

    /// A version check whose read fails says nothing about the screen: the
    /// version is neither passed nor failed, so its next draft is still
    /// `version_unchecked` and is not read.
    #[test]
    fn a_failed_check_read_records_nothing_for_the_version() {
        for (answer, live, verdict) in [
            (ReadAnswer::Refused("timeout"), true, "read_failed"),
            (ReadAnswer::Truncated, true, "read_truncated"),
            (ReadAnswer::Screen, false, "pane_unavailable"),
        ] {
            let bell = Bell::start(json!({}));
            bell.know_version(None);
            *bell.screen.lock().unwrap() = CODEX_EMPTY.into();
            *bell.read_answer.lock().unwrap() = answer;
            let start = now();
            {
                let mut guard = bell.runtime.lock().unwrap();
                crate::runtime::delivery::tests::observe_turn_ended(
                    &mut guard,
                    "recipient",
                    start - 60_000,
                );
                if !live {
                    crate::runtime::delivery::tests::set_live(&mut guard, None);
                }
            }
            let mut doorbell = Doorbell::default();
            let checked = pass_logged(&bell, &mut doorbell, start);
            let record = checked
                .iter()
                .find(|record| record["kind"] == "composer.version_checked")
                .unwrap_or_else(|| panic!("{verdict}: {checked:?}"));
            assert_eq!(record["verdict"], verdict);
            bell.runtime
                .lock()
                .unwrap()
                .note_delivery_key_at("recipient", start - 40_000);
            let later = pass_logged(&bell, &mut doorbell, start + 20_000);
            let skipped = later
                .iter()
                .find(|record| record["kind"] == "composer.not_read")
                .unwrap_or_else(|| panic!("{verdict}: {later:?}"));
            assert_eq!(skipped["reason"], "version_unchecked", "{verdict}");
        }
    }

    #[test]
    fn the_bell_targets_match_the_reviewed_adapter_declarations() {
        for kind in [
            "claude",
            "claude-code",
            "claude_code",
            "codex",
            "grok",
            "pi",
            "omp",
            "hermes",
            "opencode",
        ] {
            assert!(bell_target(kind), "{kind}");
        }
        for kind in ["goose", "cursor", "gemini", "amp", ""] {
            assert!(!bell_target(kind), "{kind}");
        }
    }

    /// A brief that an agent's composer reads empty, with nothing on its
    /// pane moved since the typing, was dropped by a program still
    /// starting: it is typed again once, as the second of its typings. One
    /// the agent holds as its own paste mark of the brief's line count got
    /// the text and lost only its Enter, so it gets the Enter and nothing
    /// is typed: a brief that landed is never entered twice.
    #[test]
    fn a_brief_a_starting_agent_dropped_is_typed_again_and_one_it_holds_as_a_paste_gets_its_enter()
    {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        use crate::engine::fake::{FakeEngine, delivery_agent, reply};
        use crate::runtime::typed_input::tests::{input_of, spawned_with};
        const CODEX_EMPTY: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/codex-0-empty.ansi");
        const CLAUDE_PASTED: &str = include_str!(
            "../../../hide-agent-adapter/tests/fixtures/composer/claude-3-pasted.ansi"
        );
        const T: u64 = 100_000;
        let twelve: String = (1..=12)
            .map(|n| format!("composer check line {n:02}"))
            .collect::<Vec<_>>()
            .join("\n");
        for (kind, brief, screen, typed, entered, action) in [
            (
                "codex",
                "Node api: add the call.\nReport by letter.",
                CODEX_EMPTY,
                1,
                0,
                Resubmitted::Retyped,
            ),
            (
                "claude",
                twelve.as_str(),
                CLAUDE_PASTED,
                0,
                1,
                Resubmitted::Entered,
            ),
        ] {
            let (root, mut runtime, spawn) = spawned_with(kind, brief, false, T, false);
            let screen = screen.to_owned();
            let fake = FakeEngine::start(move |method, _| match method {
                "delivery_agent" => reply(delivery_agent(&json!({
                    "pane_id": "child", "agent": kind, "agent_status": "idle",
                    "interactive_ready": true, "launch_pending": false,
                }))),
                "read_screen" => reply(crate::engine::PaneText {
                    text: screen.clone(),
                    truncated: false,
                }),
                "prompt_agent" | "send_keys" => reply(()),
                other => panic!("{kind}: a resubmit reads and types, got {other}"),
            });
            crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
            runtime.typed_input_work(T + RECORD_WAIT_MS);
            runtime.take_session_rereads();
            let work = runtime.typed_input_work(T + RECORD_WAIT_MS + REREAD_WAIT_MS);
            let item = work.into_iter().next().expect(kind);
            let resubmit = item.resubmit.expect("its composer is read");
            let owner = Arc::new(Mutex::new(runtime));
            let (_worker, client) = crate::delivery::worker::Worker::store(
                Arc::downgrade(&owner),
                crate::handle::ChangeNotifier::noop(),
                root.path().join("delivery.sqlite3"),
            )
            .unwrap();
            owner.lock().unwrap().install_delivery_client(client);
            assert_eq!(
                resubmit_brief(&owner, &spawn, &item.observation, &resubmit),
                Ok(action),
                "{kind}"
            );
            assert_eq!(fake.calls_of("prompt_agent").len(), typed, "{kind}");
            assert_eq!(fake.calls_of("send_keys").len(), entered, "{kind}");
            assert_eq!(
                input_of(&owner.lock().unwrap(), &spawn).attempts,
                2,
                "{kind}"
            );
        }
    }

    /// A brief is neither typed again nor given its Enter once the operator
    /// stopped its agent's mission, before the composer is read or while it
    /// is.
    #[test]
    fn a_brief_is_not_typed_again_to_an_agent_of_a_stopped_mission() {
        use crate::delivery::typed::{RECORD_WAIT_MS, REREAD_WAIT_MS};
        use crate::engine::fake::{FakeEngine, delivery_agent, reply};
        use crate::runtime::typed_input::tests::{input_of, spawned_with};
        const EMPTY: &str =
            include_str!("../../../hide-agent-adapter/tests/fixtures/composer/codex-0-empty.ansi");
        const T: u64 = 100_000;
        for stopped_at in ["the start", "read_screen"] {
            let (root, mut runtime, spawn) =
                spawned_with("codex", "Node api: add the call.", false, T, false);
            let agent = crate::runtime::delivery::tests::observed(&runtime, "child").actor;
            let held: Arc<Mutex<std::sync::Weak<Mutex<Runtime>>>> = Arc::default();
            let owner = Arc::clone(&held);
            let stopped = agent.clone();
            let fake = FakeEngine::start(move |method, _| {
                if method == stopped_at
                    && let Some(runtime) = owner.lock().unwrap().upgrade()
                {
                    runtime.lock().unwrap().stopped_mission_for_test(&stopped);
                }
                match method {
                    "delivery_agent" => reply(delivery_agent(&json!({
                        "pane_id": "child", "agent": "codex", "agent_status": "idle",
                        "interactive_ready": true, "launch_pending": false,
                    }))),
                    "read_screen" => reply(crate::engine::PaneText {
                        text: EMPTY.to_owned(),
                        truncated: false,
                    }),
                    other => panic!("{stopped_at}: nothing is typed, got {other}"),
                }
            });
            crate::runtime::delivery::tests::set_live(&mut runtime, Some(&fake));
            runtime.typed_input_work(T + RECORD_WAIT_MS);
            runtime.take_session_rereads();
            let work = runtime.typed_input_work(T + RECORD_WAIT_MS + REREAD_WAIT_MS);
            let item = work.into_iter().next().expect("its composer is read");
            let resubmit = item.resubmit.expect("its composer is read");
            if stopped_at == "the start" {
                runtime.stopped_mission_for_test(&agent);
            }
            let owner = Arc::new(Mutex::new(runtime));
            *held.lock().unwrap() = Arc::downgrade(&owner);
            let (_worker, client) = crate::delivery::worker::Worker::store(
                Arc::downgrade(&owner),
                crate::handle::ChangeNotifier::noop(),
                root.path().join("delivery.sqlite3"),
            )
            .unwrap();
            owner.lock().unwrap().install_delivery_client(client);
            assert_eq!(
                resubmit_brief(&owner, &spawn, &item.observation, &resubmit),
                Err("mission_halted"),
                "{stopped_at}"
            );
            assert_eq!(
                fake.calls_of("read_screen").len(),
                usize::from(stopped_at == "read_screen"),
                "nothing is read for one stopped before"
            );
            // One stopped before spends none of the brief's typings.
            assert_eq!(
                input_of(&owner.lock().unwrap(), &spawn).attempts,
                1 + u8::from(stopped_at == "read_screen"),
                "{stopped_at}"
            );
        }
    }

    /// B10, B12 through the doorbell itself: a resting receiver's new cell
    /// types one bell from Hide; an update types none; a cell taken back and
    /// posted again before any pass (a blocked child's session swapped in
    /// one drive) is a new cell and types a second.
    #[test]
    fn the_doorbell_rings_a_new_cell_once_and_a_recurrence_again() {
        use crate::runtime::delivery::tests::observed;
        let bell = Bell::start(json!({}));
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        // The fixture's letter is answered: only the cell can ring.
        bell.ack(&bell.letter);
        let recipient = observed(&bell.runtime.lock().unwrap(), "recipient").actor;
        let post = |line: &str, fact: u64| {
            bell.runtime
                .lock()
                .unwrap()
                .post_status(&recipient, "child:w1:p9".into(), line.into(), false, fact)
                .unwrap();
        };
        let mut doorbell = Doorbell::default();
        let start = now();
        let typed = |bell: &Bell| -> Vec<String> {
            bell.typed().iter().map(|call| call.to_string()).collect()
        };
        post("child blocked once", 1);
        bell.pass(&mut doorbell, start);
        let first = typed(&bell);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(first[0].contains("child blocked once"), "{first:?}");
        post("child still blocked", 2);
        bell.pass(&mut doorbell, start + 1_000);
        assert_eq!(typed(&bell).len(), 1, "an update rings nothing");
        // Resolved and back within one drive, with no pass between.
        {
            let mut guard = bell.runtime.lock().unwrap();
            guard.retract_status("child:w1:p9");
            guard
                .post_status(
                    &recipient,
                    "child:w1:p9".into(),
                    "child blocked again".into(),
                    false,
                    3,
                )
                .unwrap();
        }
        bell.pass(&mut doorbell, start + 2_000);
        let again = typed(&bell);
        assert_eq!(again.len(), 2, "the recurrence rings: {again:?}");
        assert!(again[1].contains("child blocked again"), "{again:?}");
    }

    /// A `progress` letter is news, never the reason a turn starts
    /// (`Letter::rings`): alone it is rung neither at rest nor mid-turn, past
    /// the mid-turn wait or sent with `--now`, and its hold is none the
    /// operator acts on. A `--force` one keeps the bell its sender asked for.
    #[test]
    fn a_progress_letter_alone_is_never_rung_at_rest_or_mid_turn_even_with_now() {
        let bell = Bell::start(json!({}));
        // The fixture's report is answered: only progress letters wait.
        bell.ack(&bell.letter);
        let mut doorbell = Doorbell::default();
        let start = now();
        let progress = bell.send_kind("plan", "progress", false, false);
        let urgent = bell.send_kind("pushed", "progress", true, false);
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty(), "at rest");
        for id in [&progress, &urgent] {
            assert_eq!(doorbell.held.get(id), Some(&Hold::Rides), "{id}");
        }
        assert_eq!(crate::delivery::held::held_for(Hold::Rides), None);
        // Both letters are past the mid-turn wait here, counted from their
        // arrival at `start`, so neither is held for it.
        bell.working_since(start - MID_TURN_WAIT_MS);
        let mid_turn = start + MID_TURN_WAIT_MS + 1_000;
        bell.pass(&mut doorbell, mid_turn);
        assert!(bell.typed().is_empty(), "mid-turn, past the wait and --now");
        for id in [&progress, &urgent] {
            assert_eq!(doorbell.held.get(id), Some(&Hold::Rides), "{id}");
        }
        let forced = bell.send_kind("forced", "progress", false, true);
        bell.pass(&mut doorbell, mid_turn + 1_000);
        assert_eq!(bell.typed().len(), 1, "the --force letter is typed");
        assert!(bell.letter_forced(&forced));
    }

    /// A progress letter rides the next bell rung for another letter to its
    /// recipient: the line counts it among the letters it names.
    #[test]
    fn the_next_bell_for_another_letter_names_a_waiting_progress_letter() {
        let bell = Bell::start(json!({}));
        bell.ack(&bell.letter);
        let mut doorbell = Doorbell::default();
        let start = now();
        bell.send_kind("plan", "progress", false, false);
        bell.pass(&mut doorbell, start);
        assert!(bell.typed().is_empty());
        bell.send_kind("done", "report", false, false);
        bell.pass(&mut doorbell, start + 1_000);
        let typed = bell.typed();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].to_string().contains("and 1 more"), "{typed:?}");
    }

    /// A status cell rings with the `progress` word on its line, which is no
    /// progress letter: it still rings at rest while one waits beside it,
    /// and its turn takes no letter.
    #[test]
    fn a_status_cell_still_rings_at_rest_beside_a_waiting_progress_letter() {
        use crate::runtime::delivery::tests::observed;
        let bell = Bell::start(json!({}));
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        bell.ack(&bell.letter);
        let progress = bell.send_kind("plan", "progress", false, false);
        let recipient = observed(&bell.runtime.lock().unwrap(), "recipient").actor;
        bell.runtime
            .lock()
            .unwrap()
            .post_status(
                &recipient,
                "child:w1:p9".into(),
                "CI failed".into(),
                false,
                1,
            )
            .unwrap();
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, now());
        let typed = bell.typed();
        assert_eq!(typed.len(), 1, "{typed:?}");
        assert!(typed[0].to_string().contains("CI failed"), "{typed:?}");
        let guard = bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == progress)
            .unwrap();
        assert!(letter.state == State::Pending && !letter.handed && !letter.bell_sent);
    }

    /// A node that keeps failing `OwedConfirmations` holds the retry bell with
    /// `Hold::OwedConfirmations` for at most `PRE_RING_OWED_FAILURES` asks
    /// rather than silencing the pane forever; once those tries are spent, the
    /// doorbell rings the bell.
    #[test]
    fn a_failing_owed_ask_is_bounded_and_still_rings_the_bell() {
        let owing = Owing::start(vec![
            hide_node_link::LinkError::Unknown("slow".into()),
            hide_node_link::LinkError::Unknown("slow".into()),
            hide_node_link::LinkError::Unknown("slow".into()),
        ]);
        // Simulate a daemon restart (fresh doorbell) with no owed file on disk.
        let folder = hide_agent_hooks::owed::folder_in(&owing.records);
        let _ = hide_agent_hooks::owed::take(&folder, "recipient", owing.later);
        let mut restarted = Doorbell::default();
        let start = owing.later;
        // 1st failed ask: held with Hold::OwedConfirmations.
        owing.bell.pass(&mut restarted, start);
        assert_eq!(owing.bell.typed().len(), 1);
        assert_eq!(
            restarted.held.get(&owing.bell.letter),
            Some(&Hold::OwedConfirmations)
        );
        // 2nd failed ask after first retry backoff (5 s): still held.
        owing.bell.pass(&mut restarted, start + RETRY_FIRST_MS);
        assert_eq!(owing.bell.typed().len(), 1);
        assert_eq!(
            restarted.held.get(&owing.bell.letter),
            Some(&Hold::OwedConfirmations)
        );
        // 3rd failed ask after doubled backoff (10 s): cap reached, bell rings!
        owing
            .bell
            .pass(&mut restarted, start + RETRY_FIRST_MS + RETRY_FIRST_MS * 2);
        assert_eq!(
            owing.bell.typed().len(),
            2,
            "a persistently failing OwedConfirmations ask must not silence the pane forever"
        );
    }

    /// In the ordinary case where the recipient's turn ended after the pull
    /// (`status_changed_at > handed_at`), `settle_owed` runs before
    /// `settle_owed_before_ring` in every pass; its failures must count toward
    /// `PRE_RING_OWED_FAILURES` so a persistently failing node still lets the
    /// bell ring after the cap instead of holding the pane forever.
    #[test]
    fn a_failing_owed_ask_after_turn_end_is_bounded_and_still_rings_the_bell() {
        let mut owing = Owing::start(vec![
            hide_node_link::LinkError::Unknown("slow".into()),
            hide_node_link::LinkError::Unknown("slow".into()),
            hide_node_link::LinkError::Unknown("slow".into()),
        ]);
        // Drop the owed file so we test failure-cap recovery rather than settlement.
        let folder = hide_agent_hooks::owed::folder_in(&owing.records);
        let _ = hide_agent_hooks::owed::take(&folder, "recipient", owing.later);
        // Date `handed_at_unix_ms` and the subsequent turn end in the past
        // (`pulled_at < turn_ended <= real_now - INPUT_QUIET_MS`) so
        // `settle_owed` runs FIRST in every pass AND the real-clock
        // `delivery_bell_current` check accepts Bell #2 once the cap clears.
        let start = now();
        let pulled_at = start - 120_000;
        let turn_ended = start - 60_000;
        {
            let mut guard = owing.bell.runtime.lock().unwrap();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger
                .letters
                .iter_mut()
                .find(|letter| letter.id == owing.bell.letter)
                .unwrap()
                .handed_at_unix_ms = Some(pulled_at);
            guard.publish_delivery(Arc::new(ledger), false);
            crate::runtime::delivery::tests::observe_turn_ended(
                &mut guard,
                "recipient",
                turn_ended,
            );
        }
        // 1st failure (from `settle_owed`): held with Hold::OwedConfirmations.
        owing.bell.pass(&mut owing.doorbell, start);
        assert_eq!(owing.bell.typed().len(), 1);
        assert_eq!(
            owing.doorbell.held.get(&owing.bell.letter),
            Some(&Hold::OwedConfirmations)
        );
        // 2nd failure after 5 s backoff: still held.
        owing.bell.pass(&mut owing.doorbell, start + RETRY_FIRST_MS);
        assert_eq!(owing.bell.typed().len(), 1);
        assert_eq!(
            owing.doorbell.held.get(&owing.bell.letter),
            Some(&Hold::OwedConfirmations)
        );
        // 3rd failure after doubled 10 s backoff: cap reached in `settle_owed`,
        // `settle_owed_before_ring` clears, and Bell #2 rings in the same pass.
        owing.bell.pass(
            &mut owing.doorbell,
            start + RETRY_FIRST_MS + RETRY_FIRST_MS * 2,
        );
        assert_eq!(
            owing.bell.typed().len(),
            2,
            "failures counted in settle_owed must also cap pre-ring waiting"
        );
    }

    /// A failing `OwedConfirmations` ask skips further asks to that same
    /// device for the rest of the pass (at most one ask per failing device per
    /// pass across multiple pulled panes) and never blocks another pane's bell
    /// from ringing in the same pass.
    #[test]
    fn a_failing_device_owed_ask_runs_once_per_pass_and_does_not_block_other_bells() {
        use crate::delivery::Command;
        use crate::runtime::delivery::tests::{authority, observe_panes_at_rest, observed};
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        struct CountingFailingNode {
            node: hide_node::Local,
            calls: Arc<std::sync::atomic::AtomicUsize>,
        }
        impl crate::node_access::NodeLink for CountingFailingNode {
            fn call(
                &self,
                call: hide_node_link::protocol::Call,
                timeout: Duration,
            ) -> Result<crate::node_access::LinkAnswer, hide_node_link::LinkError> {
                if matches!(
                    call,
                    hide_node_link::protocol::Call::OwedConfirmations { .. }
                ) {
                    self.calls.fetch_add(1, Ordering::Relaxed);
                    return Err(hide_node_link::LinkError::Unknown("slow".into()));
                }
                self.node.call(call, timeout)
            }
        }
        let bell = Bell::start(json!({}));
        bell.runtime
            .lock()
            .unwrap()
            .install_delivery_client(bell.client.clone());
        let home = tempfile::tempdir().unwrap();
        bell.runtime
            .lock()
            .unwrap()
            .use_own_node(Arc::new(CountingFailingNode {
                node: hide_node::Local::new(Some(home.path().to_path_buf())),
                calls: Arc::clone(&calls),
            }));
        let start = now();
        let pulled_at = start - 120_000;
        let turn_ended = start - 60_000;
        // Observe two pulled panes (`pulled-a`, `pulled-b`) alongside Bell's
        // normal unpulled `recipient` pane on the same machine, all resting
        // past `pulled_at` and past the 30 s quiet period.
        observe_panes_at_rest(
            &mut bell.runtime.lock().unwrap(),
            &[
                ("pulled-a", "done", 2, "pulled-a-native"),
                ("pulled-b", "done", 2, "pulled-b-native"),
                ("recipient", "idle", 2, "recipient-native"),
            ],
            turn_ended,
        );
        // Send real letters to `pulled-a` and `pulled-b` through the worker so
        // the ledger stays valid when `recipient`'s bell reserves in the store.
        let (sender, pulled_a, pulled_b) = {
            let guard = bell.runtime.lock().unwrap();
            (
                observed(&guard, "sender").actor,
                observed(&guard, "pulled-a"),
                observed(&guard, "pulled-b"),
            )
        };
        let mut pulled_ids = Vec::new();
        for (target_name, target_obs, intent) in [
            ("pulled-a", pulled_a, "pulled-a-intent"),
            ("pulled-b", pulled_b, "pulled-b-intent"),
        ] {
            let sent = bell
                .client
                .submit(
                    Effect::Command {
                        authority: authority(&sender),
                        actor: sender.clone(),
                        target: Some(Box::new(target_obs)),
                        command: Box::new(Command::Send {
                            target: target_name.into(),
                            intent: intent.into(),
                            body: "body".into(),
                            kind: "report".into(),
                            now: false,
                            force: false,
                        }),
                        language: crate::model::InterfaceLanguage::English,
                    },
                    Duration::from_secs(5),
                )
                .unwrap();
            pulled_ids.push(sent["id"].as_str().unwrap().to_owned());
        }
        {
            let mut guard = bell.runtime.lock().unwrap();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            for letter in &mut ledger.letters {
                if pulled_ids.contains(&letter.id) {
                    letter.handed_at_unix_ms = Some(pulled_at);
                }
            }
            guard.publish_delivery(Arc::new(ledger), false);
        }
        let mut doorbell = Doorbell::default();
        bell.pass(&mut doorbell, start);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "a failing device must cost at most one OwedConfirmations ask across all its panes in a pass"
        );
        assert_eq!(
            bell.typed().len(),
            1,
            "a failing OwedConfirmations ask must not block another pane's bell in the same pass"
        );
        // A subsequent pass inside the per-device backoff window spends 0 asks.
        bell.pass(&mut doorbell, start + 1_000);
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1,
            "per-device backoff suppresses extra asks until retry_at"
        );
    }

    /// If a hook dies after `LetterConfirm` succeeded and before `owed::clear`
    /// removed the file, a later `settle_owed` pass takes the leftover record
    /// cleanly, changes nothing on the already-delivered letter, rings no
    /// second bell, and sends no unconfirmed-input notice.
    #[test]
    fn a_leftover_owed_record_for_an_already_confirmed_letter_changes_nothing() {
        let mut owing = Owing::start(Vec::new());
        // Direct confirm succeeded before the hook could call `owed::clear`.
        prompt_confirm(&owing.bell, vec![owing.bell.letter.clone()]);
        crate::runtime::delivery::tests::observe_turn_ended(
            &mut owing.bell.runtime.lock().unwrap(),
            "recipient",
            owing.later,
        );
        let after = owing.later + crate::delivery::INPUT_QUIET_MS + 1_000;
        owing.bell.pass(&mut owing.doorbell, after);
        assert_eq!(owing.bell.typed().len(), 1, "no second bell");
        let guard = owing.bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let letter = ledger
            .letters
            .iter()
            .find(|letter| letter.id == owing.bell.letter)
            .unwrap();
        assert_eq!(letter.state, State::Delivered);
        assert_eq!(letter.hook_confirmed, Some(true));
        assert_eq!(letter.input_noticed, 0);
    }

    /// A pulled letter whose hook saved an owed confirmation and whose
    /// recipient then exited (`State::NoRecipient`) is still settled into
    /// `State::Delivered` by `Doorbell::settle_owed` when no other live agent
    /// occupies its pane.
    #[test]
    fn an_owed_confirmation_settles_a_pulled_letter_after_its_recipient_ended() {
        let owing = Owing::start(Vec::new());
        let recipient = crate::runtime::delivery::tests::observed(
            &owing.bell.runtime.lock().unwrap(),
            "recipient",
        )
        .actor;
        // Recipient exits before `settle_owed` runs: the runtime drops its
        // observation and the store ends its unconfirmed pending letter as
        // `no_recipient` via `Effect::EndClosed`.
        crate::runtime::delivery::tests::observe_recipient_gone(
            &mut owing.bell.runtime.lock().unwrap(),
        );
        owing
            .bell
            .client
            .submit(
                Effect::EndClosed(vec![crate::agent_sleep::DormantRegistration {
                    id: "agent-recipient".into(),
                    actor: recipient,
                }]),
                Duration::from_secs(1),
            )
            .unwrap();
        {
            let guard = owing.bell.runtime.lock().unwrap();
            let ledger = guard.delivery_state().unwrap();
            let ended = ledger
                .letters
                .iter()
                .find(|letter| letter.id == owing.bell.letter)
                .unwrap();
            assert_eq!(ended.state, State::NoRecipient);
            assert_eq!(ended.hook_confirmed, Some(false));
        }
        // `Doorbell::pass` asks the node for the ended pane's owed
        // confirmation and settles `no_recipient` -> `delivered`.
        let mut doorbell = Doorbell::default();
        owing.bell.pass(&mut doorbell, owing.later + OWED_SETTLE_MS);
        let guard = owing.bell.runtime.lock().unwrap();
        let ledger = guard.delivery_state().unwrap();
        let settled = ledger
            .letters
            .iter()
            .find(|letter| letter.id == owing.bell.letter)
            .unwrap();
        assert_eq!(settled.state, State::Delivered);
        assert_eq!(settled.hook_confirmed, Some(true));
    }
}
