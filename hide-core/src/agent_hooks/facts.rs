//! What each pane's agent hook last reported, held by the core.
//!
//! The hook reports through hided's hook request (`HookCommand::Status`),
//! proven to come from the pane like every other hook request, and the core
//! keeps the report here (PRD engine-bundle-1 D-7). Nothing is written to
//! the engine, so an engine restart loses nothing and needs no restore
//! (D-8).
//!
//! A pane can run more than one session's hooks: the operator's own Stop hook
//! that starts `claude -p` runs Hide's hooks in the pane's environment. So a
//! pane keeps the latest report of each session it heard from, at most
//! [`SESSIONS_PER_PANE`], and a projection lays only the one for the session
//! the engine reports for the pane's agent; an agent whose session the engine names by
//! a path, or not at all, takes the session that reported last.
//!
//! A turn the hook reported stands until the same session's next hook event
//! (`agent_state::axes`): the engine's reading of the screen never overrides it,
//! and no timer ends it. A turn no hook reports the end of is ended by the
//! signal the agent does give (Claude Code's `idle_prompt` notification after
//! an interrupt, Codex's `Interrupt`), and a pane whose agent the engine no longer
//! lists drops its facts. The one reading of the screen a wait follows is its
//! permission dialog's: the engine read it on the screen and then read the
//! agent go on past it, which is the operator's answer, and no hook event
//! comes between that answer and the end of the call it allowed
//! ([`follow_dialog`]).
//!
//! The store has its own small lock, never held across I/O and always taken
//! under the runtime lock (runtime, then facts): to record a report, and in
//! each sync pass, this machine's and a device's, to lay the facts on the
//! session in the step that observes it for delivery. What a restart must
//! keep (runtime, version, session and counts, not the turn) is saved on a
//! thread of its own when it changes ([`LatestFile`]), so no write happens
//! under either lock.
//!
//! The turn itself is not laid again after a restart, but whether it was
//! running or waiting on the operator is kept (`SessionFact::busy`): a pane
//! whose agent was busy when its engine went (this daemon's start, or the
//! end of a device's link) was cut mid-turn, and the heal that resumes it
//! reads that here ([`HookFacts::take_cut`]), for this machine's panes and a
//! device's alike.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use hide_node_link::panes::{HookCounts, HookStatusReport, HookSubagent, HookTurn};
use serde::{Deserialize, Serialize};

use super::PaneHookTokens;
use crate::agent_state::agent_turn::{self, DialogOnScreen, Hook, ReadEnd};
use crate::latest_file::{LatestFile, read_capped};
use crate::sidebar::{SessionAgentPayload, SessionSnapshotPayload};

/// The panes the core keeps facts for. A pane leaves when its pane closes or
/// its agent ends, so this bounds panes whose agents never appeared to the engine.
pub(crate) const PANE_LIMIT: usize = 1024;
/// The sessions one pane keeps, the same number the hook's own file keeps;
/// the one heard from least recently goes first.
pub(crate) use hide_agent_hooks::counters::SESSIONS_PER_PANE;
const READ_CAP: u64 = 4 * 1024 * 1024;
const SCHEMA_VERSION: u32 = 1;

pub(crate) type SharedHookFacts = Arc<Mutex<HookFacts>>;

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
struct SessionFact {
    runtime: String,
    version: u32,
    session: Option<String>,
    counts: Option<HookCounts>,
    /// The running subagents the session names, as its hook last listed them
    /// with `counts`; kept with them, so a restart lists what it counts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    subagents: Vec<HookSubagent>,
    #[serde(skip)]
    turn: Option<HookTurn>,
    /// How often the session said it set to work, and how many waits on the
    /// operator it opened (`Hook::counted`): what tells one turn's work, or
    /// one ask, from the next, whatever the screen shows meanwhile.
    #[serde(skip)]
    began: u64,
    #[serde(skip)]
    asks: u64,
    /// `counts` was reported before the engine that reads the pane now: a
    /// subagent that ended while no report could reach the core is still in
    /// it, and the session's read says which run.
    #[serde(skip)]
    counts_before: bool,
    /// How many tasks other than subagents the hook's own list said ran when
    /// it reported the turn's end (`HookStatusReport::background`), which the
    /// turn waits on from that instant; memory only, like `turn`, and 0 once
    /// the turn is anything but ended.
    #[serde(skip)]
    background: u32,
    /// The turn was running or waiting on the operator when the session last
    /// moved: kept across a restart, where `turn` is not, so the heal of a
    /// pane cut under it knows the agent was at work ([`HookFacts::take_cut`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    busy: bool,
    /// The engine state the agent was in when `turn` was first laid on it:
    /// a turn end the session read finds under a later state ended this
    /// turn, which no hook event of the session may follow (Claude Code's
    /// interruption, which sends neither `Stop` nor always `idle_prompt`).
    #[serde(skip)]
    turn_seq: Option<Laid>,
    /// The turn the hook's `waiting` came over, which the wait's end brings
    /// back for a hook that reports that end (`Hooks::ends_waits`): a
    /// finished one, or none, when a panel opened at rest.
    #[serde(skip)]
    under_wait: Option<HookTurn>,
    /// The session's hook tells when something covers its prompt
    /// (`HookStatusReport::tells_cover`). Memory only, and gone with a
    /// device's link: what opened while no report could reach the core is
    /// not known, so the pane is not rung until its hook speaks again.
    #[serde(skip)]
    tells_cover: bool,
    /// The calls whose permission the operator has not answered yet, as the
    /// hook last said them: the session waits on the operator while any is
    /// open, whatever `turn` says (a background subagent's dialog outlives
    /// the main turn's `Stop`).
    #[serde(skip)]
    waiting: Vec<String>,
    /// What the permission request of the session's last report asks to run,
    /// when it named it: the session's next report of any kind replaces it, so
    /// it is the dialog's until the next hook event and nothing after.
    #[serde(skip)]
    asked: Option<hide_node_link::panes::HookAsked>,
    /// The engine state when `waiting` was last laid on the agent: a
    /// session read under a later state that finds a call's result ends
    /// its approval (a refusal in the dialog sends no hook event).
    #[serde(skip)]
    waiting_seq: Option<Laid>,
    /// Where the permission dialog of the session's open wait stands on the
    /// screen, as the engine reads it ([`follow_dialog`]).
    #[serde(skip)]
    dialog: Dialog,
    /// Where the question the session's running turn asks stands on the
    /// screen ([`follow_question`]), for an agent whose screen says so. Kept
    /// once settled, so a restart does not open again a question its session
    /// file never closes.
    #[serde(default, skip_serializing_if = "Dialog::unsettled")]
    question: Dialog,
    /// Why the provider refused the turn that ended (`StopFailure`), with
    /// when the hook said so; memory only, as the turn is, and gone once
    /// the turn is anything but ended.
    #[serde(skip)]
    refused: Option<TurnRefused>,
    /// The account variables the session's start reported its agent runs
    /// with, empty for the default account
    /// (`hide_agent_hooks::account::reported_variables`); kept, so a restart
    /// reads the pane in the same account. None before a start reported
    /// them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    account: Option<Vec<(String, String)>>,
    /// Where the start that reported `account` falls among this machine's
    /// reported starts, later ones higher, so the last start of a profile
    /// is known whatever its pane is called (D-35, B25); 0 for one saved
    /// before it was kept, older than any.
    #[serde(default, skip_serializing_if = "is_zero")]
    account_start: u64,
}

/// A turn the provider refused (`HookRefusal`) and when its hook said so,
/// which is when the turn ended: an agent that then waits on its screen for
/// a usage limit's reset reads as working to the engine, so no engine state
/// marks that time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TurnRefused {
    pub refusal: hide_node_link::panes::HookRefusal,
    pub at_unix_ms: u64,
}

impl SessionFact {
    /// Follows `busy` to the turn as it stands now, and answers whether it
    /// moved.
    fn settle_busy(&mut self) -> bool {
        let busy = matches!(self.turn, Some(HookTurn::Working | HookTurn::Waiting))
            || !self.waiting.is_empty();
        std::mem::replace(&mut self.busy, busy) != busy
    }
}

impl PaneFacts {
    /// Whether the pane's agent was at work as its session last moved.
    fn busy(&self) -> bool {
        self.sessions.last().is_some_and(|fact| fact.busy)
    }
}

fn is_zero(value: &u64) -> bool {
    *value == 0
}

/// The engine state a running turn or an open approval was first laid
/// under. A state sequence compares only with one read on the same engine
/// (status-model.md, Across an engine restart): a device's engine goes with
/// its link, and the one the next link opens counts from the start again,
/// so what was laid or reported before that engine began is older than any
/// state it reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Laid {
    At(u64),
    BeforeThisEngine,
}

impl Laid {
    /// Whether the engine state `now` came after this one.
    fn before(self, now: u64) -> bool {
        match self {
            Self::At(since) => now > since,
            Self::BeforeThisEngine => true,
        }
    }
}

/// Where the permission dialog of a session's open wait stands on the
/// screen. No hook event comes between the operator's answer and the end of
/// the call it allowed (Claude Code's `PermissionRequest` names the call, and
/// only that call's `PostToolUse` follows), so the engine's reading of the
/// screen is what says the operator answered.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Dialog {
    /// No read of this engine has shown the dialog since the wait opened.
    #[default]
    Unseen,
    /// The engine read the agent blocked on it.
    Shown,
    /// The engine read the agent go on past it: the operator answered.
    Answered,
}

impl Dialog {
    fn unsettled(&self) -> bool {
        *self != Self::Answered
    }
}

/// The most open approvals one session reports; the hook keeps the same
/// bound (`hide_agent_hooks::counters::WAITING_LIMIT`).
const WAITING_LIMIT: usize = hide_agent_hooks::counters::WAITING_LIMIT;

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
struct PaneFacts {
    /// Oldest first; the last is the session that reported last.
    sessions: Vec<SessionFact>,
    /// A projection laid a session on an agent the engine listed here, so a pane
    /// that lists none afterwards has lost its agent.
    seen_agent: bool,
    /// The session id the engine last named for the pane's agent.
    #[serde(
        rename = "herdr_session",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    engine_session: Option<String>,
    /// A hook reported since the engine last named another session for the pane:
    /// the hook's session, proven to run in the pane, is then the pane's
    /// current one even where the engine still names an earlier one (an agent
    /// started again in the same pane).
    #[serde(skip)]
    reported_since_engine: bool,
    /// The session a projection last laid on the pane's agent ([`bound`]),
    /// whose start's account is the pane's ([`HookFacts::reported_accounts`]).
    /// Memory only: until the first projection after a restart lays one, the
    /// session that reported its start last speaks for the account.
    #[serde(skip)]
    laid: Option<LaidSession>,
}

/// Which session fact a projection laid on a pane's agent.
#[derive(Clone, Debug, Eq, PartialEq)]
struct LaidSession {
    runtime: String,
    session: Option<String>,
}

impl LaidSession {
    fn of(fact: &SessionFact) -> Self {
        Self {
            runtime: fact.runtime.clone(),
            session: fact.session.clone(),
        }
    }

    fn is(&self, fact: &SessionFact) -> bool {
        self.runtime == fact.runtime && self.session == fact.session
    }
}

#[derive(Deserialize, Serialize)]
struct Stored {
    schema_version: u32,
    panes: BTreeMap<String, PaneFacts>,
}

/// The account one pane's agent reported at its session's start.
pub(crate) struct Reported<'a> {
    pub pane: &'a str,
    /// The agent's adapter id.
    pub runtime: &'a str,
    pub session: Option<&'a str>,
    /// Empty for the agent's default account.
    pub variables: &'a [(String, String)],
    /// The start's place among the machine's reported starts, later higher.
    pub start: u64,
}

/// What the core has heard from one pane's agent hook ([`HookFacts::heard`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Heard {
    /// No report from the pane reached the core.
    Nothing,
    /// Reports came, and none named a session.
    Report,
    /// A report named the agent's session.
    Session,
}

impl Heard {
    /// The word the diagnostic log writes.
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Nothing => "none",
            Self::Report => "report",
            Self::Session => "session",
        }
    }
}

/// What recording a report did.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Recorded {
    /// A projection laid now would differ.
    pub changed: bool,
}

#[derive(Default)]
pub(crate) struct HookFacts {
    panes: BTreeMap<String, PaneFacts>,
    /// The panes whose agent was busy when its engine went: this core's start
    /// read them from the file, and the end of a device's link from the
    /// sessions it held. Taken by the heal that resumes the pane's agent, and
    /// forgotten when the agent reports again without one (it was never cut)
    /// or the pane closes. Memory only, at most [`PANE_LIMIT`].
    cut: std::collections::BTreeSet<String>,
    /// High water mark, retained when the pane with the latest start closes.
    account_start: u64,
    file: Option<LatestFile<BTreeMap<String, PaneFacts>>>,
    /// A projection laid another session on a pane's agent, or dropped a
    /// pane's facts, since [`Self::take_laid_moved`]: the panes' accounts
    /// are to be worked out again.
    laid_moved: bool,
}

impl HookFacts {
    /// The facts the last run saved under `path`, and that file for the
    /// saves to come. A missing file is a first run, which starts from the
    /// pane records the hooks keep on this machine (`seed`), so a pane whose
    /// agent last reported to the engine stays connected; any other reason a file
    /// is not used is a diagnostic, and the next save replaces it.
    pub(crate) fn restore(
        path: PathBuf,
        seed: impl FnOnce() -> Vec<(String, Vec<hide_agent_hooks::counters::SessionRecord>)>,
    ) -> Self {
        let mut seeded = false;
        let panes = match read_capped(&path, READ_CAP).and_then(|bytes| {
            bytes
                .map(|bytes| {
                    let stored: Stored = serde_json::from_slice(&bytes)
                        .map_err(|error| format!("could not be decoded: {error}"))?;
                    if stored.schema_version != SCHEMA_VERSION {
                        return Err(format!(
                            "has schema version {}, expected {SCHEMA_VERSION}",
                            stored.schema_version
                        ));
                    }
                    Ok(stored.panes)
                })
                .transpose()
        }) {
            Ok(Some(panes)) => panes,
            Ok(None) => {
                seeded = true;
                seed()
                    .into_iter()
                    .map(|(pane, records)| (pane, seeded_facts(records)))
                    .collect()
            }
            Err(message) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "agent_hooks",
                    "kind": "facts.discarded",
                    "path": path.to_string_lossy(),
                    "message": message,
                }));
                BTreeMap::new()
            }
        };
        let account_start = panes
            .values()
            .flat_map(|facts| &facts.sessions)
            .map(|fact| fact.account_start)
            .max()
            .unwrap_or(0);
        let panes: BTreeMap<String, PaneFacts> = panes
            .into_iter()
            .filter(|(_, facts)| {
                !facts.sessions.is_empty() && facts.sessions.len() <= SESSIONS_PER_PANE
            })
            .take(PANE_LIMIT)
            .collect();
        // Every agent this core starts after was cut if it was at work: the
        // holders that outlived the last daemon say otherwise by reporting.
        let cut = panes
            .iter()
            .filter(|(_, facts)| facts.busy())
            .map(|(pane, _)| pane.clone())
            .collect();
        let facts = Self {
            account_start,
            panes,
            cut,
            file: Some(LatestFile::new(
                path,
                "hide-hook-facts-save",
                "agent_hooks",
                "facts",
                encode,
            )),
            laid_moved: false,
        };
        // Saved at once, so the records are read on this first run only.
        if seeded {
            facts.save();
        }
        facts
    }

    /// Records one report from `pane`, the pane id as the core projects it.
    pub(crate) fn record(
        &mut self,
        pane: &str,
        report: &HookStatusReport,
        now: u64,
    ) -> Result<Recorded, &'static str> {
        if !self.panes.contains_key(pane) && self.panes.len() >= PANE_LIMIT {
            return Err("hook_facts_full");
        }
        if report.waiting.as_ref().is_some_and(|waiting| {
            waiting.len() > WAITING_LIMIT
                || waiting
                    .iter()
                    .any(|call| call.len() > hide_session::calls::NAME_LIMIT + 17)
        }) {
            return Err("hook_waiting_invalid");
        }
        if report.asked.as_ref().is_some_and(|asked| {
            asked.command.len() > hide_agent_hooks::report::ASKED_COMMAND_LIMIT
        }) {
            return Err("hook_asked_invalid");
        }
        if report.account.as_ref().is_some_and(|account| {
            account.len() > hide_agent_hooks::account::REPORTED_VARIABLES
                || account.iter().any(|(name, value)| {
                    name.is_empty()
                        || name.len() > 256
                        || value.len() > hide_agent_hooks::account::REPORTED_VALUE_BYTES
                })
        }) {
            return Err("hook_account_invalid");
        }
        let same = |fact: &SessionFact| {
            fact.runtime == report.runtime
                && match (&report.session, &fact.session) {
                    (Some(reported), Some(kept)) => reported == kept,
                    (None, _) | (Some(_), None) => true,
                }
        };
        // A repeated report keeps its place. Only a new start advances the
        // high water mark, independently of the panes still alive.
        let previous = self
            .panes
            .get(pane)
            .and_then(|facts| facts.sessions.iter().rfind(|fact| same(fact)));
        let new_start = report.account.is_some()
            && previous.is_none_or(|fact| {
                fact.account_start == 0
                    || fact.account != report.account
                    || (report.session.is_some() && fact.session != report.session)
            });
        let start = if new_start {
            let next = self
                .account_start
                .checked_add(1)
                .ok_or("hook_account_starts_full")?;
            self.account_start = next;
            Some(next)
        } else {
            None
        };
        let facts = self.panes.entry(pane.to_owned()).or_default();
        let before = facts.clone();
        let mut fact = match facts.sessions.iter().rposition(same) {
            Some(at) => facts.sessions.remove(at),
            None => SessionFact {
                runtime: report.runtime.clone(),
                version: report.version,
                session: None,
                counts: None,
                subagents: Vec::new(),
                turn: None,
                began: 0,
                asks: 0,
                counts_before: false,
                background: 0,
                busy: false,
                turn_seq: None,
                under_wait: None,
                tells_cover: false,
                waiting: Vec::new(),
                asked: None,
                waiting_seq: None,
                dialog: Dialog::Unseen,
                question: Dialog::Unseen,
                refused: None,
                account: None,
                account_start: 0,
            },
        };
        facts.reported_since_engine = true;
        let turn_before = fact.turn;
        fact.version = report.version;
        if let Some(tells) = report.tells_cover {
            fact.tells_cover = tells;
        }
        if report.session.is_some() {
            fact.session.clone_from(&report.session);
        }
        if report.counts.is_some() {
            fact.counts = report.counts;
            fact.counts_before = false;
            // A helper before the list sends counts alone, naming none.
            fact.subagents = report.subagents.clone().unwrap_or_default();
        }
        if let Some(start) = start {
            fact.account.clone_from(&report.account);
            fact.account_start = start;
        }
        if report.session_start {
            // A session a new process took up has no turn running yet; one
            // that compacted goes on (`Change::Compacted`).
            fact.turn = None;
            fact.waiting.clear();
            fact.asked = None;
            fact.dialog = Dialog::Unseen;
        }
        // Every report is a hook event of the session, and an approval's
        // end sends none that is certain (a patch allowed or a command refused
        // in the dialog), so the next event of any kind ends the command.
        fact.asked.clone_from(&report.asked);
        let mut asks = false;
        if let Some(waiting) = &report.waiting
            && *waiting != fact.waiting
        {
            // A call that asks now has a dialog of its own, which no read has
            // shown yet; a call that ended leaves the others' dialog as it was.
            if waiting.iter().any(|call| !fact.waiting.contains(call)) {
                fact.dialog = Dialog::Unseen;
                asks = true;
            }
            fact.waiting.clone_from(waiting);
            fact.waiting_seq = None;
        }
        fact.turn = match (report.turn, fact.turn) {
            // A prompt that waits after a finished turn is that turn's rest.
            (Some(HookTurn::Idle), Some(HookTurn::Done)) => Some(HookTurn::Done),
            // A panel that opened before any turn ran and closed again leaves
            // the session as it was, with no turn to call interrupted.
            (Some(HookTurn::Idle), Some(HookTurn::Waiting))
                if ends_waits(&fact) && fact.under_wait.is_none() =>
            {
                None
            }
            (Some(turn), _) => Some(turn),
            (None, kept) => kept,
        };
        // The list a turn's end carried is that end's: the next end brings
        // its own, and a turn that goes on, waits or rests has none.
        fact.background = match (report.turn, fact.turn) {
            (Some(HookTurn::Done), _) => report.background.unwrap_or(0),
            (_, Some(HookTurn::Done)) => fact.background,
            _ => 0,
        };
        if fact.turn != turn_before {
            fact.turn_seq = None;
            if fact.turn == Some(HookTurn::Waiting) {
                fact.dialog = Dialog::Unseen;
                fact.under_wait = turn_before;
                asks = true;
            }
            if fact.turn == Some(HookTurn::Working) && turn_before != Some(HookTurn::Waiting) {
                fact.began += 1;
            }
        }
        fact.asks += u64::from(asks);
        // A refusal is the ended turn's: a turn that ends again without one
        // (a `Stop`), or any other turn, has none, while the prompt that
        // rests after it (`idle_prompt`) leaves it.
        match (report.turn, &report.refused) {
            (Some(HookTurn::Done), Some(refusal)) => {
                fact.refused = Some(TurnRefused {
                    refusal: refusal.clone(),
                    at_unix_ms: now,
                });
            }
            (Some(HookTurn::Done), None) => fact.refused = None,
            _ if fact.turn != Some(HookTurn::Done) => fact.refused = None,
            _ => {}
        }
        fact.settle_busy();
        // A report made since the engine that laid the fact ended speaks for
        // the engine reading the pane now: the turn or approvals it restates
        // are laid again under that engine's state, so a session read of an
        // earlier turn can never end them.
        if report.turn.is_some() && fact.turn_seq == Some(Laid::BeforeThisEngine) {
            fact.turn_seq = None;
        }
        if report.waiting.is_some() && fact.waiting_seq == Some(Laid::BeforeThisEngine) {
            fact.waiting_seq = None;
        }
        facts.sessions.push(fact);
        if facts.sessions.len() > SESSIONS_PER_PANE {
            facts.sessions.remove(0);
        }
        // The derived equality compares the turn too, which the file leaves out.
        let changed = *facts != before;
        if stored_part_moved(&before, facts) {
            self.save();
        }
        Ok(Recorded { changed })
    }

    /// Each pane's account as its agent's session start reported it
    /// (`SessionFact::account`), from the session a projection last laid on
    /// the pane's agent ([`bound`]): a session another program in the pane
    /// starts (a `claude -p` the agent runs with another `CLAUDE_CONFIG_DIR`)
    /// reports its own account through the same hooks, and taking it woke the
    /// agent in an account its conversation is not in (#2889). Before a
    /// projection laid one, the session that reported its start last speaks.
    pub(crate) fn reported_accounts(&self) -> impl Iterator<Item = Reported<'_>> {
        self.panes.iter().filter_map(|(pane, facts)| {
            let fact = match &facts.laid {
                Some(laid) => facts.sessions.iter().rev().find(|fact| laid.is(fact))?,
                None => facts
                    .sessions
                    .iter()
                    .rev()
                    .find(|fact| fact.account.is_some())?,
            };
            Some(Reported {
                pane,
                runtime: &fact.runtime,
                session: fact.session.as_deref(),
                variables: fact.account.as_deref()?,
                start: fact.account_start,
            })
        })
    }

    /// What the core has heard from the agent hook in `pane`, the id the
    /// facts are kept under: no report, reports that named no session, or a
    /// report that named one. A spawn that waits for its child's session
    /// logs it, so a hook that never reached the core reads apart from a
    /// session the engine has not taken.
    pub(crate) fn heard(&self, pane: &str) -> Heard {
        match self.panes.get(pane) {
            None => Heard::Nothing,
            Some(facts) if facts.sessions.iter().any(|fact| fact.session.is_some()) => {
                Heard::Session
            }
            Some(_) => Heard::Report,
        }
    }

    /// Whether a projection moved what the panes' accounts are read from
    /// since the last call ([`Self::reported_accounts`]).
    pub(crate) fn take_laid_moved(&mut self) -> bool {
        std::mem::take(&mut self.laid_moved)
    }

    /// Lays the facts on `payload`'s agents and answers each agent pane's
    /// hook tokens, by `payload`'s own pane id. `key` turns that id into the
    /// one the facts are kept under; `owns` says which kept ids this payload
    /// speaks for, so a pane it no longer lists, or lists without the agent
    /// it had, has its facts dropped.
    pub(crate) fn lay(
        &mut self,
        payload: &mut SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
    ) -> BTreeMap<String, PaneHookTokens> {
        let mut tokens = BTreeMap::new();
        let mut moved = false;
        for agent in &mut payload.agents {
            agent.hook = Hook::default();
            agent.hook_refused = None;
            agent.hook_asked = None;
            let Some(pane) = agent.pane_id.clone().or_else(|| agent.id.clone()) else {
                continue;
            };
            let Some(facts) = self.panes.get_mut(&key(&pane)) else {
                continue;
            };
            if !facts.seen_agent {
                facts.seen_agent = true;
                moved = true;
            }
            if let Some(named) = engine_session(agent)
                && facts.engine_session.as_deref() != Some(named)
            {
                // The engine naming another session than before is newer than
                // every report so far; its first naming is not.
                if facts.engine_session.is_some() {
                    facts.reported_since_engine = false;
                }
                facts.engine_session = Some(named.to_owned());
                moved = true;
            }
            let at = bound_at(facts, agent);
            let laid = at.map(|at| LaidSession::of(&facts.sessions[at]));
            if facts.laid != laid {
                facts.laid = laid;
                self.laid_moved = true;
            }
            let Some(fact) = at.and_then(|at| facts.sessions.get_mut(at)) else {
                continue;
            };
            end_by_session_read(fact, agent);
            follow_dialog(fact, agent);
            let asks_on_screen = asks_on_screen(fact);
            if asks_on_screen && follow_question(fact, agent) {
                moved = true;
            }
            if fact.settle_busy() {
                moved = true;
            }
            // An answered dialog leaves the call it allowed running, and the
            // turn that waited on it going on. One no read has shown is not
            // the operator's while the screen of an agent that would show it
            // reads the agent at work: its own reviewer has the request.
            let own_end = ends_waits(fact);
            let asks = match fact.dialog {
                Dialog::Answered => own_end,
                Dialog::Shown => true,
                Dialog::Unseen => {
                    !asks_on_screen
                        || agent_turn::dialog_on_screen(agent) != DialogOnScreen::Working
                }
            };
            let turn = match fact.turn {
                _ if asks && !fact.waiting.is_empty() => Some(HookTurn::Waiting),
                Some(HookTurn::Waiting) if !asks => Some(HookTurn::Working),
                // The turn it ended is not the one the pane runs now: one
                // began while no report could reach the core.
                Some(HookTurn::Done | HookTurn::Idle)
                    if fact.turn_seq == Some(Laid::BeforeThisEngine)
                        && agent_turn::read_running(agent) =>
                {
                    None
                }
                turn => turn,
            };
            // The dialog still holds the pane, but it asks a question: the
            // session read words it while it holds for the engine's state, and
            // between that state's change and its read the row stays a question
            // rather than turning into an approval (`axes::native_user_turn`).
            // Only an agent whose key table says its command comes from the
            // hook (`by_hook`) has it on the row: no other card reads it.
            agent.hook_asked = fact.asked.clone().filter(|_| {
                turn == Some(HookTurn::Waiting)
                    && agent
                        .agent
                        .as_deref()
                        .is_some_and(crate::operator_input::permission_by_hook)
            });
            let question = asks
                && !fact.waiting.is_empty()
                && fact
                    .waiting
                    .iter()
                    .all(|call| hide_session::calls::asks_question(call));
            // Only the turn's end carries the tasks it left running.
            let left = if turn == Some(HookTurn::Done) {
                fact.background
            } else {
                0
            };
            let hook = Hook::reported(turn, question)
                .background(left)
                .tells_cover(fact.tells_cover)
                .counted(fact.began, fact.asks)
                .question_settled(fact.question == Dialog::Answered);
            agent.hook = if own_end {
                hook.over(fact.under_wait)
            } else {
                hook
            };
            agent.hook_refused = fact
                .refused
                .clone()
                .filter(|_| turn == Some(HookTurn::Done));
            // The conversation went on in another session of the agent, one
            // that runs outside the pane (Claude Code's background sessions,
            // whose hooks speak for no pane): this session's last turn is not
            // what the pane shows, so the screen decides, as for an agent whose
            // hook reported no turn.
            if agent_turn::continued_elsewhere(agent) {
                agent.hook = Hook::default();
                agent.hook_refused = None;
                agent.hook_asked = None;
            }
            // Of the subagents counted before this engine, only the ones the
            // session's read on it still proves run.
            let proven = fact
                .counts_before
                .then(|| agent_turn::proven_subagents(agent))
                .flatten()
                .unwrap_or(u32::MAX);
            tokens.insert(
                pane,
                PaneHookTokens {
                    version: Some(fact.version),
                    working: fact.counts.map(|counts| counts.working.min(proven)),
                    done: fact.counts.map(|counts| counts.done),
                    blocked: None,
                    subagents: fact
                        .counts
                        .map_or_else(Vec::new, |_| fact.subagents.clone()),
                },
            );
        }
        let listed: std::collections::BTreeSet<String> = payload
            .panes
            .iter()
            .map(|pane| key(&pane.pane_id))
            .collect();
        let with_agent: std::collections::BTreeSet<String> = payload
            .agents
            .iter()
            .filter_map(|agent| agent.pane_id.as_deref().or(agent.id.as_deref()))
            .map(&key)
            .collect();
        let before = self.panes.len();
        self.panes.retain(|pane, facts| {
            !owns(pane)
                || (listed.contains(pane) && (with_agent.contains(pane) || !facts.seen_agent))
        });
        // A cut pane stays one while it is listed: its agent comes back in it.
        self.cut.retain(|pane| !owns(pane) || listed.contains(pane));
        if self.panes.len() != before {
            self.laid_moved = true;
        }
        if moved || self.panes.len() != before {
            self.save();
        }
        tokens
    }

    /// The engine that read the panes `owns` speaks for ended with its
    /// device's link: every turn and approval it holds was laid or reported
    /// before the next engine, whose state sequences count from the start
    /// again, so any state that engine reads comes after them. Memory only,
    /// as the turns are.
    pub(crate) fn engine_ended(&mut self, owns: impl Fn(&str) -> bool) {
        for (pane, facts) in self.panes.iter_mut().filter(|(pane, _)| owns(pane)) {
            // An agent at work when its engine went is cut, unless it
            // reports again from the holder that kept it.
            if facts.busy() && self.cut.len() < PANE_LIMIT {
                self.cut.insert(pane.clone());
            }
            for fact in &mut facts.sessions {
                fact.tells_cover = false;
                // What the turn's end left running may have ended unheard:
                // the next engine's read of the session says what runs.
                fact.background = 0;
                fact.counts_before = true;
                if fact.turn.is_some() {
                    fact.turn_seq = Some(Laid::BeforeThisEngine);
                }
                if !fact.waiting.is_empty() {
                    fact.waiting_seq = Some(Laid::BeforeThisEngine);
                }
                // Only the next engine's own read of the dialog shows it.
                if fact.dialog == Dialog::Shown {
                    fact.dialog = Dialog::Unseen;
                }
            }
        }
    }

    /// Whether `pane`'s agent was cut mid-turn and no heal has settled it
    /// yet.
    pub(crate) fn cut_pending(&self, pane: &str) -> bool {
        self.cut.contains(pane)
    }

    /// Whether `pane`'s agent was cut mid-turn, for the heal that resumed
    /// it, spending the cut: the heal reads it once.
    pub(crate) fn take_cut(&mut self, pane: &str) -> bool {
        self.cut.remove(pane)
    }

    /// `pane`'s agent reported again with no heal behind it: the holder
    /// kept it running, so nothing cut it.
    pub(crate) fn forget_cut(&mut self, pane: &str) {
        self.cut.remove(pane);
    }

    fn save(&self) {
        if let Some(file) = &self.file {
            file.save(self.panes.clone());
        }
    }
}

/// The session id the engine names for `agent`, when it names one by id.
fn engine_session(agent: &SessionAgentPayload) -> Option<&str> {
    agent
        .agent_session
        .as_ref()
        .filter(|session| session.kind == "id")
        .map(|session| session.value.as_str())
}

/// Ends the hook's running or waiting turn when the session read, made under
/// a later engine state than the one the turn was first laid under, finds
/// the session's last turn ended while the engine reads the agent at rest or
/// stopped on a screen it names (`agent_turn::read_ends_hook_turn`). The turn
/// stands until the session's next hook event or that read; how it ended is
/// the turn's to say (`agent_turn`, from the same read). A wait whose hook reports its own end
/// (`Hooks::ends_waits`) may stand over that finished turn, so a read of the
/// turn's end says nothing of it.
fn end_by_session_read(fact: &mut SessionFact, agent: &SessionAgentPayload) {
    close_answered_waits(fact, agent);
    if fact.turn == Some(HookTurn::Waiting) && ends_waits(fact) {
        return;
    }
    if fact.turn.is_some() && fact.turn_seq.is_none() {
        fact.turn_seq = agent.state_change_seq.map(Laid::At);
    }
    let (Some(HookTurn::Working | HookTurn::Waiting), Some(since)) = (fact.turn, fact.turn_seq)
    else {
        return;
    };
    fact.turn = match agent_turn::read_ends_hook_turn(agent, |read| since.before(read)) {
        Some(ReadEnd::Finished(refused)) => {
            // The record says why no hook event did (Codex's refused turn,
            // Grok's, one Claude Code's own compaction failed).
            fact.refused = refused.map(|refusal| TurnRefused {
                refusal,
                at_unix_ms: crate::runtime::unix_milliseconds(),
            });
            Some(HookTurn::Done)
        }
        // A stop closes every dialog of the turn, a subagent's too.
        Some(ReadEnd::Stopped) => {
            fact.waiting.clear();
            fact.waiting_seq = None;
            Some(HookTurn::Idle)
        }
        None => return,
    };
}

/// Ends each open approval whose call the session read, made under a later
/// engine state than the one the approval was first laid under, finds a
/// result for: the call ran, or the operator refused it in the dialog,
/// which sends no hook event and lets the turn go on writing (D-9, D-10).
fn close_answered_waits(fact: &mut SessionFact, agent: &SessionAgentPayload) {
    if fact.waiting.is_empty() {
        return;
    }
    if fact.waiting_seq.is_none() {
        fact.waiting_seq = agent.state_change_seq.map(Laid::At);
    }
    let Some(since) = fact.waiting_seq else {
        return;
    };
    let answered = agent_turn::calls_answered_after(agent, |read| since.before(read));
    if !answered.is_empty() {
        fact.waiting.retain(|open| !answered.contains(open));
    }
}

/// Follows the permission dialog of the session's open wait, a call's
/// approval or a turn that waits on the operator, on the screen: the engine
/// reading the agent blocked shows it, and a later read of the agent working
/// or at rest says the operator answered it, which no hook event says until
/// the call it allowed ends. A read of the agent blocked again (the next
/// call's dialog, or this one drawn again) holds the row again; a wait whose
/// dialog the engine never read blocked stands until the hook or the session
/// read ends it, as before.
fn follow_dialog(fact: &mut SessionFact, agent: &SessionAgentPayload) {
    if fact.waiting.is_empty() && fact.turn != Some(HookTurn::Waiting) {
        fact.dialog = Dialog::Unseen;
        return;
    }
    fact.dialog = match (agent_turn::dialog_on_screen(agent), fact.dialog) {
        (DialogOnScreen::Shown, _) => Dialog::Shown,
        (DialogOnScreen::Working | DialogOnScreen::Resting, Dialog::Shown) => Dialog::Answered,
        (_, kept) => kept,
    };
}

/// Whether the session's agent shows on its screen every ask of its own that
/// stands (`Hooks::asks_on_screen`).
fn asks_on_screen(fact: &SessionFact) -> bool {
    hide_agent_adapter::definition::builtin_hooks(&fact.runtime)
        .is_some_and(hide_agent_adapter::definition::Hooks::asks_on_screen)
}

/// Whether the session's hook reports the end of a wait it reported
/// (`Hooks::ends_waits`).
fn ends_waits(fact: &SessionFact) -> bool {
    hide_agent_adapter::definition::builtin_hooks(&fact.runtime)
        .is_some_and(hide_agent_adapter::definition::Hooks::ends_waits)
}

/// Follows the question a running turn asks beside its work (Codex's
/// `request_user_input_async`) on the screen, for an agent that shows it
/// there as long as it stands: read blocked and then at work in the same
/// turn, the question was settled, by an answer the session file will tell or
/// by a skip nothing records. The turn's end takes an unanswered question off
/// the screen too, so what the screen shows then settles nothing, and the
/// question stays the operator's. The next question shows again. Answers
/// whether what is kept across a restart moved.
fn follow_question(fact: &mut SessionFact, agent: &SessionAgentPayload) -> bool {
    let before = fact.question.unsettled();
    fact.question = match (
        fact.turn,
        agent_turn::dialog_on_screen(agent),
        fact.question,
    ) {
        (Some(HookTurn::Working), DialogOnScreen::Shown, _) => Dialog::Shown,
        (Some(HookTurn::Working), DialogOnScreen::Working, Dialog::Shown) => Dialog::Answered,
        (Some(HookTurn::Done | HookTurn::Idle), _, Dialog::Shown) => Dialog::Unseen,
        (_, _, kept) => kept,
    };
    before != fact.question.unsettled()
}

/// The session fact that speaks for `agent`: of the agent's runtime, and the
/// session the engine reports for it when the engine names one by id. Where none has
/// that id and a hook reported since the engine last changed the id it names, the
/// session that reported last speaks: the hook proves its process runs in
/// the pane, and the engine can keep naming the session of an agent that ended
/// there.
fn bound_at(facts: &PaneFacts, agent: &SessionAgentPayload) -> Option<usize> {
    let runtime = hide_agent_adapter::adapter(agent.agent.as_deref()?)?.id;
    let reported = engine_session(agent);
    let named = facts.sessions.iter().rposition(|fact| {
        fact.runtime == runtime
            && match (reported, fact.session.as_deref()) {
                (Some(reported), Some(kept)) => reported == kept,
                _ => true,
            }
    });
    named.or_else(|| {
        facts
            .reported_since_engine
            .then(|| {
                facts
                    .sessions
                    .iter()
                    .rposition(|fact| fact.runtime == runtime)
            })
            .flatten()
    })
}

/// A pane's facts from the records its hooks kept: no turn, which no record
/// before this one carried, and counts for an agent whose hooks count.
fn seeded_facts(records: Vec<hide_agent_hooks::counters::SessionRecord>) -> PaneFacts {
    let sessions = records
        .into_iter()
        .rev()
        .take(SESSIONS_PER_PANE)
        .rev()
        .map(|record| SessionFact {
            refused: None,
            counts: hide_agent_adapter::adapter(&record.agent)
                .and_then(|adapter| adapter.subagent_counts)
                .map(|_| HookCounts {
                    working: record.counters.working,
                    done: record.counters.done,
                }),
            subagents: record.subagents,
            runtime: record.agent,
            version: record.version,
            session: record.session,
            turn: None,
            began: 0,
            asks: 0,
            counts_before: false,
            background: 0,
            busy: matches!(record.turn, Some(HookTurn::Working | HookTurn::Waiting)),
            turn_seq: None,
            under_wait: None,
            tells_cover: false,
            waiting: Vec::new(),
            asked: None,
            waiting_seq: None,
            dialog: Dialog::Unseen,
            question: Dialog::Unseen,
            account: None,
            account_start: 0,
        })
        .collect();
    PaneFacts {
        sessions,
        ..PaneFacts::default()
    }
}

fn stored_part_moved(before: &PaneFacts, after: &PaneFacts) -> bool {
    before.seen_agent != after.seen_agent
        || before.engine_session != after.engine_session
        || before.sessions.len() != after.sessions.len()
        || before
            .sessions
            .iter()
            .zip(&after.sessions)
            .any(|(left, right)| {
                (
                    &left.runtime,
                    left.version,
                    &left.session,
                    left.counts,
                    &left.subagents,
                    &left.account,
                    left.account_start,
                    left.busy,
                ) != (
                    &right.runtime,
                    right.version,
                    &right.session,
                    right.counts,
                    &right.subagents,
                    &right.account,
                    right.account_start,
                    right.busy,
                )
            })
}

fn encode(panes: &BTreeMap<String, PaneFacts>) -> Result<Vec<u8>, String> {
    serde_json::to_vec(&Stored {
        schema_version: SCHEMA_VERSION,
        panes: panes.clone(),
    })
    .map_err(|error| format!("could not be encoded: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(session: Option<&str>, turn: Option<HookTurn>) -> HookStatusReport {
        HookStatusReport {
            runtime: "claude-code".to_owned(),
            version: hide_agent_hooks::HOOK_VERSION,
            session: session.map(str::to_owned),
            turn,
            counts: None,
            subagents: None,
            session_start: false,
            waiting: None,
            account: None,
            refused: None,
            asked: None,
            background: None,
            tells_cover: None,
        }
    }

    #[test]
    fn a_pane_reads_as_heard_only_once_its_hook_reported_and_named_a_session() {
        let mut facts = HookFacts::default();
        assert_eq!(facts.heard("w1:p1"), Heard::Nothing);
        facts
            .record("w1:p1", &report(None, Some(HookTurn::Working)), 1)
            .unwrap();
        assert_eq!(facts.heard("w1:p1"), Heard::Report);
        facts
            .record("w1:p1", &report(Some("s-1"), None), 2)
            .unwrap();
        assert_eq!(facts.heard("w1:p1"), Heard::Session);
        assert_eq!(facts.heard("w1:p2"), Heard::Nothing);
    }

    fn payload(session: &str) -> SessionSnapshotPayload {
        serde_json::from_value(json!({
            "agents": [{"pane_id": "w1:p1", "agent": "claude", "agent_status": "idle",
                "agent_session": {"kind": "id", "value": session}}],
            "panes": [{"pane_id": "w1:p1"}],
        }))
        .unwrap()
    }

    fn lay(
        facts: &mut HookFacts,
        payload: &mut SessionSnapshotPayload,
    ) -> BTreeMap<String, PaneHookTokens> {
        facts.lay(payload, str::to_owned, |pane| !pane.starts_with("remote:"))
    }

    /// Whatever covered the prompt while no report could reach the core is
    /// not known to it, so neither a restart nor a device's lost link keeps
    /// the hook's word that it tells.
    #[test]
    fn a_restart_and_a_lost_link_forget_that_the_hook_tells_what_covers_the_prompt() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("facts.json");
        let tells = |facts: &mut HookFacts| {
            let mut laid = payload("s-1");
            lay(facts, &mut laid);
            laid.agents[0].hook == Hook::reported(None, false).tells_cover(true)
        };
        let told = HookStatusReport {
            tells_cover: Some(true),
            ..report(Some("s-1"), None)
        };
        {
            let mut facts = HookFacts::restore(path.clone(), Vec::new);
            facts.record("w1:p1", &told, 1).unwrap();
            assert!(tells(&mut facts));
            facts.engine_ended(|_| true);
            assert!(!tells(&mut facts));
            facts.record("w1:p1", &told, 2).unwrap();
            assert!(tells(&mut facts));
        }
        let mut facts = HookFacts::restore(path, || unreachable!("saved above"));
        assert_eq!(facts.heard("w1:p1"), Heard::Session);
        assert!(!tells(&mut facts));
    }

    fn laid_turn(facts: &mut HookFacts, session: &str) -> Option<HookTurn> {
        let mut laid = payload(session);
        lay(facts, &mut laid);
        laid.agents[0].hook.turn()
    }

    /// The pane's agent as the engine reads it, `status` at state `seq`, with
    /// what the session read made under that state says of its last turn
    /// and of its tool calls.
    fn read(
        status: &str,
        seq: u64,
        ended: Option<hide_session::turns::TurnEnded>,
        answered: &[&str],
    ) -> SessionSnapshotPayload {
        let mut read = payload("s-1");
        read.agents[0].agent_status = status.into();
        read.agents[0].state_change_seq = Some(seq);
        read.agents[0].facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::read(
                Some(seq),
                ended,
                answered.iter().map(|call| (*call).to_owned()).collect(),
            ),
            ..Default::default()
        });
        read
    }

    /// The turn laid on the agent and the approvals still open after `read`.
    fn after(
        facts: &mut HookFacts,
        mut read: SessionSnapshotPayload,
    ) -> (Option<HookTurn>, Vec<String>) {
        lay(facts, &mut read);
        let open = facts.panes["w1:p1"]
            .sessions
            .last()
            .unwrap()
            .waiting
            .clone();
        (read.agents[0].hook.turn(), open)
    }

    fn asking(call: &str) -> HookStatusReport {
        let mut asking = report(Some("s-1"), Some(HookTurn::Waiting));
        asking.waiting = Some(vec![call.to_owned()]);
        asking
    }

    /// A turn the provider refused keeps why and when on the row while it
    /// stands ended, even with the engine reading the agent at work (Claude
    /// Code waits on its screen for a usage limit's reset); the rest after
    /// it keeps it, and the next turn, or an end without a refusal, clears it.
    #[test]
    fn a_refused_turn_keeps_why_and_when_until_the_next_turn() {
        use hide_node_link::panes::{HookRefusal, RefusalKind};
        let refusal = HookRefusal {
            kind: RefusalKind::Limit,
            line: "You've hit your limit · resets 4pm".to_owned(),
        };
        let refused_at = |facts: &mut HookFacts| {
            let mut laid = read("working", 9, None, &[]);
            lay(facts, &mut laid);
            let agent = &laid.agents[0];
            (
                agent.hook.turn(),
                agent
                    .hook_refused
                    .as_ref()
                    .map(|refused| refused.at_unix_ms),
            )
        };
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 10)
            .unwrap();
        let mut ended = report(Some("s-1"), Some(HookTurn::Done));
        ended.refused = Some(refusal.clone());
        facts.record("w1:p1", &ended, 20).unwrap();
        assert_eq!(refused_at(&mut facts), (Some(HookTurn::Done), Some(20)));
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Idle)), 80)
            .unwrap();
        facts
            .record("w1:p1", &report(Some("s-1"), None), 90)
            .unwrap();
        assert_eq!(refused_at(&mut facts), (Some(HookTurn::Done), Some(20)));
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 100)
            .unwrap();
        assert_eq!(refused_at(&mut facts), (Some(HookTurn::Working), None));
        facts.record("w1:p1", &ended, 110).unwrap();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Done)), 120)
            .unwrap();
        assert_eq!(refused_at(&mut facts), (Some(HookTurn::Done), None));
        facts.record("w1:p1", &ended, 130).unwrap();
        facts.record("w1:p1", &asking("call-1"), 140).unwrap();
        assert_eq!(refused_at(&mut facts), (Some(HookTurn::Waiting), None));
    }

    /// Codex at its usage limit sends no hook event for the turn it refused:
    /// its record ends the turn while its screen shows the notice, which the
    /// engine reads blocked. The row stood working for ever, so nothing could
    /// be sent and the agent could not be moved to another account. A
    /// permission dialog, which the screen reads blocked too, ends no turn.
    #[test]
    fn a_turn_refused_at_the_usage_limit_ends_on_the_read_under_its_notice() {
        use hide_agent_adapter::definition::Asks;
        use hide_session::turns::TurnEnded;
        for (asks, turn) in [
            (Some(Asks::UsageLimit), HookTurn::Done),
            (None, HookTurn::Working),
        ] {
            let mut facts = HookFacts::default();
            facts
                .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 10)
                .unwrap();
            lay(&mut facts, &mut read("working", 9, None, &[]));
            let mut refused = read("blocked", 10, Some(TurnEnded::Completed), &[]);
            refused.agents[0].screen_asks = asks;
            assert_eq!(after(&mut facts, refused).0, Some(turn), "{asks:?}");
        }
    }

    /// A pane's Claude Code moved its conversation to its background sessions
    /// (`/bg` or `←`): the session read finds `continued-in`, so the hook's
    /// last turn of the pane's session is not laid and the screen decides.
    /// Before, the row stood at that turn's end, at rest, while the
    /// conversation worked on the pane's screen.
    #[test]
    fn a_session_that_continued_elsewhere_lays_no_hook_turn() {
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Done)), 10)
            .unwrap();
        let mut ended = read(
            "working",
            9,
            Some(hide_session::turns::TurnEnded::Completed),
            &[],
        );
        lay(&mut facts, &mut ended);
        assert_eq!(ended.agents[0].hook.turn(), Some(HookTurn::Done));
        let mut moved = payload("s-1");
        moved.agents[0].agent_status = "working".into();
        moved.agents[0].state_change_seq = Some(12);
        moved.agents[0].facts = Some(crate::request_view::RowFacts {
            record: crate::agent_state::agent_turn::Record::continued_elsewhere(12),
            ..Default::default()
        });
        lay(&mut facts, &mut moved);
        assert_eq!(moved.agents[0].hook.turn(), None);
    }

    /// The command a permission request asks to run stands on an agent whose
    /// key table says its hook names it, while its hook says the turn waits,
    /// and ends with the session's next report of any kind: a patch allowed
    /// or a command refused in the dialog sends none that is certain.
    #[test]
    fn the_command_a_request_asks_to_run_ends_with_the_sessions_next_report() {
        use hide_node_link::panes::HookAsked;
        let codex = |session: &str, turn: Option<HookTurn>, command: Option<&str>| {
            let mut said = report(Some(session), turn);
            "codex".clone_into(&mut said.runtime);
            said.asked = command.and_then(HookAsked::of);
            said
        };
        // The agent's row as the pane's engine lists it, bound to `session`.
        let laid = |facts: &mut HookFacts, agent: &str, session: &str| {
            let mut read = payload(session);
            read.agents[0].agent = Some(agent.to_owned());
            lay(facts, &mut read);
            (
                read.agents[0].hook.turn(),
                read.agents[0]
                    .hook_asked
                    .as_ref()
                    .map(|asked| asked.command.clone()),
            )
        };
        let waiting = |command: &str| (Some(HookTurn::Waiting), Some(command.to_owned()));
        let mut facts = HookFacts::default();
        let ask = |facts: &mut HookFacts, command: &str, at| {
            facts
                .record(
                    "w1:p1",
                    &codex("s-1", Some(HookTurn::Waiting), Some(command)),
                    at,
                )
                .unwrap();
        };
        ask(&mut facts, "cargo test", 10);
        assert_eq!(laid(&mut facts, "codex", "s-1"), waiting("cargo test"));
        // The next request replaces it, and one that names none ends it.
        ask(&mut facts, "git push", 20);
        assert_eq!(laid(&mut facts, "codex", "s-1"), waiting("git push"));
        facts
            .record("w1:p1", &codex("s-1", Some(HookTurn::Waiting), None), 30)
            .unwrap();
        assert_eq!(
            laid(&mut facts, "codex", "s-1"),
            (Some(HookTurn::Waiting), None)
        );
        // A refused or allowed command is followed by a report that says no
        // turn (a count), one that says the turn goes on, or an interrupt.
        for (next, after) in [
            (codex("s-1", None, None), Some(HookTurn::Waiting)),
            (
                codex("s-1", Some(HookTurn::Working), None),
                Some(HookTurn::Working),
            ),
            (
                codex("s-1", Some(HookTurn::Idle), None),
                Some(HookTurn::Idle),
            ),
            (
                codex("s-1", Some(HookTurn::Done), None),
                Some(HookTurn::Done),
            ),
        ] {
            ask(&mut facts, "rm -r build", 40);
            facts.record("w1:p1", &next, 50).unwrap();
            assert_eq!(laid(&mut facts, "codex", "s-1"), (after, None));
        }
        // A session start ends it too, whatever the start carries.
        ask(&mut facts, "rm -r build", 60);
        let mut start = codex("s-1", None, Some("rm -r build"));
        start.session_start = true;
        facts.record("w1:p1", &start, 70).unwrap();
        assert_eq!(laid(&mut facts, "codex", "s-1"), (None, None));
        // Two sessions kept in one pane each have their own, and a report of
        // one ends only its own.
        ask(&mut facts, "make a", 80);
        facts
            .record(
                "w1:p1",
                &codex("s-2", Some(HookTurn::Waiting), Some("make b")),
                90,
            )
            .unwrap();
        assert_eq!(laid(&mut facts, "codex", "s-1"), waiting("make a"));
        assert_eq!(laid(&mut facts, "codex", "s-2"), waiting("make b"));
        facts
            .record("w1:p1", &codex("s-2", Some(HookTurn::Working), None), 100)
            .unwrap();
        assert_eq!(laid(&mut facts, "codex", "s-1"), waiting("make a"));
        assert_eq!(laid(&mut facts, "codex", "s-2").1, None);
        // An agent whose table does not say its hook names the command has
        // none on its row, though the report carried one.
        let mut claude = report(Some("s-1"), Some(HookTurn::Waiting));
        claude.asked = HookAsked::of("rm -rf build");
        let mut other = HookFacts::default();
        other.record("w1:p1", &claude, 10).unwrap();
        assert_eq!(
            laid(&mut other, "claude", "s-1"),
            (Some(HookTurn::Waiting), None)
        );
        // A pane that restarts, listed no more, loses its facts and the command.
        let mut gone: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [], "panes": []})).unwrap();
        lay(&mut facts, &mut gone);
        assert_eq!(laid(&mut facts, "codex", "s-1"), (None, None));
        // A command past the report's limit is refused, never kept whole.
        let mut oversize = codex("s-1", Some(HookTurn::Waiting), None);
        oversize.asked = Some(HookAsked {
            command: "x".repeat(hide_agent_hooks::report::ASKED_COMMAND_LIMIT + 1),
            cut: false,
            patch: false,
        });
        assert_eq!(
            facts.record("w1:p1", &oversize, 110).unwrap_err(),
            "hook_asked_invalid"
        );
    }

    /// A device's engine goes with its link and the next link's engine counts
    /// its states from the start again: a turn the hook last said was
    /// running when the link went down ends once that next engine reads the
    /// agent at rest and the session read under that state says the turn
    /// ended. A lower sequence alone, read as if it were the same engine's,
    /// never ended it, and the restore's unknown step does not either.
    /// A session's start keeps the account it reported through a restart;
    /// facts an earlier build saved, with no account, read as before.
    #[test]
    fn a_reported_account_is_kept_and_facts_saved_before_it_read_as_before() {
        let mut facts = HookFacts::default();
        let mut started = report(Some("s-1"), None);
        started.session_start = true;
        started.account = Some(vec![("CLAUDE_CONFIG_DIR".into(), "/accounts/a".into())]);
        assert!(facts.record("w1:p1", &started, 0).unwrap().changed);
        let saved = encode(&facts.panes).unwrap();
        let stored: Stored = serde_json::from_slice(&saved).unwrap();
        let restored = HookFacts {
            panes: stored.panes,
            account_start: 1,
            file: None,
            cut: Default::default(),
            laid_moved: false,
        };

        let reported: Vec<_> = restored
            .reported_accounts()
            .map(|r| (r.pane, r.session, r.variables.to_vec()))
            .collect();
        assert_eq!(
            reported,
            [(
                "w1:p1",
                Some("s-1"),
                vec![("CLAUDE_CONFIG_DIR".to_owned(), "/accounts/a".to_owned())]
            )]
        );
        // A later event of the session says nothing of it and keeps it.
        let mut facts = restored;
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 0)
            .unwrap();
        assert_eq!(facts.reported_accounts().count(), 1);
        let older: Stored = serde_json::from_value(serde_json::json!({
            "schema_version": SCHEMA_VERSION,
            "panes": {"w1:p2": {"sessions": [{"runtime": "claude-code", "version": 1, "session": "s-2", "counts": null}], "seen_agent": true}},
        }))
        .unwrap();
        let older = HookFacts {
            panes: older.panes,
            account_start: 0,
            file: None,
            cut: Default::default(),
            laid_moved: false,
        };

        assert_eq!(older.reported_accounts().count(), 0);
    }

    /// #2889: a session another program in the pane starts (a `claude -p`
    /// the agent runs with another `CLAUDE_CONFIG_DIR`) reports its own
    /// account after the agent's, through the same hooks; the pane keeps the
    /// account of the session the engine names for its agent, and takes the
    /// new one once the engine names that session.
    #[test]
    fn the_pane_s_account_is_its_agent_s_session_s_not_a_later_one_s_in_the_pane() {
        let started = |session: &str, folder: &str| {
            let mut started = report(Some(session), None);
            started.session_start = true;
            started.account = Some(vec![("CLAUDE_CONFIG_DIR".into(), folder.into())]);
            started
        };
        let account = |facts: &HookFacts| {
            facts
                .reported_accounts()
                .map(|r| (r.session.map(str::to_owned), r.variables[0].1.clone()))
                .collect::<Vec<_>>()
        };
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &started("own", "/accounts/a"), 0)
            .unwrap();
        lay(&mut facts, &mut payload("own"));
        facts
            .record("w1:p1", &started("nested", "/accounts/b"), 0)
            .unwrap();
        assert_eq!(
            account(&facts),
            [(Some("own".to_owned()), "/accounts/a".to_owned())]
        );

        // The agent started again in the pane with the other account: the
        // engine names its session, and its account is the pane's.
        lay(&mut facts, &mut payload("nested"));
        assert_eq!(
            account(&facts),
            [(Some("nested".to_owned()), "/accounts/b".to_owned())]
        );

        // Codex follows in the pane, its session named by a path: the engine
        // keeps the id it last named, and Codex's own start is the account.
        facts.take_laid_moved();
        let mut codex = started("rollout", "/accounts/codex");
        codex.runtime = "codex".to_owned();
        facts.record("w1:p1", &codex, 0).unwrap();
        let mut path: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [{"pane_id": "w1:p1", "agent": "codex", "agent_status": "idle",
                "agent_session": {"kind": "path", "value": "/sessions/rollout.jsonl"}}],
            "panes": [{"pane_id": "w1:p1"}],
        }))
        .unwrap();
        lay(&mut facts, &mut path);
        assert_eq!(
            account(&facts),
            [(Some("rollout".to_owned()), "/accounts/codex".to_owned())]
        );
        assert!(facts.take_laid_moved());
        assert!(!facts.take_laid_moved(), "taken once");

        // A restart keeps no laid session: the start that reported last
        // speaks until the next projection lays one.
        let saved = encode(&facts.panes).unwrap();
        let stored: Stored = serde_json::from_slice(&saved).unwrap();
        let restored = HookFacts {
            panes: stored.panes,
            ..HookFacts::default()
        };
        assert_eq!(
            account(&restored),
            [(Some("rollout".to_owned()), "/accounts/codex".to_owned())]
        );
    }

    /// A session's report names its running subagents with its counts: the
    /// pane's tokens carry them, a restart keeps them, a report of the turn
    /// alone leaves them, and counts from a helper that names none clear them.
    #[test]
    fn the_named_subagents_go_with_the_counts_through_a_restart() {
        let explore = HookSubagent {
            id: "a1".to_owned(),
            kind: Some("Explore".to_owned()),
            task: Some("find the login code".to_owned()),
            started_unix_ms: Some(5),
        };
        let counted = |subagents: Option<Vec<HookSubagent>>| {
            let mut counted = report(Some("s-1"), Some(HookTurn::Working));
            counted.counts = Some(HookCounts {
                working: 2,
                done: 0,
            });
            counted.subagents = subagents;
            counted
        };
        let laid = |facts: &mut HookFacts| {
            let mut laid = payload("s-1");
            lay(facts, &mut laid).remove("w1:p1").unwrap().subagents
        };
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &counted(Some(vec![explore.clone()])), 0)
            .unwrap();
        assert_eq!(laid(&mut facts), std::slice::from_ref(&explore));
        let stored: Stored = serde_json::from_slice(&encode(&facts.panes).unwrap()).unwrap();
        let mut facts = HookFacts {
            panes: stored.panes,
            account_start: 0,
            file: None,
            cut: Default::default(),
            laid_moved: false,
        };

        assert_eq!(laid(&mut facts), std::slice::from_ref(&explore));
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Done)), 1)
            .unwrap();
        assert_eq!(laid(&mut facts), std::slice::from_ref(&explore));
        let mut renamed = explore.clone();
        renamed.task = Some("read the router".to_owned());
        assert!(
            facts
                .record("w1:p1", &counted(Some(vec![renamed])), 2)
                .unwrap()
                .changed,
            "a subagent's new words are a change to save"
        );
        facts.record("w1:p1", &counted(None), 3).unwrap();
        assert!(laid(&mut facts).is_empty());
    }

    #[test]
    fn a_turn_from_an_engine_that_ended_ends_on_the_next_engines_read_of_it_at_rest() {
        use hide_session::turns::TurnEnded::Completed;
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 0)
            .unwrap();
        let working = Some(HookTurn::Working);
        assert_eq!(after(&mut facts, read("working", 57, None, &[])).0, working);
        assert_eq!(
            after(&mut facts, read("done", 2, Some(Completed), &[])).0,
            working,
            "a state of the same engine before the turn's ends nothing"
        );

        facts.engine_ended(|_| true);
        assert_eq!(after(&mut facts, read("unknown", 0, None, &[])).0, working);
        assert_eq!(
            after(&mut facts, read("unknown", 0, Some(Completed), &[])).0,
            working,
            "a restored pane not yet read again is not at rest"
        );
        assert_eq!(
            after(&mut facts, read("idle", 2, None, &[])).0,
            working,
            "at rest, with no session read saying the turn ended"
        );
        let done = Some(HookTurn::Done);
        assert_eq!(
            after(&mut facts, read("done", 2, Some(Completed), &[])).0,
            done
        );
        assert_eq!(
            after(&mut facts, read("done", 2, Some(Completed), &[])).0,
            done
        );
    }

    /// What a hook reports once the engine that laid its turn ended speaks
    /// for the next engine: a turn or approvals it says again, unchanged,
    /// are laid again under that engine's state, so a session read of the
    /// turn before them, under that same state, ends neither.
    #[test]
    fn a_turn_reported_again_after_its_engine_ended_is_laid_under_the_next_one() {
        use hide_session::turns::TurnEnded::Completed;
        let mut facts = HookFacts::default();
        facts.record("w1:p1", &asking("call-1"), 0).unwrap();
        after(&mut facts, read("blocked", 57, None, &[]));
        facts.engine_ended(|_| true);
        facts.record("w1:p1", &asking("call-1"), 0).unwrap();
        assert_eq!(
            after(&mut facts, read("idle", 2, Some(Completed), &["call-1"])),
            (Some(HookTurn::Waiting), vec!["call-1".to_owned()])
        );
        assert_eq!(
            after(&mut facts, read("idle", 3, Some(Completed), &["call-1"])),
            (Some(HookTurn::Done), Vec::new()),
            "a read under a later state of the next engine ends them"
        );
    }

    /// An approval open when its engine ended closes on the next engine's
    /// session read that finds its call's result, working or not (D-10); a
    /// read that finds no result, or the restore's unknown step, leaves it.
    #[test]
    fn an_approval_from_an_engine_that_ended_closes_on_the_next_engines_read_of_its_answer() {
        let mut facts = HookFacts::default();
        facts.record("w1:p1", &asking("call-1"), 0).unwrap();
        after(&mut facts, read("blocked", 57, None, &[]));
        facts.engine_ended(|_| true);
        let open = vec!["call-1".to_owned()];
        assert_eq!(after(&mut facts, read("unknown", 0, None, &[])).1, open);
        assert_eq!(after(&mut facts, read("working", 1, None, &[])).1, open);
        assert_eq!(
            after(&mut facts, read("working", 1, None, &["call-1"])),
            (Some(HookTurn::Waiting), Vec::new())
        );
    }

    /// The end of one device's engine leaves every pane it does not speak
    /// for as it was.
    #[test]
    fn an_engine_that_ended_leaves_the_turns_of_other_panes_as_they_were() {
        let mut facts = HookFacts::default();
        for pane in ["w1:p1", "remote:mini:pane:t1"] {
            facts
                .record(pane, &report(Some("s-1"), Some(HookTurn::Working)), 0)
                .unwrap();
        }
        let mut both = read("working", 57, None, &[]);
        let mut device = both.agents[0].clone();
        device.pane_id = Some("remote:mini:pane:t1".to_owned());
        both.agents.push(device);
        both.panes
            .push(serde_json::from_value(json!({"pane_id": "remote:mini:pane:t1"})).unwrap());
        facts.lay(&mut both, str::to_owned, |_| true);
        facts.engine_ended(|pane| crate::address::is_pane_of(pane, "mini"));
        let anchor = |facts: &HookFacts, pane: &str| facts.panes[pane].sessions[0].turn_seq;
        assert_eq!(anchor(&facts, "w1:p1"), Some(Laid::At(57)));
        assert_eq!(
            anchor(&facts, "remote:mini:pane:t1"),
            Some(Laid::BeforeThisEngine)
        );
    }

    /// An agent started again in its pane: the engine can keep naming the session
    /// that ended there, and the session the hook reported since speaks for
    /// the pane until the engine names yet another one.
    #[test]
    fn the_session_the_hook_reported_since_the_engine_last_changed_its_id_speaks_for_the_pane() {
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-new"), Some(HookTurn::Working)), 0)
            .unwrap();
        assert_eq!(laid_turn(&mut facts, "s-old"), Some(HookTurn::Working));
        // The engine names another session after the report: the engine is the newer
        // word, and no fact of that session is kept.
        assert_eq!(laid_turn(&mut facts, "s-other"), None);
        // The hook reports again: its session speaks again.
        facts
            .record("w1:p1", &report(Some("s-new"), Some(HookTurn::Done)), 0)
            .unwrap();
        assert_eq!(laid_turn(&mut facts, "s-other"), Some(HookTurn::Done));
        // A session the engine names that has its own fact keeps speaking, even
        // when another session in the pane reported later (`claude -p`).
        facts
            .record(
                "w1:p1",
                &report(Some("s-other"), Some(HookTurn::Waiting)),
                0,
            )
            .unwrap();
        facts
            .record(
                "w1:p1",
                &report(Some("s-print"), Some(HookTurn::Working)),
                0,
            )
            .unwrap();
        assert_eq!(laid_turn(&mut facts, "s-other"), Some(HookTurn::Waiting));
    }

    #[test]
    fn a_turn_is_laid_for_the_panes_own_session_with_its_version() {
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 0)
            .unwrap();
        let mut laid = payload("s-1");
        let tokens = lay(&mut facts, &mut laid);
        assert_eq!(laid.agents[0].hook.turn(), Some(HookTurn::Working));
        assert_eq!(
            tokens["w1:p1"].version,
            Some(hide_agent_hooks::HOOK_VERSION)
        );
        assert_eq!(laid_turn(&mut facts, "another"), None);
    }

    #[test]
    fn a_nested_session_never_takes_the_panes_own_sessions_place() {
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("pane"), Some(HookTurn::Done)), 0)
            .unwrap();
        let mut nested = report(Some("nested"), Some(HookTurn::Working));
        nested.counts = Some(HookCounts {
            working: 0,
            done: 0,
        });
        facts.record("w1:p1", &nested, 0).unwrap();
        assert_eq!(laid_turn(&mut facts, "pane"), Some(HookTurn::Done));
    }

    #[test]
    fn an_idle_prompt_ends_an_interrupted_turn_and_leaves_a_finished_one_finished() {
        let mut facts = HookFacts::default();
        let idle = report(Some("s-1"), Some(HookTurn::Idle));
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 0)
            .unwrap();
        facts.record("w1:p1", &idle, 0).unwrap();
        assert_eq!(laid_turn(&mut facts, "s-1"), Some(HookTurn::Idle));
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Done)), 0)
            .unwrap();
        assert!(!facts.record("w1:p1", &idle, 0).unwrap().changed);
        assert_eq!(laid_turn(&mut facts, "s-1"), Some(HookTurn::Done));
    }

    #[test]
    fn a_pane_whose_agent_ended_or_that_closed_loses_its_facts() {
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Done)), 0)
            .unwrap();
        // Before the engine lists the agent, its pane keeps the report.
        let mut empty: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [], "panes": [{"pane_id": "w1:p1"}]})).unwrap();
        lay(&mut facts, &mut empty);
        assert_eq!(facts.panes.len(), 1);
        lay(&mut facts, &mut payload("s-1"));
        lay(&mut facts, &mut empty);
        assert!(
            facts.panes.is_empty(),
            "the agent the engine listed is gone"
        );
        facts
            .record("w1:p1", &report(Some("s-1"), None), 0)
            .unwrap();
        let mut closed: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [], "panes": []})).unwrap();
        lay(&mut facts, &mut closed);
        assert!(facts.panes.is_empty(), "the pane closed");
    }

    #[test]
    fn a_device_payload_drops_none_of_this_machines_facts() {
        let mut facts = HookFacts::default();
        facts.record("w1:p1", &report(None, None), 0).unwrap();
        let mut device: SessionSnapshotPayload =
            serde_json::from_value(json!({"agents": [], "panes": []})).unwrap();
        facts.lay(
            &mut device,
            |pane| format!("remote:d:pane:{pane}"),
            |pane| pane.starts_with("remote:d:pane:"),
        );
        assert_eq!(facts.panes.len(), 1);
    }

    #[test]
    fn a_session_start_clears_the_turn_and_repeats_change_nothing() {
        let mut facts = HookFacts::default();
        let working = report(Some("s-1"), Some(HookTurn::Working));
        assert!(facts.record("w1:p1", &working, 0).unwrap().changed);
        assert!(!facts.record("w1:p1", &working, 0).unwrap().changed);
        let mut start = report(Some("s-1"), None);
        start.session_start = true;
        assert!(facts.record("w1:p1", &start, 0).unwrap().changed);
        assert_eq!(laid_turn(&mut facts, "s-1"), None);
    }

    #[test]
    fn panes_past_the_limit_are_refused_and_sessions_past_theirs_drop_the_oldest() {
        let mut facts = HookFacts::default();
        for index in 0..PANE_LIMIT {
            facts
                .record(&format!("w1:p{index}"), &report(None, None), 0)
                .unwrap();
        }
        assert_eq!(
            facts.record("w1:extra", &report(None, None), 0),
            Err("hook_facts_full")
        );
        let mut facts = HookFacts::default();
        for index in 0..=SESSIONS_PER_PANE {
            facts
                .record("w1:p1", &report(Some(&format!("s-{index}")), None), 0)
                .unwrap();
        }
        let kept = &facts.panes["w1:p1"].sessions;
        assert_eq!(kept.len(), SESSIONS_PER_PANE);
        assert_eq!(kept[0].session.as_deref(), Some("s-1"));
    }

    #[test]
    fn what_a_restart_keeps_reads_back_without_the_turn() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("hook-facts.json");
        {
            let mut facts = HookFacts::restore(path.clone(), Vec::new);
            let mut counted = report(Some("s-1"), Some(HookTurn::Working));
            counted.counts = Some(HookCounts {
                working: 2,
                done: 1,
            });
            facts.record("w1:p1", &counted, 0).unwrap();
        }
        let mut facts = HookFacts::restore(path, Vec::new);
        let mut laid = payload("s-1");
        let tokens = lay(&mut facts, &mut laid);
        assert_eq!(laid.agents[0].hook.turn(), None);
        assert_eq!(
            (tokens["w1:p1"].working, tokens["w1:p1"].done),
            (Some(2), Some(1))
        );
    }

    /// The first run with no facts file starts from the records the hooks
    /// kept while they reported to the engine, so a running agent stays connected;
    /// a later run reads its own file and never those records again.
    #[test]
    fn a_first_run_keeps_the_panes_the_hooks_recorded_and_reads_them_once() {
        let home = tempfile::tempdir().unwrap();
        let panes = hide_agent_hooks::counters::state_directory(home.path()).unwrap();
        std::fs::create_dir_all(&panes).unwrap();
        std::fs::write(
            panes.join("w1_p1.json"),
            r#"{"working":1,"done":2,"version":8,"agent":"claude-code","session":"s-1"}"#,
        )
        .unwrap();
        std::fs::write(panes.join("stray.json"), "{}").unwrap();
        let state = tempfile::tempdir().unwrap();
        let path = state.path().join("hook-facts.json");
        {
            let mut facts = HookFacts::restore(path.clone(), || {
                hide_agent_hooks::counters::every_pane(home.path(), PANE_LIMIT)
            });
            let tokens = lay(&mut facts, &mut payload("s-1"));
            assert_eq!(
                (
                    tokens["w1:p1"].version,
                    tokens["w1:p1"].working,
                    tokens["w1:p1"].done
                ),
                (Some(8), Some(1), Some(2))
            );
        }
        let mut facts = HookFacts::restore(path, || unreachable!("read once"));
        assert!(lay(&mut facts, &mut payload("s-1")).contains_key("w1:p1"));
    }

    /// The facts file the 1.2.1 daemon wrote for a Claude pane (an isolated
    /// run of that release) reads, and is written back, as the same document:
    /// the engine's session for the pane keeps its key, `herdr_session`.
    #[test]
    fn a_facts_file_release_1_2_1_wrote_is_written_back_as_the_same_document() {
        let written = include_str!("../../tests/fixtures/release-1.2.1/hook-facts.json");
        let stored: Stored = serde_json::from_str(written).unwrap();
        assert_eq!(
            stored.panes["h1:p4"].engine_session.as_deref(),
            Some("c3-session-36709")
        );
        assert_eq!(
            serde_json::to_value(&stored).unwrap(),
            serde_json::from_str::<serde_json::Value>(written).unwrap()
        );
    }

    /// PRD letters-missions-simplify D-19: a pane whose agent was at work
    /// when its daemon went is cut once the next core reads its file, and
    /// one at rest is not; the turn itself is not laid again.
    #[test]
    fn a_pane_busy_when_its_daemon_went_is_cut_once_the_next_core_starts() {
        let root = tempfile::tempdir().unwrap();
        let mut facts = HookFacts::default();
        facts
            .record("w1:p1", &report(Some("s-1"), Some(HookTurn::Working)), 0)
            .unwrap();
        facts
            .record("w1:p2", &report(Some("s-2"), Some(HookTurn::Done)), 0)
            .unwrap();
        let mut asking = report(Some("s-3"), Some(HookTurn::Done));
        asking.waiting = Some(vec!["Bash".to_owned()]);
        facts.record("w1:p3", &asking, 0).unwrap();
        facts
            .record("w1:p4", &report(Some("s-4"), Some(HookTurn::Working)), 0)
            .unwrap();
        let path = root.path().join("facts.json");
        std::fs::write(&path, encode(&facts.panes).unwrap()).unwrap();

        let mut next = HookFacts::restore(path, Vec::new);
        assert!(!next.take_cut("w1:p2"), "at rest");
        assert!(next.take_cut("w1:p3"), "waiting on the operator is at work");
        next.forget_cut("w1:p4");
        assert!(
            !next.take_cut("w1:p4"),
            "it reported with no heal behind it"
        );
        assert_eq!(laid_turn(&mut next, "s-1"), None, "no turn is laid again");
        assert!(next.take_cut("w1:p1"));
        assert!(!next.take_cut("w1:p1"), "taken once");
    }

    /// A skipped question leaves no record, so the session file holds it open
    /// for good: a restart keeps that the screen settled it, and the next
    /// question the screen shows stands again.
    #[test]
    fn a_question_the_screen_settled_stays_settled_across_a_restart_until_the_next_one() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("facts.json");
        let asks = |status: &str| {
            let mut asks = payload("s-1");
            asks.agents[0].agent = Some("codex".to_owned());
            asks.agents[0].agent_status = status.into();
            asks.agents[0].facts = Some(crate::request_view::RowFacts {
                user_turn: Some(hide_session::turns::UserTurnFact {
                    kind: hide_session::turns::UserTurnKind::Question,
                    content: None,
                }),
                ..Default::default()
            });
            asks
        };
        let stands = |facts: &mut HookFacts, status: &str| {
            let mut asks = asks(status);
            lay(facts, &mut asks);
            agent_turn::native_user_turn(&asks.agents[0]).is_some()
        };
        let mut said = report(Some("s-1"), Some(HookTurn::Working));
        "codex".clone_into(&mut said.runtime);
        let mut facts = HookFacts::default();
        facts.record("w1:p1", &said, 0).unwrap();
        assert!(stands(&mut facts, "working"), "no read has shown it yet");
        assert!(stands(&mut facts, "blocked"));
        assert!(!stands(&mut facts, "working"), "the screen went on past it");
        std::fs::write(&path, encode(&facts.panes).unwrap()).unwrap();

        let mut next = HookFacts::restore(path, Vec::new);
        assert!(!stands(&mut next, "working"));
        next.record("w1:p1", &said, 0).unwrap();
        assert!(stands(&mut next, "blocked"), "the next question");
    }

    /// B20: a device's pane whose agent was at work when its link ended is
    /// cut, and stays cut while the next engine lists the pane until its
    /// agent shows; a pane that closed is cut no more.
    #[test]
    fn a_device_pane_busy_when_its_link_ended_is_cut_until_it_closes() {
        let on_mini = |pane: &str| crate::address::scoped_pane_id("mini", pane);
        let mut facts = HookFacts::default();
        for (pane, turn) in [
            (on_mini("w1:p1"), HookTurn::Working),
            (on_mini("w1:p2"), HookTurn::Working),
            (on_mini("w1:p3"), HookTurn::Idle),
            ("w1:p1".to_owned(), HookTurn::Working),
        ] {
            facts
                .record(&pane, &report(Some("s-1"), Some(turn)), 0)
                .unwrap();
        }
        let owns = |pane: &str| crate::address::is_pane_of(pane, "mini");
        facts.engine_ended(owns);
        // The next link's engine lists the first pane, a shell yet.
        let mut listed: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": [], "panes": [{"pane_id": on_mini("w1:p1")}],
        }))
        .unwrap();
        facts.lay(&mut listed, str::to_owned, owns);
        assert!(facts.take_cut(&on_mini("w1:p1")));
        assert!(!facts.take_cut(&on_mini("w1:p2")), "its pane closed");
        assert!(!facts.take_cut(&on_mini("w1:p3")), "at rest");
        assert!(
            !facts.take_cut("w1:p1"),
            "this machine's engine did not end"
        );
    }
}
