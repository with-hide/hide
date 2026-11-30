//! The agent's turn, made here and nowhere else
//! (`docs/adr/0064-one-turn-per-agent.md`): the one module that reads the
//! hook's turn, the engine's reading of the screen and the session record to
//! decide where a turn stands. Every screen and the core's own decisions read
//! the turn this makes: whether the agent works, asks, waits or rests, when
//! the running turn began, how the last one ended and what it left.
//!
//! It is made in two steps. The pass that lays the hook facts
//! (`Runtime::lay_hook_facts`, a device's pass alike) makes each agent's own
//! turn and lays it on the agent ([`Turns::lay`]); where the rows have their
//! lineage, [`settle`] adds what the turn waits on and the work it left.
//!
//! A turn starts in the pass that turns it from resting to working, so its
//! time never waits for the session read that lands after it. A turn the core
//! did not see begin (one already running when this core, or a device's next
//! engine, first showed the pane; one the pane's new agent or session
//! brought; one first seen asking or unreadable right after rest) has no
//! start, and the row's time is then the session's own request.

use std::collections::{HashMap, HashSet};

use super::axes::AgentActivity;
use crate::model::{
    AgentTurnSnapshot, AgentWait, GivenBack, SidebarAgentSnapshot, TurnAsk, TurnEnd, TurnPhase,
    TurnWait, WorkLeft,
};
use crate::sidebar::{SessionAgentPayload, SessionSnapshotPayload};
use hide_node_link::panes::HookTurn;

// The materials, read in the ranks the row's axes use: the hook first, then
// the session read, then the engine.

/// Nothing this agent reports now can be trusted as a demand, a wait or a
/// completion: its list was not confirmed (`telemetry_stale`), or its pane's
/// terminal failed to restore and no process is left to ask or finish
/// anything (`terminal_failed`).
pub(super) fn reports_nothing(agent: &SessionAgentPayload) -> bool {
    agent.telemetry_stale || agent.terminal_failed
}

/// The turn the pane's own session's hook last reported: the first rank of
/// every axis below (PRD engine-bundle-1 D-9). It stands until that session's
/// next hook event; the engine's state decides only an agent whose session has
/// reported no turn (`agent_hooks::facts`).
pub(super) fn hook_turn(agent: &SessionAgentPayload) -> Option<HookTurn> {
    agent.hook
}

/// Whether the agent waits for the operator's approval: its hook saying it
/// asks for a permission or an answer first; then a plan approval its session
/// read holds, which no hook reports; then the engine's blocked prompt. A wait read
/// from how the last turn ended cannot hold an agent that is already working
/// again; one an agent kind reads from its session's current state can,
/// because the engine keeps that kind `working` while it waits.
pub(crate) fn agent_blocked(agent: &SessionAgentPayload) -> bool {
    approval_prompt(agent) || session_wait(agent)
}

/// A permission prompt or dialog holds the pane: the hook's `waiting` turn,
/// or the engine's blocked prompt. A hook whose dialect reports waits and
/// that reported the turn has said whether it waits, so the engine's blocked
/// prompt is no longer the answer for it; any other hook's turn says nothing
/// of a wait (agy's working turn while its question or permission is on the
/// screen), so the screen says it.
fn approval_prompt(agent: &SessionAgentPayload) -> bool {
    if reports_nothing(agent) {
        return false;
    }
    match hook_turn(agent) {
        Some(turn) if hook_reports_waits(agent) => turn == HookTurn::Waiting,
        Some(HookTurn::Waiting) => true,
        _ => agent.agent_status.as_deref() == Some("blocked"),
    }
}

/// Whether the agent's hook reports a turn that waits on the operator, as
/// its built-in definition's hook dialect says.
fn hook_reports_waits(agent: &SessionAgentPayload) -> bool {
    agent
        .agent
        .as_deref()
        .and_then(hide_agent_adapter::adapter)
        .and_then(|adapter| hide_agent_adapter::definition::builtin_hooks(adapter.id))
        .is_some_and(hide_agent_adapter::definition::Hooks::reports_waits)
}

/// A native question or plan approval the session read holds for the engine's
/// current state, while the activity axis does not say the agent went on
/// working past it (a kind that waits while it works excepted).
fn session_wait(agent: &SessionAgentPayload) -> bool {
    !reports_nothing(agent)
        && agent
            .facts
            .as_ref()
            .is_some_and(|facts| facts.awaiting_operator)
        && (agent_activity(agent) != AgentActivity::Working
            || agent
                .agent
                .as_deref()
                .and_then(hide_session::Agent::from_kind)
                .is_some_and(hide_session::Agent::waits_while_working))
}

/// The agent's own native question, read from its session for the engine's
/// current state. It holds whatever the activity, since an asynchronous
/// question stays open while the agent works (Codex
/// `request_user_input_async`), and the demand axis shows it so.
pub(super) fn native_question(agent: &SessionAgentPayload) -> bool {
    !reports_nothing(agent)
        && native_user_turn(agent)
            .is_some_and(|turn| turn.kind == hide_session::turns::UserTurnKind::Question)
}

/// The agent's own native question or plan: the one the session read holds
/// for the engine's current state, else, while the hook's open wait is on the
/// agent's question dialog (`hook_question`), a question no read has worded.
/// The engine's state moves as the operator answers, before the session read
/// of that state and the call's end reach the core.
pub(crate) fn native_user_turn(
    agent: &SessionAgentPayload,
) -> Option<hide_session::turns::UserTurnFact> {
    agent
        .facts
        .as_ref()
        .and_then(|facts| facts.user_turn.clone())
        .or_else(|| {
            agent
                .hook_question
                .then_some(hide_session::turns::UserTurnFact {
                    kind: hide_session::turns::UserTurnKind::Question,
                    content: None,
                })
        })
}

/// The turn and approval the core decides for one agent, from the same ranks
/// the row's axes use: the hook first, then the session read, then the engine.
/// The screen's axes, the letter doorbell and the tool-letter handover read
/// this one answer, so a row shown at rest and a letter held as working
/// cannot disagree (`docs/status-model.md`, Where each axis comes from).
/// Whether the pane takes input now (the engine's own blocked prompt, its
/// readiness, a draft in the composer) is not a turn and is decided apart
/// from it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TurnProjection {
    pub activity: AgentActivity,
    /// A permission prompt or dialog holds the pane (`approval_prompt`).
    pub prompt: bool,
    /// The agent's own native question or a plan approval waits for the
    /// operator (`native_question`, `session_wait`).
    pub operator_wait: bool,
    /// The activity is the turn the agent's own hook reported, not the engine's
    /// reading of its screen: proof the agent itself started or ended it.
    pub reported: bool,
    /// The agent rests because its turn was interrupted, by a key in its
    /// terminal or Hide's ■, as its hook or its session record says (PRD
    /// desk-queue D-08): the operator's waiting words stop with it.
    pub interrupted: bool,
}

pub(crate) fn turn_projection(agent: &SessionAgentPayload) -> TurnProjection {
    let activity = agent_activity(agent);
    TurnProjection {
        activity,
        prompt: approval_prompt(agent),
        operator_wait: native_question(agent) || session_wait(agent),
        reported: !reports_nothing(agent) && hook_turn(agent).is_some(),
        interrupted: activity == AgentActivity::Stopped && turn_interrupted(agent),
    }
}

/// Whether the agent's last turn ended interrupted: its hook's `idle` (a
/// prompt it waits at without having finished a turn), or, for an agent
/// whose hook reported no turn, its session record's interrupted end.
fn turn_interrupted(agent: &SessionAgentPayload) -> bool {
    match hook_turn(agent) {
        Some(HookTurn::Idle) => true,
        Some(_) => false,
        None => agent.facts.as_ref().is_some_and(|facts| {
            facts.turn_ended == Some(hide_session::turns::TurnEnded::Interrupted)
        }),
    }
}

/// The activity axis: the hook's turn first, then the engine's `agent_status`. A
/// state the engine does not name is reported as unknown rather than folded into
/// idle (engineering rule 4). A turn that just ended whose session read has
/// not landed is not a stop yet: whether a background task will wake the
/// agent is not known, and a row announced as finished there is taken back
/// when the read lands (#902). It goes on as it was. A pane whose terminal
/// failed to restore runs no process, so its agent is stopped with nothing to
/// interrupt, never unknown: the engine reports it `unknown` for good, and reading
/// that as an unread activity would ask for a status check nothing can give.
pub(crate) fn agent_activity(agent: &SessionAgentPayload) -> AgentActivity {
    if agent.terminal_failed {
        return AgentActivity::Stopped;
    }
    if agent.telemetry_stale {
        return AgentActivity::Unknown;
    }
    match hook_turn(agent) {
        Some(HookTurn::Working) => return AgentActivity::Working,
        // An agent that asks goes on only once it is answered.
        Some(HookTurn::Done | HookTurn::Idle | HookTurn::Waiting) => {
            return AgentActivity::Stopped;
        }
        None => {}
    }
    if turn_end_read_owed(agent) {
        return AgentActivity::Working;
    }
    match agent.agent_status.as_deref() {
        Some("working") => AgentActivity::Working,
        Some("idle") | Some("done") => AgentActivity::Stopped,
        _ => AgentActivity::Unknown,
    }
}

/// Whether the engine ended the agent's turn and its session is not read yet:
/// the row is not yet a stop (#902), so [`agent_activity`] reads it working
/// when no hook turn speaks, though the turn on the engine is over.
pub(crate) fn turn_end_read_owed(agent: &SessionAgentPayload) -> bool {
    matches!(agent.agent_status.as_deref(), Some("idle" | "done"))
        && agent
            .facts
            .as_ref()
            .is_some_and(|facts| facts.turn_end_unread)
}

/// One agent's turn as this module makes it: what the screens draw, and the
/// projection the core's delivery reads under the engine state it was made
/// for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct AgentTurn {
    pub shown: AgentTurnSnapshot,
    pub projection: TurnProjection,
}

impl AgentTurn {
    /// The turn of an agent no kept turn follows (a payload the hook facts
    /// were not laid on): the same phase, with no start the core saw.
    pub(crate) fn unkept(agent: &SessionAgentPayload) -> Self {
        make(agent, Kept::Unseen)
    }
}

/// The agent's own turn from its materials and the turn kept for its pane.
fn make(agent: &SessionAgentPayload, kept: Kept) -> AgentTurn {
    let projection = turn_projection(agent);
    let (phase, asks) = own_phase(agent, &projection);
    let ended = (phase == TurnPhase::Resting).then(|| ended(agent, &projection));
    AgentTurn {
        shown: AgentTurnSnapshot {
            phase,
            asks,
            waits_on: None,
            started_at_unix_ms: started(agent, kept, phase),
            ended,
            given_back: None,
            left: WorkLeft::default(),
        },
        projection,
    }
}

/// When a turn that runs began: the pass the core saw turn it working, else,
/// for a turn the core did not see begin, the session's own latest request,
/// which is the best word of its start there is. None at rest.
fn started(agent: &SessionAgentPayload, kept: Kept, phase: TurnPhase) -> Option<u64> {
    match kept {
        Kept::Seen { at, .. } => Some(at),
        Kept::Unseen if phase != TurnPhase::Resting => session_request_at(agent),
        Kept::Unseen | Kept::Resting { .. } => None,
    }
}

/// The session's latest request, the operator's or another agent's, as its
/// read recorded it.
fn session_request_at(agent: &SessionAgentPayload) -> Option<u64> {
    agent.facts.as_ref().and_then(|facts| {
        facts
            .operator_request
            .iter()
            .chain(facts.other_request.iter())
            .map(|request| request.at_unix_ms)
            .filter(|at| *at > 0)
            .max()
    })
}

/// The session's latest request of the operator's, as its read recorded
/// it: never a wake the agent's runtime made, which the read does not count
/// as a request (`hide_session::INJECTED_PREFIXES`), nor a letter's bell.
fn operator_request_at(agent: &SessionAgentPayload) -> Option<u64> {
    agent
        .facts
        .as_ref()
        .and_then(|facts| facts.operator_request.as_ref())
        .map(|request| request.at_unix_ms)
        .filter(|at| *at > 0)
}

/// The time a row counts from: the running turn's start, else, at rest,
/// the session's latest request. Every screen's row time reads this.
pub(crate) fn row_time(agent: &SessionAgentPayload, turn: &AgentTurnSnapshot) -> Option<u64> {
    turn.started_at_unix_ms.or_else(|| {
        (turn.phase == TurnPhase::Resting)
            .then(|| session_request_at(agent))
            .flatten()
    })
}

/// Where the agent's own turn stands, before what it waits on is known.
fn own_phase(
    agent: &SessionAgentPayload,
    projection: &TurnProjection,
) -> (TurnPhase, Option<TurnAsk>) {
    if projection.prompt {
        return (TurnPhase::Asking, Some(TurnAsk::Permission));
    }
    if projection.operator_wait {
        return (TurnPhase::Asking, Some(TurnAsk::Question));
    }
    let phase = match projection.activity {
        // The row stays working until the ended turn's session is read
        // (#902), but the turn on the engine is over: a prompt that lands
        // first starts its own.
        AgentActivity::Working if agent.hook.is_none() && turn_end_read_owed(agent) => {
            TurnPhase::Resting
        }
        AgentActivity::Working => TurnPhase::Working,
        AgentActivity::Stopped => TurnPhase::Resting,
        AgentActivity::Unknown => TurnPhase::Unknown,
    };
    (phase, None)
}

/// How the turn that left the agent at rest ended. A session whose file no
/// read ever found recorded nothing of the turn, whatever ended it: a prompt
/// cancelled before its first output is never ran though its hook's turn
/// reads interrupted (`agent_hooks::facts` ends a working hook turn on that
/// read as `idle`). Only the hook's own finished turn outranks it.
fn ended(agent: &SessionAgentPayload, projection: &TurnProjection) -> TurnEnd {
    let unanswered = agent.facts.as_ref().and_then(|facts| facts.turn_ended)
        == Some(hide_session::turns::TurnEnded::Unanswered);
    if unanswered && hook_turn(agent).is_none_or(|turn| turn != HookTurn::Done) {
        TurnEnd::NeverRan
    } else if projection.interrupted {
        TurnEnd::Interrupted
    } else {
        TurnEnd::Done
    }
}

/// The second step, where the row has its lineage: what a resting turn
/// waits on (the row's settled wait: its background tasks, its children,
/// its subagents or a reply) and the work it left. Called last whenever the
/// row's axes are derived again (`derive_from_axes`), so it reads the wait
/// the row settled.
pub(crate) fn settle(row: &mut SidebarAgentSnapshot) {
    row.turn.left = WorkLeft {
        background: super::axes::background_left(row),
        children: row.descendant_counts.working,
        subagents: if super::axes::subagents_running(row) {
            row.subagents
        } else {
            0
        },
    };
    if matches!(row.turn.phase, TurnPhase::Resting | TurnPhase::Waiting) {
        let waits_on = row.wait.and_then(|wait| match wait {
            AgentWait::Background => Some(TurnWait::Background),
            AgentWait::Children => Some(TurnWait::Children),
            AgentWait::Subagents => Some(TurnWait::Subagents),
            AgentWait::Reply => Some(TurnWait::Reply),
            // A pull request's checks are not the agent's turn.
            AgentWait::Checks => None,
        });
        row.turn.phase = if waits_on.is_some() {
            TurnPhase::Waiting
        } else {
            TurnPhase::Resting
        };
        row.turn.waits_on = waits_on;
    }
}

/// What the screen showed when it refused ■, looked at last before the keys
/// (D-24): a fact the turn takes for the engine state it was read under, so
/// a turn the screen refused never stays shown as working.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ScreenSaw {
    Rest,
    Asking,
}

/// Each pane's turn, kept only for the panes the last pass listed.
#[derive(Debug, Default)]
pub(crate) struct Turns {
    panes: HashMap<String, Pane>,
}

#[derive(Debug)]
struct Pane {
    who: Who,
    kept: Kept,
    /// The engine state the running or last turn began in, when the core saw
    /// it begin: a session read made under it or before says nothing of how
    /// that turn ended, since the record may still hold the turn before.
    began: Option<u64>,
    /// The screen's refusal and the engine state it was read under.
    screen: Option<(Option<u64>, ScreenSaw)>,
    /// The words Hide last typed into the pane for the operator.
    words: Option<Words>,
    /// The last pass read the turn of those words at rest, ended never ran.
    never_ran: bool,
}

/// Words Hide typed into a pane for the operator (a conversation box's
/// send), kept until a later turn begins, so that the turn they began, if
/// Hide's stop ended it before the agent did anything, gives them back to
/// the box (`docs/adr/0064-one-turn-per-agent.md`, Words given back).
#[derive(Debug)]
struct Words {
    text: String,
    /// The start of the turn the words began (`Pane::began`), from the first
    /// pass after the typing that does not read the agent at rest.
    turn: Option<Option<u64>>,
    /// Hide's stop reached that turn (`Turns::stopped`).
    stopped: bool,
    back: Back,
}

/// Where words owed back stand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Back {
    /// Not given back: their turn has not ended never ran after a stop, or
    /// has, and waits for the doorbell's look ([`Turns::owed`]).
    No,
    /// The agent's own input did not show exactly these words where its
    /// definition says it puts cancelled words back, so they stay there.
    Declined,
    /// Given back at this time, in epoch milliseconds.
    Given(u64),
}

/// The agent and the session a turn belongs to: another one in the same pane
/// never takes its turn.
#[derive(Debug, Eq, PartialEq)]
struct Who {
    agent: Option<String>,
    session: Option<String>,
}

impl Who {
    fn of(agent: &SessionAgentPayload) -> Self {
        Self {
            agent: agent.agent.clone(),
            session: agent
                .agent_session
                .as_ref()
                .map(|session| session.value.clone()),
        }
    }

    /// Whether `next` is still this agent and session. A session named
    /// where none was is this one's first: an agent such as Codex names its
    /// session only once its first turn is under way, and that turn is the
    /// one already kept.
    fn goes_on_as(&self, next: &Self) -> bool {
        self.agent == next.agent && (self.session.is_none() || self.session == next.session)
    }
}

/// What is kept of a pane's turn between passes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kept {
    /// At rest since `since`, in epoch milliseconds; `before` is the start
    /// of the turn that rested, if one ran (`None` inside for one whose
    /// start the core did not see), which the turn takes up again if it
    /// rested waiting.
    Resting {
        before: Option<Option<u64>>,
        since: u64,
    },
    /// It began at `at`, in epoch milliseconds. `rested` is when the turn
    /// rested waiting before it went on, for a turn taken up again: a
    /// request of the operator's the session records after that is a new
    /// turn's.
    Seen { at: u64, rested: Option<u64> },
    /// It may run, but the core did not see it begin.
    Unseen,
}

/// What says the operator began a turn: Hide typed their words and no turn
/// has taken them yet (`Turns::typing`), or the session's latest request of
/// theirs, as its read recorded it. A wake the agent's runtime makes (a
/// background task's notice, a subagent's or a child's result) is neither.
#[derive(Clone, Copy)]
struct Asked {
    typed: bool,
    operator_at: Option<u64>,
}

/// What a pass says of the pane's turn.
#[derive(Clone, Copy, Eq, PartialEq)]
enum Moment {
    Working,
    /// The turn is over.
    Resting,
    /// Asking the operator, or in a state no one can read: the turn, if one
    /// runs, goes on.
    Held,
}

impl Moment {
    fn of(phase: TurnPhase) -> Self {
        match phase {
            TurnPhase::Working => Self::Working,
            TurnPhase::Resting | TurnPhase::Waiting => Self::Resting,
            TurnPhase::Asking | TurnPhase::Unknown => Self::Held,
        }
    }
}

impl Kept {
    /// The turn of a pane seen for the first time, or anew: one that may run
    /// has no start the core saw.
    fn first(moment: Moment, now_unix_ms: u64) -> Self {
        match moment {
            Moment::Resting => Self::Resting {
                before: None,
                since: now_unix_ms,
            },
            Moment::Working | Moment::Held => Self::Unseen,
        }
    }

    /// The pane's turn after a pass that says `moment`, and whether the pass
    /// began a turn of its own. `waited` says the rest the pane was last shown
    /// in was a wait (`settle`): its turn was not over, and working, asking or
    /// unreadable again is the same turn, unless the operator began it
    /// (`asked`): their words start a new turn whatever it waited on. A
    /// request of theirs the session's read records only after the turn went
    /// on starts the new turn then, at the request's own time.
    fn step(self, moment: Moment, now_unix_ms: u64, waited: bool, asked: Asked) -> (Self, bool) {
        let waited = waited && !asked.typed;
        let next = self.follow(moment, now_unix_ms, waited);
        let resumed = waited
            && matches!(
                self,
                Self::Resting {
                    before: Some(Some(_)),
                    ..
                }
            );
        let began = matches!(self, Self::Resting { .. })
            && !matches!(next, Self::Resting { .. })
            && !resumed;
        match next {
            Self::Seen {
                rested: Some(rested),
                ..
            } => match asked.operator_at.filter(|at| *at > rested) {
                Some(at) => (Self::Seen { at, rested: None }, true),
                None => (next, began),
            },
            _ => (next, began),
        }
    }

    fn follow(self, moment: Moment, now_unix_ms: u64, waited: bool) -> Self {
        match (self, moment) {
            (Self::Seen { at, .. }, Moment::Resting) => Self::Resting {
                before: Some(Some(at)),
                since: now_unix_ms,
            },
            (Self::Unseen, Moment::Resting) => Self::Resting {
                before: Some(None),
                since: now_unix_ms,
            },
            (rest @ Self::Resting { .. }, Moment::Resting) => rest,
            (
                Self::Resting {
                    before: Some(before),
                    since,
                },
                Moment::Working | Moment::Held,
            ) if waited => before.map_or(Self::Unseen, |at| Self::Seen {
                at,
                rested: Some(since),
            }),
            (Self::Resting { .. }, Moment::Working) => Self::Seen {
                at: now_unix_ms,
                rested: None,
            },
            // Asking or unreadable right after rest: a turn may have begun
            // and asked within one pass, so its start went unseen.
            (Self::Resting { .. }, Moment::Held) => Self::Unseen,
            (kept, _) => kept,
        }
    }
}

impl Turns {
    /// Makes each of `payload`'s agents' own turn and lays it on the agent
    /// (`SessionAgentPayload::turn`). `key` turns a payload's pane id into
    /// the one kept, and `owns` says which kept panes this payload speaks
    /// for, so a pane it no longer lists is dropped, as the hook facts are
    /// (`agent_hooks::facts::HookFacts::lay`). `waited` says which kept
    /// panes were last shown waiting (`settle`, on the rows last
    /// published), whose turn goes on when it works again. Call it after the
    /// hook facts and the labels are laid, since the turn reads both.
    pub(crate) fn lay(
        &mut self,
        payload: &mut SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
        waited: impl Fn(&str) -> bool,
        now_unix_ms: u64,
    ) {
        let mut listed = HashSet::new();
        for agent in &mut payload.agents {
            let Some(pane) = agent.pane_id.as_deref().or(agent.id.as_deref()) else {
                continue;
            };
            let pane = key(pane);
            let who = Who::of(agent);
            // Another agent or session in the pane is a pane seen anew.
            if self
                .panes
                .get(&pane)
                .is_some_and(|kept| !kept.who.goes_on_as(&who))
            {
                self.panes.remove(&pane);
            }
            if let Some(kept) = self.panes.get_mut(&pane) {
                forget_end_read_before(agent, kept.began);
                kept.who = Who::of(agent);
            }
            let mut turn = make(agent, Kept::Unseen);
            let mut first = false;
            let kept = self.panes.entry(pane.clone()).or_insert_with(|| {
                first = true;
                let kept = Kept::first(Moment::of(turn.shown.phase), now_unix_ms);
                Pane {
                    who,
                    kept,
                    began: (kept == Kept::Unseen)
                        .then_some(agent.state_change_seq)
                        .flatten(),
                    screen: None,
                    words: None,
                    never_ran: false,
                }
            });
            if !first {
                take_screen(kept, agent, &mut turn);
                let asked = Asked {
                    typed: kept
                        .words
                        .as_ref()
                        .is_some_and(|words| words.turn.is_none()),
                    operator_at: operator_request_at(agent),
                };
                let (next, began) = kept.kept.step(
                    Moment::of(turn.shown.phase),
                    now_unix_ms,
                    waited(&pane),
                    asked,
                );
                kept.kept = next;
                if began {
                    kept.began = agent.state_change_seq;
                }
            }
            turn.shown.started_at_unix_ms = started(agent, kept.kept, turn.shown.phase);
            follow_words(kept, &mut turn);
            agent.turn = Some(turn);
            listed.insert(pane);
        }
        self.panes
            .retain(|pane, _| !owns(pane) || listed.contains(pane));
    }

    /// The engine that read the panes `owns` speaks for ended with its
    /// device's link, as the hook facts are told
    /// (`agent_hooks::facts::HookFacts::engine_ended`): the next engine's
    /// states say nothing of the turns before it, so each of those panes is
    /// seen anew and a turn running then has no start the core saw.
    pub(crate) fn engine_ended(&mut self, owns: impl Fn(&str) -> bool) {
        self.panes.retain(|pane, _| !owns(pane));
    }

    /// The screen refused ■ in `pane`, as `saw`, while the core held the
    /// engine state `seq`: the pane's next passes take it while the engine
    /// reads what the screen saw (`take_screen`). A pane not kept is one no
    /// pass listed, which the next pass sees anew.
    pub(crate) fn screen_refused(&mut self, pane: &str, seq: Option<u64>, saw: ScreenSaw) {
        if let Some(kept) = self.panes.get_mut(pane) {
            kept.screen = Some((seq, saw));
        }
    }

    /// Hide is about to type `text` into `pane` for the operator: the next
    /// turn the pane begins is theirs. Called before the write, so the turn
    /// can never begin before the words are kept.
    pub(crate) fn typing(&mut self, pane: &str, text: &str) {
        if let Some(kept) = self.panes.get_mut(pane) {
            kept.words = Some(Words {
                text: text.to_owned(),
                turn: None,
                stopped: false,
                back: Back::No,
            });
        }
    }

    /// The last write into `pane` for the operator typed nothing: no turn
    /// is its words'.
    pub(crate) fn untyped(&mut self, pane: &str) {
        if let Some(kept) = self.panes.get_mut(pane)
            && kept
                .words
                .as_ref()
                .is_some_and(|words| words.turn.is_none())
        {
            kept.words = None;
        }
    }

    /// Hide's stop may have reached `pane`'s turn.
    pub(crate) fn stopped(&mut self, pane: &str) {
        if let Some(words) = self
            .panes
            .get_mut(pane)
            .and_then(|kept| kept.words.as_mut())
        {
            words.stopped = true;
        }
    }

    /// The words owed back, by pane: their turn rests, ended never ran after
    /// Hide's stop, and they were neither given back nor declined. A stop
    /// record that lands first makes the turn interrupted, and nothing is
    /// owed.
    pub(crate) fn owed(&self) -> Vec<(String, String)> {
        self.panes
            .iter()
            .filter(|(_, kept)| owes(kept))
            .filter_map(|(pane, kept)| Some((pane.clone(), kept.words.as_ref()?.text.clone())))
            .collect()
    }

    /// Whether `text` is still owed back in `pane`: the doorbell's last look
    /// before it clears the agent's input.
    pub(crate) fn still_owed(&self, pane: &str, text: &str) -> bool {
        self.panes.get(pane).is_some_and(|kept| {
            owes(kept) && kept.words.as_ref().is_some_and(|words| words.text == text)
        })
    }

    /// The doorbell's answer for `text` owed in `pane`: given back at
    /// `now_unix_ms`, or left in the agent's own input.
    pub(crate) fn answer_owed(&mut self, pane: &str, text: &str, given: bool, now_unix_ms: u64) {
        if let Some(words) = self
            .panes
            .get_mut(pane)
            .and_then(|kept| kept.words.as_mut())
            .filter(|words| words.text == text && words.back == Back::No)
        {
            words.back = if given {
                Back::Given(now_unix_ms)
            } else {
                Back::Declined
            };
        }
    }
}

/// Whether the pane's words are owed back now; see [`Turns::owed`].
fn owes(kept: &Pane) -> bool {
    kept.words.as_ref().is_some_and(|words| {
        words.stopped && words.back == Back::No && words.turn == Some(kept.began)
    }) && kept.never_ran
}

/// Follows the pane's words with this pass's turn: the first pass that does
/// not read the agent at rest after the typing gives them their turn, and a
/// later turn's start lets them go. While their turn rests, the turn says
/// whether it ended never ran, which [`Turns::owed`] reads, and carries the
/// words once given back.
fn follow_words(kept: &mut Pane, turn: &mut AgentTurn) {
    kept.never_ran = false;
    let Some(words) = kept.words.as_mut() else {
        return;
    };
    match words.turn {
        None if turn.shown.phase != TurnPhase::Resting => words.turn = Some(kept.began),
        Some(began) if began != kept.began => {
            kept.words = None;
            return;
        }
        _ => {}
    }
    if words.turn != Some(kept.began) || turn.shown.phase != TurnPhase::Resting {
        return;
    }
    kept.never_ran = turn.shown.ended == Some(TurnEnd::NeverRan);
    if let Back::Given(at_unix_ms) = words.back {
        turn.shown.given_back = Some(GivenBack {
            words: words.text.clone(),
            at_unix_ms,
        });
    }
}

/// A session read made under the engine state the pane's turn `began` in,
/// or an earlier one, may hold the turn before it: what it says of how the
/// last turn ended is not this turn's, so the turn is made without it.
fn forget_end_read_before(agent: &mut SessionAgentPayload, began: Option<u64>) {
    let Some(facts) = agent.facts.as_mut() else {
        return;
    };
    if facts.turn_ended.is_some()
        && began.is_some_and(|began| facts.record_seq.is_none_or(|read| read <= began))
    {
        facts.turn_ended = None;
    }
}

/// Lays the screen's refusal on a turn shown working. The engine looked at
/// the screen when the keys were to be typed, at its own state then, which
/// is the one the core held or a later one: so the refusal holds over the
/// state the core held and every later one that still reads what the screen
/// saw, and the first later state that reads otherwise (the agent working
/// again, or a question come or gone) drops it.
fn take_screen(pane: &mut Pane, agent: &SessionAgentPayload, turn: &mut AgentTurn) {
    let Some((seq, saw)) = pane.screen else {
        return;
    };
    let blocked = agent.agent_status.as_deref() == Some("blocked");
    let still = match saw {
        ScreenSaw::Rest => !blocked && agent.agent_status.as_deref() != Some("working"),
        ScreenSaw::Asking => blocked,
    };
    if seq != agent.state_change_seq && !still {
        pane.screen = None;
        return;
    }
    if turn.shown.phase != TurnPhase::Working {
        return;
    }
    match saw {
        ScreenSaw::Rest => {
            turn.shown.phase = TurnPhase::Resting;
            turn.shown.ended = Some(ended(agent, &turn.projection));
        }
        ScreenSaw::Asking => {
            turn.shown.phase = TurnPhase::Asking;
            turn.shown.asks = Some(TurnAsk::Permission);
        }
    }
}

#[cfg(test)]
mod tests {
    use hide_node_link::panes::HookTurn;
    use serde_json::json;

    use super::*;

    const PANE: &str = "w1:p1";

    fn payload(status: &str, seq: u64, hook: Option<HookTurn>) -> SessionSnapshotPayload {
        payload_of("claude", "native-a", status, seq, hook)
    }

    fn payload_of(
        agent: &str,
        session: &str,
        status: &str,
        seq: u64,
        hook: Option<HookTurn>,
    ) -> SessionSnapshotPayload {
        let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents": [{
            "pane_id": PANE, "agent": agent, "agent_status": status, "state_change_seq": seq,
            "agent_session": {"kind": "id", "value": session},
        }]}))
        .unwrap();
        payload.agents[0].hook = hook;
        payload
    }

    /// The turn laid on the pane's agent by a pass at `now`.
    fn turn(
        starts: &mut Turns,
        mut payload: SessionSnapshotPayload,
        now: u64,
    ) -> AgentTurnSnapshot {
        starts.lay(&mut payload, str::to_owned, |_| true, |_| false, now);
        payload.agents[0].turn.take().expect("a laid turn").shown
    }

    /// The start laid on the pane's agent by a pass at `now`.
    fn laid(starts: &mut Turns, payload: SessionSnapshotPayload, now: u64) -> Option<u64> {
        turn(starts, payload, now).started_at_unix_ms
    }

    #[test]
    fn a_turn_the_screen_refused_to_stop_at_rest_is_not_shown_working() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        // The hook says the turn runs; the screen reads the agent at rest.
        let hooked = || payload("idle", 3, Some(HookTurn::Working));
        assert_eq!(turn(&mut starts, hooked(), 2_000).phase, TurnPhase::Working);
        starts.screen_refused(PANE, Some(3), ScreenSaw::Rest);
        let refused = turn(&mut starts, hooked(), 3_000);
        assert_eq!(refused.phase, TurnPhase::Resting);
        assert_eq!(refused.started_at_unix_ms, None);
        // The next state the engine reads is the turn's again.
        let next = turn(
            &mut starts,
            payload("working", 4, Some(HookTurn::Working)),
            4_000,
        );
        assert_eq!(
            (next.phase, next.started_at_unix_ms),
            (TurnPhase::Working, Some(4_000))
        );
        // A refusal while asking shows the turn asking, and keeps its start.
        starts.screen_refused(PANE, Some(4), ScreenSaw::Asking);
        let asking = turn(
            &mut starts,
            payload("working", 4, Some(HookTurn::Working)),
            5_000,
        );
        assert_eq!(asking.phase, TurnPhase::Asking);
        assert_eq!(asking.asks, Some(TurnAsk::Permission));
        assert_eq!(asking.started_at_unix_ms, Some(4_000));
    }

    #[test]
    fn a_turn_cancelled_before_its_first_output_ended_as_never_ran() {
        let mut starts = Turns::default();
        let mut cancelled = payload("idle", 5, None);
        cancelled.agents[0].facts = Some(crate::request_view::RowFacts {
            turn_ended: Some(hide_session::turns::TurnEnded::Unanswered),
            ..Default::default()
        });
        let ended = turn(&mut starts, cancelled, 1_000);
        assert_eq!(
            (ended.phase, ended.ended),
            (TurnPhase::Resting, Some(TurnEnd::NeverRan))
        );
        let interrupted = turn(&mut starts, payload("idle", 6, Some(HookTurn::Idle)), 2_000);
        assert_eq!(interrupted.ended, Some(TurnEnd::Interrupted));
        let done = turn(&mut starts, payload("done", 7, Some(HookTurn::Done)), 3_000);
        assert_eq!(done.ended, Some(TurnEnd::Done));
        // The hook's interrupted turn, the one its facts make of a working
        // turn whose read found no file, still never ran; only the hook's
        // own finished turn outranks the read.
        let unrecorded = |status: &str, seq: u64, hook: HookTurn| {
            let mut payload = payload(status, seq, Some(hook));
            payload.agents[0].facts = Some(crate::request_view::RowFacts {
                turn_ended: Some(hide_session::turns::TurnEnded::Unanswered),
                ..Default::default()
            });
            payload
        };
        let hooked = turn(&mut starts, unrecorded("idle", 8, HookTurn::Idle), 4_000);
        assert_eq!(hooked.ended, Some(TurnEnd::NeverRan));
        let finished = turn(&mut starts, unrecorded("done", 9, HookTurn::Done), 5_000);
        assert_eq!(finished.ended, Some(TurnEnd::Done));
    }

    /// A pass of the pane at `seq` whose record read under `record_seq` says
    /// the turn ended `ended`.
    fn read_as(
        status: &str,
        seq: u64,
        ended: hide_session::turns::TurnEnded,
        record_seq: u64,
    ) -> SessionSnapshotPayload {
        let mut payload = payload(status, seq, None);
        payload.agents[0].facts = Some(crate::request_view::RowFacts {
            turn_ended: Some(ended),
            record_seq: Some(record_seq),
            ..Default::default()
        });
        payload
    }

    /// Mission-115 stop-restore: the words a box sent began a turn that
    /// Hide's stop ended before the agent did anything. They are owed back
    /// once, the turn carries them once given, and the next turn lets them
    /// go.
    #[test]
    fn words_a_stop_ended_before_the_agent_did_anything_are_given_back_once() {
        use hide_session::turns::TurnEnded::Unanswered;
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        starts.typing(PANE, "이름을 바꿔 줘");
        laid(&mut starts, payload("working", 4, None), 2_000);
        starts.stopped(PANE);
        let ended = turn(&mut starts, read_as("idle", 5, Unanswered, 5), 3_000);
        assert_eq!(ended.ended, Some(TurnEnd::NeverRan));
        assert_eq!(ended.given_back, None);
        assert_eq!(
            starts.owed(),
            [(PANE.to_owned(), "이름을 바꿔 줘".to_owned())]
        );
        assert!(starts.still_owed(PANE, "이름을 바꿔 줘"));

        starts.answer_owed(PANE, "이름을 바꿔 줘", true, 3_500);
        assert!(starts.owed().is_empty());
        let given = turn(&mut starts, read_as("idle", 6, Unanswered, 5), 4_000);
        assert_eq!(
            given.given_back,
            Some(GivenBack {
                words: "이름을 바꿔 줘".to_owned(),
                at_unix_ms: 3_500,
            })
        );

        // The next turn is the operator's own: nothing is owed or carried.
        let next = turn(&mut starts, payload("working", 7, None), 5_000);
        assert_eq!(next.given_back, None);
        starts.stopped(PANE);
        let rested = turn(&mut starts, read_as("idle", 8, Unanswered, 8), 6_000);
        assert_eq!(rested.given_back, None);
        assert!(starts.owed().is_empty());
    }

    /// Mission-115 stop-restore, the race: a turn that wrote only text is
    /// stopped, and the read under the stop lands before Claude Code writes
    /// the text and its interruption (about 90 ms later on 2.1.332), so the
    /// turn reads never ran for that moment. The words are owed only while
    /// it does: the record landing first takes them away before the
    /// doorbell's last look, and an agent input the look finds without them
    /// leaves them there.
    #[test]
    fn a_stop_record_that_lands_first_wins_over_words_owed_back() {
        use hide_session::turns::TurnEnded::{Interrupted, Unanswered};
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        starts.typing(PANE, "강에 대해 써 줘");
        laid(&mut starts, payload("working", 4, None), 2_000);
        starts.stopped(PANE);
        laid(&mut starts, read_as("idle", 5, Unanswered, 5), 3_000);
        assert_eq!(starts.owed().len(), 1);
        let recorded = turn(&mut starts, read_as("idle", 5, Interrupted, 5), 3_100);
        assert_eq!(recorded.ended, Some(TurnEnd::Interrupted));
        assert!(starts.owed().is_empty());
        assert!(!starts.still_owed(PANE, "강에 대해 써 줘"));

        // The look came first and found the agent's input empty: the words
        // are left there, never owed again for that turn.
        let mut looked = Turns::default();
        laid(&mut looked, payload("idle", 3, None), 1_000);
        looked.typing(PANE, "강에 대해 써 줘");
        laid(&mut looked, payload("working", 4, None), 2_000);
        looked.stopped(PANE);
        laid(&mut looked, read_as("idle", 5, Unanswered, 5), 3_000);
        looked.answer_owed(PANE, "강에 대해 써 줘", false, 3_050);
        let after = turn(&mut looked, read_as("idle", 5, Interrupted, 5), 3_100);
        assert_eq!(after.given_back, None);
        assert!(looked.owed().is_empty());
    }

    /// Words no stop of Hide's reached (Esc in the terminal) are the
    /// terminal's to keep, and words whose write typed nothing began no
    /// turn.
    #[test]
    fn words_are_owed_back_only_after_hide_s_stop_and_only_once_typed() {
        use hide_session::turns::TurnEnded::Unanswered;
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        starts.typing(PANE, "하나");
        laid(&mut starts, payload("working", 4, None), 2_000);
        laid(&mut starts, read_as("idle", 5, Unanswered, 5), 3_000);
        assert!(starts.owed().is_empty(), "a stop in the terminal");

        starts.typing(PANE, "둘");
        starts.untyped(PANE);
        laid(&mut starts, payload("working", 6, None), 4_000);
        starts.stopped(PANE);
        laid(&mut starts, read_as("idle", 7, Unanswered, 7), 5_000);
        assert!(starts.owed().is_empty(), "a write that typed nothing");
    }

    /// The record's word on how a turn ended holds while the engine's state
    /// moves (a key, a resize), and a read made before a turn began never
    /// says how that turn ended.
    #[test]
    fn a_turn_s_end_holds_over_later_states_and_an_older_read_is_not_the_next_turn_s() {
        let read = |status: &str, seq: u64, ended, record_seq: u64| {
            let mut payload = payload(status, seq, None);
            payload.agents[0].facts = Some(crate::request_view::RowFacts {
                turn_ended: Some(ended),
                record_seq: Some(record_seq),
                ..Default::default()
            });
            payload
        };
        use hide_session::turns::TurnEnded::{Interrupted, Unanswered};
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        laid(&mut starts, payload("working", 4, None), 2_000);
        let cancelled = turn(&mut starts, read("idle", 5, Unanswered, 5), 3_000);
        assert_eq!(cancelled.ended, Some(TurnEnd::NeverRan));
        // A resize moves the engine's state; the session holds nothing new.
        let resized = turn(&mut starts, read("idle", 6, Unanswered, 5), 4_000);
        assert_eq!(resized.ended, Some(TurnEnd::NeverRan));
        // The next turn begins under state 7 and rests under 8 before its
        // read lands: the read under 5 is the last turn's.
        laid(&mut starts, read("working", 7, Unanswered, 5), 5_000);
        let unread = turn(&mut starts, read("idle", 8, Interrupted, 7), 6_000);
        assert_eq!(unread.ended, Some(TurnEnd::Done));
        let landed = turn(&mut starts, read("idle", 8, Interrupted, 8), 7_000);
        assert_eq!(landed.ended, Some(TurnEnd::Interrupted));
    }

    /// The pane's turn laid by a pass at `now`, whose last shown rest was a
    /// wait when `waited`.
    fn turn_after(
        starts: &mut Turns,
        mut payload: SessionSnapshotPayload,
        waited: bool,
        now: u64,
    ) -> AgentTurnSnapshot {
        starts.lay(&mut payload, str::to_owned, |_| true, |_| waited, now);
        payload.agents[0].turn.take().expect("a laid turn").shown
    }

    #[test]
    fn a_turn_that_rested_waiting_keeps_its_start_when_it_works_again() {
        let mut starts = Turns::default();
        turn_after(&mut starts, payload("idle", 1, None), false, 1_000);
        let first = turn_after(&mut starts, payload("working", 2, None), false, 2_000);
        assert_eq!(first.started_at_unix_ms, Some(2_000));
        // It rests while its background task runs; the row shows it waiting.
        turn_after(&mut starts, payload("idle", 3, None), false, 3_000);
        turn_after(&mut starts, payload("idle", 4, None), true, 4_000);
        // The task ends and the agent works on: the same turn.
        let again = turn_after(&mut starts, payload("working", 5, None), true, 90_000);
        assert_eq!(again.started_at_unix_ms, Some(2_000));
        // Asking right after the wait is the same turn too.
        turn_after(&mut starts, payload("idle", 6, None), true, 91_000);
        let asks = turn_after(&mut starts, payload("blocked", 7, None), true, 92_000);
        assert_eq!(asks.started_at_unix_ms, Some(2_000));
        // A rest that was no wait ends it; the next turn has its own start.
        turn_after(&mut starts, payload("idle", 8, None), false, 93_000);
        let next = turn_after(&mut starts, payload("working", 9, None), false, 95_000);
        assert_eq!(next.started_at_unix_ms, Some(95_000));
    }

    /// The pane's pass at `seq` whose session read recorded the operator's
    /// latest request at `asked`.
    fn asked_at(status: &str, seq: u64, asked: u64) -> SessionSnapshotPayload {
        let mut payload = payload(status, seq, None);
        payload.agents[0].facts = Some(crate::request_view::RowFacts {
            operator_request: Some(
                serde_json::from_value(
                    json!({"text": "다음", "at_unix_ms": asked, "requester": {"kind": "operator"}}),
                )
                .expect("a request"),
            ),
            ..Default::default()
        });
        payload
    }

    /// Mission-115 stop-restore: words the operator sends while a turn waits
    /// on its background work begin a new turn at 0 s, whether Hide typed
    /// them or the session's read records them; only a wake the agent's
    /// runtime made, which is no request of theirs, goes on with the turn
    /// that waited.
    #[test]
    fn the_operator_s_words_after_a_wait_begin_a_new_turn_and_a_wake_does_not() {
        let waiting = |starts: &mut Turns| {
            turn_after(starts, asked_at("idle", 1, 500), false, 1_000);
            let first = turn_after(starts, asked_at("working", 2, 500), false, 2_000);
            assert_eq!(first.started_at_unix_ms, Some(2_000));
            turn_after(starts, asked_at("idle", 3, 500), false, 3_000);
            turn_after(starts, asked_at("idle", 4, 500), true, 4_000);
        };
        // Hide types the operator's words into the waiting agent.
        let mut typed = Turns::default();
        waiting(&mut typed);
        typed.typing(PANE, "이제 테스트를 돌려 줘");
        let sent = turn_after(&mut typed, asked_at("working", 5, 500), true, 60_000);
        assert_eq!(sent.started_at_unix_ms, Some(60_000));

        // The operator types in the terminal: the turn goes on until the read
        // records their request, then counts from it.
        let mut terminal = Turns::default();
        waiting(&mut terminal);
        let unread = turn_after(&mut terminal, asked_at("working", 5, 500), true, 60_000);
        assert_eq!(unread.started_at_unix_ms, Some(2_000));
        let read = turn_after(&mut terminal, asked_at("working", 5, 59_900), true, 60_100);
        assert_eq!(read.started_at_unix_ms, Some(59_900));
        let held = turn_after(&mut terminal, asked_at("working", 6, 59_900), true, 61_000);
        assert_eq!(held.started_at_unix_ms, Some(59_900));

        // A background task's notice wakes it: the same turn, and a request
        // of the operator's made before the turn rested is that turn's own.
        let mut woken = Turns::default();
        waiting(&mut woken);
        let again = turn_after(&mut woken, asked_at("working", 5, 2_500), true, 60_000);
        assert_eq!(again.started_at_unix_ms, Some(2_000));
    }

    #[test]
    fn a_refusal_holds_over_later_states_that_read_the_same_until_one_reads_work() {
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        let hooked = |status: &str, seq: u64| payload(status, seq, Some(HookTurn::Working));
        assert_eq!(
            turn(&mut starts, hooked("working", 4), 2_000).phase,
            TurnPhase::Working
        );
        // The core held state 4; the engine looked at its own later state.
        starts.screen_refused(PANE, Some(4), ScreenSaw::Rest);
        assert_eq!(
            turn(&mut starts, hooked("idle", 5), 3_000).phase,
            TurnPhase::Resting
        );
        assert_eq!(
            turn(&mut starts, hooked("done", 6), 4_000).phase,
            TurnPhase::Resting
        );
        // The engine reads the agent working again: a turn of its own.
        let next = turn(&mut starts, hooked("working", 7), 5_000);
        assert_eq!(
            (next.phase, next.started_at_unix_ms),
            (TurnPhase::Working, Some(5_000))
        );
        // A refusal as asking holds while the engine reads it blocked, and
        // goes when it reads otherwise.
        starts.screen_refused(PANE, Some(7), ScreenSaw::Asking);
        assert_eq!(
            turn(&mut starts, hooked("blocked", 8), 6_000).phase,
            TurnPhase::Asking
        );
        assert_eq!(
            turn(&mut starts, hooked("working", 9), 7_000).phase,
            TurnPhase::Working
        );
    }

    #[test]
    fn a_turn_the_core_did_not_see_begin_counts_from_the_session_s_request() {
        let mut starts = Turns::default();
        let mut running = payload("working", 4, None);
        running.agents[0].facts = Some(crate::request_view::RowFacts {
            operator_request: Some(
                serde_json::from_value(json!({"text": "고쳐 줘", "at_unix_ms": 700, "requester": {"kind": "operator"}}))
                    .expect("a request"),
            ),
            ..Default::default()
        });
        let turn = turn(&mut starts, running, 1_000);
        assert_eq!(
            (turn.phase, turn.started_at_unix_ms),
            (TurnPhase::Working, Some(700))
        );
    }

    #[test]
    fn a_resting_turn_with_a_background_task_left_waits_and_is_not_working() {
        let mut starts = Turns::default();
        let mut payload = payload("idle", 3, None);
        starts.lay(&mut payload, str::to_owned, |_| true, |_| false, 1_000);
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        row.row_facts = Some(crate::request_view::RowFacts {
            wake_devices: 2,
            ..Default::default()
        });
        row.wait = Some(AgentWait::Background);
        settle(&mut row);
        assert_eq!(row.turn.phase, TurnPhase::Waiting);
        assert_eq!(row.turn.waits_on, Some(TurnWait::Background));
        assert_eq!(row.turn.left.background, 2);
        // Once nothing is left it rests.
        row.wait = None;
        settle(&mut row);
        assert_eq!(
            (row.turn.phase, row.turn.waits_on),
            (TurnPhase::Resting, None)
        );
    }

    #[test]
    fn a_second_prompt_counts_from_the_pass_that_turns_the_row_working() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        // Thirteen minutes after the last turn the operator sends again.
        let sent = 13 * 60_000;
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), sent),
            Some(sent)
        );
        // A dialog the operator answers, and a state no one can read, keep the turn.
        let asks = payload("working", 5, Some(HookTurn::Waiting));
        assert_eq!(laid(&mut starts, asks, sent + 5_000), Some(sent));
        assert_eq!(
            laid(&mut starts, payload("blocked", 6, None), sent + 6_000),
            Some(sent)
        );
        assert_eq!(
            laid(&mut starts, payload("unknown", 7, None), sent + 7_000),
            Some(sent)
        );
        assert_eq!(
            laid(&mut starts, payload("working", 8, None), sent + 9_000),
            Some(sent)
        );
        // At rest the row reads the session's request, and the next turn its own start.
        assert_eq!(
            laid(&mut starts, payload("idle", 9, None), sent + 20_000),
            None
        );
        let again = sent + 80_000;
        assert_eq!(
            laid(&mut starts, payload("working", 10, None), again),
            Some(again)
        );
    }

    #[test]
    fn the_hook_s_turn_decides_when_a_turn_starts_and_ends_as_the_row_shows_it() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        // The hook says the turn began while the engine still reads the pane idle.
        let working = payload("idle", 3, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, working, 2_000), Some(2_000));
        // A long turn the engine reads as done stays the hook's running turn.
        let done = payload("done", 4, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, done, 60_000), Some(2_000));
        let back = payload("working", 5, Some(HookTurn::Working));
        assert_eq!(laid(&mut starts, back, 61_000), Some(2_000));
        // The hook's end ends it, whatever the engine reads.
        let ended = payload("working", 5, Some(HookTurn::Done));
        assert_eq!(laid(&mut starts, ended, 70_000), None);
    }

    #[test]
    fn a_prompt_that_lands_before_the_ended_turn_is_read_starts_its_own_turn() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 2_000),
            Some(2_000)
        );
        // An agent with no hook ended its turn; until its session is read the
        // row still reads working.
        let mut ended = payload("idle", 5, None);
        ended.agents[0].facts = Some(crate::request_view::RowFacts {
            turn_end_unread: true,
            ..Default::default()
        });
        assert_eq!(agent_activity(&ended.agents[0]), AgentActivity::Working);
        assert_eq!(laid(&mut starts, ended, 60_000), None);
        // A letter typed into it at once is a new turn.
        assert_eq!(
            laid(&mut starts, payload("working", 6, None), 60_200),
            Some(60_200)
        );
    }

    #[test]
    fn a_turn_already_running_when_the_pane_is_first_seen_has_no_start() {
        let mut starts = Turns::default();
        // This core started while the agent worked.
        assert_eq!(
            laid(&mut starts, payload("working", 0, None), 600_000),
            None
        );
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 601_000),
            None
        );
        // A pane that restores as unknown and then reads working is the same case.
        let mut restored = Turns::default();
        assert_eq!(
            laid(&mut restored, payload("unknown", 0, None), 600_000),
            None
        );
        assert_eq!(
            laid(&mut restored, payload("working", 1, None), 601_000),
            None
        );
        // Its next turn has a start.
        assert_eq!(laid(&mut restored, payload("idle", 2, None), 650_000), None);
        assert_eq!(
            laid(&mut restored, payload("working", 3, None), 700_000),
            Some(700_000)
        );
    }

    #[test]
    fn a_new_engine_s_first_working_state_is_not_a_turn_the_core_saw_begin() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 1, None), 1_000), None);
        // A device's link ended and came back while the agent began a turn: the
        // new engine counts from the start again, here past the last one's count.
        starts.engine_ended(|pane| pane == PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 2, None), 500_000),
            None
        );
        assert_eq!(
            laid(&mut starts, payload("working", 3, None), 501_000),
            None
        );
        // Its next turn has a start; another device's engine ending leaves it.
        assert_eq!(laid(&mut starts, payload("idle", 4, None), 502_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 5, None), 503_000),
            Some(503_000)
        );
        starts.engine_ended(|pane| pane != PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 1, None), 504_000),
            Some(503_000)
        );
        // A link that ends again brings an engine whose count is below the last.
        assert_eq!(laid(&mut starts, payload("idle", 6, None), 505_000), None);
        starts.engine_ended(|pane| pane == PANE);
        assert_eq!(
            laid(&mut starts, payload("working", 0, None), 900_000),
            None
        );
        // Without the link's end, a lower count is the same engine's pane seen on.
        let mut same = Turns::default();
        assert_eq!(laid(&mut same, payload("idle", 9, None), 1_000), None);
        assert_eq!(
            laid(&mut same, payload("working", 2, None), 2_000),
            Some(2_000)
        );
    }

    #[test]
    fn a_turn_that_asks_before_the_core_sees_it_work_has_no_start() {
        // The prompt and its approval passed within one pass after rest; the
        // answer resumes the same turn, not a new one.
        for asks in [
            payload("blocked", 5, None),
            payload("idle", 5, Some(HookTurn::Waiting)),
        ] {
            let mut starts = Turns::default();
            assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
            assert_eq!(laid(&mut starts, asks, 2_000), None);
            assert_eq!(laid(&mut starts, payload("working", 6, None), 62_000), None);
            assert_eq!(laid(&mut starts, payload("idle", 7, None), 70_000), None);
            assert_eq!(
                laid(&mut starts, payload("working", 8, None), 80_000),
                Some(80_000)
            );
        }
    }

    #[test]
    fn another_agent_or_session_in_the_pane_never_takes_the_last_one_s_start() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 3, None), 1_000), None);
        assert_eq!(
            laid(&mut starts, payload("working", 4, None), 2_000),
            Some(2_000)
        );
        // Its agent ended and another runs in the same pane, seen first at work.
        let codex = payload_of("codex", "native-b", "working", 6, None);
        assert_eq!(laid(&mut starts, codex, 90_000), None);
        // A new session of the same agent is no more the old turn's.
        let mut again = Turns::default();
        assert_eq!(laid(&mut again, payload("working", 4, None), 2_000), None);
        assert_eq!(laid(&mut again, payload("idle", 5, None), 3_000), None);
        assert_eq!(
            laid(&mut again, payload("working", 6, None), 4_000),
            Some(4_000)
        );
        let cleared = payload_of("claude", "native-c", "working", 7, None);
        assert_eq!(laid(&mut again, cleared, 5_000), None);
    }

    /// Mission-115 stop-restore: a fresh Codex names its session only once
    /// its first turn is under way. That turn is the one the pane began: it
    /// keeps its start, and the words that began it are still owed back when
    /// a stop ends it before Codex did anything.
    #[test]
    fn a_session_named_during_its_first_turn_keeps_that_turn_and_its_words() {
        use hide_session::turns::TurnEnded::Unanswered;
        let unnamed = |status: &str, seq: u64| {
            let mut payload = payload_of("codex", "-", status, seq, None);
            payload.agents[0].agent_session = None;
            payload
        };
        let mut starts = Turns::default();
        laid(&mut starts, unnamed("idle", 3), 1_000);
        starts.typing(PANE, "이 폴더의 파일 목록을 보여 줘");
        assert_eq!(laid(&mut starts, unnamed("working", 4), 2_000), Some(2_000));
        let named = payload_of("codex", "native-n", "working", 5, None);
        assert_eq!(laid(&mut starts, named, 2_400), Some(2_000));
        starts.stopped(PANE);
        let mut ended = payload_of("codex", "native-n", "idle", 6, None);
        ended.agents[0].facts = Some(crate::request_view::RowFacts {
            turn_ended: Some(Unanswered),
            record_seq: Some(6),
            ..Default::default()
        });
        assert_eq!(
            turn(&mut starts, ended, 2_600).ended,
            Some(TurnEnd::NeverRan)
        );
        assert_eq!(
            starts.owed(),
            [(PANE.to_owned(), "이 폴더의 파일 목록을 보여 줘".to_owned())]
        );
        // A session named after another one is still another session.
        let cleared = payload_of("codex", "native-o", "working", 7, None);
        assert_eq!(laid(&mut starts, cleared, 3_000), None);
        assert!(starts.owed().is_empty());
    }

    #[test]
    fn a_pane_the_payload_no_longer_lists_is_forgotten_and_others_kept() {
        let mut starts = Turns::default();
        laid(&mut starts, payload("idle", 3, None), 1_000);
        let mut other: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": []})).unwrap();
        // A payload that speaks for another machine's panes leaves this one.
        starts.lay(
            &mut other,
            str::to_owned,
            |pane| pane != PANE,
            |_| false,
            2_000,
        );
        assert!(starts.panes.contains_key(PANE));
        starts.lay(&mut other, str::to_owned, |_| true, |_| false, 3_000);
        assert!(starts.panes.is_empty());
    }
}
