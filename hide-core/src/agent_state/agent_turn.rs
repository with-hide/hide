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

use super::axes::{AgentActivity, AgentDemand};
use crate::labels::worker::RecordReader;
use crate::model::{
    AgentTurnSnapshot, AgentWait, SidebarAgentSnapshot, TurnAsk, TurnEnd, TurnPhase, TurnWait,
    WorkLeft,
};
use crate::request_view::RowFacts;
use crate::sidebar::{SessionAgentPayload, SessionSnapshotPayload};
use hide_node_link::panes::{HookRefusal, HookTurn, RefusalKind};

// The materials, read in the ranks the row's axes use: the hook first, then
// the session read, then the engine. Each is a type of this module whose
// value only this module reads: every other place carries it, writes it or
// compares it for a move, and asks the turn for what it means, so a feature
// that decides a turn of its own does not build (ADR 0064).

/// The engine's reading of the agent's screen (`agent_status` on the wire):
/// `working`, `blocked`, `idle`, `done` or a state it does not name. The
/// turn's last rank, and the last look before keys are typed (D-24,
/// [`Screen::takes_keys`]); a place that needs to know whether the agent
/// works reads the turn instead.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Screen(Option<String>);

/// Kept as the engine named it, and as `unknown` where it named nothing, in
/// a watch saved to the ledger (`delivery::watch::Watch::last_status`).
impl serde::Serialize for Screen {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.named().unwrap_or("unknown"))
    }
}

/// Read back as written: `unknown` and an absent state are one state.
impl<'de> serde::Deserialize<'de> for Screen {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Option::<String>::deserialize(deserializer).map(Self::reported)
    }
}

impl schemars::JsonSchema for Screen {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        String::schema_name()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }

    fn inline_schema() -> bool {
        true
    }
}

impl Screen {
    /// The state the engine reported, as it reported it: made only where
    /// the engine's answer enters the core.
    pub(crate) fn reported(status: Option<String>) -> Self {
        Self(status.filter(|status| status != "unknown"))
    }

    fn named(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// The engine reads the agent working.
    fn working(&self) -> bool {
        self.named() == Some("working")
    }

    /// The engine reads the agent at rest: idle or done.
    fn resting(&self) -> bool {
        matches!(self.named(), Some("idle" | "done"))
    }

    /// The engine reads a blocked prompt on the screen.
    fn blocked(&self) -> bool {
        self.named() == Some("blocked")
    }
}

/// Hide's own words for a registration whose pane is gone, which a letter's
/// observation carries where the engine's screen would be: never a state the
/// engine reads.
impl Screen {
    /// The registration's pane closed, and no reopen brings it back.
    pub(crate) fn closed() -> Self {
        Self::named_as("closed")
    }

    /// A reopen is bringing the registration's pane back.
    pub(crate) fn reopening() -> Self {
        Self::named_as("reopening")
    }

    /// The agent sleeps: its pane is gone until it is woken.
    pub(crate) fn asleep() -> Self {
        Self::named_as("asleep")
    }

    /// A letter repeated to a registration that has no observation now: no
    /// state the engine reads.
    pub(crate) fn repeated() -> Self {
        Self::named_as("repeated")
    }

    /// A sleeping agent's pane as its saved row draws it: at rest, done
    /// when its last turn finished.
    pub(crate) fn slept(completed: bool) -> Self {
        Self::named_as(if completed { "done" } else { "idle" })
    }

    fn named_as(word: &str) -> Self {
        Self::reported(Some(word.to_owned()))
    }

    /// Whether this is [`Screen::closed`].
    pub(crate) fn is_closed(&self) -> bool {
        self.named() == Some("closed")
    }
}

/// Test builds only: no feature makes a screen from a word but the engine's
/// report at its boundary ([`Screen::reported`]).
#[cfg(test)]
impl From<&str> for Screen {
    fn from(status: &str) -> Self {
        Self::reported(Some(status.to_owned()))
    }
}

/// The screen's word for a message a person reads (an agent busy for a
/// sleep, a log line); no decision reads it.
impl std::fmt::Display for Screen {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.named().unwrap_or("unknown"))
    }
}

// The last look before keys (D-24): before Hide types into a pane, the
// screen is looked at once more. These answer only whether keys may go in
// now; whether the agent works is the turn's.

/// Why the screen's state is not one keys may be typed against yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ScreenUnsettled {
    /// The engine reports work it has not confirmed by its sequence.
    Unconfirmed,
    /// The engine names no state it knows, or confirms none.
    Unnamed,
}

/// Whether the engine names the agent's state and confirms it by its
/// sequence `seq`: it names no state of an agent it does not know.
pub(crate) fn screen_unsettled(screen: &Screen, seq: Option<u64>) -> Option<ScreenUnsettled> {
    match (screen.named(), seq) {
        (Some("working"), None) => Some(ScreenUnsettled::Unconfirmed),
        (Some("idle" | "done" | "working" | "blocked"), Some(_)) => None,
        _ => Some(ScreenUnsettled::Unnamed),
    }
}

/// Why the screen refuses keys the turn would allow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum KeysRefused {
    /// The engine holds the pane at a prompt the turn does not show (a hook
    /// that reports the turn working outranks it), and refuses input there.
    Prompt,
    /// A kind that takes letters at its tools (`tool_letters`) is typed into
    /// only at rest, and the engine reads its own screens that take keys as
    /// work (Grok's plan review).
    Working,
}

/// Whether the screen refuses keys now, for an agent whose kind takes
/// letters at its tools when `tool_letters`.
pub(crate) fn keys_refused(screen: &Screen, tool_letters: bool) -> Option<KeysRefused> {
    if screen.blocked() {
        Some(KeysRefused::Prompt)
    } else if screen.working() && tool_letters {
        Some(KeysRefused::Working)
    } else {
        None
    }
}

/// Whether the screen shows a composer that can be read: the engine reads
/// the agent at rest or working, not at a prompt or in a state it does not
/// name.
pub(crate) fn composer_shown(screen: &Screen) -> bool {
    screen.resting() || screen.working()
}

/// Whether the screen shows the composer of an agent at rest, which a
/// completed turn left empty.
pub(crate) fn composer_at_rest(screen: &Screen) -> bool {
    screen.resting()
}

/// Whether a fresh look at the screen finds the agent at rest, idle or done:
/// the last look before its process is ended (agent sleep) or before keys go
/// to a fork's new pane. Whether the agent's turn works is the turn's.
pub(crate) fn screen_at_rest(screen: &Screen) -> bool {
    screen.resting()
}

/// Whether a fresh look at the screen finds the agent at work, for a start
/// that waits for the agent to take its first words.
pub(crate) fn screen_shows_work(screen: &Screen) -> bool {
    screen.working()
}

/// Whether a fresh look at the screen finds a prompt holding the pane, for a
/// start's answer that says what its screen asks, and for a fork that types
/// nothing into it and waits for the person's answer.
pub(crate) fn screen_holds_prompt(screen: &Screen) -> bool {
    screen.blocked()
}

/// Whether the screen says where the agent is. A restored pane reports
/// `unknown` until its holder has read the screen again (status-model.md,
/// Across an engine restart), which is no state.
pub(crate) fn screen_known(screen: &Screen) -> bool {
    screen.named().is_some()
}

/// Whether the session record of `agent`, read by a node that advertises
/// `readers`, reports its turns: the format reports them and the node reads
/// them. A node of an older build reads no turn for an agent whose reader
/// came later (Pi's), so a pane there is read on the
/// screen's word and never waits for a read its node cannot make. With the
/// node's readers unknown (its link down), the format's word stands.
pub(crate) fn record_reports_turns(
    agent: hide_session::Agent,
    readers: Option<&hide_node_link::sessions::ReaderFeatures>,
) -> bool {
    agent.reports_turns()
        && readers.is_none_or(|readers| {
            readers.supports(
                agent.as_str(),
                hide_node_link::sessions::ReaderFeature::Turns,
            )
        })
}

/// Whether the screen's state, where the engine named one, is in
/// characters `valid` allows, as a ledger key must be.
pub(crate) fn screen_valid_as(screen: &Screen, valid: impl Fn(&str) -> bool) -> bool {
    screen.named().is_none_or(valid)
}

/// What the session record's own reader takes of the screen, which only it
/// can prove to be ([`RecordReader`]): it reads the session when the screen
/// stops, since the turn's end waits for that very read (#902), and dates
/// what it read by the state it was read under, so it makes the record the
/// turn reads and never a turn's phase or end. No other place takes the
/// screen's state; they ask the turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ScreenRead {
    Working,
    /// A prompt holds the pane.
    Asking,
    /// Idle or done.
    AtRest,
    /// The engine names no state.
    Unknown,
}

impl ScreenRead {
    /// The word kept in the label store, which reads both rests alike.
    fn word(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Asking => "blocked",
            Self::AtRest => "idle",
            Self::Unknown => "unknown",
        }
    }
}

impl serde::Serialize for ScreenRead {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.word())
    }
}

/// Read back from the store as the engine's word was kept, `done` among them.
impl<'de> serde::Deserialize<'de> for ScreenRead {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let screen = Screen::reported(Some(String::deserialize(deserializer)?));
        Ok(read_screen(&screen))
    }
}

fn read_screen(screen: &Screen) -> ScreenRead {
    if screen.working() {
        ScreenRead::Working
    } else if screen.blocked() {
        ScreenRead::Asking
    } else if screen.resting() {
        ScreenRead::AtRest
    } else {
        ScreenRead::Unknown
    }
}

/// The screen as the record's reader takes it ([`ScreenRead`]).
pub(crate) fn screen_for_record_reader(_: RecordReader, screen: &Screen) -> ScreenRead {
    read_screen(screen)
}

/// The engine's own word for the screen, which the link ledger keeps as a
/// session's native state (`hide session show`'s `native_state`, a CLI
/// contract), for the record's reader that writes it.
pub(crate) fn screen_word_for_ledger(_: RecordReader, screen: &Screen) -> Option<String> {
    screen.0.clone()
}

/// Whether a pane beside the ones a close takes may still be closed with
/// them, by a fresh look at its screen: at rest, or working or at a prompt
/// when the operator approved closing it so.
pub(crate) fn close_allows(screen: &Screen, approved: bool) -> bool {
    screen.resting() || (approved && (screen.working() || screen.blocked()))
}

/// The turn the pane's own session's hook last reported, and whether every
/// call it says waits on the operator is the agent's own question dialog
/// (`hide_session::calls::asks_question`), so its wait is a question rather
/// than a permission. Laid by the core's hook facts (`agent_hooks::facts`),
/// never read from the engine; the first rank of every axis (PRD
/// engine-bundle-1 D-9).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Hook {
    turn: Option<HookTurn>,
    question: bool,
    /// How many tasks other than subagents the agent's own list at the turn's
    /// end said still run (Claude Code's `Stop` input, `background_tasks`).
    /// The list is the agent's word at the instant it stops, so the turn
    /// rests waiting on them at once, with no read to wait for.
    background: u32,
    /// The question the session read holds was settled on the agent's screen
    /// (`agent_hooks::facts::follow_question`): skipped, or answered before
    /// the read that says so.
    question_settled: bool,
    /// The wait stands over an agent at rest: a panel opened after its turn
    /// ended, or before any ran, which begins no turn of its own.
    over_rest: bool,
    /// The turn the wait stands over, none before any ran.
    under: Option<HookTurn>,
    /// The hook tells when something covers the agent's prompt
    /// (`HookStatusReport::tells_cover`).
    tells_cover: bool,
    /// How many times the hook said the agent set to work, so one that worked
    /// and rested between two passes is seen to have.
    began: u64,
    /// How many waits on the operator the hook opened: the wait it reports is
    /// this one, however often its dialog leaves the screen and comes back.
    asks: u64,
}

impl Hook {
    /// What the hook reported: its turn, and whether its wait is the
    /// agent's own question.
    pub(crate) fn reported(turn: Option<HookTurn>, question: bool) -> Self {
        Self {
            turn,
            question,
            background: 0,
            question_settled: false,
            over_rest: false,
            under: None,
            tells_cover: false,
            began: 0,
            asks: 0,
        }
    }

    /// The same report, with how often the hook said the agent set to work
    /// and how many waits it opened.
    pub(crate) fn counted(self, began: u64, asks: u64) -> Self {
        Self {
            began,
            asks,
            ..self
        }
    }

    /// The same report, with whether the hook tells when something covers
    /// the prompt.
    pub(crate) fn tells_cover(self, tells_cover: bool) -> Self {
        Self {
            tells_cover,
            ..self
        }
    }

    /// The same report, with the turn its wait stands over: one that does
    /// not run leaves the agent at rest under it.
    pub(crate) fn over(self, under: Option<HookTurn>) -> Self {
        Self {
            over_rest: under != Some(HookTurn::Working) && self.turn == Some(HookTurn::Waiting),
            under,
            ..self
        }
    }

    /// The same report, with the tasks its turn's end listed as running.
    pub(crate) fn background(self, running: u32) -> Self {
        Self {
            background: running,
            ..self
        }
    }

    /// The same report, with whether the screen settled the session's open
    /// question.
    pub(crate) fn question_settled(self, settled: bool) -> Self {
        Self {
            question_settled: settled,
            ..self
        }
    }
}

/// Test builds only: the hook facts lay a pane's hook ([`Hook::reported`]).
#[cfg(test)]
impl From<Option<HookTurn>> for Hook {
    fn from(turn: Option<HookTurn>) -> Self {
        Self::reported(turn, false)
    }
}

/// What the session's last complete read says of the turn, laid with the
/// rest of the session's facts by the label overlay (`labels::overlay`):
/// how it ended, the calls answered, a plan that waits for the operator,
/// the background work it left, and the engine state it was read under.
/// Each holds until a newer read replaces it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Record {
    /// The session's last turn proposed a plan and waits for the operator
    /// to approve it, as read for the agent's current engine state (PRD
    /// codex-plan-approval-hold D-05).
    awaiting_operator: bool,
    /// How many background tasks the read proves still run and will wake
    /// the agent when they end; zero is "none proven", which for an agent
    /// whose session cannot report them is every case.
    wake_devices: u32,
    /// How many of `wake_devices` are subagents, from the same read.
    wake_subagents: u32,
    /// The devices the agent waited for died with their process and nothing
    /// has begun since (B16).
    wake_vanished: bool,
    /// The turn that just ended in the agent's current engine state has not
    /// had its session read yet (#902).
    end_unread: bool,
    /// How the session's last turn ended; `None` while it runs or the read
    /// does not settle it.
    ended: Option<hide_session::turns::TurnEnded>,
    /// Why the provider refused that turn, when that ended it.
    refused: Option<HookRefusal>,
    /// The keys of the session's last tool calls that have a result.
    answered_calls: Vec<String>,
    /// The engine's `state_change_seq` the facts above were read under.
    seq: Option<u64>,
    /// The read found the conversation went on in another session of the
    /// agent, one that runs outside the pane (Claude Code's background
    /// sessions), and no turn of this session started since.
    continued_elsewhere: bool,
}

impl Record {
    /// A read under the engine state `seq` that found how the turn ended
    /// and the calls answered.
    pub(crate) fn read(
        seq: Option<u64>,
        ended: Option<hide_session::turns::TurnEnded>,
        answered_calls: Vec<String>,
    ) -> Self {
        Self {
            seq,
            ended,
            answered_calls,
            ..Self::default()
        }
    }

    /// A read under `seq` that found no file for a session no read ever
    /// found: the turn given to the agent never ran.
    pub(crate) fn unrecorded(seq: u64) -> Self {
        Self::read(
            Some(seq),
            Some(hide_session::turns::TurnEnded::Unanswered),
            Vec::new(),
        )
    }

    /// A read under `seq` that found the conversation went on in another
    /// session of the agent: it says nothing of a turn's end, a wait or work
    /// left, since none of this session's is the pane's any more.
    pub(crate) fn continued_elsewhere(seq: u64) -> Self {
        Self {
            seq: Some(seq),
            continued_elsewhere: true,
            ..Self::default()
        }
    }

    /// The provider's refusal the last turn ended on.
    pub(crate) fn refused(mut self, refused: Option<HookRefusal>) -> Self {
        self.refused = refused;
        self
    }

    /// The plan the session's last turn proposed waits for the operator.
    pub(crate) fn awaiting_operator(mut self, awaiting: bool) -> Self {
        self.awaiting_operator = awaiting;
        self
    }

    /// The background work the read proves left: `devices` running, of
    /// them `subagents` subagents, and whether the ones waited for died.
    pub(crate) fn wake(mut self, devices: u32, subagents: u32, vanished: bool) -> Self {
        (self.wake_devices, self.wake_subagents, self.wake_vanished) =
            (devices, subagents, vanished);
        self
    }

    /// The engine's turn that just ended is not read yet (#902).
    pub(crate) fn end_unread(mut self, unread: bool) -> Self {
        self.end_unread = unread;
        self
    }
}

/// What a test of the record's reader (`labels::overlay`) checks it laid.
/// Test builds only: no feature reads the record but the turn.
#[cfg(test)]
impl Record {
    pub(crate) fn ended(&self) -> Option<hide_session::turns::TurnEnded> {
        self.ended
    }

    pub(crate) fn answered_calls(&self) -> &[String] {
        &self.answered_calls
    }

    pub(crate) fn wake_devices(&self) -> u32 {
        self.wake_devices
    }

    pub(crate) fn seq(&self) -> Option<u64> {
        self.seq
    }

    pub(crate) fn is_awaiting_operator(&self) -> bool {
        self.awaiting_operator
    }
}

/// What a test of the hook facts (`agent_hooks::facts`) checks they laid.
/// Test builds only: no feature reads the hook's turn but the turn.
#[cfg(test)]
impl Hook {
    pub(crate) fn turn(&self) -> Option<HookTurn> {
        self.turn
    }
}

/// The engine's reading of the agent's screen.
fn screen(agent: &SessionAgentPayload) -> &Screen {
    &agent.agent_status
}

/// What the session's last complete read says of the turn, if it was read.
fn record(agent: &SessionAgentPayload) -> Option<&Record> {
    agent.facts.as_ref().map(|facts| &facts.record)
}

/// Whether the session's last read found the conversation went on in another
/// session of the agent, outside the pane (Claude Code's `/bg` or `←`): the
/// pane's hook speaks for a session that no longer runs there, so no hook turn
/// is laid and the engine's reading of the screen decides
/// (`agent_hooks::facts`).
pub(crate) fn continued_elsewhere(agent: &SessionAgentPayload) -> bool {
    record(agent).is_some_and(|record| record.continued_elsewhere)
}

/// Whether the session's last read on this engine found a turn running that
/// the screen shows at work: a finished turn a hook reported to an engine
/// before it is not the pane's any more (`agent_hooks::facts`).
pub(crate) fn read_running(agent: &SessionAgentPayload) -> bool {
    screen(agent).working()
        && record(agent).is_some_and(|record| record.seq.is_some() && record.ended.is_none())
}

/// How many subagents the session's last read on this engine proves run, for
/// an agent whose records say so.
pub(crate) fn proven_subagents(agent: &SessionAgentPayload) -> Option<u32> {
    let reports = agent
        .agent
        .as_deref()
        .and_then(hide_session::Agent::from_kind)
        .is_some_and(hide_session::Agent::reports_wake_devices);
    record(agent)
        .filter(|record| reports && record.seq.is_some())
        .map(|record| record.wake_subagents)
}

/// The engine state the session's last read was made under.
pub(crate) fn read_seq(agent: &SessionAgentPayload) -> Option<u64> {
    record(agent).and_then(|record| record.seq)
}

/// How a session read ended a hook's turn that the hook itself has not
/// ended: how the turn ended is [`ended`]'s to say, from the same read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ReadEnd {
    /// The record says the turn ended with no one stopping it, and why when
    /// the provider refused it.
    Finished(Option<HookRefusal>),
    /// The record says the turn stopped before it finished: interrupted, or
    /// given and never run.
    Stopped,
}

/// Whether the session's last read ends the hook's running or waiting
/// turn: the read was made under an engine state after the one the turn was
/// laid under (`after`, given the read's state), it found the session's
/// last turn ended, and the engine reads the agent at rest, or stopped on a
/// screen only a person or a reset ends ([`stopped_on_screen`]): Codex sends
/// no hook event for a turn its usage limit refused, and its record ends that
/// turn under the notice. The read is the later fact, so no timer is involved
/// (D-9), and a state the engine moved to after the read (a key, a resize)
/// does not take it back.
pub(crate) fn read_ends_hook_turn(
    agent: &SessionAgentPayload,
    after: impl Fn(u64) -> bool,
) -> Option<ReadEnd> {
    let record = record(agent)?;
    let over = screen(agent).resting() || stopped_on_screen(agent).is_some();
    if !record.seq.is_some_and(after) || !over {
        return None;
    }
    match record.ended? {
        hide_session::turns::TurnEnded::Completed => {
            Some(ReadEnd::Finished(record.refused.clone()))
        }
        hide_session::turns::TurnEnded::Interrupted
        | hide_session::turns::TurnEnded::Unanswered => Some(ReadEnd::Stopped),
    }
}

/// The calls the session's last read found a result for, when it was made
/// under an engine state after the one an open approval was laid under
/// (`after`): the call ran, or the operator refused it in its dialog.
pub(crate) fn calls_answered_after(
    agent: &SessionAgentPayload,
    after: impl Fn(u64) -> bool,
) -> &[String] {
    record(agent)
        .filter(|record| record.seq.is_some_and(after))
        .map_or(&[], |record| record.answered_calls.as_slice())
}

/// What the screen says of a permission dialog the hook's wait opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DialogOnScreen {
    /// The screen shows a blocked prompt.
    Shown,
    /// The screen reads the agent working: a dialog it showed was answered.
    Working,
    /// The screen reads the agent at rest: a dialog it showed was answered.
    Resting,
    /// The screen's state names neither.
    Unread,
}

/// The screen's word on a hook's permission dialog (`agent_hooks::facts`).
pub(crate) fn dialog_on_screen(agent: &SessionAgentPayload) -> DialogOnScreen {
    let screen = screen(agent);
    if screen.blocked() {
        DialogOnScreen::Shown
    } else if screen.working() {
        DialogOnScreen::Working
    } else if screen.resting() {
        DialogOnScreen::Resting
    } else {
        DialogOnScreen::Unread
    }
}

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
fn hook_turn(agent: &SessionAgentPayload) -> Option<HookTurn> {
    if operators_window(agent) {
        agent.hook.under
    } else {
        agent.hook.turn
    }
}

/// A window the operator opened with their own keys over the agent at rest
/// (OpenCode's list of models, a panel a command of Pi's extension opens),
/// which its hook tells as a wait so that no letter is typed into it: it asks
/// nothing, as `/model` in Claude Code does (operator decision 2026-12-02),
/// and the row stays what it was under it. One the engine reads blocked is a
/// dialog of the agent's, a subagent's permission among them.
fn operators_window(agent: &SessionAgentPayload) -> bool {
    agent.hook.over_rest && agent.keyed_at_rest && !screen(agent).blocked()
}

/// Whether the agent waits for the operator's approval: its hook saying it
/// asks for a permission or an answer first; then a plan approval its session
/// read holds, which no hook reports; then the engine's blocked prompt. A wait read
/// from how the last turn ended cannot hold an agent that is already working
/// again; one an agent kind reads from its session's current state can,
/// because the engine keeps that kind `working` while it waits.
///
/// An agent its account's usage limit stopped asks for no approval: it is the
/// block [`agent_demand`] names, whichever way its agent shows it. A question
/// of the agent's own holds it until it is answered, whether or not a hook or
/// the screen shows the wait (omp's, Codex's beside its work).
pub(crate) fn agent_blocked(agent: &SessionAgentPayload) -> bool {
    (approval_prompt(agent) && !limit_reached(agent))
        || session_wait(agent)
        || native_question(agent)
}

/// Whether the agent stopped because its account used up its usage limit: its
/// hook said the provider refused the turn for it (Claude Code, which goes on
/// showing its prompt box), or its screen stands on the notice its rules name
/// (Codex CLI, which sends no event). A running turn of its hook is past it.
pub(crate) fn limit_reached(agent: &SessionAgentPayload) -> bool {
    use hide_agent_adapter::definition::Asks;
    if reports_nothing(agent) {
        return false;
    }
    let refused = agent
        .hook_refused
        .as_ref()
        .is_some_and(|refused| refused.refusal.kind == RefusalKind::Limit);
    let noticed = stopped_on_screen(agent) == Some(Asks::UsageLimit);
    match hook_turn(agent) {
        Some(HookTurn::Waiting) => false,
        Some(HookTurn::Working) if hook_reports_waits(agent) => false,
        Some(HookTurn::Working) | None => noticed,
        Some(HookTurn::Done | HookTurn::Idle) => refused || noticed,
    }
}

/// What the agent said of the provider's refusal its turn ended on, for one
/// that is not its account's limit: a server that failed past the retries, a
/// login that is gone. The turn did nothing it was asked for past that point,
/// so the row is blocked and says this line, and once that was read it waits
/// on whatever still runs under it (`axes::settle_wait`).
/// None while the screen names the stop itself (a send it refused), which
/// says better what the operator has to do, and once the turn is any other.
pub(crate) fn refused_line(agent: &SessionAgentPayload) -> Option<&str> {
    agent
        .hook_refused
        .as_ref()
        .map(|refused| &refused.refusal)
        .filter(|refusal| {
            refusal.kind == RefusalKind::Error
                && !reports_nothing(agent)
                && stopped_on_screen(agent).is_none()
        })
        .map(|refusal| refusal.line.as_str())
}

/// What stopped the agent, while a screen only a person ends holds it as the
/// approval above: the rule its screen matched names it
/// (`hide_screen_rules::Asks`), and the row says it in place of the label's
/// sentence about the turn before. None while the screen holds nothing, or
/// its hold is not the row's (a running turn's hook, a menu the operator
/// opened).
pub(crate) fn screen_asks(
    agent: &SessionAgentPayload,
) -> Option<hide_agent_adapter::definition::Asks> {
    if limit_reached(agent) {
        return Some(hide_agent_adapter::definition::Asks::UsageLimit);
    }
    stopped_on_screen(agent).filter(|_| approval_prompt(agent))
}

/// The stop the agent's screen shows by name: the rule it matched reads it
/// blocked and says what it asks of a person. A permission dialog of a
/// running turn names nothing.
fn stopped_on_screen(agent: &SessionAgentPayload) -> Option<hide_agent_adapter::definition::Asks> {
    agent.screen_asks.filter(|_| screen(agent).blocked())
}

/// A permission prompt or dialog holds the pane: the hook's `waiting` turn,
/// or the engine's blocked prompt. A hook whose dialect reports waits says
/// whether its running turn waits, so while it reports the turn working the
/// engine's blocked prompt is not the answer; any other hook's working turn
/// says nothing of a wait (agy's working turn while its question or
/// permission is on the screen), so the screen says it. Once a hook reported
/// the turn ended, what the screen shows next is no part of a turn any hook
/// reports: a menu the agent opens on its own then asks, such as the one
/// Codex opens after a turn when its account nears its usage limit
/// (with-hide/hide#3346), while one the operator opened with their own keys
/// since the agent came to rest, such as `/model`, does not
/// (`keyed_at_rest`, operator decision 2026-12-02); and a question or plan
/// approval of the agent's own the session read holds on that screen stays
/// the session's. A stopped turn with proven background work outranks an
/// inferred blocker from a screen fallback rule.
fn approval_prompt(agent: &SessionAgentPayload) -> bool {
    if reports_nothing(agent) {
        return false;
    }
    let screen_prompt = || screen(agent).blocked() && !background_beats_inference(agent);
    match hook_turn(agent) {
        Some(HookTurn::Waiting) => true,
        Some(HookTurn::Working) if hook_reports_waits(agent) => false,
        Some(HookTurn::Done | HookTurn::Idle) if hook_reports_waits(agent) => {
            screen_prompt()
                && !agent.keyed_at_rest
                && !native_question(agent)
                && !session_wait(agent)
        }
        _ => screen_prompt(),
    }
}

/// Whether what holds the pane is a menu or a panel that opened after the
/// agent's turn finished, such as Codex's offer of another model near its
/// usage limit or agy's survey: it asks the operator as any prompt does
/// ([`approval_prompt`]) and is no part of that turn, whose answer is
/// already given. The hook says the turn finished; where it reported none, as
/// after a restart, the session read made under the screen's own state does.
/// The agent's own question or plan approval is its turn's, whatever reported
/// the end.
pub(crate) fn menu_after_turn(agent: &SessionAgentPayload) -> bool {
    let finished = match hook_turn(agent) {
        Some(HookTurn::Done) => true,
        Some(HookTurn::Waiting) => agent.hook.over_rest && agent.hook.under == Some(HookTurn::Done),
        Some(HookTurn::Working | HookTurn::Idle) => false,
        None => record(agent).is_some_and(|record| {
            record.seq.is_some()
                && record.seq == agent.state_change_seq
                && record.ended == Some(hide_session::turns::TurnEnded::Completed)
        }),
    };
    finished
        && approval_prompt(agent)
        && !limit_reached(agent)
        && !native_question(agent)
        && !session_wait(agent)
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
        && record(agent).is_some_and(|record| record.awaiting_operator)
        && !question_settled(agent)
        && (agent_activity(agent) != AgentActivity::Working
            || agent
                .agent
                .as_deref()
                .and_then(hide_session::Agent::from_kind)
                .is_some_and(hide_session::Agent::waits_while_working))
}

/// Whether what the session read holds open is a question the agent's screen
/// settled ([`Hook::question_settled`]): the file goes on holding it, and it
/// asks no one any more.
fn question_settled(agent: &SessionAgentPayload) -> bool {
    agent.hook.question_settled
        && agent
            .facts
            .as_ref()
            .and_then(|facts| facts.user_turn.as_ref())
            .is_some_and(|turn| turn.kind == hide_session::turns::UserTurnKind::Question)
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
/// of that state and the call's end reach the core. A question the agent's
/// screen settled is none, though the session file still holds it open.
pub(crate) fn native_user_turn(
    agent: &SessionAgentPayload,
) -> Option<hide_session::turns::UserTurnFact> {
    recorded_ask(agent).cloned().or_else(|| {
        agent
            .hook
            .question
            .then_some(hide_session::turns::UserTurnFact {
                kind: hide_session::turns::UserTurnKind::Question,
                content: None,
            })
    })
}

/// The question or plan the session read holds open for the operator, unless
/// the agent's screen settled it.
fn recorded_ask(agent: &SessionAgentPayload) -> Option<&hide_session::turns::UserTurnFact> {
    agent
        .facts
        .as_ref()
        .and_then(|facts| facts.user_turn.as_ref())
        .filter(|_| !question_settled(agent))
}

/// The demand axis. A block outranks a question and a question an approval,
/// so the worse thing waiting is the one the row names. The label's block or
/// question is the last turn's end, which a turn that works again is past. A
/// used-up usage limit is a block no label has to read: a reset or another
/// account ends it. So is any other refusal of the provider's the turn ended
/// on ([`refused_line`]).
pub(crate) fn agent_demand(agent: &SessionAgentPayload) -> AgentDemand {
    let label = agent
        .label
        .as_ref()
        .filter(|_| agent_activity(agent) != AgentActivity::Working);
    if reports_nothing(agent) {
        AgentDemand::None
    } else if limit_reached(agent)
        || refused_line(agent).is_some()
        || label.is_some_and(|label| label.blocked)
    {
        AgentDemand::Error
    } else if native_question(agent) || label.is_some_and(|label| label.question) {
        AgentDemand::Question
    } else if agent_blocked(agent) {
        AgentDemand::Approval
    } else {
        AgentDemand::None
    }
}

/// Whether the materials show a finished turn the core may not have seen
/// run: its hook saying the turn ended, or, without a hook's turn, the
/// engine's `done`, or its `idle` with the completion it keeps
/// (`completion_seq`) after its tab-scoped seen turned `done` into `idle`. A
/// ready pane shows none. The engine's tab-scoped seen value never decides
/// Hide's pane-level read axis.
fn completion_shown(agent: &SessionAgentPayload) -> bool {
    if reports_nothing(agent) {
        return false;
    }
    if let Some(turn) = hook_turn(agent) {
        return turn == HookTurn::Done;
    }
    let screen = screen(agent);
    screen.named() == Some("done")
        || (screen.named() == Some("idle") && agent.completion_seq.is_some())
}

/// How many background tasks that are not subagents the row still waits on:
/// the more of what the agent's own list at the turn's end named and what
/// the session read proves. A stopped Claude Code turn's running subagent is
/// one it launched in the background, so the session proves it as a task
/// too, and it is counted once, as a subagent; the read's two counts are the
/// same read's. The list comes with the stop, before any read of it, so a
/// task the agent ran shows as a wait the moment it rests; it ends with the
/// next end's list, or when the read proves the work died with its process
/// (`wake_vanished`).
pub(crate) fn background_left(agent: &SidebarAgentSnapshot) -> u32 {
    background_count(&agent.hook, agent.row_facts.as_ref())
}

fn background_count(hook: &Hook, facts: Option<&RowFacts>) -> u32 {
    let (proven, vanished) = facts.map_or((0, false), |facts| {
        (
            facts
                .record
                .wake_devices
                .saturating_sub(facts.record.wake_subagents),
            facts.record.wake_vanished,
        )
    });
    let listed = if vanished { 0 } else { hook.background };
    proven.max(listed)
}

/// Whether an unfinished turn has its own live background work to wait for.
pub(super) fn background_pending(hook: &Hook, facts: Option<&RowFacts>) -> bool {
    background_count(hook, facts) > 0 && !super::axes::turn_read_finished(facts)
}

/// Whether a stopped turn's background work outranks an inferred blocker.
fn background_beats_inference(agent: &SessionAgentPayload) -> bool {
    if !agent.inferred_blocker {
        return false;
    }
    let stopped = match hook_turn(agent) {
        Some(HookTurn::Done | HookTurn::Idle) => true,
        Some(HookTurn::Working | HookTurn::Waiting) => false,
        None => record(agent).is_some_and(|record| {
            matches!(
                record.ended,
                Some(
                    hide_session::turns::TurnEnded::Completed
                        | hide_session::turns::TurnEnded::Interrupted
                )
            )
        }),
    };
    stopped && background_pending(&agent.hook, agent.facts.as_ref())
}

/// Whether the work the agent waited for died with its process and nothing
/// has begun since (B16), as the session's last read says.
pub(crate) fn work_vanished(facts: &crate::request_view::RowFacts) -> bool {
    facts.record.wake_vanished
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
    /// A permission prompt or dialog holds the pane (`approval_prompt`), or
    /// a window of the operator's covers its composer (`operators_window`).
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
    /// The agent's hook tells when something covers its prompt
    /// (`Hook::tells_cover`), which a bell asks of an agent whose screen
    /// cannot show it (`doorbell::rings`).
    pub tells_cover: bool,
}

pub(crate) fn turn_projection(agent: &SessionAgentPayload) -> TurnProjection {
    let activity = agent_activity(agent);
    TurnProjection {
        activity,
        prompt: approval_prompt(agent) || operators_window(agent),
        operator_wait: native_question(agent) || session_wait(agent),
        reported: !reports_nothing(agent) && hook_turn(agent).is_some(),
        interrupted: activity == AgentActivity::Stopped && turn_interrupted(agent),
        tells_cover: agent.hook.tells_cover,
    }
}

/// Whether the agent's last turn ended interrupted: its hook's `idle` (a
/// prompt it waits at without having finished a turn), or, for an agent
/// whose hook reported no turn, its session record's interrupted end.
fn turn_interrupted(agent: &SessionAgentPayload) -> bool {
    match hook_turn(agent) {
        Some(HookTurn::Idle) => true,
        Some(_) => false,
        None => record(agent).is_some_and(|record| {
            record.ended == Some(hide_session::turns::TurnEnded::Interrupted)
        }),
    }
}

/// The activity axis: the hook's turn first, then the engine's `agent_status`. A
/// state the engine does not name is reported as unknown rather than folded into
/// idle (engineering rule 4). A turn that just ended whose session read has
/// not landed is not a stop yet, whether the hook or the engine said it
/// ended: whether a background task will wake the agent is not known, and a
/// row announced as finished there is taken back when the read lands (#902).
/// It goes on as it was. A pane whose terminal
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
    if limit_reached(agent) {
        return AgentActivity::Stopped;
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
    let screen = screen(agent);
    if screen.working() {
        AgentActivity::Working
    } else if screen.resting() || background_beats_inference(agent) {
        AgentActivity::Stopped
    } else {
        AgentActivity::Unknown
    }
}

/// Whether the engine ended the agent's turn and its session is not read yet:
/// the row is not yet a stop (#902), so [`agent_activity`] reads it working
/// when no hook turn speaks, though the turn on the engine is over.
fn turn_end_read_owed(agent: &SessionAgentPayload) -> bool {
    screen(agent).resting() && record(agent).is_some_and(|record| record.end_unread)
}

/// One agent's turn as this module makes it: what the screens draw, and the
/// projection the core's delivery reads under the engine state it was made
/// for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AgentTurn {
    pub shown: AgentTurnSnapshot,
    pub projection: TurnProjection,
    /// When the turn last rested, in epoch ms, while it rests: the pass that
    /// saw it end, or the first pass that saw the pane at rest.
    pub rested_at_unix_ms: Option<u64>,
    /// The last time the agent took input and set to work, in epoch ms: a
    /// turn's start, or the turn going on after the operator answered its
    /// ask or after its wait. Input typed before it was taken; only the
    /// letter doorbell's draft clock reads it, and no screen shows it.
    pub took_input_at_unix_ms: Option<u64>,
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
    let ended = (phase == TurnPhase::Resting)
        .then(|| ended(agent, &projection))
        .flatten();
    AgentTurn {
        shown: AgentTurnSnapshot {
            phase,
            asks,
            waits_on: None,
            started_at_unix_ms: started(agent, kept, phase),
            rested_start_unix_ms: rested_start(kept, phase, session_request(agent)),
            ended,
            left: WorkLeft::default(),
            number: 0,
            since_unix_ms: 0,
        },
        projection,
        rested_at_unix_ms: None,
        took_input_at_unix_ms: None,
    }
}

/// When a turn that runs began. None at rest.
fn started(agent: &SessionAgentPayload, kept: Kept, phase: TurnPhase) -> Option<u64> {
    match kept {
        Kept::Resting { .. } => None,
        Kept::Unseen if phase == TurnPhase::Resting => None,
        _ => turn_start(agent, kept),
    }
}

/// The start of the last turn, for an agent at rest, the one time a resting
/// row counts from on every screen and for every agent: the session's request
/// that began it, else, while no read made after the turn began has landed,
/// the pass the core saw it begin.
fn rested_start(kept: Kept, phase: TurnPhase, request: Option<NativeRequest>) -> Option<u64> {
    let request = request.map(|request| request.at);
    match kept {
        Kept::Resting {
            before: Some(Some(at)),
            ..
        } => request.or(Some(at)),
        // A turn the core did not see begin: the session's request is the
        // best word of its start there is.
        Kept::Resting { .. } => request,
        Kept::Unseen if phase == TurnPhase::Resting => request,
        _ => None,
    }
}

/// The start of the turn `kept` follows, the one running or the one the
/// agent rested from: the pass the core saw turn it working, else, for a
/// turn the core did not see begin, the session's own latest request, which
/// is the best word of its start there is. None when no turn ran.
fn turn_start(agent: &SessionAgentPayload, kept: Kept) -> Option<u64> {
    match kept {
        Kept::Seen { at, .. }
        | Kept::Resting {
            before: Some(Some(at)),
            ..
        } => Some(at),
        Kept::Unseen
        | Kept::Resting {
            before: Some(None), ..
        } => session_request_at(agent),
        Kept::Resting { before: None, .. } => None,
    }
}

/// The session's latest request, the operator's or another agent's, as its
/// read recorded it.
fn session_request_at(agent: &SessionAgentPayload) -> Option<u64> {
    session_request(agent).map(|request| request.at)
}

/// Evidence from one request in this session. Its record offset distinguishes
/// a newer request from a time correction to the same one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub(crate) struct NativeRequest {
    at: u64,
    offset: Option<u64>,
}

impl NativeRequest {
    fn order(self, previous: Self) -> std::cmp::Ordering {
        match (self.offset, previous.offset) {
            (Some(current), Some(previous)) => current.cmp(&previous),
            _ => self.at.cmp(&previous.at),
        }
    }
}

fn session_request(agent: &SessionAgentPayload) -> Option<NativeRequest> {
    agent
        .facts
        .iter()
        .flat_map(|facts| {
            facts
                .operator_request
                .iter()
                .chain(facts.other_request.iter())
        })
        .filter(|request| request.at_unix_ms > 0)
        .map(|request| NativeRequest {
            at: request.at_unix_ms,
            offset: request.offset,
        })
        .max_by(|left, right| left.order(*right))
}

/// Whether the row's work has not finished: its turn works, or rests
/// waiting on work it started (its background tasks, subagents, children
/// or a reply), or its pull request's checks still run. Every count of a
/// row's unfinished descendants reads this, on rows whose wait is settled
/// (`settle`).
pub(crate) fn unfinished(row: &SidebarAgentSnapshot) -> bool {
    matches!(row.turn.phase, TurnPhase::Working | TurnPhase::Waiting)
        || row.wait == Some(AgentWait::Checks)
}

/// The state the row's turn stands in (`AgentTurnSnapshot::since_unix_ms`):
/// what a reader that keeps something of a state names it by. None on a row
/// no core laid a turn on, such as one a test makes by hand.
pub(crate) fn stands_since(row: &SidebarAgentSnapshot) -> Option<u64> {
    Some(row.turn.since_unix_ms).filter(|since| *since != 0)
}

/// The time a row counts from: the running turn's start, else, at rest,
/// the start of the last turn (`rested_start`). Every screen's row time
/// reads this, and the phone reads the same two fields of the turn; a
/// letter's draft clock reads it too, as the turn that took the input typed
/// before it (`ProjectedTurn::started_at_unix_ms`).
pub(crate) fn row_time(turn: &AgentTurnSnapshot) -> Option<u64> {
    turn.started_at_unix_ms.or(turn.rested_start_unix_ms)
}

/// Where the agent's own turn stands, before what it waits on is known.
fn own_phase(
    agent: &SessionAgentPayload,
    projection: &TurnProjection,
) -> (TurnPhase, Option<TurnAsk>) {
    // The notice of a used-up limit holds the pane as a prompt does, and
    // asks nothing: the turn is over. So does a window of the operator's.
    if projection.prompt && !limit_reached(agent) && !operators_window(agent) {
        return (TurnPhase::Asking, Some(TurnAsk::Permission));
    }
    if projection.operator_wait {
        return (TurnPhase::Asking, Some(TurnAsk::Question));
    }
    let phase = match projection.activity {
        // The row stays working until the ended turn's session is read
        // (#902), but the turn on the engine is over: a prompt that lands
        // first starts its own.
        AgentActivity::Working if hook_turn(agent).is_none() && turn_end_read_owed(agent) => {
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
/// read as `idle`). Only the hook's own finished turn outranks it. A turn
/// ended done only where the materials show it finished
/// (`completion_shown`); none where they show no completion, or the agent
/// reports nothing.
fn ended(agent: &SessionAgentPayload, projection: &TurnProjection) -> Option<TurnEnd> {
    let unanswered = record(agent).and_then(|record| record.ended)
        == Some(hide_session::turns::TurnEnded::Unanswered);
    if reports_nothing(agent) {
        None
    } else if unanswered && hook_turn(agent).is_none_or(|turn| turn != HookTurn::Done) {
        Some(TurnEnd::NeverRan)
    } else if projection.interrupted {
        Some(TurnEnd::Interrupted)
    } else if completion_shown(agent) {
        Some(TurnEnd::Done)
    } else {
        // A ready pane, or a stop the screen shows no completion of.
        None
    }
}

/// The second step, where the row has its lineage: what a resting turn
/// waits on (the row's settled wait: its background tasks, its children,
/// its subagents or a reply) and the work it left. Called last whenever the
/// row's axes are derived again (`derive_from_axes`), so it reads the wait
/// the row settled.
pub(crate) fn settle(row: &mut SidebarAgentSnapshot) {
    row.turn.left = WorkLeft {
        background: background_left(row),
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
        // A turn that waits on work it started is the turn the agent rested
        // from, and counts from its start on every screen; at rest it has none.
        row.turn.started_at_unix_ms = waits_on.and(
            row.turn
                .started_at_unix_ms
                .or(row.turn.rested_start_unix_ms),
        );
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

/// What an agent asks the operator, by every name its materials give it: the
/// wait its hook opened, the question or plan its session record holds, and
/// the engine state its screen showed it in. The hook's is the surest and the
/// screen's the least, since a dialog still open can leave the screen and
/// come back.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Asking {
    hook: Option<u64>,
    record: Option<u64>,
    screen: Option<u64>,
}

impl Asking {
    fn of(agent: &SessionAgentPayload) -> Self {
        use std::hash::{DefaultHasher, Hash, Hasher};
        Self {
            hook: (hook_turn(agent) == Some(HookTurn::Waiting)).then_some(agent.hook.asks),
            record: recorded_ask(agent).map(|turn| {
                let mut hasher = DefaultHasher::new();
                (turn.kind == hide_session::turns::UserTurnKind::Question).hash(&mut hasher);
                turn.content
                    .as_ref()
                    .map(|asked| asked.text())
                    .hash(&mut hasher);
                hasher.finish()
            }),
            screen: screen(agent)
                .blocked()
                .then_some(agent.state_change_seq)
                .flatten(),
        }
    }

    /// Whether `now` is this ask still: by the surest name both have, and with
    /// none in common only while the agent has asked without a break
    /// (`unbroken`), which the screen's own name needs too.
    fn is(self, now: Self, unbroken: bool) -> bool {
        let same = |before: Option<u64>, now: Option<u64>| Some(before? == now?);
        same(self.hook, now.hook)
            .or(same(self.record, now.record))
            .or(same(self.screen, now.screen).map(|same| same && unbroken))
            .unwrap_or(unbroken)
    }

    /// The same ask, with the names `now` gives it.
    fn also(self, now: Self) -> Self {
        Self {
            hook: now.hook.or(self.hook),
            record: now.record.or(self.record),
            screen: now.screen.or(self.screen),
        }
    }
}

/// Whether the engine reads an agent at rest again after it left the rest
/// `before`, each by the engine's count of the screen's states. A finished
/// turn marked seen (`done` to `idle`) is the same rest.
fn rested_anew(before: &(Screen, Option<u64>), now: &(Screen, Option<u64>)) -> bool {
    let seen = before.0.named() == Some("done") && now.0.named() == Some("idle");
    before.0.resting() && now.0.resting() && before.1 != now.1 && !seen
}

/// The turn's phase as its state is told apart: a rest that waits on work the
/// turn started is a rest (`settle`).
fn standing(phase: TurnPhase) -> TurnPhase {
    if phase == TurnPhase::Waiting {
        TurnPhase::Resting
    } else {
        phase
    }
}

impl Pane {
    /// Moves the state the agent stands in (`AgentTurnSnapshot::since_unix_ms`)
    /// after a pass that read `phase`; `ran` says a turn ran wholly between
    /// this pass and the one before, and `worked` that the agent worked since,
    /// which at a pane's first reading is no turn between two rests.
    fn stand(
        &mut self,
        agent: &SessionAgentPayload,
        phase: TurnPhase,
        (ran, worked): (bool, bool),
        now: u64,
    ) {
        let phase = standing(phase);
        if phase == TurnPhase::Unknown {
            return;
        }
        // A question the screen does not show (Grok's, omp's) stands in the
        // session alone, which is read after the first passes: what they show
        // in its place says nothing of it. The read landing or failing, no
        // session to read, or the agent seen to go on ends that.
        if let Some(ask) = &mut self.kept_ask {
            let unread = phase != TurnPhase::Asking && agent.session_unread;
            if unread && *ask.shows.get_or_insert(phase) == phase {
                return;
            }
            self.kept_ask = None;
        }
        // A question the record no longer holds was answered: the same words
        // asked again are another.
        if phase != TurnPhase::Asking
            && recorded_ask(agent).is_none()
            && let Some((asked, _)) = self.asked.as_mut()
        {
            asked.record = None;
        }
        // The first reading of a pane listed before its screen was read finds
        // the agent where it stood: at rest, unless its hook says it worked
        // meanwhile, it did nothing since.
        let first_read = self.known == TurnPhase::Unknown && phase == TurnPhase::Resting && !worked;
        let moved = (self.known != phase && !first_read) || ran;
        if phase == TurnPhase::Asking {
            let now_asked = Asking::of(agent);
            match self.asked {
                Some((asked, since)) if asked.is(now_asked, !moved) => {
                    self.since = since;
                    self.asked = Some((asked.also(now_asked), since));
                }
                None if !moved => self.asked = Some((now_asked, self.since)),
                _ => {
                    self.newer(now);
                    self.asked = Some((now_asked, self.since));
                }
            }
        } else if moved {
            self.newer(now);
        }
        self.known = phase;
    }

    fn newer(&mut self, now: u64) {
        self.newest = next_number(self.newest, now);
        self.since = self.newest;
    }
}

/// Each pane's turn, kept only for the panes the last pass listed.
#[derive(Debug, Default)]
pub(crate) struct Turns {
    panes: HashMap<String, Pane>,
}

/// The part of a delegated session's turn its registration keeps across
/// restarts. The number identifies it. The times help attribute a report.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct TurnCheckpoint {
    pub number: u64,
    pub started_at: Option<u64>,
    /// The request the native read confirmed for this turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) request: Option<NativeRequest>,
    /// The last known request while the current turn's request is unread.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) previous_request: Option<NativeRequest>,
    /// The previous rest bounds which reports a delayed request might own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) previous_rest: Option<u64>,
    /// The report seen when this end began waiting for its native request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) report_at_rest: Option<u64>,
    pub rested_at: Option<u64>,
    pub waiting: bool,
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
    /// Hide typed the operator's words into the pane and no turn has taken
    /// them yet (`Turns::typing`): the next turn is theirs.
    typed: bool,
    /// The turn's number (`AgentTurnSnapshot::number`).
    number: u64,
    /// The start the core observed, used until the request is confirmed.
    word_since: Option<u64>,
    request: Option<NativeRequest>,
    previous_request: Option<NativeRequest>,
    previous_rest: Option<u64>,
    /// Session reads alone cannot replace the turn restored after a gap.
    restoring: bool,
    /// A saved wait still applies until the pane is read again.
    restored_wait: bool,
    /// When the agent last took input and set to work
    /// (`AgentTurn::took_input_at_unix_ms`).
    took_input_at: Option<u64>,
    /// The last phase a pass read other than unknown: a turn that goes from
    /// working to unknown and back took no input in between.
    known: TurnPhase,
    /// The state the agent stands in (`AgentTurnSnapshot::since_unix_ms`) and
    /// the newest one the pane had, which an ask that comes back is older than.
    since: u64,
    newest: u64,
    /// The last ask, and the state it stood in.
    asked: Option<(Asking, u64)>,
    /// How often the hook had said the agent set to work
    /// (`Hook::began`) as of the last pass.
    hook_began: u64,
    /// What the engine read of the screen as of the last pass, and its count
    /// of the screen's states then.
    last_screen: (Screen, Option<u64>),
    /// An ask kept from before a start of the core or of the pane's engine,
    /// while nothing proves it over (`Pane::stand`).
    kept_ask: Option<KeptAsk>,
}

/// An ask the label record kept, while its session is still to be read
/// (`SessionAgentPayload::session_unread`) and the agent is not seen to go on.
#[derive(Clone, Copy, Debug, Default)]
struct KeptAsk {
    /// What the pane shows in its place meanwhile.
    shows: Option<TurnPhase>,
}

/// A turn number after `last` for a turn that began at `now_unix_ms`: the
/// core's clock, moved past `last` when the clock did not advance, so no two
/// turns of a pane, in this core's life or another's, share one.
fn next_number(last: u64, now_unix_ms: u64) -> u64 {
    now_unix_ms.max(last.saturating_add(1))
}

/// The agent and the session a turn belongs to: another one in the same pane
/// never takes its turn.
#[derive(Debug, Eq, PartialEq)]
struct Who {
    agent: Option<String>,
    session: Option<String>,
    lineage: Option<String>,
}

impl Who {
    fn of(agent: &SessionAgentPayload) -> Self {
        Self {
            agent: agent.agent.clone(),
            session: agent
                .agent_session
                .as_ref()
                .map(|session| session.value.clone()),
            lineage: agent.lineage_session.clone(),
        }
    }

    /// Whether `next` is still this agent and session. A session named
    /// where none was is this one's first: an agent such as Codex names its
    /// session only once its first turn is under way, and that turn is the
    /// one already kept.
    fn goes_on_as(&self, next: &Self) -> bool {
        self.agent == next.agent
            && match (&self.lineage, &next.lineage) {
                (Some(before), Some(after)) => before == after,
                _ => {
                    self.session.is_none() || next.session.is_none() || self.session == next.session
                }
            }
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

/// What says a new turn began: Hide typed the operator's words and no turn
/// has taken them yet (`Turns::typing`), or the session's latest request, the
/// operator's or a letter's, as its read recorded it. A wake the agent's
/// runtime makes (a background task's notice, a subagent's result) is
/// neither: the turn that waited on it goes on.
#[derive(Clone, Copy)]
struct Asked {
    typed: bool,
    request_at: Option<u64>,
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
    /// The moment of `agent`'s own `phase`. A panel over a rested agent asks
    /// the operator while the turn stays over.
    fn of(agent: &SessionAgentPayload, phase: TurnPhase) -> Self {
        match phase {
            TurnPhase::Asking if agent.hook.over_rest => Self::Resting,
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
                    before: Some(_),
                    ..
                }
            );
        let began = matches!(self, Self::Resting { .. })
            && !matches!(next, Self::Resting { .. })
            && !resumed;
        // A turn that ran wholly between two passes: the session recorded a
        // request after the agent rested, and it rests again.
        if let (Self::Resting { since, .. }, Self::Resting { .. }) = (self, next)
            && let Some(at) = asked.request_at.filter(|at| *at > since)
        {
            return (
                Self::Resting {
                    before: Some(Some(at)),
                    since: now_unix_ms,
                },
                true,
            );
        }
        match next {
            Self::Seen {
                rested: Some(rested),
                ..
            } => match asked.request_at.filter(|at| *at > rested) {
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
    /// published), whose turn goes on when it works again. `keyed` says when
    /// a kept pane last took input the operator typed, which lays
    /// `SessionAgentPayload::keyed_at_rest`. Call it after the hook facts
    /// and the labels are laid, since the turn reads both.
    #[allow(clippy::too_many_arguments)] // pane keys, inputs and saved turns have separate owners
    pub(crate) fn lay(
        &mut self,
        payload: &mut SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
        waited: impl Fn(&str) -> bool,
        keyed: impl Fn(&str) -> u64,
        restore: impl Fn(&str, &SessionAgentPayload) -> Option<TurnCheckpoint>,
        now_unix_ms: u64,
    ) {
        let mut listed = HashSet::new();
        for agent in &mut payload.agents {
            let Some(pane) = agent.pane_id.as_deref().or(agent.id.as_deref()) else {
                continue;
            };
            let pane = key(pane);
            let who = Who::of(agent);
            // Another agent or session in the pane is a pane seen anew: where
            // the one before it stood is not where it stands.
            let mut before = None;
            if self
                .panes
                .get(&pane)
                .is_some_and(|kept| !kept.who.goes_on_as(&who))
            {
                before = self.panes.remove(&pane);
            }
            let replaced = before.is_some();
            // Some engines name the session after the first pane pass.
            // Pick up its saved turn when that identity first becomes known.
            let saved = if self
                .panes
                .get(&pane)
                .is_none_or(|kept| kept.who.lineage.is_none() && who.lineage.is_some())
            {
                restore(&pane, agent)
            } else {
                None
            };
            if saved.is_some() {
                before = self.panes.remove(&pane).or(before);
            }
            if let Some(kept) = self.panes.get_mut(&pane) {
                forget_end_read_before(agent, kept.began);
                let mut who = Who::of(agent);
                who.session = who.session.or_else(|| kept.who.session.take());
                who.lineage = who.lineage.or_else(|| kept.who.lineage.take());
                kept.who = who;
            }
            agent.keyed_at_rest = self.panes.get(&pane).is_some_and(
                |kept| matches!(kept.kept, Kept::Resting { since, .. } if keyed(&pane) >= since),
            );
            let mut turn = make(agent, Kept::Unseen);
            let mut first = false;
            // The label record of a pane outlives its agent, so its date is of
            // where this one stands only while it says where that is.
            let stood_since = agent.changed_at_unix_ms.filter(|_| agent.stood.is_some());
            let kept = self.panes.entry(pane.clone()).or_insert_with(|| {
                first = saved.is_none();
                let kept = match saved {
                    Some(saved) => match saved.rested_at {
                        Some(since) => Kept::Resting {
                            before: Some(saved.started_at),
                            since,
                        },
                        None => saved
                            .started_at
                            .map_or(Kept::Unseen, |at| Kept::Seen { at, rested: None }),
                    },
                    None => Kept::first(Moment::of(agent, turn.shown.phase), now_unix_ms),
                };
                Pane {
                    who,
                    kept,
                    began: (first && kept == Kept::Unseen)
                        .then_some(agent.state_change_seq)
                        .flatten(),
                    screen: None,
                    typed: false,
                    number: saved.map_or(now_unix_ms, |saved| saved.number),
                    word_since: saved.and_then(|saved| saved.started_at),
                    request: saved.and_then(|saved| saved.request),
                    previous_request: saved.and_then(|saved| saved.previous_request),
                    previous_rest: saved.and_then(|saved| saved.previous_rest),
                    restoring: saved.is_some(),
                    restored_wait: saved.is_some_and(|saved| saved.waiting),
                    took_input_at: None,
                    // The label record keeps where the pane stood and since
                    // when across a start of the core and a device's link.
                    known: before
                        .as_ref()
                        .map(|before| before.known)
                        .or(agent.stood)
                        .unwrap_or(standing(turn.shown.phase)),
                    since: before
                        .as_ref()
                        .map(|before| before.since)
                        .or(stood_since)
                        .unwrap_or(now_unix_ms),
                    newest: before
                        .as_ref()
                        .map(|before| before.newest)
                        .or(stood_since)
                        .unwrap_or(now_unix_ms),
                    asked: None,
                    hook_began: agent.hook.began,
                    last_screen: (screen(agent).clone(), agent.state_change_seq),
                    kept_ask: (before.is_none() && agent.stood == Some(TurnPhase::Asking))
                        .then(KeptAsk::default),
                }
            });
            if !first {
                take_screen(kept, agent, &mut turn);
            }
            // The hook says the agent worked and rested again since the last
            // pass, which no pass saw; of an agent with no word of a hook the
            // screen says so, by a rest that is not the one before it.
            let shows = (screen(agent).clone(), agent.state_change_seq);
            let worked = match hook_turn(agent) {
                Some(_) => agent.hook.began != kept.hook_began,
                // The rests a restored pane reports are the saved turn's.
                None => !kept.restoring && rested_anew(&kept.last_screen, &shows),
            };
            let ran_between = worked
                && turn.shown.phase == TurnPhase::Resting
                && matches!(kept.kept, Kept::Resting { .. });
            kept.hook_began = agent.hook.began;
            kept.last_screen = shows;
            let mut ran = ran_between || replaced;
            let read = read_seq(agent);
            let fresh = turn.shown.phase != TurnPhase::Unknown && read == agent.state_change_seq;
            let native = session_request(agent);
            if !first {
                let request = native.filter(|request| {
                    !kept.restoring
                        && kept
                            .request
                            .or(kept.previous_request)
                            .is_none_or(|previous| request.order(previous).is_gt())
                });
                let asked = Asked {
                    typed: kept.typed,
                    request_at: request.map(|request| request.at),
                };
                // An unreadable pass proves no new work. In particular a
                // pane restored at rest can first be listed as unknown.
                let moment = Moment::of(agent, turn.shown.phase);
                let before = kept.kept;
                let (next, began) = if turn.shown.phase == TurnPhase::Unknown {
                    (kept.kept, false)
                } else {
                    let waited = kept.restored_wait || waited(&pane);
                    if ran_between {
                        let (worked, began) =
                            kept.kept.step(Moment::Working, now_unix_ms, waited, asked);
                        let (rests, _) = worked.step(moment, now_unix_ms, false, asked);
                        (rests, began)
                    } else {
                        kept.kept.step(moment, now_unix_ms, waited, asked)
                    }
                };
                kept.kept = next;
                if turn.shown.phase != TurnPhase::Unknown {
                    kept.restored_wait = false;
                }
                // A new turn found at rest again ran between two passes.
                ran |= began && matches!(next, Kept::Resting { .. });
                if began {
                    kept.began = agent.state_change_seq;
                    kept.number = next_number(kept.number, now_unix_ms);
                    kept.previous_request = kept.request.or(kept.previous_request);
                    kept.previous_rest = match before {
                        Kept::Resting { since, .. } => Some(since),
                        Kept::Seen { rested, .. } => rested,
                        Kept::Unseen => None,
                    };
                    kept.word_since = match next {
                        Kept::Seen { at, .. } => Some(at),
                        Kept::Resting {
                            before: Some(at), ..
                        } => at,
                        _ => None,
                    };
                    kept.request = request.filter(|request| Some(request.at) == kept.word_since);
                    kept.took_input_at = Some(now_unix_ms);
                }
                kept.restoring &= !began;
                // The agent set to work after an answer, a wait or a rest:
                // what was typed before it was taken.
                let known = kept
                    .kept_ask
                    .and_then(|ask| ask.shows)
                    .unwrap_or(kept.known);
                if turn.shown.phase == TurnPhase::Working && known != TurnPhase::Working {
                    kept.took_input_at = Some(now_unix_ms);
                }
            }
            if worked || ran {
                kept.kept_ask = None;
            }
            kept.stand(agent, turn.shown.phase, (ran, worked), now_unix_ms);
            turn.shown.ended = (turn.shown.phase == TurnPhase::Resting)
                .then(|| ended(agent, &turn.projection))
                .flatten();
            turn.shown.started_at_unix_ms = started(agent, kept.kept, turn.shown.phase);
            let after_begin = native.filter(|_| {
                kept.began
                    .is_none_or(|began| read.is_some_and(|read| read > began))
            });
            let at_rest = match kept.kept {
                Kept::Resting {
                    before: Some(Some(_)),
                    ..
                } => after_begin,
                _ => native,
            };
            turn.shown.rested_start_unix_ms = rested_start(kept.kept, turn.shown.phase, at_rest);
            if turn.shown.phase != TurnPhase::Unknown
                && (!kept.restoring || fresh)
                && let Some(request) = after_begin
                && kept.request.map_or_else(
                    || {
                        kept.previous_request
                            .is_none_or(|old| request.order(old).is_gt())
                    },
                    |current| request.order(current).is_eq(),
                )
            {
                kept.request = Some(request);
            }
            if kept.word_since.is_none() {
                kept.word_since = turn_start(agent, kept.kept)
                    .or(turn.shown.rested_start_unix_ms)
                    .or_else(|| (turn.shown.phase == TurnPhase::Working).then_some(now_unix_ms));
            }
            turn.shown.number = kept.number;
            turn.shown.since_unix_ms = kept.since;
            turn.took_input_at_unix_ms = kept.took_input_at;
            turn.rested_at_unix_ms = match kept.kept {
                Kept::Resting { since, .. } => Some(since),
                _ => None,
            };
            // The first pass that does not read the agent at rest after the
            // typing is the turn the words began.
            if matches!(turn.shown.phase, TurnPhase::Working | TurnPhase::Asking) {
                kept.typed = false;
            }
            // The row says since when it stands so by the turn's own word.
            if agent.changed_at_unix_ms.is_some() {
                agent.changed_at_unix_ms = Some(kept.since);
            }
            agent.turn = Some(turn);
            listed.insert(pane);
        }
        self.panes
            .retain(|pane, _| !owns(pane) || listed.contains(pane));
    }

    pub(crate) fn checkpoint(&self, row: &SidebarAgentSnapshot) -> Option<TurnCheckpoint> {
        let pane = self.panes.get(&row.pane_id)?;
        (pane.number == row.turn.number).then_some(TurnCheckpoint {
            number: pane.number,
            started_at: pane.request.map(|request| request.at).or(pane.word_since),
            request: pane.request,
            previous_request: pane.previous_request.filter(|_| pane.request.is_none()),
            previous_rest: pane.previous_rest,
            report_at_rest: None,
            rested_at: match pane.kept {
                Kept::Resting { since, .. } => Some(since),
                _ => None,
            },
            waiting: pane.restored_wait || row.turn.phase == TurnPhase::Waiting,
        })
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

    /// Hide is about to type the operator's words into `pane`: the next
    /// turn the pane begins is theirs. Called before the write, so the turn
    /// can never begin before the core knows.
    pub(crate) fn typing(&mut self, pane: &str) {
        if let Some(kept) = self.panes.get_mut(pane) {
            kept.typed = true;
        }
    }

    /// The last write of the operator's words into `pane` typed nothing: the
    /// next turn is not theirs for it.
    pub(crate) fn untyped(&mut self, pane: &str) {
        if let Some(kept) = self.panes.get_mut(pane) {
            kept.typed = false;
        }
    }
}

/// A session read made under the engine state the pane's turn `began` in,
/// or an earlier one, may hold the turn before it: what it says of how the
/// last turn ended is not this turn's, so the turn is made without it.
fn forget_end_read_before(agent: &mut SessionAgentPayload, began: Option<u64>) {
    let Some(record) = agent.facts.as_mut().map(|facts| &mut facts.record) else {
        return;
    };
    if record.ended.is_some()
        && began.is_some_and(|began| record.seq.is_none_or(|read| read <= began))
    {
        record.ended = None;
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
    let blocked = screen(agent).blocked();
    let still = match saw {
        ScreenSaw::Rest => !blocked && !screen(agent).working(),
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
            // How it ended is laid with the kept turn (`Turns::lay`).
            turn.shown.phase = TurnPhase::Resting;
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
        payload.agents[0].hook = hook.into();
        payload
    }

    /// The turn laid on the pane's agent by a pass at `now`.
    fn turn(
        starts: &mut Turns,
        mut payload: SessionSnapshotPayload,
        now: u64,
    ) -> AgentTurnSnapshot {
        starts.lay(
            &mut payload,
            str::to_owned,
            |_| true,
            |_| false,
            |_| 0,
            |_, _| None,
            now,
        );
        payload.agents[0].turn.take().expect("a laid turn").shown
    }

    /// The start laid on the pane's agent by a pass at `now`.
    fn laid(starts: &mut Turns, payload: SessionSnapshotPayload, now: u64) -> Option<u64> {
        turn(starts, payload, now).started_at_unix_ms
    }

    /// The pane's whole turn after a pass at `now` over `status`, with the
    /// rest it was last shown in a wait when `waited`.
    fn pass(starts: &mut Turns, status: &str, seq: u64, now: u64, waited: bool) -> AgentTurn {
        let mut payload = payload(status, seq, None);
        starts.lay(
            &mut payload,
            str::to_owned,
            |_| true,
            |_| waited,
            |_| 0,
            |_, _| None,
            now,
        );
        payload.agents[0].turn.take().expect("a laid turn")
    }

    /// A pane whose turn is made anew stands where its label record left it,
    /// since when it did, until it stands elsewhere.
    #[test]
    fn a_turn_made_anew_goes_on_from_where_the_agent_stood() {
        for (status, since) in [("idle", 1_000), ("working", 9_000)] {
            let mut restored = payload(status, 3, None);
            restored.agents[0].stood = Some(TurnPhase::Resting);
            restored.agents[0].changed_at_unix_ms = Some(1_000);
            let shown = turn(&mut Turns::default(), restored, 9_000);
            assert_eq!(shown.since_unix_ms, since, "{status}");
        }
    }

    /// A question of the agent's own that its screen does not show stands over
    /// a start of Hide as the ask it was: the first passes have no read of the
    /// session yet, whatever they show, and the read finds it still open. One
    /// the read finds answered, or an agent that goes on before it, is dated
    /// anew.
    #[test]
    fn a_question_the_screen_does_not_show_is_one_ask_over_a_restart() {
        // Grok's screen reads work while it waits, omp's reads rest.
        let pass = |starts: &mut Turns, status: &str, read: Option<bool>, now: u64| {
            let kind = if status == "working" { "grok" } else { "omp" };
            let mut payload = payload_of(kind, "s", status, 3, None);
            let agent = &mut payload.agents[0];
            agent.stood = Some(TurnPhase::Asking);
            agent.changed_at_unix_ms = Some(1_000);
            agent.session_unread = read.is_none();
            agent.facts = Some(crate::request_view::RowFacts {
                user_turn: (read == Some(true)).then_some(hide_session::turns::UserTurnFact {
                    kind: hide_session::turns::UserTurnKind::Question,
                    content: None,
                }),
                record: Record::read(read.map(|_| 3), None, Vec::new()),
                ..Default::default()
            });
            let shown = turn(starts, payload, now);
            (shown.phase, shown.since_unix_ms)
        };
        for status in ["idle", "working"] {
            let mut starts = Turns::default();
            for now in [9_000, 9_100] {
                assert_eq!(pass(&mut starts, status, None, now).1, 1_000, "{status}");
            }
            assert_eq!(
                pass(&mut starts, status, Some(true), 9_500),
                (TurnPhase::Asking, 1_000),
                "{status}"
            );
        }
        let mut starts = Turns::default();
        pass(&mut starts, "idle", None, 9_000);
        assert_eq!(
            pass(&mut starts, "idle", Some(false), 9_500),
            (TurnPhase::Resting, 9_500),
            "answered while Hide was away"
        );
        // While the read is still to come, `seen` says what shows the agent
        // went on: its screen, its hook, or a rest the engine counts anew.
        for seen in ["screen", "hook", "rest"] {
            let mut starts = Turns::default();
            let unread = |status: &str, seq: u64, began: u64| {
                let mut payload = payload_of("omp", "s", status, seq, None);
                let agent = &mut payload.agents[0];
                agent.stood = Some(TurnPhase::Asking);
                agent.changed_at_unix_ms = Some(1_000);
                agent.session_unread = true;
                if seen == "hook" {
                    agent.hook = Hook::reported(Some(HookTurn::Working), false).counted(began, 0);
                }
                payload
            };
            let first = if seen == "hook" { "working" } else { "idle" };
            let shown = turn(&mut starts, unread(first, 3, 0), 9_000);
            assert_eq!(shown.since_unix_ms, 1_000, "{seen}");
            let (status, seq) = match seen {
                "rest" => ("idle", 5),
                _ => ("working", 3),
            };
            let shown = turn(&mut starts, unread(status, seq, 1), 9_500);
            assert_eq!(shown.since_unix_ms, 9_500, "{seen}");
        }
    }

    /// A new agent is listed before its screen is read. The first reading that
    /// finds it at rest is no rest of its own: the end judged meanwhile is this
    /// one's. An agent first read working or asking came to stand so.
    #[test]
    fn the_first_reading_of_an_agent_at_rest_dates_no_new_rest() {
        for (status, dated) in [
            ("idle", 1_000),
            ("done", 1_000),
            ("working", 1_070),
            ("blocked", 1_070),
        ] {
            let mut starts = Turns::default();
            let listed = turn(&mut starts, payload("unknown", 0, None), 1_000);
            assert_eq!(
                (listed.phase, listed.since_unix_ms),
                (TurnPhase::Unknown, 1_000)
            );
            let read = turn(&mut starts, payload(status, 1, None), 1_070);
            assert_eq!(read.since_unix_ms, dated, "{status}");
        }
    }

    /// The hook counted a turn between the listing and the first reading, so
    /// where the agent rests is that turn's end.
    #[test]
    fn a_turn_that_ran_before_the_first_reading_rests_at_its_own_time() {
        let mut starts = Turns::default();
        turn(&mut starts, payload("unknown", 0, None), 1_000);
        let mut ended = payload("done", 1, None);
        ended.agents[0].hook = Hook::reported(Some(HookTurn::Done), false).counted(1, 0);
        let read = turn(&mut starts, ended, 9_000);
        assert_eq!(read.since_unix_ms, 9_000);
    }

    /// An agent with no hook has its screen alone: a rest the engine counts
    /// anew came after work no pass saw, and a finished turn marked seen did
    /// not.
    #[test]
    fn a_rest_the_screen_counts_anew_is_another_turn_for_an_agent_with_no_hook() {
        for (hook, before, now, another) in [
            (None, "done", "done", true),
            (None, "idle", "done", true),
            (None, "done", "idle", false),
            (Some(HookTurn::Done), "done", "done", false),
        ] {
            let mut starts = Turns::default();
            let first = turn(&mut starts, payload(before, 3, hook), 1_000);
            let second = turn(&mut starts, payload(now, 5, hook), 2_000);
            let moved = (
                second.number != first.number,
                second.since_unix_ms != first.since_unix_ms,
            );
            assert_eq!(moved, (another, another), "{hook:?}: {before} to {now}");
        }
    }

    /// Review of #3298, S2a: a resting row counts from the session's request
    /// that began its last turn, for every agent alike; while no read made
    /// after the core saw the turn begin has landed, from that pass, never
    /// from the request of the turn before.
    #[test]
    fn a_resting_row_counts_from_the_request_that_began_its_last_turn() {
        let read = |status: &str, seq: u64, asked: u64, read: u64| {
            let mut pass = asked_at(status, seq, asked);
            if let Some(facts) = pass.agents[0].facts.as_mut() {
                facts.record = Record::read(Some(read), None, Vec::new());
            }
            pass
        };
        let mut starts = Turns::default();
        turn(&mut starts, read("idle", 1, 500, 1), 1_000);
        turn(&mut starts, read("working", 2, 500, 1), 2_000);
        let unread = turn(&mut starts, read("idle", 3, 500, 2), 9_000);
        assert_eq!(
            row_time(&unread),
            Some(2_000),
            "the turn before's request is not this one's"
        );
        let landed = turn(&mut starts, read("idle", 3, 1_900, 3), 9_500);
        assert_eq!(row_time(&landed), Some(1_900), "the request that began it");
    }

    /// Review of #3298, S3: the agent takes input when it sets to work, at a
    /// turn's start and when it goes on after the operator answered its ask
    /// (a menu answered by key is no draft), never while it works on, asks or
    /// rests, nor across a pass whose screen nothing could read.
    #[test]
    fn the_agent_takes_input_only_when_it_sets_to_work() {
        let mut starts = Turns::default();
        let mut took = |status: &str, seq: u64, now: u64| {
            pass(&mut starts, status, seq, now, false).took_input_at_unix_ms
        };
        assert_eq!(took("idle", 1, 1_000), None);
        assert_eq!(took("working", 2, 2_000), Some(2_000), "a turn's start");
        assert_eq!(took("working", 3, 3_000), Some(2_000));
        assert_eq!(took("blocked", 4, 4_000), Some(2_000));
        assert_eq!(took("working", 5, 5_000), Some(5_000), "the ask answered");
        assert_eq!(took("unknown", 6, 6_000), Some(5_000));
        assert_eq!(
            took("working", 7, 7_000),
            Some(5_000),
            "a pass nothing could read is no leaving work"
        );
        assert_eq!(took("idle", 8, 8_000), Some(5_000));
    }

    /// Review of #3298, O1: a turn's number moves only when a new turn
    /// begins, not when the agent goes on after its ask or its wait, and
    /// always past the pane's earlier numbers, so a finished turn's key
    /// never repeats an earlier turn's.
    #[test]
    fn a_turn_s_number_moves_only_with_a_new_turn() {
        let mut starts = Turns::default();
        let mut number = |status: &str, seq: u64, now: u64, waited: bool| {
            pass(&mut starts, status, seq, now, waited).shown.number
        };
        let first = number("idle", 1, 1_000, false);
        let turn = number("working", 2, 2_000, false);
        assert!(turn > first, "a new turn");
        assert_eq!(number("blocked", 3, 3_000, false), turn);
        assert_eq!(number("working", 4, 4_000, false), turn, "the ask answered");
        assert_eq!(number("idle", 5, 5_000, false), turn);
        assert_eq!(number("working", 6, 6_000, true), turn, "the wait went on");
        assert_eq!(number("idle", 7, 7_000, false), turn);
        let next = number("working", 8, 8_000, false);
        assert!(next > turn, "a turn after a rest is new");
        assert_eq!(number("idle", 9, 8_000, false), next);
        assert!(
            number("working", 10, 8_000, false) > next,
            "a new turn in the same millisecond still has a number of its own"
        );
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
            record: crate::agent_state::agent_turn::Record::read(
                None,
                Some(hide_session::turns::TurnEnded::Unanswered),
                Vec::new(),
            ),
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
                record: crate::agent_state::agent_turn::Record::read(
                    None,
                    Some(hide_session::turns::TurnEnded::Unanswered),
                    Vec::new(),
                ),
                ..Default::default()
            });
            payload
        };
        let hooked = turn(&mut starts, unrecorded("idle", 8, HookTurn::Idle), 4_000);
        assert_eq!(hooked.ended, Some(TurnEnd::NeverRan));
        let finished = turn(&mut starts, unrecorded("done", 9, HookTurn::Done), 5_000);
        assert_eq!(finished.ended, Some(TurnEnd::Done));
    }

    /// The record's word on how a turn ended holds while the engine's state
    /// moves (a key, a resize), and a read made before a turn began never
    /// says how that turn ended.
    #[test]
    fn a_turn_s_end_holds_over_later_states_and_an_older_read_is_not_the_next_turn_s() {
        let read = |status: &str, seq: u64, ended, record_seq: u64| {
            let mut payload = payload(status, seq, None);
            payload.agents[0].facts = Some(crate::request_view::RowFacts {
                record: crate::agent_state::agent_turn::Record::read(
                    Some(record_seq),
                    Some(ended),
                    Vec::new(),
                ),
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
        // The screen shows no completion of it, so it has no end until the
        // read lands.
        let unread = turn(&mut starts, read("idle", 8, Interrupted, 7), 6_000);
        assert_eq!(unread.ended, None);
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
        starts.lay(
            &mut payload,
            str::to_owned,
            |_| true,
            |_| waited,
            |_| 0,
            |_, _| None,
            now,
        );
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

    /// mission-115 turn-readers 6c: a resting row counts from the start of
    /// the turn it rested from, by one rule for every agent, and the phone
    /// reads the same field of the turn; a row first seen at rest counts from
    /// the session's latest request.
    #[test]
    fn a_resting_row_counts_from_its_last_turns_start_for_every_agent() {
        for kind in ["claude", "codex"] {
            let mut starts = Turns::default();
            let pass = |status, seq| payload_of(kind, "native-a", status, seq, None);
            turn(&mut starts, pass("idle", 1), 1_000);
            turn(&mut starts, pass("working", 2), 2_000);
            let rested = turn(&mut starts, pass("idle", 3), 9_000);
            assert_eq!(rested.phase, TurnPhase::Resting, "{kind}");
            assert_eq!(row_time(&rested), Some(2_000), "{kind}");
            let wire = serde_json::to_value(rested).unwrap();
            assert_eq!(wire["rested_start_unix_ms"], 2_000, "{kind}");

            let mut fresh = Turns::default();
            let mut seen = pass("idle", 1);
            seen.agents[0].facts = Some(crate::request_view::RowFacts {
                operator_request: Some(crate::labels::facts::Request {
                    text: "go".into(),
                    offset: None,
                    cut: false,
                    images: 0,
                    at_unix_ms: 500,
                    requester: crate::labels::facts::Requester::Operator,
                    first: true,
                }),
                ..Default::default()
            });
            assert_eq!(
                row_time(&turn(&mut fresh, seen, 1_000)),
                Some(500),
                "{kind}"
            );
        }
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
        typed.typing(PANE);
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

    /// Review of #3298, verify F3: a letter typed into a turn that waits on
    /// its background shell begins a new turn, as the operator's words do;
    /// once it rests, the row counts from the letter, not from the turn that
    /// waited.
    #[test]
    fn a_letter_into_a_waiting_turn_begins_the_turn_the_rested_row_counts_from() {
        let letter_at = |status: &str, seq: u64, asked: u64| {
            let mut payload = payload(status, seq, None);
            payload.agents[0].facts = Some(crate::request_view::RowFacts {
                other_request: Some(
                    serde_json::from_value(json!({"text": "[Hide 편지] 다음", "at_unix_ms": asked,
                        "requester": {"kind": "named", "name": "lead"}}))
                    .expect("a request"),
                ),
                ..Default::default()
            });
            payload
        };
        let mut starts = Turns::default();
        turn_after(&mut starts, letter_at("idle", 1, 500), false, 1_000);
        turn_after(&mut starts, letter_at("working", 2, 500), false, 2_000);
        turn_after(&mut starts, letter_at("idle", 3, 500), false, 3_000);
        turn_after(&mut starts, letter_at("idle", 4, 500), true, 4_000);
        // The letter is typed; the agent works, then the read records it.
        turn_after(&mut starts, letter_at("working", 5, 500), true, 60_000);
        let read = turn_after(&mut starts, letter_at("working", 5, 59_900), true, 60_100);
        assert_eq!(read.started_at_unix_ms, Some(59_900));
        let rested = turn_after(&mut starts, letter_at("idle", 6, 59_900), false, 90_000);
        assert_eq!(rested.rested_start_unix_ms, Some(59_900));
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

    /// A turn already running when the core first sees its pane (Hide
    /// started again) counts from the session's request, and keeps that
    /// start when the agent rests waiting on a shell it started (mission-115
    /// stop-restore R7), so the wait does not count from 0 s.
    #[test]
    fn a_turn_the_core_did_not_see_begin_counts_from_the_session_s_request() {
        let mut starts = Turns::default();
        let requested = |status, seq| {
            let mut pass = payload(status, seq, None);
            pass.agents[0].facts = Some(crate::request_view::RowFacts {
                operator_request: Some(
                    serde_json::from_value(json!({"text": "고쳐 줘", "at_unix_ms": 700, "requester": {"kind": "operator"}}))
                        .expect("a request"),
                ),
                ..Default::default()
            });
            pass
        };
        let running = turn(&mut starts, requested("working", 4), 1_000);
        assert_eq!(
            (running.phase, running.started_at_unix_ms),
            (TurnPhase::Working, Some(700))
        );

        let mut rested = requested("idle", 5);
        starts.lay(
            &mut rested,
            str::to_owned,
            |_| true,
            |_| false,
            |_| 0,
            |_, _| None,
            2_000,
        );
        let mut row = crate::sidebar::project_agents(rested).agents.remove(0);
        row.wait = Some(AgentWait::Background);
        settle(&mut row);
        assert_eq!(
            (row.turn.phase, row.turn.started_at_unix_ms),
            (TurnPhase::Waiting, Some(700)),
            "the wait counts from the same start"
        );
        row.wait = None;
        settle(&mut row);
        assert_eq!(row.turn.started_at_unix_ms, None, "a rest has no start");
        row.wait = Some(AgentWait::Background);
        settle(&mut row);
        assert_eq!(row.turn.started_at_unix_ms, Some(700));
    }

    /// Mission-115 stop-restore: a turn stopped while a shell it started
    /// runs keeps its start while it waits, so no screen counts it from 0 s
    /// again. Before, the start was dropped when the agent rested, and the
    /// phone counted the wait from the engine's newer change.
    #[test]
    fn a_resting_turn_with_a_background_task_left_waits_and_is_not_working() {
        let mut starts = Turns::default();
        assert_eq!(laid(&mut starts, payload("idle", 1, None), 100), None);
        assert_eq!(
            laid(&mut starts, payload("working", 2, None), 500),
            Some(500)
        );
        let mut payload = payload("idle", 3, None);
        starts.lay(
            &mut payload,
            str::to_owned,
            |_| true,
            |_| false,
            |_| 0,
            |_, _| None,
            1_000,
        );
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        row.row_facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::default().wake(2, 0, false),
            ..Default::default()
        });
        row.wait = Some(AgentWait::Background);
        settle(&mut row);
        assert_eq!(row.turn.phase, TurnPhase::Waiting);
        assert_eq!(row.turn.waits_on, Some(TurnWait::Background));
        assert_eq!(row.turn.left.background, 2);
        assert_eq!(row.turn.started_at_unix_ms, Some(500), "the turn's start");
        // Once nothing is left it rests, and a rest has no start.
        row.wait = None;
        settle(&mut row);
        assert_eq!(
            (
                row.turn.phase,
                row.turn.waits_on,
                row.turn.started_at_unix_ms
            ),
            (TurnPhase::Resting, None, None)
        );
        // Settled again on the same row, the wait counts from the same start.
        row.wait = Some(AgentWait::Background);
        settle(&mut row);
        assert_eq!(row.turn.started_at_unix_ms, Some(500));
    }

    /// Review of #3298, verify F1: the agent's own list at its turn's end
    /// is the first word of what it left running, before any read of it,
    /// and the session read adds to it or, proving the work died with its
    /// process, ends it.
    #[test]
    fn the_tasks_the_turn_end_listed_are_a_wait_until_the_read_proves_them_dead() {
        let mut payload = payload("idle", 3, Some(HookTurn::Done));
        payload.agents[0].hook = Hook::reported(Some(HookTurn::Done), false).background(1);
        let mut row = crate::sidebar::project_agents(payload).agents.remove(0);
        assert_eq!(background_left(&row), 1, "no read has landed");
        let read = |devices, subagents, vanished| {
            Some(crate::request_view::RowFacts {
                record: Record::default().wake(devices, subagents, vanished),
                ..Default::default()
            })
        };
        // A read that finds the same shell, or more, counts the larger once.
        row.row_facts = read(1, 0, false);
        assert_eq!(background_left(&row), 1);
        row.row_facts = read(3, 1, false);
        assert_eq!(
            background_left(&row),
            2,
            "the read's tasks are not subagents"
        );
        // A read that has not caught up with the shell never lowers the wait.
        row.row_facts = read(0, 0, false);
        assert_eq!(background_left(&row), 1);
        // The work died with its process: nothing is left to wait on.
        row.row_facts = read(0, 0, true);
        assert_eq!(background_left(&row), 0);
        // A report with no list is the read's alone, as it was.
        row.hook = Hook::reported(Some(HookTurn::Done), false);
        row.row_facts = read(2, 0, false);
        assert_eq!(background_left(&row), 2);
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
            record: crate::agent_state::agent_turn::Record::default().end_unread(true),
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
    /// keeps its start, and a stop before Codex did anything ends it never
    /// ran.
    #[test]
    fn a_session_named_during_its_first_turn_keeps_that_turn() {
        use hide_session::turns::TurnEnded::Unanswered;
        let unnamed = |status: &str, seq: u64| {
            let mut payload = payload_of("codex", "-", status, seq, None);
            payload.agents[0].agent_session = None;
            payload
        };
        let mut starts = Turns::default();
        laid(&mut starts, unnamed("idle", 3), 1_000);
        starts.typing(PANE);
        assert_eq!(laid(&mut starts, unnamed("working", 4), 2_000), Some(2_000));
        let named = payload_of("codex", "native-n", "working", 5, None);
        assert_eq!(laid(&mut starts, named, 2_400), Some(2_000));
        let mut ended = payload_of("codex", "native-n", "idle", 6, None);
        ended.agents[0].facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::read(
                Some(6),
                Some(Unanswered),
                Vec::new(),
            ),
            ..Default::default()
        });
        assert_eq!(
            turn(&mut starts, ended, 2_600).ended,
            Some(TurnEnd::NeverRan)
        );
        // A session named after another one is still another session.
        let cleared = payload_of("codex", "native-o", "working", 7, None);
        assert_eq!(laid(&mut starts, cleared, 3_000), None);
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
            |_| 0,
            |_, _| None,
            2_000,
        );
        assert!(starts.panes.contains_key(PANE));
        starts.lay(
            &mut other,
            str::to_owned,
            |_| true,
            |_| false,
            |_| 0,
            |_, _| None,
            3_000,
        );
        assert!(starts.panes.is_empty());
    }
}
