//! Memory-only admission and observations. Disk, process and helper work is
//! owned by delivery workers, never by the owner-thread caller.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::delivery::correspondence::Correspondence;
use crate::delivery::doorbell::Turn;
use crate::delivery::ledger::{BELLS, Ledger};
use crate::delivery::mailbox::Exchange;
use crate::delivery::worker::{Authority, Client, KeptLetter, Prepared, PreparedHuman, Proven};
use crate::delivery::{Actor, Command};
use crate::labels::overlay::LabelOverlay;
use crate::sidebar::SessionSnapshotPayload;
use crate::workspace_control::{Caller, Context, Query};

use super::{Runtime, unix_milliseconds};

pub(crate) const OBSERVATION_LIMIT: usize = 2048;

/// Everything that has reached a pane, counted in the order the core saw
/// it, never by the clocks it was stamped with: a screen's or a device's
/// clock can run behind the core's, so only the order says that one fact
/// came after another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Inputs {
    /// The pane's input generation (`Observation::input_generation`).
    pub input_generation: u64,
    /// Hide's own typings (`Observation::hide_typings`).
    pub hide_typings: u64,
}

#[derive(Clone)]
pub(crate) struct Observation {
    pub actor: Actor,
    pub raw_pane_id: String,
    /// This incarnation must already have been observed before a passive
    /// post-tool event can name it. A freshness TTL alone proves no identity.
    pub observed_since_unix_ms: u64,
    pub terminal_id: Option<String>,
    /// The engine's own `agent_status`, read only as a gate on input: whether
    /// the engine knows the agent's state, holds it at its blocked prompt (where
    /// `agent.prompt` refuses), and the clocks of a draft and of the quiet
    /// period. Whether the agent works or waits is `projected`, never this.
    pub status: crate::agent_state::agent_turn::Screen,
    /// Keep identity and input clocks while a read is delayed, but admit no bell.
    pub telemetry_stale: bool,
    pub state_change_seq: Option<u64>,
    /// The engine connection `status` and `state_change_seq` were read on
    /// (`agent_state::ReadConnection::mark`), which a sequence is compared
    /// within (`delivery::watch::StateRead`).
    pub engine: Option<String>,
    pub status_changed_at_unix_ms: u64,
    /// The last input hide routed to this pane: a key, a paste, a phone
    /// write or an agent-find key.
    pub last_input_at_unix_ms: u64,
    /// When the core last read this agent's state (the observe pass that
    /// laid it); it holds until a later read changes it.
    pub observed_at_unix_ms: u64,
    /// The last moment the pane's input was proven submitted: a prompt hook
    /// of the pane's own session, or a phone reply. No key proves it. Input
    /// after it and after the turn's start is an unsent draft.
    pub last_submit_at_unix_ms: u64,
    /// The newest input the operator released by pressing Deliver now on
    /// this pane's waiting letters (`deliver_letters_now`): input up to it is
    /// no draft the bell waits for, since the operator saw the composer above
    /// which the mark sits and chose to ring. Input after it is a draft again.
    pub released_input_at_unix_ms: u64,
    /// How many inputs were noted here, each counted once whatever its
    /// clock says: a writer that read it before an off-lock write knows
    /// after the write whether anyone else's input came meanwhile
    /// (`delivery_pane_unmoved`, `note_pane_send_write`).
    pub input_generation: u64,
    /// The `input_generation` a `hide pane send`'s own write left. While it
    /// is still the newest, the newest input is that sender's and no
    /// person's draft (`Observation::person_draft`); any input noted after
    /// it, or during that write, is not.
    pub pane_send_generation: Option<u64>,
    /// The last input that answered the agent's screen: a key the operator
    /// typed, a phone reply, or a `hide pane send` whose every write landed
    /// (`note_pane_send_answered`). A brief or letter typed before it may be
    /// typed again (`typed::retype_due`); a send that stopped partway or
    /// lost its reply landed input and answered nothing.
    pub answered_at_unix_ms: u64,
    /// The last prompt hook of the pane's own session that ran at rest; 0
    /// until one runs. A turn it started that has ended with no key since
    /// leaves the composer known empty, the moment an agent version's
    /// composer declaration is checked (`composer_check_due`).
    pub hook_submit_at_unix_ms: u64,
    /// How many times Hide itself typed into the pane: a bell, a mission
    /// answer, a brief typed again or its Enter, a 마무리 맡기기's words
    /// (`Runtime::note_hide_typing`). It is no person's draft, so it holds no
    /// bell, but the composer shows it until the agent takes it.
    pub hide_typings: u64,
    /// What had reached the pane, as the core saw it, when the last prompt
    /// hook of its own session that counts as a submission ran: at rest, or
    /// right after the core saw the turn take input with nothing reached
    /// since (`Runtime::note_prompt_submitted`). `None` until one does in
    /// this core's life.
    pub submitted: Option<Inputs>,
    /// What had reached the pane, as the core saw it, when it first saw the
    /// current turn take input (`lay_delivery_turns`), which a prompt hook
    /// that arrives after the engine reported the turn is held to.
    pub at_work: Option<Inputs>,
    /// `hide pane send` writes into the pane that the engine was asked for
    /// and whose input is not noted yet: text may stand in the composer that
    /// no input record shows (`Runtime::begin_pane_send_write`).
    pub writes_in_flight: u32,
    pub session: Option<hide_session::session_activity::SessionActivityRequest>,
    /// The raw session reference value (`agent_session.value`) when valid for
    /// a registration (`coordination::kept_session`), for every agent kind
    /// whether or not it has a session file.
    pub session_value: Option<String>,
    /// The session a thread of this pane reads, for every agent with a
    /// thread reader.
    pub thread: Option<super::session_thread::ThreadReference>,
    pub host_scope: Option<String>,
    pub turn: Turn,
    /// The turn the core decides for the agent (`agent_state::turn_projection`),
    /// laid where the hook's and the session read's facts are laid
    /// (`lay_delivery_turns`). It stands only for the engine state it was laid
    /// under ([`Self::projected_turn`]).
    pub projected: Option<ProjectedTurn>,
    /// The observe pass that last saw the pane (`observe_delivery`). The same
    /// step under the lock lays that pass's turn, so a turn laid by an
    /// earlier pass, which stands for facts this pass may have moved (a
    /// question just read), is never read with this observation.
    pub observed_generation: u64,
    /// Why the session the pane runs cannot be read, while its turn is
    /// [`Turn::Unread`] because the last read refused for a reason reading
    /// again cannot clear (the reader's code). Letters wait on it, so their
    /// senders are told and the row is marked (`held_letters.rs`).
    pub unreadable: Option<String>,
}

/// One `observe_delivery` pass, as the token the same step under the lock
/// lays its turns with (`Runtime::ingest_observed_session` for this machine,
/// [`Runtime::observe_device_session`] for a device). Only that step lays
/// the pane's turn, from the payload and the label overlay that pass read: an
/// ingest of another payload, such as an editor's close status with the
/// overlay the runtime held before, certifies nothing (`lay_delivery_turns`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "only the pass's own step lays its turns"]
pub(super) struct ObservedPass(u64);

/// The core's turn for an agent, as laid on its observation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProjectedTurn {
    /// The engine's `state_change_seq` of the agent the turn was decided from.
    pub seq: Option<u64>,
    pub turn: crate::agent_state::TurnProjection,
    /// The state the turn stands in (`AgentTurnSnapshot::since_unix_ms`).
    pub since: Option<u64>,
    /// Where the turn stands (`agent_state::agent_turn`), the answer ■ and
    /// the screens read: a turn the screen refused, or one whose engine turn
    /// ended unread, is not working here even while `turn.activity` is.
    pub phase: crate::model::TurnPhase,
    /// The observe pass whose facts the turn was laid from
    /// ([`Observation::observed_generation`]).
    pub generation: u64,
    /// When the latest turn began (`agent_turn::row_time`): the running
    /// turn's start, the start of the turn a wait goes on with, or at rest
    /// the start of the turn the agent rested from.
    pub started_at_unix_ms: Option<u64>,
    /// The last time the agent took input and set to work
    /// (`AgentTurn::took_input_at_unix_ms`): input typed before it was
    /// taken, such as a prompt or the answer to a menu.
    pub took_input_at_unix_ms: Option<u64>,
    /// When the turn last rested, while it rests (`AgentTurn::rested_at_unix_ms`).
    pub rested_at_unix_ms: Option<u64>,
}

impl ProjectedTurn {
    /// Since when the agent works, for the wait a letter makes mid-turn:
    /// the turn's start, or, for a turn with no start known, the first
    /// observation of the pane.
    pub(crate) fn working_since(&self, observation: &Observation) -> u64 {
        self.started_at_unix_ms
            .unwrap_or(observation.observed_since_unix_ms)
    }

    /// The last change of the pane, the screen's or the turn's (its start or
    /// its rest), which the quiet period counts from.
    pub(crate) fn changed_at(&self, observation: &Observation) -> u64 {
        observation
            .status_changed_at_unix_ms
            .max(self.started_at_unix_ms.unwrap_or(0))
            .max(self.rested_at_unix_ms.unwrap_or(0))
    }

    /// Whether the turn works.
    pub(crate) fn working(&self) -> bool {
        self.phase == crate::model::TurnPhase::Working
    }
}

/// Each agent's turn as the core made it (`agent_state::agent_turn`), by the
/// agent's pane id in `payload`, which must already carry the hook's and the
/// session read's facts and the turn laid with them.
pub(crate) fn delivery_turns(
    payload: &SessionSnapshotPayload,
) -> Vec<(
    String,
    Option<u64>,
    crate::agent_state::agent_turn::AgentTurn,
)> {
    payload
        .agents
        .iter()
        .filter_map(|agent| {
            let pane = agent.pane_id.as_deref()?;
            let turn = agent
                .turn
                .unwrap_or_else(|| crate::agent_state::agent_turn::AgentTurn::unkept(agent));
            Some((pane.to_owned(), agent.state_change_seq, turn))
        })
        .collect()
}

/// What a target key names for a delivery or pane command, read once by
/// [`Runtime::resolve_target`] and carried to what the command runs on.
pub(crate) enum Target {
    Agent(Box<crate::coordination::AgentRecord>),
    /// A spawn with no registration yet.
    Spawn,
    /// An agent the engine shows in a pane before it registers.
    Observed(Box<Observation>),
    /// An agent of another core, by its address
    /// (`core:<device>:agent:<id>`): no pane or registration of this core.
    /// Only a letter reaches it, and the send reads which paired machine
    /// answers for the address (`Runtime::core_send_target`).
    Core(String),
}

impl Target {
    /// The identity a letter or a watch reaches, if any.
    pub(crate) fn actor(&self) -> Option<&Actor> {
        match self {
            Target::Agent(record) => Some(&record.actor),
            Target::Observed(observation) => Some(&observation.actor),
            Target::Spawn | Target::Core(_) => None,
        }
    }

    /// Whether `stored`, the recipient a letter was recorded with, is the
    /// one this names: the same identity, or for another core's agent the
    /// same address.
    fn names(&self, stored: &Actor) -> bool {
        match self {
            Target::Core(address) => stored
                .core_address()
                .is_some_and(|kept| kept.to_string() == *address),
            _ => self
                .actor()
                .is_some_and(|actor| actor.same_identity(stored)),
        }
    }
}

/// Whether a command's target may be an agent asleep or closed for Reopen
/// closed: a letter waits for it, a watch does not.
fn repeated_kind(command: &Command) -> bool {
    matches!(command, Command::Send { .. })
}

impl Observation {
    /// The core's turn for the pass the pane was last observed in: none
    /// while the read is stale, and none when that pass laid no turn for
    /// the pane (a pane a move this machine runs draws as it was before it,
    /// `overlay_pane_moves`), since an earlier pass's turn may stand for
    /// facts this one moved (a question read while the engine's state stays the
    /// same).
    pub(crate) fn projected_turn(&self) -> Option<&ProjectedTurn> {
        self.projected.as_ref().filter(|projected| {
            !self.telemetry_stale
                && projected.generation == self.observed_generation
                && projected.seq == self.state_change_seq
        })
    }

    /// The state the pane's turn stood in as it was last laid
    /// (`AgentTurnSnapshot::since_unix_ms`): what the operator's waiting line
    /// follows, so a turn the screen does not show is one all the same.
    pub(crate) fn turn_since(&self) -> Option<u64> {
        self.projected.and_then(|projected| projected.since)
    }

    /// The name the agent answers to, apart from where it sits: an agent
    /// the engine gave no name is called by its pane id (`actor.name` restates
    /// the pane), and a pane id is per machine, so it is no name that a
    /// caller on another machine could mean.
    pub(crate) fn given_name(&self) -> Option<&str> {
        (self.actor.name != self.raw_pane_id).then_some(self.actor.name.as_str())
    }

    /// Input hide routed after the last submission, the last time the
    /// agent took input and set to work, and the input the operator last
    /// released: an unsent draft, a prompt Esc brought back, a recalled
    /// input.
    pub(crate) fn unsent_draft(&self) -> bool {
        self.last_input_at_unix_ms
            > self
                .last_submit_at_unix_ms
                .max(self.took_input_at())
                .max(self.released_input_at_unix_ms)
    }

    /// The last time the agent took input and set to work, as its turn was
    /// last laid (`ProjectedTurn::took_input_at_unix_ms`); 0 when it never
    /// did. Input hide sent before it was consumed, such as the answer to a
    /// menu.
    pub(crate) fn took_input_at(&self) -> u64 {
        self.projected
            .and_then(|projected| projected.took_input_at_unix_ms)
            .unwrap_or(0)
    }

    /// The engine's reading of the agent this observation holds.
    pub(crate) fn read(&self) -> crate::delivery::watch::StateRead<'_> {
        crate::delivery::watch::StateRead {
            engine: self.engine.as_deref(),
            status: &self.status,
            seq: self.state_change_seq,
        }
    }

    /// A draft a person may be writing: an unsent draft
    /// ([`Observation::unsent_draft`]) whose newest input is not what a
    /// `hide pane send` wrote. The one rule a pane send is held by.
    pub(crate) fn person_draft(&self) -> bool {
        self.unsent_draft() && self.pane_send_generation != Some(self.input_generation)
    }

    /// Lays the core's turn for the pane. A turn that took input the core had
    /// not seen it take marks what had reached the pane by then (`at_work`):
    /// all a prompt hook arriving after it can have taken.
    pub(crate) fn lay_turn(&mut self, projected: ProjectedTurn) {
        if projected.took_input_at_unix_ms.is_some()
            && self
                .projected
                .is_none_or(|old| old.took_input_at_unix_ms != projected.took_input_at_unix_ms)
        {
            self.at_work = Some(self.inputs());
        }
        self.projected = Some(projected);
    }

    /// What has reached the pane so far, as the core saw it.
    pub(crate) fn inputs(&self) -> Inputs {
        Inputs {
            input_generation: self.input_generation,
            hide_typings: self.hide_typings,
        }
    }

    /// Nothing reached the pane since a prompt hook of its own session took
    /// what its composer held: no key, no `hide pane send`, written or on
    /// its way, no phone reply and no typing of Hide's own, so the composer
    /// shows only what the agent drew there since. Read by the order the
    /// core saw each fact in ([`Inputs`]), never by their times: false until
    /// such a hook runs in this core's life, as after a restart, when a
    /// draft from before could still stand there.
    pub(crate) fn untouched_since_submission(&self) -> bool {
        self.writes_in_flight == 0 && self.submitted == Some(self.inputs())
    }
}

/// Runtime-owned facts read under the runtime lock before `hide agent adopt`
/// commits in the delivery store (`coordination::executor::adopt`).
pub(crate) struct AdoptFacts {
    pub(crate) mission_role: bool,
    pub(crate) same_project: bool,
    pub(crate) caller_project: Option<String>,
    pub(crate) already_registered: bool,
}

/// The panes of the live registrations on each machine, read again only
/// when the ledger is another one than the one they were read from: what a
/// pane read's shells alone are narrowed to.
#[derive(Default)]
pub(crate) struct RegisteredPanes {
    read_from: Option<std::sync::Weak<Ledger>>,
    panes: std::collections::HashMap<String, HashSet<String>>,
}

impl RegisteredPanes {
    /// Reads the panes of `ledger`'s live registrations, unless they were
    /// read from it already: one pass over the registrations a ledger.
    pub(crate) fn read(&mut self, ledger: &Arc<Ledger>) {
        if self
            .read_from
            .as_ref()
            .is_some_and(|read| std::ptr::eq(read.as_ptr(), Arc::as_ptr(ledger)))
        {
            return;
        }
        self.panes.clear();
        for record in ledger
            .agents
            .iter()
            .filter(|record| !record.ended && !record.actor.code_owned())
        {
            self.panes
                .entry(record.actor.device_id.clone())
                .or_default()
                .insert(record.pane.clone());
        }
        self.read_from = Some(Arc::downgrade(ledger));
    }

    /// Whether a live registration on `device` names its pane `pane`.
    pub(crate) fn names(&self, device: &str, pane: &str) -> bool {
        self.panes
            .get(device)
            .is_some_and(|panes| panes.contains(pane))
    }
}

impl Runtime {
    /// `labels` is the device's label overlay, whose session reads say what
    /// an agent waits for; without one, an agent whose read reports turns is
    /// not known to wait for nothing.
    ///
    /// A sync pass calls it only inside the step that lays the pass's turns
    /// (`ingest_observed_session`, [`Self::observe_device_session`]): a tool
    /// or turn-end ask, or a bell, that met an observation whose turn is not
    /// laid yet would read the agent as not working (with-hide/hide-private#560).
    pub(super) fn observe_delivery(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
        host_scope: Option<&str>,
        labels: Option<&LabelOverlay>,
    ) -> ObservedPass {
        self.continue_moved_registrations(device, payload, host_scope);
        self.lay_agents_in_background(device, labels);
        self.delivery_observe_generation += 1;
        let generation = self.delivery_observe_generation;
        let now = unix_milliseconds();
        let terminals: std::collections::HashMap<_, _> = payload
            .panes
            .iter()
            .map(|pane| (pane.pane_id.as_str(), pane.terminal_id.as_deref()))
            .collect();
        let mut present = HashSet::new();
        let mut excess = false;
        let mut unreadable_moved = false;
        let mut identities_moved = false;
        let engine = self.read_mark(device);
        // What the device's node reads of a session; unknown while the link
        // is down.
        let link = self.linked_node(device).ok().map(|(_, link)| link);
        let readers = link.as_ref().and_then(|link| link.reader_features());
        for agent in &payload.agents {
            let (Some(pane), Some(name), Some(kind)) = (
                agent.pane_id.as_deref(),
                agent.id.as_deref(),
                agent.agent.as_deref(),
            ) else {
                continue;
            };
            let status = &agent.agent_status;
            if ![pane, name, kind]
                .into_iter()
                .all(crate::delivery::valid_key)
                || !crate::agent_state::agent_turn::screen_valid_as(
                    status,
                    crate::delivery::valid_key,
                )
            {
                continue;
            }
            let pane_id = crate::address::pane_for_caller(
                crate::address::Reader::On(self.node.as_str()),
                device,
                pane,
            );
            if !self.delivery_observations.contains_key(&pane_id)
                && self.delivery_observations.len() >= OBSERVATION_LIMIT
            {
                excess = true;
                continue;
            }
            present.insert(pane_id.clone());
            let actor = Actor {
                pane_id: pane_id.clone(),
                name: name.to_owned(),
                kind: kind.to_owned(),
                device_id: device.to_owned(),
                session: agent.lineage_session.clone(),
            };
            if !actor.valid() {
                continue;
            }
            let previous = self
                .delivery_observations
                .get(&pane_id)
                .filter(|old| old.actor.same_identity(&actor));
            if previous.is_none()
                && let Some(old) = self.delivery_observations.get(&pane_id)
            {
                self.seen_agents
                    .remember(self.delivery_ledger.as_deref().ok(), old);
            }
            let terminal_id = terminals.get(pane).copied().flatten().map(str::to_owned);
            let observed_since_unix_ms = previous
                .filter(|old| {
                    old.terminal_id == terminal_id
                        && old.host_scope.as_deref() == host_scope
                        && hide_agent_adapter::canonical_kind(&old.actor.kind)
                            == hide_agent_adapter::canonical_kind(&actor.kind)
                        && old.session.as_ref().map(|reference| {
                            (
                                reference.reference_kind.as_str(),
                                reference.reference_value.as_str(),
                            )
                        }) == agent
                            .agent_session
                            .as_ref()
                            .map(|reference| (reference.kind.as_str(), reference.value.as_str()))
                })
                .map_or(now, |old| old.observed_since_unix_ms);
            // The ledger's watches are read only for an agent whose last
            // observation does not already say when its state began: a
            // resting pass looks no agent up in them.
            let read = crate::delivery::watch::StateRead {
                engine: engine.as_deref(),
                status,
                seq: agent.state_change_seq,
            };
            let changed_at = previous
                .filter(|old| !read.moved_from(&old.read()))
                .map(|old| old.status_changed_at_unix_ms)
                .or_else(|| {
                    self.delivery_ledger
                        .as_ref()
                        .ok()
                        .and_then(|ledger| {
                            ledger.watches.iter().find(|watch| {
                                watch.target.same_identity(&actor)
                                    && !read.moved_from(&watch.last_read())
                            })
                        })
                        .map(|watch| watch.status_changed_at_unix_ms)
                })
                .unwrap_or(now);
            // Turn reporting is the session record's, independent of
            // letters and bell eligibility. An unread turn-capable session
            // stays held.
            let session_kind = hide_session::Agent::from_kind(kind);
            let turn = match session_kind {
                Some(kind)
                    if crate::agent_state::agent_turn::record_reports_turns(kind, readers) =>
                {
                    labels
                        .and_then(|labels| labels.waiting(agent))
                        .map_or(Turn::Unread, |_| Turn::Read)
                }
                _ => Turn::NotReported,
            };
            let unreadable = (turn == Turn::Unread)
                .then(|| labels.and_then(|labels| labels.refusal(agent)))
                .flatten()
                .map(str::to_owned);
            unreadable_moved |=
                previous.and_then(|old| old.unreadable.as_deref()) != unreadable.as_deref();
            // Every read of the agent's session is made in the account its
            // profile names (PRD agent-profiles B19).
            let account = self.pane_account(
                &pane_id,
                kind,
                agent.name.as_deref(),
                agent
                    .agent_session
                    .as_ref()
                    .map(|reference| reference.value.as_str()),
            );
            let session = session_kind
                .zip(agent.agent_session.as_ref())
                .filter(|(_, reference)| {
                    reference.value.len() <= 4096
                        && matches!(reference.kind.as_str(), "id" | "path")
                })
                .map(|(agent_kind, reference)| {
                    hide_session::session_activity::SessionActivityRequest {
                        agent: agent_kind,
                        account: account.clone(),
                        reference_kind: reference.kind.clone(),
                        reference_value: reference.value.clone(),
                        cwd: agent.cwd.clone().filter(|cwd| cwd.len() <= 4096),
                        exact_route: false,
                        expected_id: None,
                    }
                });
            // A pane seen for the first time after a restart, an update or a
            // device's return keeps the draft the last run held in it, unless
            // its turn works, which a submission started (`lay_delivery_turns`).
            let draft_kept =
                previous.is_none() && self.composer_marks.iter().any(|mark| mark.matches(&actor));
            let session_value = agent
                .agent_session
                .as_ref()
                .map(|reference| reference.value.clone())
                .filter(|value| crate::coordination::kept_session(value).is_ok());
            identities_moved |= previous.is_none_or(|old| {
                !old.actor.same_identity(&actor) || old.session_value != session_value
            });
            let observation = Observation {
                actor,
                raw_pane_id: pane.to_owned(),
                observed_since_unix_ms,
                terminal_id,
                status: status.clone(),
                telemetry_stale: agent.telemetry_stale,
                state_change_seq: agent.state_change_seq,
                engine: engine.clone(),
                status_changed_at_unix_ms: changed_at,
                // A pane hide has not seen before has no key it knows of, so
                // every clock starts at this observation: a 30 second grace,
                // and no draft assumed, unless the last run kept one.
                last_input_at_unix_ms: previous.map(|old| old.last_input_at_unix_ms).unwrap_or(now),
                last_submit_at_unix_ms: previous.map(|old| old.last_submit_at_unix_ms).unwrap_or(
                    if draft_kept {
                        now.saturating_sub(1)
                    } else {
                        now
                    },
                ),
                released_input_at_unix_ms: previous.map_or(0, |old| old.released_input_at_unix_ms),
                input_generation: previous.map_or(0, |old| old.input_generation),
                pane_send_generation: previous.and_then(|old| old.pane_send_generation),
                answered_at_unix_ms: previous.map_or(0, |old| old.answered_at_unix_ms),
                observed_at_unix_ms: if agent.telemetry_stale {
                    previous.map_or(0, |old| old.observed_at_unix_ms)
                } else {
                    now
                },
                hook_submit_at_unix_ms: previous.map_or(0, |old| old.hook_submit_at_unix_ms),
                hide_typings: previous.map_or(0, |old| old.hide_typings),
                submitted: previous.and_then(|old| old.submitted),
                at_work: previous.and_then(|old| old.at_work),
                writes_in_flight: previous.map_or(0, |old| old.writes_in_flight),
                session,
                session_value,
                thread: super::session_thread::ThreadReference::of(agent, account).map(|thread| {
                    let background =
                        self.agents_in_background
                            .went_on_in(device, &pane_id, thread.session());
                    thread.read_in(background)
                }),
                host_scope: host_scope
                    .filter(|scope| scope.len() <= 4096)
                    .map(str::to_owned),
                turn,
                projected: previous.and_then(|old| old.projected),
                observed_generation: generation,
                unreadable,
            };
            self.delivery_observations
                .insert(pane_id.clone(), observation);
            self.sync_composer_mark(&pane_id, now);
        }
        let mut departed = Vec::new();
        self.delivery_observations.retain(|pane, observation| {
            let keep = observation.actor.device_id != device || present.contains(pane);
            if !keep {
                self.seen_agents
                    .remember(self.delivery_ledger.as_deref().ok(), observation);
                departed.push(observation.actor.clone());
            }
            keep
        });
        // An agent that left a pane that stays may have ended mid-turn there,
        // which only a later read says (`PaneGone::AgentExited`): its exit is
        // read now, while the rows still show its turn.
        if !departed.is_empty()
            && let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone)
        {
            for actor in &departed {
                if let Some(id) = crate::coordination::registered_id(&ledger, actor) {
                    self.child_departed(&ledger, &id);
                }
            }
        }
        if self.seen_agents.read_departures(device, payload) {
            self.child_ends.panes_read += 1;
        }
        let observed = &self.delivery_observations;
        self.delivery_input_traced
            .retain(|pane, _| observed.contains_key(pane));
        if excess {
            self.delivery_overflow.insert(device.to_owned());
        } else {
            self.delivery_overflow.remove(device);
        }
        self.delivery_connected.insert(device.to_owned());
        if unreadable_moved {
            self.held_letters.touch();
        }
        self.observe_registration_panes(device, payload, host_scope);
        self.observe_successions(device, payload, host_scope);
        // A woken pane is first seen here; the session projection that
        // follows publishes whatever this settles.
        self.settle_dormant_registrations();
        self.follow_resumed_conductors(device, payload);
        self.follow_session_thread(device, payload);
        identities_moved |= !departed.is_empty();
        if identities_moved
            || !self.observed_registrations.is_empty()
            || self.observed_registrations_deferred
        {
            self.observe_unregistered_agents();
        }
        ObservedPass(generation)
    }

    /// Observes `payload` and lays the turn the session ingest lays from it,
    /// for a test whose agents carry no hook facts.
    #[cfg(test)]
    pub(crate) fn observe_delivery_laid(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
        host_scope: Option<&str>,
        labels: Option<&LabelOverlay>,
    ) {
        let pass = self.observe_delivery(device, payload, host_scope, labels);
        let mut laid = payload.clone();
        if let Some(labels) = labels {
            labels.apply(&mut laid);
        }
        // Such a test rings by the kind alone, so the word some kinds need of
        // their hook first is given.
        for agent in &mut laid.agents {
            agent.hook = agent.hook.tells_cover(true);
        }
        self.lay_delivery_turns(device, pass, delivery_turns(&laid));
    }

    /// A device coordinator's pass, in one step under the lock: observes the
    /// device's `payload` for delivery as its engine listed it, draws the
    /// sleeping agents that the engine no longer lists, lays the pass's label
    /// `overlay` and the hook's facts on it, and lays each observed pane's
    /// turn from them. Answers each agent pane's hook tokens, by the device's
    /// own pane id. Memory work only; the session's projection is built
    /// outside the lock.
    /// A device coordinator's pass under the lock, in the order of this
    /// machine's (`session_sync::coordinator`, `publish_session`): the
    /// resumes the device's engine said join their parents' counts first
    /// (`take_heal`) and the panes it names healing are noted, so the read
    /// that names one of those agents not resumed finds it in its parent's
    /// count when it ends its registration (`heal_not_woken`); then the
    /// device's panes are observed ([`Self::observe_device_session`]), and
    /// the restore after the device's switch says what it closed. Answers
    /// each agent pane's hook tokens, by the device's own pane id.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn device_session_pass(
        &mut self,
        device: &str,
        engine: &dyn crate::engine::Engine,
        payload: &mut SessionSnapshotPayload,
        overlay: Option<&LabelOverlay>,
        healing: &[String],
        not_carried: Option<&[crate::session_sync::NotCarried]>,
        now_unix_ms: u64,
    ) -> std::collections::BTreeMap<String, crate::agent_hooks::PaneHookTokens> {
        self.take_heal(device, engine, now_unix_ms);
        self.note_healing(device, healing, now_unix_ms);
        let tokens = self.observe_device_session(device, payload, overlay);
        if let Some(left) = not_carried {
            self.settle_switch_open(device, left);
        }
        tokens
    }

    pub(crate) fn observe_device_session(
        &mut self,
        device: &str,
        payload: &mut SessionSnapshotPayload,
        overlay: Option<&LabelOverlay>,
    ) -> std::collections::BTreeMap<String, crate::agent_hooks::PaneHookTokens> {
        let pass = self.observe_delivery(device, payload, None, overlay);
        self.settle_node_agent_sleep(device, payload);
        if let Some(overlay) = overlay {
            overlay.apply(payload);
        }
        self.lay_session_names(device, payload);
        // The device's hooks report to the core, never to its engine, so their
        // facts are laid here the way the labels are (`agent_hooks::facts`).
        let tokens = self.lay_hook_facts(
            payload,
            |pane| crate::address::scoped_pane_id(device, pane),
            |pane| crate::address::is_pane_of(pane, device),
        );
        self.lay_delivery_turns(device, pass, delivery_turns(payload));
        tokens
    }

    /// Lays the core's turn on each pane of `device` that `pass` observed,
    /// from agents that carry the hook's and the session read's facts
    /// (`delivery_turns`) of that same pass. Runs in the step under the lock
    /// that made the observation, where those facts are laid, so a hook
    /// event's republish moves it too.
    pub(super) fn lay_delivery_turns(
        &mut self,
        device: &str,
        pass: ObservedPass,
        turns: impl IntoIterator<
            Item = (
                String,
                Option<u64>,
                crate::agent_state::agent_turn::AgentTurn,
            ),
        >,
    ) {
        let local = device == self.node.as_str();
        for (pane, seq, turn) in turns {
            // A device's panes in the local payload carry no hook facts of
            // their own; the device's coordinator lays them.
            let key = if local {
                if crate::address::is_device_pane(&pane) {
                    continue;
                }
                pane
            } else {
                crate::address::scoped_pane_id(device, &pane)
            };
            let Some(observation) = self
                .delivery_observations
                .get_mut(&key)
                .filter(|observation| observation.observed_generation == pass.0)
            else {
                continue;
            };
            // A pane first seen keeps the draft its last run left only
            // while no turn runs: one running took it.
            if observation.projected.is_none()
                && turn.shown.phase == crate::model::TurnPhase::Working
            {
                observation.last_submit_at_unix_ms = observation
                    .last_submit_at_unix_ms
                    .max(observation.observed_since_unix_ms);
            }
            observation.lay_turn(ProjectedTurn {
                seq,
                turn: turn.projection,
                since: Some(turn.shown.since_unix_ms).filter(|since| *since != 0),
                phase: turn.shown.phase,
                generation: pass.0,
                started_at_unix_ms: crate::agent_state::agent_turn::row_time(&turn.shown),
                took_input_at_unix_ms: turn.took_input_at_unix_ms,
                rested_at_unix_ms: turn.rested_at_unix_ms,
            });
        }
    }

    /// Continue a registration only when this host still reports its terminal
    /// incarnation and native session. Public pane ids may change when the engine
    /// moves a pane between its workspaces. The saved terminal also lets the
    /// first read after a daemon restart establish that continuity.
    fn continue_moved_registrations(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
        host_scope: Option<&str>,
    ) {
        // A local observation must identify its socket incarnation. Remote
        // sync is already scoped by the authenticated node, and deliberately
        // carries no local socket path into this core.
        let Some(scope) = host_scope.or_else(|| (device != self.node.as_str()).then_some(device))
        else {
            return;
        };
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return;
        };
        let present: HashSet<_> = payload
            .panes
            .iter()
            .map(|pane| pane.pane_id.as_str())
            .chain(
                payload
                    .agents
                    .iter()
                    .filter_map(|agent| agent.pane_id.as_deref()),
            )
            .collect();
        let agents: std::collections::HashMap<_, _> = payload
            .agents
            .iter()
            .filter_map(|agent| agent.pane_id.as_deref().map(|pane| (pane, agent)))
            .collect();
        // A duplicated terminal in a malformed/transitional read proves no move.
        let mut terminals = std::collections::HashMap::new();
        for pane in &payload.panes {
            if let Some(terminal) = pane.terminal_id.as_deref().filter(|id| !id.is_empty()) {
                terminals
                    .entry(terminal)
                    .and_modify(|pane: &mut Option<&str>| *pane = None)
                    .or_insert(Some(pane.pane_id.as_str()));
            }
        }
        let mut continuations = Vec::new();
        for record in &ledger.agents {
            if record.ended
                || record.actor.code_owned()
                || record.actor.device_id != device
                || record.host_scope != scope
            {
                continue;
            }
            let pending = self.registration_rebinds.get(&record.id);
            let previous_pane = pending.map_or(record.actor.pane_id.as_str(), |pending| {
                pending.to.pane_id.as_str()
            });
            let previous = self
                .delivery_observations
                .get(previous_pane)
                .filter(|old| old.host_scope.as_deref() == host_scope);
            let Some(terminal) = record
                .terminal_id
                .as_deref()
                .or_else(|| pending.and_then(|pending| pending.terminal_id.as_deref()))
                .or_else(|| previous.and_then(|old| old.terminal_id.as_deref()))
            else {
                continue;
            };
            let Some(Some(pane)) = terminals.get(terminal) else {
                continue;
            };
            if *pane != record.pane && present.contains(record.pane.as_str()) {
                continue;
            }
            let Some(agent) = agents.get(pane) else {
                continue;
            };
            let (Some(name), Some(kind), Some(session)) = (
                agent.id.as_deref(),
                agent.agent.as_deref(),
                agent.lineage_session.as_deref(),
            ) else {
                continue;
            };
            // A conversation the engine names by its file (Pi, omp) goes on
            // under another path once it was carried to another account.
            let unchanged = record.actor.session.as_deref() == Some(session);
            let elsewhere = agent
                .agent_session
                .as_ref()
                .map(|reference| reference.value.as_str())
                .filter(|now| {
                    !unchanged
                        && hide_session::session_carry::same_conversation(&record.session, now)
                        && crate::coordination::kept_session(now).is_ok()
                });
            if (!unchanged && elsewhere.is_none())
                || hide_agent_adapter::canonical_kind(&record.actor.kind)
                    != hide_agent_adapter::canonical_kind(kind)
            {
                continue;
            }
            let pane_id = crate::address::pane_for_caller(
                crate::address::Reader::On(self.node.as_str()),
                device,
                pane,
            );
            let actor = Actor {
                pane_id,
                name: name.to_owned(),
                kind: kind.to_owned(),
                device_id: device.to_owned(),
                session: Some(session.to_owned()),
            };
            if record.actor.same_identity(&actor) && record.terminal_id.as_deref() == Some(terminal)
            {
                continue;
            }
            if !actor.valid()
                || ledger.agents.iter().any(|other| {
                    other.id != record.id && !other.ended && other.actor.same_identity(&actor)
                })
            {
                continue;
            }
            continuations.push((
                record.id.clone(),
                previous_pane.to_owned(),
                crate::coordination::Rebind {
                    from: record.actor.clone(),
                    to: actor,
                    pane: (*pane).to_owned(),
                    terminal_id: Some(terminal.to_owned()),
                    session: elsewhere.map(str::to_owned),
                },
            ));
        }
        for (id, previous_pane, rebind) in continuations {
            if previous_pane != rebind.to.pane_id
                && let Some(mut observation) = self.delivery_observations.remove(&previous_pane)
            {
                observation.actor = rebind.to.clone();
                observation.raw_pane_id.clone_from(&rebind.pane);
                self.delivery_observations
                    .insert(rebind.to.pane_id.clone(), observation);
            }
            if let (Some(from), Some(to)) = (&rebind.from.session, &rebind.to.session)
                && from != to
                && self.snapshot.ui_state.agent_sleep.follow_parent(from, to)
            {
                self.persist_ui_state();
            }
            self.registrations_gone.remove(&id);
            self.registration_rebinds.insert(id, rebind);
        }
    }

    /// A host's session sync is about to ask the engine for a fresh snapshot.
    /// Until that snapshot publishes, the host's panes are unknown and no
    /// registration on it is ended.
    pub(crate) fn begin_delivery_pane_read(&mut self, device: &str) {
        if !self.delivery_pane_owner_registered(device) {
            return;
        }
        let floor = self
            .delivery_ledger
            .as_ref()
            .ok()
            .map(|ledger| ledger.next_id);
        self.child_ends.panes_read += 1;
        self.delivery_panes.insert(
            device.to_owned(),
            crate::coordination::PaneRead {
                host_scope: None,
                floor,
                panes: None,
                shells: HashMap::new(),
            },
        );
    }

    /// Whether `device`'s pane `pane` (its own id) is held for an agent the
    /// core brings back there: a sleep record, a Reopen on its way, or work
    /// that goes back to it should the agent it went to end
    /// (`work_may_come_back`). All are kept under the core's pane id, `remote:<device>:pane:<id>` on a
    /// device, as the observations are.
    fn pane_held_for_agent(&self, device: &str, pane: &str) -> bool {
        let key = crate::address::pane_for_caller(
            crate::address::Reader::On(self.node.as_str()),
            device,
            pane,
        );
        self.snapshot
            .ui_state
            .agent_sleep
            .records
            .contains_key(&key)
            || matches!(
                self.pane_reopens.get(&key),
                Some(crate::model::PaneReopenSnapshot::Pending)
            )
            || self.work_may_come_back(&key)
    }

    /// Records the host's published panes and, when they changed, which live
    /// registrations on it lost their pane or the agent in it: a registered
    /// pane the engine reads as its shell alone runs no agent, whose
    /// registration ends (`coordination::PaneGone::AgentExited`), save one
    /// held for an agent that comes back there ([`Self::pane_held_for_agent`]).
    /// A publish whose panes and registered shells did not move costs two
    /// borrowed sets and no copy; the pass over the registrations runs only
    /// when they moved, so a terminal no registration names, whose commands
    /// come and go, moves nothing.
    fn observe_registration_panes(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
        host_scope: Option<&str>,
    ) {
        if !self.delivery_pane_owner_registered(device) {
            return;
        }
        // An agent's pane is one of the panes; a payload of agents alone
        // (a device read before its layout) still names them.
        let panes: HashSet<&str> = payload
            .panes
            .iter()
            .map(|pane| pane.pane_id.as_str())
            .chain(
                payload
                    .agents
                    .iter()
                    .filter_map(|agent| agent.pane_id.as_deref()),
            )
            .collect();
        if let Ok(ledger) = self.delivery_ledger.as_ref() {
            self.registered_panes.read(ledger);
        }
        let shells: HashMap<&str, &crate::session_sync::NoAgent> = payload
            .panes
            .iter()
            .filter(|pane| {
                self.registered_panes.names(device, &pane.pane_id)
                    && !self.pane_held_for_agent(device, &pane.pane_id)
            })
            .filter_map(|pane| Some((pane.pane_id.as_str(), pane.no_agent.as_ref()?)))
            .collect();
        let read = self.delivery_panes.get(device);
        let same = |known: &HashSet<String>, now: &HashSet<&str>| {
            known.len() == now.len() && now.iter().all(|pane| known.contains(*pane))
        };
        if read.is_some_and(|read| {
            read.host_scope.as_deref() == host_scope
                && read.panes.as_ref().is_some_and(|known| same(known, &panes))
                && read.shells.len() == shells.len()
                && shells
                    .iter()
                    .all(|(pane, why)| read.shells.get(*pane) == Some(*why))
        }) {
            return;
        }
        // A transition judged without the ledger would be lost, so the
        // previous read stays until a ledger can judge it.
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return;
        };
        let held = self.carried_registrations();
        let read =
            self.delivery_panes
                .entry(device.to_owned())
                .or_insert(crate::coordination::PaneRead {
                    host_scope: None,
                    floor: None,
                    panes: None,
                    shells: HashMap::new(),
                });
        read.host_scope = host_scope.map(str::to_owned);
        let shells = shells
            .into_iter()
            .map(|(pane, why)| (pane.to_owned(), why.clone()))
            .collect();
        let shells_before = std::mem::replace(&mut read.shells, shells);
        let previous = read
            .panes
            .replace(panes.into_iter().map(str::to_owned).collect());
        self.child_ends.panes_read += 1;
        let seen = &self.seen_agents;
        let gone = crate::coordination::gone_registrations(
            &ledger,
            device,
            read,
            previous.as_ref(),
            |record| seen.saw_leave(record),
        );
        // An agent its pane still holds keeps its registration, and its parent
        // hears once that it did not come back, as of one that ended.
        let kept: Vec<String> = ledger
            .agents
            .iter()
            .filter(|record| record.actor.device_id == device && read.keeps(record))
            .filter(|record| {
                shells_before
                    .get(&record.pane)
                    .is_none_or(|before| before.kept().is_none())
            })
            .map(|record| record.id.clone())
            .collect();
        // The rows are still the ones before this read, so a pane that left
        // mid-turn says so, one Reopen closed carries included: its program
        // ended while it worked (`runtime::child_ends`). So does an agent
        // whose program ended in a pane that stays.
        for (id, reason) in &gone {
            if matches!(
                reason,
                crate::coordination::PaneGone::Left | crate::coordination::PaneGone::AgentExited
            ) {
                self.child_exited(&ledger, id);
            }
        }
        // A restore that did not resume an agent ends its registration
        // whoever carries it, and owes no wake letter for it.
        let unresumed: Vec<String> = gone
            .iter()
            .filter(|(_, reason)| *reason == crate::coordination::PaneGone::NotResumed)
            .map(|(id, _)| id.clone())
            .collect();
        self.registrations_gone
            .extend(gone.into_iter().filter(|(id, reason)| {
                *reason == crate::coordination::PaneGone::NotResumed || !held.contains(id)
            }));
        self.heal_not_woken(&unresumed);
        self.tell_not_woken(&kept);
    }

    /// Whether the pane of live registration `record` still holds its agent
    /// with no shell running, for a Retry or the next restore
    /// (`session_sync::NoAgent::Kept`).
    pub(super) fn pane_keeps(&self, record: &crate::coordination::AgentRecord) -> bool {
        self.delivery_panes
            .get(&record.actor.device_id)
            .is_some_and(|read| read.keeps(record))
    }

    /// The live registrations whose pane still holds their agent
    /// ([`Self::pane_keeps`]). With no such pane, no registration is looked at.
    pub(super) fn kept_registrations(
        &self,
    ) -> impl Iterator<Item = &crate::coordination::AgentRecord> {
        let any = self
            .delivery_panes
            .values()
            .any(|read| read.shells.values().any(|shell| shell.kept().is_some()));
        self.delivery_ledger
            .as_ref()
            .ok()
            .filter(|_| any)
            .into_iter()
            .flat_map(|ledger| &ledger.agents)
            .filter(|record| self.pane_keeps(record))
    }

    /// Whether a restore or a Retry is still to bring back the agent `actor`
    /// names, which no read lists meanwhile: its pane holds it, or its engine
    /// names the pane healing. A watch on it waits for it as it was.
    fn restore_holds_actor(&self, ledger: &Ledger, actor: &Actor) -> bool {
        !self.delivery_observations.contains_key(&actor.pane_id)
            && ledger.agents.iter().any(|record| {
                !record.ended
                    && record.actor.same_identity(actor)
                    && (self.pane_keeps(record)
                        || self.still_healing(&record.machine, &record.pane))
            })
    }

    /// The registrations Hide carries over to a pane of their own agent's,
    /// so neither their pane's absence ends them nor another agent there
    /// takes them over: a sleeping session's, whose pane is closed on
    /// purpose and whose wake continues it; an archive's; one closed for
    /// Reopen closed, whose reopen continues it (`closed_registrations.rs`);
    /// and one the store has still to move (`registration_rebinds`).
    fn carried_registrations(&self) -> HashSet<String> {
        self.snapshot
            .ui_state
            .agent_sleep
            .dormant
            .values()
            .filter_map(|record| record.registration.as_ref())
            .chain(self.snapshot.ui_state.session_archive.held_registrations())
            .map(|registration| registration.id.clone())
            .chain(
                self.reopen_held_registrations()
                    .map(|registration| registration.id.clone()),
            )
            .chain(self.registration_rebinds.keys().cloned())
            .collect()
    }

    /// Notes, for each live registration on `device`, whether its pane runs
    /// another agent's conversation now (a new one started there, or another
    /// resumed there) with the registration of the agent that runs there,
    /// which the delivery store hands it over to (`coordination::succeed`,
    /// PRD letters-missions-simplify D-02, B2). The pane is the same terminal
    /// the registration was made in; a registration Hide carries over to a
    /// pane of its own agent (`carried_registrations`) is not taken over.
    /// Judged again by every read of the device, so an agent that leaves the
    /// pane before the store takes it over leaves nothing behind. A read
    /// whose panes run the agents their registrations name costs one look
    /// per live registration on the device.
    fn observe_successions(
        &mut self,
        device: &str,
        payload: &SessionSnapshotPayload,
        host_scope: Option<&str>,
    ) {
        let Some(scope) = host_scope.or_else(|| (device != self.node.as_str()).then_some(device))
        else {
            return;
        };
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return;
        };
        let on_device = |record: &crate::coordination::AgentRecord| {
            !record.ended
                && !record.actor.code_owned()
                && record.actor.device_id == device
                && record.host_scope == scope
        };
        let taken: Vec<(String, String, Option<String>)> = ledger
            .agents
            .iter()
            .filter(|record| on_device(record))
            .filter(|record| {
                self.delivery_observations
                    .get(&record.actor.pane_id)
                    .is_some_and(|observation| {
                        !observation.actor.same_identity(&record.actor)
                            && observation.actor.session.is_some()
                            && record.terminal_id.as_ref().is_none_or(|terminal| {
                                observation.terminal_id.as_ref() == Some(terminal)
                            })
                    })
            })
            .map(|record| {
                (
                    record.id.clone(),
                    record.actor.pane_id.clone(),
                    record.project.clone(),
                )
            })
            .collect();
        let device_ids: HashSet<String> = ledger
            .agents
            .iter()
            .filter(|record| on_device(record))
            .map(|record| record.id.clone())
            .collect();
        self.registration_successions
            .retain(|id, _| !device_ids.contains(id));
        if taken.is_empty() {
            return;
        }
        let carried = self.carried_registrations();
        for (id, pane, project) in taken {
            if carried.contains(&id) {
                continue;
            }
            if let Some(successor) = self.heir_record(device, &pane, payload, project) {
                self.registration_successions
                    .insert(id, crate::coordination::Succession { successor });
            }
        }
    }

    /// Asks the coordinator of `machine`, this one's or a connected
    /// device's, to read its session again and publish it.
    pub(crate) fn read_machine_again(&mut self, machine: &str) {
        if machine == self.node.as_str() {
            self.request_republish();
        } else if let Some(sync) = self
            .remote_connections
            .get(machine)
            .and_then(|connection| connection.sync.as_ref())
        {
            sync.republish_waker().wake();
        }
    }

    /// The registrations the delivery store has still to hand over to the
    /// next agent in their pane.
    pub(crate) fn delivery_successions(
        &self,
    ) -> std::collections::BTreeMap<String, crate::coordination::Succession> {
        self.registration_successions.clone()
    }

    /// Observed pane agents with confirmed sessions queued for automatic
    /// registration as unnamed operator roots in the delivery store's upkeep.
    pub(crate) fn delivery_observed_registrations(&self) -> Vec<crate::coordination::AgentRecord> {
        self.observed_registrations.values().cloned().collect()
    }

    /// Whether `actor` is already queued for automatic observed registration,
    /// which runs in the delivery store's upkeep before any command in the
    /// same batch applies.
    pub(super) fn pending_observed_registration(&self, actor: &Actor) -> bool {
        self.observed_registrations
            .values()
            .any(|record| record.actor.same_identity(actor))
    }

    /// Single judge for whether Hide currently carries an existing
    /// registration onto `pane_id` or for the conversation `actor` runs:
    /// moved-pane rebind, pane succession, an active dormant sleep wake
    /// (`SavingWake`/`Creating`/`SavingStart`/`Starting`/`WakeUnknown`, never
    /// merely `Sleeping` or `Failed`), an active archive resume, or an active
    /// Reopen closed (`reopen_settled` + `reopen_continuations`, never items
    /// merely sitting on `recent_closed`).
    fn carried_conversation_holds(&self, device: &str, pane_id: &str, actor: &Actor) -> bool {
        use crate::agent_sleep::DormantPhase;
        let same_conversation = |other: &Actor| {
            other.device_id == actor.device_id
                && hide_agent_adapter::canonical_kind(&other.kind)
                    == hide_agent_adapter::canonical_kind(&actor.kind)
                && actor.session.is_some()
                && other.session == actor.session
        };
        let node = self.node.as_str();
        let to_pane =
            |destination: &str| crate::address::same_pane(node, device, destination, pane_id);
        let ui = &self.snapshot.ui_state;
        self.registration_rebinds
            .values()
            .any(|rebind| to_pane(&rebind.to.pane_id) || same_conversation(&rebind.to))
            || self
                .registration_successions
                .values()
                .any(|succession| to_pane(&succession.successor.actor.pane_id))
            || ui.agent_sleep.dormant.values().any(|record| {
                let waking = matches!(
                    record.phase,
                    DormantPhase::SavingWake
                        | DormantPhase::Creating
                        | DormantPhase::SavingStart
                        | DormantPhase::Starting
                        | DormantPhase::WakeUnknown
                );
                record.wake_pane_id.as_deref().is_some_and(to_pane)
                    || (waking
                        && record
                            .registration
                            .as_ref()
                            .is_some_and(|held| same_conversation(&held.actor)))
            })
            || ui
                .session_archive
                .records
                .values()
                .flat_map(|record| &record.members)
                .any(|member| {
                    let resuming = member.resume.in_flight()
                        || matches!(member.resume, crate::session_archive::Resume::Done { .. });
                    resuming
                        && (member.resume.made_pane().is_some_and(to_pane)
                            || member
                                .registration
                                .as_ref()
                                .is_some_and(|held| same_conversation(&held.actor)))
                })
            || self
                .reopening_registrations()
                .any(|held| same_conversation(&held.actor))
            || self.reopen_continuations_hold_pane(device, pane_id)
    }

    /// Whether an in-flight Fork owns `pane_id` on `device`.
    fn fork_holds_pane(&self, device: &str, pane_id: &str) -> bool {
        let node = self.node.as_str();
        self.forks_in_flight.values().any(|pending| {
            pending.pane_id.as_deref().is_some_and(|fork_pane| {
                crate::address::same_pane(node, device, fork_pane, pane_id)
            })
        })
    }

    /// Queues every observed pane agent whose confirmed session has no
    /// registration yet for automatic registration as an unnamed operator root
    /// (`coordination::register_observed`), and wakes the delivery store when
    /// new candidates appear. Uses one ledger-side index (`ObservedIndex`) and
    /// one runtime-side continuation judge (`carried_conversation_holds`) for
    /// both pruning queued entries and selecting new candidates, keeping the
    /// pass strictly `O(agents + waits + observations)` under `Mutex<Runtime>`.
    /// Records `observed_registrations_deferred` whenever a session-bearing
    /// pane is skipped for a transient reason (hold, fork, wait, running spawn,
    /// or missing machine id/scope) so the next `observe_delivery` retries
    /// even when the payload's identities did not move.
    pub(super) fn observe_unregistered_agents(&mut self) {
        self.observed_registrations_deferred = false;
        if self.delivery_observations.is_empty() && self.observed_registrations.is_empty() {
            return;
        }
        self.observed_registrations.retain(|pane, record| {
            self.delivery_observations
                .get(pane)
                .is_some_and(|observation| observation.actor.same_identity(&record.actor))
        });
        let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone) else {
            return;
        };
        let running = crate::coordination::running();
        let index = crate::coordination::ObservedIndex::of(&ledger, running.as_deref());
        let mut queued = std::mem::take(&mut self.observed_registrations);
        queued.retain(|pane, record| {
            let device = record.machine.as_str();
            !index.blocks(&record.actor, device, record.pane.as_str())
                && !self.fork_holds_pane(device, pane)
                && !self.carried_conversation_holds(device, pane, &record.actor)
        });
        self.observed_registrations = queued;
        let mut candidates = Vec::new();
        for (pane_id, observation) in &self.delivery_observations {
            if observation.actor.code_owned() || observation.actor.session.is_none() {
                continue;
            }
            let Some(session_value) = observation.session_value.as_deref() else {
                continue;
            };
            if self
                .observed_registrations
                .get(pane_id)
                .is_some_and(|queued| queued.actor.same_identity(&observation.actor))
            {
                continue;
            }
            let device = observation.actor.device_id.as_str();
            let raw_pane = observation.raw_pane_id.as_str();
            if index.settled_blocks(&observation.actor, device, raw_pane) {
                continue;
            }
            if index.transient_blocks(device, raw_pane)
                || self.fork_holds_pane(device, pane_id)
                || self.carried_conversation_holds(device, pane_id, &observation.actor)
            {
                self.observed_registrations_deferred = true;
                continue;
            }
            let session = crate::sidebar::SessionAgentSessionPayload {
                kind: "id".to_owned(),
                value: session_value.to_owned(),
            };
            let project = self
                .pane_checkout(device, pane_id)
                .map(|checkout| checkout.path.clone())
                .filter(|path| crate::delivery::valid_key(path));
            if let Some(record) =
                self.observed_registration(device, observation, Some(&session), None, project)
            {
                candidates.push((pane_id.clone(), record));
            } else {
                self.observed_registrations_deferred = true;
            }
        }
        if candidates.is_empty() {
            return;
        }
        for (pane_id, record) in candidates {
            self.observed_registrations.insert(pane_id, record);
        }
        if let Some(client) = self.delivery_client.as_ref() {
            let _ = client.post(crate::delivery::worker::Effect::Upkeep);
        }
    }

    /// Registers an unregistered local Hide Bot thread when it sends its first
    /// letter or asks another core for a start (threads have no pane, so
    /// `observe_unregistered_agents` never sees them).
    pub(super) fn sender_thread_registration(
        &self,
        ledger: &Ledger,
        actor: &Actor,
    ) -> Option<crate::coordination::AgentRecord> {
        if crate::coordination::registered_id(ledger, actor).is_some() {
            return None;
        }
        actor.desk_thread_on(self.node.as_str()).and_then(|_| {
            crate::coordination::executor::code_owned_record(actor, &actor.pane_id).ok()
        })
    }

    /// The registration of the agent `observation` holds on `device`, in
    /// the shape every registration of an engine's agent takes
    /// (`coordination::executor::registration`), with the session reference
    /// and the name the engine gives it: none while the observation names no
    /// scope or the engine no session for it.
    pub(super) fn observed_registration(
        &self,
        device: &str,
        observation: &Observation,
        session: Option<&crate::sidebar::SessionAgentSessionPayload>,
        name: Option<String>,
        project: Option<String>,
    ) -> Option<crate::coordination::AgentRecord> {
        use crate::coordination::executor::{HostIdentity, Native, native_session, registration};
        observation.actor.require_native_identity().ok()?;
        let on_node = device == self.node.as_str();
        // The engine the agent was observed on: its socket on this node, the
        // device itself for a device's (`continue_moved_registrations`).
        let scope = observation
            .host_scope
            .clone()
            .or_else(|| (!on_node).then(|| device.to_owned()))?;
        let native_machine = self.native_machine(device).ok()?;
        let native = Native {
            pane: &observation.raw_pane_id,
            session: native_session(session).ok()?,
            terminal_id: observation.terminal_id.clone(),
            actor: observation.actor.clone(),
        };
        let host = HostIdentity {
            machine: device,
            on_node,
            scope: &scope,
            native_machine: &native_machine,
        };
        Some(registration(
            native,
            &host,
            observation.raw_pane_id.clone(),
            name,
            None,
            project,
        ))
    }

    /// The project `(device_id, folder)` holding `checkout` on `device`: the
    /// catalog's workspace whose folder, or one of whose checkouts, it is.
    /// The one key `hide agent adopt` compares, for its caller and its
    /// target alike, so two checkouts of one project never read as two.
    fn project_holding(&self, device: &str, checkout: &str) -> Option<(String, String)> {
        self.catalog_workspaces()
            .find(|workspace| {
                workspace.device_id == device
                    && (workspace.path == checkout
                        || workspace
                            .checkouts
                            .iter()
                            .any(|listed| listed.path == checkout))
            })
            .map(|workspace| (workspace.device_id.clone(), workspace.path.clone()))
    }

    /// The project `record` belongs to, by [`Self::project_holding`] of the
    /// checkout it runs in: the one whose tabs hold its pane while it has one;
    /// else the one it was started or registered in (`AgentRecord::project`,
    /// a spawned child's always); else, for an agent the engine registered,
    /// which names none, the one its pane was in before a sleep or a close
    /// kept for Reopen took the pane away (an orphan can be asleep or closed).
    fn agent_project(&self, record: &crate::coordination::AgentRecord) -> Option<(String, String)> {
        let pane = record.pane_on(self.node.as_str());
        let checkout = self
            .pane_checkout(&record.machine, &pane)
            .map(|checkout| checkout.path.as_str())
            .or(record.project.as_deref())
            .or_else(|| {
                self.snapshot
                    .ui_state
                    .agent_sleep
                    .dormant
                    .values()
                    .find(|dormant| {
                        dormant
                            .registration
                            .as_ref()
                            .is_some_and(|held| held.id == record.id)
                    })
                    .map(|dormant| dormant.context.checkout_path.as_str())
            })
            .or_else(|| {
                self.recent_closed
                    .iter()
                    .find_map(|item| item.registration_checkout_path(&record.id))
            })?;
        self.project_holding(&record.machine, checkout)
    }

    /// Runtime-owned admission facts for `hide agent adopt <target_id>`:
    /// whether the target works or checks a node of an open mission, whether
    /// it belongs to the caller's project, and the caller's registration
    /// record when it has none yet.
    pub(crate) fn adopt_facts(
        &self,
        actor: &Actor,
        context: &Context,
        target_id: &str,
    ) -> Result<AdoptFacts, String> {
        if self.missions.unreadable.is_some() {
            return Err("mission_unavailable".into());
        }
        let ledger = self.delivery_state()?;
        let caller_project = self.project_holding(&context.device_id, &context.checkout_path);
        let same_project = match (
            caller_project.as_ref(),
            ledger.agents.iter().find(|record| record.id == target_id),
        ) {
            (Some(caller_proj), Some(target)) => {
                self.agent_project(target).as_ref() == Some(caller_proj)
            }
            _ => false,
        };
        let mission_role = self.missions.book.open_node_role_in(&ledger, target_id);
        let already_registered = crate::coordination::registered_id(&ledger, actor).is_some()
            || self.pending_observed_registration(actor);
        Ok(AdoptFacts {
            mission_role,
            same_project,
            caller_project: caller_project.map(|(_, path)| path),
            already_registered,
        })
    }

    /// The registration the live execution in `pane` holds, which a sleep
    /// that closes the pane saves so its wake continues it.
    pub(super) fn delivery_registration_of(
        &self,
        pane: &str,
    ) -> Option<crate::agent_sleep::DormantRegistration> {
        let actor = &self.delivery_observations.get(pane)?.actor;
        self.delivery_ledger
            .as_ref()
            .ok()?
            .agents
            .iter()
            .find(|record| !record.ended && record.actor.same_identity(actor))
            .map(|record| crate::agent_sleep::DormantRegistration {
                id: record.id.clone(),
                actor: record.actor.clone(),
            })
    }

    /// The folder a sleeping or archived session holding `actor`'s
    /// registration runs in, which its wake or resume opens again.
    fn held_actor_folder(&self, actor: &Actor) -> Option<String> {
        let ui = &self.snapshot.ui_state;
        let dormant = ui.agent_sleep.dormant.values().find(|record| {
            record
                .registration
                .as_ref()
                .is_some_and(|registration| registration.actor.same_identity(actor))
        });
        if let Some(record) = dormant {
            return Some(record.cwd.clone());
        }
        ui.session_archive
            .records
            .values()
            .flat_map(|record| &record.members)
            .find(|member| {
                member
                    .registration
                    .as_ref()
                    .is_some_and(|registration| registration.actor.same_identity(actor))
            })
            .map(|member| {
                member
                    .cwd
                    .clone()
                    .unwrap_or_else(|| member.checkout_path.clone())
            })
    }

    /// Whether a sleeping session holds `actor`'s registration for its wake.
    fn dormant_holds_actor(&self, actor: &Actor) -> bool {
        self.snapshot
            .ui_state
            .agent_sleep
            .dormant
            .values()
            .filter_map(|record| record.registration.as_ref())
            .any(|registration| registration.actor.same_identity(actor))
    }

    /// Whether Hide is carrying registration `id` over to `pane` of
    /// `device`, the pane its conversation came back in: a wake that opened
    /// that pane, an archive resume that made it or has not made its pane
    /// yet, Reopen closed waiting for it, or a move the delivery store has
    /// still to make onto it (`registration_rebinds`). A carry aimed at
    /// another pane, such as a wake whose tab failed, does not count.
    pub(super) fn registration_continues(&self, id: &str, device: &str, pane: &str) -> bool {
        let to = |destination: &str| {
            crate::address::same_pane(self.node.as_str(), device, destination, pane)
        };
        let holds = |registration: Option<&crate::agent_sleep::DormantRegistration>| {
            registration.is_some_and(|registration| registration.id == id)
        };
        let ui = &self.snapshot.ui_state;
        self.registration_rebinds
            .get(id)
            .is_some_and(|rebind| to(&rebind.to.pane_id))
            || ui.agent_sleep.dormant.values().any(|record| {
                holds(record.registration.as_ref())
                    && record.wake_pane_id.as_deref().is_some_and(to)
            })
            || ui
                .session_archive
                .records
                .values()
                .flat_map(|record| &record.members)
                .any(|member| {
                    // The archive takes its member over in whichever pane
                    // shows its conversation, so one still starting may yet.
                    let resuming = member.resume.in_flight()
                        || matches!(member.resume, crate::session_archive::Resume::Done { .. });
                    resuming
                        && holds(member.registration.as_ref())
                        && member.resume.made_pane().is_none_or(to)
                })
            || self.reopen_continuation_to(id, &to)
    }

    /// The registrations the delivery store has still to point at a woken
    /// pane.
    pub(crate) fn delivery_registration_rebinds(
        &self,
    ) -> std::collections::BTreeMap<String, crate::coordination::Rebind> {
        self.registration_rebinds.clone()
    }

    /// A retired remote coordinator may finish before its off-lock join,
    /// but only a registered device still owns a pane read.
    fn delivery_pane_owner_registered(&self, device: &str) -> bool {
        device == self.node.as_str()
            || self
                .snapshot
                .ui_state
                .device_registrations
                .iter()
                .any(|registration| registration.id == device)
    }

    /// The registrations and spawn records the core's books still need,
    /// which a full delivery ledger keeps when it makes room
    /// (`coordination::room`): an open mission's and a plan step's still
    /// handed. Read only when a registration or spawn finds the ledger full.
    pub(crate) fn delivery_held(&self) -> Result<crate::coordination::Held, String> {
        let ledger = self.delivery_state()?;
        let mut held = crate::coordination::Held::default();
        held.keep_published(&ledger);
        self.mission_holds(Some(&ledger), &mut held);
        self.plan_holds(Some(&ledger), &mut held);
        Ok(held)
    }

    /// The registrations the delivery store has still to end.
    pub(crate) fn delivery_registrations_gone(
        &self,
    ) -> std::collections::BTreeMap<String, crate::coordination::PaneGone> {
        self.registrations_gone.clone()
    }

    /// A key, paste or phone write hide routed to a pane: a draft may have
    /// grown there, so the quiet period restarts. No key ends a draft, not
    /// even Enter: a built-in picker (`/model`, `/resume`) is opened with
    /// Enter and reads `done` to the engine, so only a prompt hook of the pane's
    /// own session, a phone reply, or the pane entering work proves the
    /// composer was sent.
    ///
    /// `path` names how the input reached the pane (`find`, `attachment`,
    /// `phone`), for the record `trace_delivery_input` leaves.
    pub(crate) fn note_delivery_key(&mut self, pane_id: &str, path: &'static str) {
        self.note_delivery_key_at(pane_id, unix_milliseconds());
        self.trace_delivery_input(pane_id, path);
    }

    /// Leaves one record per pane per second of an input the core noted
    /// itself, so a draft hold can be traced to the input that made it. The
    /// node leaves the same record for the keys it saw (`terminal.input`).
    /// Only observed panes are traced, which bounds the map.
    fn trace_delivery_input(&mut self, pane_id: &str, path: &'static str) {
        const WINDOW_MS: u64 = 1_000;
        if !self.delivery_observations.contains_key(pane_id) {
            return;
        }
        let now = unix_milliseconds();
        let last = self
            .delivery_input_traced
            .entry(pane_id.to_owned())
            .or_insert(0);
        if now.saturating_sub(*last) < WINDOW_MS {
            return;
        }
        *last = now;
        crate::diagnostic!(serde_json::json!({
            "component": "delivery",
            "kind": "delivery.input",
            "pane_id": pane_id,
            "path": path,
        }));
    }

    /// [`Runtime::note_delivery_key`] for a key its node saw typed at
    /// `at_unix_ms`: the node reports a burst's keys once, with the time of
    /// its last, so the quiet period counts from that key (PRD
    /// core-host-node-terminal D-13, B7).
    pub(crate) fn note_delivery_key_at(&mut self, pane_id: &str, at_unix_ms: u64) {
        self.reopen_resolved_session(pane_id);
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            observation.last_input_at_unix_ms = observation.last_input_at_unix_ms.max(at_unix_ms);
            observation.input_generation += 1;
            observation.answered_at_unix_ms = observation.answered_at_unix_ms.max(at_unix_ms);
            self.sync_composer_mark(pane_id, unix_milliseconds());
        }
    }

    /// Hide is about to type into `pane_id` (a bell, a mission answer, a
    /// brief's retyping or Enter, a 마무리 맡기기): noted under the lock before
    /// the off-lock typing, so no composer read after it takes the pane's
    /// last hook moment for a known-empty composer while the agent has not
    /// taken the input yet (`composer_check_due`). Only that input's own
    /// prompt hook, at a later moment, marks the composer empty again.
    /// Typing into a pane that has had no prompt hook yet needs no note,
    /// since its every hook moment comes after it: a spawn's brief, a task
    /// start's first prompt, and agy's `/fork` and the composer clearing
    /// before it in the fork's new pane.
    pub(crate) fn note_hide_typing(&mut self, pane_id: &str) {
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            observation.hide_typings += 1;
        }
    }

    /// A `hide pane send` is about to ask the engine to write into
    /// `pane_id`: from now until [`Runtime::end_pane_send_write`] the write
    /// may stand in the composer with no input noted for it yet, so nothing
    /// there is taken for the agent's own (`untouched_since_submission`).
    pub(crate) fn begin_pane_send_write(&mut self, pane_id: &str) {
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            observation.writes_in_flight += 1;
        }
    }

    /// The write [`Runtime::begin_pane_send_write`] began has ended and its
    /// input, if it may have landed, is noted.
    pub(crate) fn end_pane_send_write(&mut self, pane_id: &str) {
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            observation.writes_in_flight = observation.writes_in_flight.saturating_sub(1);
        }
    }

    /// The input generation of `pane` a writer reads before its off-lock
    /// write, or `None` for a pane Hide observes no agent in.
    pub(crate) fn input_fence(&self, pane_id: &str) -> Option<u64> {
        self.delivery_observations
            .get(pane_id)
            .map(|observation| observation.input_generation)
    }

    /// Whether a person's draft may stand in `pane` now
    /// ([`Observation::person_draft`]).
    pub(crate) fn person_draft(&self, pane_id: &str) -> bool {
        self.delivery_observations
            .get(pane_id)
            .is_some_and(Observation::person_draft)
    }

    /// Whether nothing reached `actor`'s pane since its last submission, as
    /// the core observes the pane now ([`Observation::untouched_since_submission`]):
    /// false for a pane that now runs another agent or none.
    pub(crate) fn untouched_since_submission(&self, actor: &Actor) -> bool {
        self.delivery_observations
            .get(&actor.pane_id)
            .is_some_and(|observation| {
                observation.actor.same_identity(actor) && observation.untouched_since_submission()
            })
    }

    /// A `hide pane send` write landed in `pane`, or may have with its reply
    /// lost, after the sender read `fence`. It is input, as any key is, and
    /// answers nothing until the whole send has landed. The answer is the
    /// fence for the sender's next write while no one else's input came
    /// since `fence`, which makes the newest input the sender's own, and
    /// `None` when some did: that input stays theirs, and the send stops.
    pub(crate) fn note_pane_send_write(&mut self, pane_id: &str, fence: u64) -> Option<u64> {
        self.reopen_resolved_session(pane_id);
        let now = unix_milliseconds();
        let Some(observation) = self.delivery_observations.get_mut(pane_id) else {
            return Some(fence);
        };
        let own = observation.input_generation == fence;
        observation.last_input_at_unix_ms = observation.last_input_at_unix_ms.max(now);
        observation.input_generation += 1;
        if own {
            observation.pane_send_generation = Some(observation.input_generation);
        }
        let generation = observation.input_generation;
        self.sync_composer_mark(pane_id, now);
        self.trace_delivery_input(pane_id, "pane_send");
        own.then_some(generation)
    }

    /// A `hide pane send` whose every write landed answered the agent's
    /// screen, which lets typed input be typed again (`typed::retype_due`).
    pub(crate) fn note_pane_send_answered(&mut self, pane_id: &str) {
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            observation.answered_at_unix_ms = observation
                .answered_at_unix_ms
                .max(observation.last_input_at_unix_ms);
        }
    }

    /// A phone's reply or a thread's input is text hide sent and submitted
    /// in one write, so it is a key and a submit; `source` names which.
    pub(crate) fn note_delivery_reply(&mut self, pane_id: &str, source: &'static str) {
        self.reopen_resolved_session(pane_id);
        if let Some(observation) = self.delivery_observations.get_mut(pane_id) {
            let now = unix_milliseconds();
            observation.last_input_at_unix_ms = now;
            observation.input_generation += 1;
            observation.answered_at_unix_ms = now;
            observation.last_submit_at_unix_ms = now;
            self.sync_composer_mark(pane_id, now);
            self.trace_delivery_input(pane_id, source);
        }
    }

    /// A prompt hook ran in the pane, so whatever was in its composer was
    /// submitted, whoever typed it and wherever it was typed.
    /// A hook that runs while the pane is already `working` is a queued
    /// prompt being taken up, not the composer being sent: the operator's
    /// newer draft is still there, and the turn's own entry to `working`
    /// already covers whatever was typed before it.
    ///
    /// The engine can report the turn `working` before the hook that started it
    /// reaches the core. A hook within `HOOK_AFTER_WORK_MS` of that entry,
    /// with nothing reached the pane since the core saw it (`at_work`, in
    /// the order the core saw facts, never their times), is that turn's own
    /// prompt, so it marks the moment an agent version's composer is checked
    /// at (`composer_check_due`) and counts as the submission
    /// `untouched_since_submission` reads, as a hook at rest does; a queued
    /// prompt was typed after the entry.
    fn note_prompt_submitted(&mut self, pane_id: &str) {
        const HOOK_AFTER_WORK_MS: u64 = 10_000;
        self.reopen_resolved_session(pane_id);
        let now = unix_milliseconds();
        let Some(observation) = self.delivery_observations.get_mut(pane_id) else {
            return;
        };
        let started = observation.took_input_at();
        if !observation
            .projected
            .is_some_and(|projected| projected.working())
        {
            observation.last_submit_at_unix_ms = now;
            observation.hook_submit_at_unix_ms = now;
            observation.submitted = Some(observation.inputs());
            self.sync_composer_mark(pane_id, now);
        } else if observation.at_work == Some(observation.inputs())
            && now.saturating_sub(started) <= HOOK_AFTER_WORK_MS
        {
            // Nothing reached the pane since the core saw the turn take
            // input, in the order the core saw it: a key a slow clock
            // stamped before the turn but reported after it is no part of
            // what the hook took.
            observation.hook_submit_at_unix_ms = started;
            observation.submitted = observation.at_work;
        }
    }

    /// The operator pressed Deliver now on a pane whose letters or Hide's
    /// notices wait on a possible draft (docs/delivery.md, Delivering a held
    /// letter now). The press says the composer holds nothing of theirs, so
    /// the input before it no longer holds the bell, and the doorbell's next
    /// pass rings with every guard it always applies and types the same
    /// line, a letter's bell and a status ring alike. A press the mark no
    /// longer stands for (a key reached the pane, the letters went or were
    /// taken in, the notice rang or its cells were taken since the last
    /// pass) changes nothing and is logged.
    pub(super) fn deliver_letters_now(&mut self, pane_id: &str) -> bool {
        use crate::delivery::doorbell::WAITING_MARK_REST_MS;
        let now = unix_milliseconds();
        let refusal = match (
            self.letters_waiting.get(pane_id).copied(),
            self.delivery_observations.get_mut(pane_id),
        ) {
            (None, _) => Err("no_letter_waiting"),
            (Some(_), None) => Err("pane_unavailable"),
            // The press says the input holds nothing of the operator's; it
            // cannot make a screen show an input no read finds.
            (Some(shown), Some(_))
                if shown.reason == crate::delivery::held::HeldFor::Unreadable =>
            {
                Err("composer_unreadable")
            }
            (Some(_), Some(observation))
                if !observation.unsent_draft()
                    || now.saturating_sub(
                        observation
                            .last_input_at_unix_ms
                            .max(observation.status_changed_at_unix_ms),
                    ) < WAITING_MARK_REST_MS =>
            {
                Err("pane_not_at_rest")
            }
            (Some(shown), Some(observation)) => {
                observation.released_input_at_unix_ms = observation.last_input_at_unix_ms;
                Ok(shown)
            }
        };
        let shown = match refusal {
            Ok(shown) => shown,
            Err(reason) => {
                crate::diagnostic!(serde_json::json!({"component":"delivery",
                    "kind":"deliver_now.refused","pane_id":pane_id,"reason":reason}));
                return false;
            }
        };
        crate::diagnostic!(serde_json::json!({"component":"delivery",
            "kind":"deliver_now.released","pane_id":pane_id,"letters":shown.letters,
            "notices":shown.notices}));
        self.sync_composer_mark(pane_id, now);
        let mut waiting = self.letters_waiting.clone();
        waiting.remove(pane_id);
        self.set_letters_waiting(waiting);
        self.sync_session_state() | self.refresh_agent_scopes()
    }

    /// The agent version Hide knows for `actor`, as the hook diagnosis of
    /// the machine its pane is on read it from the installed runtime's
    /// `--version`: this machine's own, or a registered device's that its
    /// coordinator read ([`Runtime::ingest_device_hook_diagnosis`]). A device
    /// not read yet or a read that found no version has none known.
    fn composer_version(&self, actor: &Actor) -> Option<String> {
        use hide_agent_hooks::MemoryCompatibility;
        let diagnosis = if self.node == actor.device_id.as_str() {
            self.hook_diagnosis.as_ref()
        } else {
            self.device_hook_diagnoses.get(actor.device_id.as_str())
        }?;
        let id = hide_agent_adapter::adapter(&actor.kind)?.id;
        if let Some(version) = diagnosis.versions.get(id) {
            return Some(version.clone())
                .filter(|version| crate::composer_checks::valid_version(version));
        }
        // A device's helper older than the map names two agents' in their
        // hooks' rows. Remove this once no kit older than the map can run.
        let row = diagnosis
            .runtimes
            .iter()
            .find(|row| row.runtime.id() == id)?;
        match &row.memory_compatibility {
            MemoryCompatibility::Supported { version } => Some(version.clone()),
            MemoryCompatibility::UpdateRequired {
                installed_version, ..
            } => installed_version.clone(),
        }
        .filter(|version| crate::composer_checks::valid_version(version))
    }

    /// A registered device's hook diagnosis, read on its own machine by the
    /// device's coordinator. Only the answer for a device that is still
    /// registered is kept, so a read that ended after the device was removed
    /// leaves nothing behind. `true` when the kept answer changed.
    pub(crate) fn ingest_device_hook_diagnosis(
        &mut self,
        device_id: &str,
        diagnosis: hide_agent_hooks::Diagnosis,
    ) -> bool {
        if !self.device_registration_exists(device_id)
            || self.device_hook_diagnoses.get(device_id) == Some(&diagnosis)
        {
            return false;
        }
        self.device_hook_diagnoses
            .insert(device_id.to_owned(), diagnosis);
        true
    }

    /// What the doorbell needs to read `observation`'s composer: where to
    /// reach it, the agent's declaration and the version Hide knows for it.
    fn composer_read(
        &self,
        observation: &Observation,
        input_at_unix_ms: u64,
    ) -> Result<crate::delivery::composer::Read, &'static str> {
        let row = hide_agent_adapter::adapter(&observation.actor.kind).ok_or("kind_undeclared")?;
        let composer = row.composer.supported().ok_or("kind_undeclared")?;
        if !composer.pickers_measured {
            return Err("pickers_unmeasured");
        }
        let version = self
            .composer_version(&observation.actor)
            .ok_or("version_unknown")?;
        Ok(crate::delivery::composer::Read {
            observed: observation.clone(),
            agent: row.id,
            composer,
            version,
            input_at_unix_ms,
            size: self.delivery_pane_size(&observation.actor.pane_id),
        })
    }

    /// The grid `pane_id`'s view last reported, rows then columns: the size
    /// its terminal runs at, which an agent draws its composer for. `None`
    /// before any view has reported one.
    pub(crate) fn delivery_pane_size(&self, pane_id: &str) -> Option<(u16, u16)> {
        self.terminal_sizes.get(pane_id).copied()
    }

    /// Whether a pane takes a composer read: the engine reports a current resting
    /// or working state, and neither a key nor
    /// a change of status came in the quiet period.
    fn composer_quiet(observation: &Observation, now: u64) -> bool {
        use crate::delivery::INPUT_QUIET_MS;
        !observation.telemetry_stale
            && crate::agent_state::agent_turn::composer_shown(&observation.status)
            && observation.state_change_seq.is_some()
            && now.saturating_sub(observation.last_input_at_unix_ms) >= INPUT_QUIET_MS
            && now.saturating_sub(observation.status_changed_at_unix_ms) >= INPUT_QUIET_MS
    }

    /// Calibration still needs a known-empty composer after a completed turn.
    fn composer_at_rest(observation: &Observation, now: u64) -> bool {
        crate::agent_state::agent_turn::composer_at_rest(&observation.status)
            && Self::composer_quiet(observation, now)
    }

    /// The composer read that may release `recipient`'s letters held on a
    /// possible draft (docs/delivery.md, Reading the composer). `None` while
    /// the input is not yet quiet on a draft; otherwise the draft generation, with the read or the reason there is
    /// none: no declaration, a version Hide does not know, or one whose
    /// check has not run or has not yet read empty.
    pub(crate) fn composer_release_due(
        &self,
        recipient: &Actor,
        now: u64,
    ) -> Option<(u64, Result<crate::delivery::composer::Read, &'static str>)> {
        let observation = self
            .delivery_observations
            .get(&recipient.pane_id)
            .filter(|observation| observation.actor.same_identity(recipient))?;
        if !observation.unsent_draft() || !Self::composer_quiet(observation, now) {
            return None;
        }
        let episode = observation.input_generation;
        let read = self.trusted_composer_read(observation, observation.last_input_at_unix_ms);
        Some((episode, read))
    }

    /// The composer read of `observation`'s pane where Hide trusts it: its
    /// agent declares a composer, and its version, this machine's or the
    /// device's, passed its check (a screen read empty when the composer was
    /// known to be). The one answer every reader of a terminal's input asks:
    /// letters before they release a draft, and a send before it types
    /// (`Runtime::composer_trusted`).
    fn trusted_composer_read(
        &self,
        observation: &Observation,
        input_at_unix_ms: u64,
    ) -> Result<crate::delivery::composer::Read, &'static str> {
        let read = self.composer_read(observation, input_at_unix_ms)?;
        match self.composer_check(read.agent, &read.version) {
            Some(check) if check.passed => Ok(read),
            Some(_) => Err("version_unconfirmed"),
            None => Err("version_unchecked"),
        }
    }

    /// Whether `pane`'s composer is read as its declaration says, by the
    /// answer letters ask ([`Self::trusted_composer_read`]): the agent's
    /// kind, or why it is not read.
    pub(crate) fn composer_trusted(&self, pane: &str) -> Result<String, &'static str> {
        let observation = self
            .delivery_observations
            .get(pane)
            .ok_or("pane_unobserved")?;
        self.trusted_composer_read(observation, observation.last_input_at_unix_ms)
            .map(|_| observation.actor.kind.clone())
    }

    /// The doorbell read `actor`'s composer for the draft that the input at
    /// `observed` described, and the screen showed it empty. Like Deliver
    /// now, input up to it is no draft any more and the pane's composer
    /// mark goes; the doorbell's next look rings with every guard it always
    /// applies. A key or a change of status since the read keeps the hold.
    pub(crate) fn release_empty_composer(&mut self, observed: &Observation, now: u64) -> bool {
        let actor = &observed.actor;
        let unmoved = self.delivery_pane_unmoved(observed).is_ok();
        let Some(observation) =
            self.delivery_observations
                .get_mut(&actor.pane_id)
                .filter(|observation| {
                    unmoved && observation.unsent_draft() && Self::composer_quiet(observation, now)
                })
        else {
            crate::diagnostic!(serde_json::json!({"component":"delivery",
                "kind":"composer.release_refused","pane_id":actor.pane_id,
                "agent":actor.kind,"reason":"input_after_read"}));
            return false;
        };
        observation.released_input_at_unix_ms = observed.last_input_at_unix_ms;
        crate::diagnostic!(serde_json::json!({"component":"delivery",
            "kind":"composer.released","pane_id":actor.pane_id,"agent":actor.kind}));
        self.sync_composer_mark(&actor.pane_id, now);
        true
    }

    /// `agent`'s `version` composer check: `None` when it has not been
    /// checked.
    fn composer_check(&self, agent: &str, version: &str) -> Option<&crate::composer_checks::Check> {
        self.composer_checks
            .iter()
            .find(|check| check.agent == agent && check.version == version)
    }

    /// A pane whose composer is known empty and whose agent version is due a
    /// check: never checked, or not yet read empty and past the wait its
    /// misses earned. The pane's known-empty moment: the turn a prompt hook
    /// of its own session started has ended, neither a key nor Hide's own
    /// typing came since, and it has rested for the quiet period
    /// (docs/delivery.md, Catching an agent's
    /// screen change). One at a time; `attempted` holds the moments already
    /// tried, by pane and hook time, so a pane's moment is read once.
    pub(crate) fn composer_check_due(
        &self,
        attempted: &std::collections::HashMap<String, u64>,
        now: u64,
    ) -> Option<crate::delivery::composer::Read> {
        self.delivery_observations.values().find_map(|observation| {
            let hook = observation.hook_submit_at_unix_ms;
            let known_empty = observation.untouched_since_submission()
                && observation.took_input_at() >= hook
                && observation
                    .projected
                    .and_then(|projected| projected.rested_at_unix_ms)
                    .is_some_and(|rested| rested >= observation.took_input_at())
                && !observation.unsent_draft()
                && Self::composer_at_rest(observation, now);
            if !known_empty || attempted.get(&observation.actor.pane_id) == Some(&hook) {
                return None;
            }
            self.composer_read(observation, hook).ok().filter(|read| {
                self.composer_check(read.agent, &read.version)
                    .is_none_or(|check| check.due(now))
            })
        })
    }

    /// Forgets the check moments of panes that are no longer observed.
    pub(crate) fn retain_composer_attempts(
        &self,
        attempted: &mut std::collections::HashMap<String, u64>,
    ) {
        attempted.retain(|pane, _| self.delivery_observations.contains_key(pane));
    }

    /// Remembers a version's composer check, passed or missed at the step
    /// `miss` names, saves it and returns the version's record.
    pub(crate) fn record_composer_check(
        &mut self,
        agent: &str,
        version: &str,
        miss: Option<&'static str>,
        now: u64,
    ) -> crate::composer_checks::Check {
        let check =
            crate::composer_checks::record(&mut self.composer_checks, agent, version, miss, now);
        if let Some(store) = &self.composer_checks_store {
            store.save(self.composer_checks.clone());
        }
        check
    }

    /// Restores the agent versions earlier runs checked and keeps the store
    /// to save every later check into.
    pub(crate) fn install_composer_checks(
        &mut self,
        store: crate::composer_checks::ComposerChecks,
        restored: Vec<crate::composer_checks::Check>,
    ) {
        self.composer_checks = restored;
        self.composer_checks_store = Some(store);
    }

    /// Where a spawn's child works, named before anything is reserved
    /// (with-hide/hide#2479): with `branch`, a worktree of the repository
    /// `repo` names, as asked; without one, a plain-folder project itself,
    /// the one `repo` names on the child's machine or, with no `repo`, the
    /// caller's own checkout. A Git project keeps both required, since its
    /// agent works in a worktree of its own. A machine the caller cannot
    /// start on is refused as such before any folder there is judged. A
    /// paired machine keeps its projects in its own Hide, so a folder of
    /// one this core lists no project for is named here as asked and judged
    /// by that machine before the spawn reserves anything (`project_ask`).
    pub(super) fn spawn_place(
        &mut self,
        caller: &Context,
        bot_folder: Option<&crate::desk::bots::WorkFolder>,
        machine: Option<&str>,
        repo: Option<String>,
        branch: Option<&str>,
        open: bool,
    ) -> Result<String, String> {
        use super::CheckoutKind;
        if branch.is_some() && bot_folder.is_some() {
            return Err("repository_unavailable".into());
        }
        if branch.is_some() {
            return repo.ok_or_else(|| "spawn_repo_required".to_owned());
        }
        let device = machine.unwrap_or(caller.device_id.as_str());
        let folder = match repo {
            Some(repo) => repo,
            // The caller's checkout is on its own machine.
            None if device == caller.device_id => caller.checkout_path.clone(),
            None => return Err("spawn_repo_required".into()),
        };
        // Asked of the device later, off this lock; what cannot be asked
        // is refused now.
        if self.project_ask(device, &folder)?.is_some() {
            return Ok(folder);
        }
        // A thread's own mission needs no project row to start its
        // first worker. The executor checks the seat's folder off-lock.
        let kind = if bot_folder.is_some() {
            Some(CheckoutKind::Folder)
        } else {
            // A worker's engine row never lends its folder to another thread.
            self.check_spawn_root(device, &folder)?;
            self.checkout_kind(device, &folder)
        };
        // A device's projects are listed with its first session; until then
        // no folder of it can be told unheld.
        if kind.is_none()
            && device != self.node.as_str()
            && !self
                .snapshot
                .status
                .remote
                .iter()
                .any(|remote| remote.target_id == device && remote.session.is_some())
        {
            return Err("spawn_project_loading".into());
        }
        // Only an explicit folder may need a node read, off this lock.
        if kind.is_some() || !open {
            CheckoutKind::admit_spawn(kind, &folder)?;
        }
        Ok(folder)
    }

    /// A listed device clone needs its identity before admission, or even
    /// before choosing a folder when the command omitted `--repo`. Unlisted
    /// folders have their origin read on the device by the executor.
    fn prepare_worker_place(
        &mut self,
        actor: &crate::delivery::Actor,
        machine: Option<&str>,
        intent: &str,
        repo: Option<String>,
    ) -> Result<Option<String>, String> {
        let device = machine.unwrap_or(&actor.device_id);
        if let Some(mission) = self.missions.book.conducted_open(actor)
            && device != mission.device_id
            && let Some(node) = mission.intent_node(intent)
            && node.runs_elsewhere()
            && let Some(listed) = self.device_worktrees.get(device)
        {
            // Resolve an explicit path before applying the host cap. For
            // automatic selection consider the device's normal bounded set.
            let candidates: Vec<String> = match repo.as_deref() {
                Some(path) => self
                    .device_root_of(device, path)
                    .filter(|root| {
                        listed.projects.get(*root).is_some_and(|project| {
                            self.device_repository_name(device, root, project.repository.as_deref())
                                .is_some()
                        })
                    })
                    .map(str::to_owned)
                    .into_iter()
                    .collect(),
                None => self
                    .node_github_repositories(device)
                    .0
                    .into_iter()
                    .filter(|(root, _)| listed.projects.contains_key(root))
                    .map(|(root, _)| root)
                    .collect(),
            };
            let mut unread = false;
            for root in candidates {
                match self.mission_folder_read(device, &root) {
                    super::missions::FolderRead::Id(_) => continue,
                    super::missions::FolderRead::Unread => unread = true,
                    super::missions::FolderRead::Failed(_) => {}
                }
                self.ask_mission_folder_read(device, &root, None);
            }
            if repo.is_none() && unread {
                return Err("mission_projects_loading".into());
            }
        }
        match repo {
            Some(_) => Ok(repo),
            None => self.node_worker_place(actor, machine, intent),
        }
    }

    /// Where the worker of the mission node `intent` names works when its
    /// spawn names no `--repo` (PRD mission-multi-repo B-6, D-13): its node's
    /// repository on the mission's machine; on another machine the one
    /// project there of the same code-host repository, refused when there
    /// are several to choose from (`mission_machine_no_repository`, with the
    /// repository's key and their folders). None for any other spawn, a node
    /// in a plain folder that names no repository, and a machine that holds
    /// none, whose spawn the mission's admission refuses.
    pub(super) fn node_worker_place(
        &self,
        actor: &crate::delivery::Actor,
        machine: Option<&str>,
        intent: &str,
    ) -> Result<Option<String>, String> {
        let Some(mission) = self.missions.book.conducted_open(actor) else {
            return Ok(None);
        };
        let Some(repository) = mission
            .intent_node(intent)
            .and_then(|node| mission.node_repository(node))
            .filter(|repository| repository.git)
        else {
            return Ok(None);
        };
        let device = machine.unwrap_or(actor.device_id.as_str());
        if device == mission.device_id {
            return Ok(Some(repository.root));
        }
        let Some(id) = self
            .github_project_on(&mission.device_id, &repository.root)
            .and_then(crate::model::GithubProjectSnapshot::repository_id)
        else {
            return Ok(None);
        };
        let clones = self.mission_clones(device, id);
        match clones.as_slice() {
            [] => Ok(None),
            [one] => Ok(Some((*one).to_owned())),
            several => Err(crate::coordination::refusal(
                "mission_machine_no_repository",
                &format!(
                    "{}: give --repo, one of {}",
                    repository.key,
                    several.join(", ")
                ),
            )),
        }
    }

    pub(crate) fn prepare_delivery(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        hint: Option<&str>,
        command: Command,
    ) -> Result<Prepared, String> {
        // The engine numbers panes per machine and an agent learns the numbers from
        // its own machine's engine, so a bare pane id names a pane on the
        // caller's machine; the core's panes are observed under their bare ids
        // and a device's under `remote:<device>:pane:<id>`. A key already
        // already scoped to a device is a full address and stays as it is.
        let node = self.node.as_str().to_owned();
        let qualify = |pane: &str| crate::address::named_pane_id(&node, device, pane);
        // Only Hide's pane attestation names the agent a command acts as; a
        // checkout-bound caller has no pane, and a hint cannot lend it one.
        // The Desk process acts as Hide's own `hide:desk` while it runs.
        let (context, actor) = if let Caller::Desk { grant } = Caller::parse(caller) {
            if hint.is_some() {
                return Err("caller_identity_conflict".into());
            }
            self.desk_authority(device, grant)?
        } else if let Caller::Access { connection, .. } = Caller::parse(caller) {
            // An external tool acts as its connection's own identity, as
            // Desk does (D-10): never a pane's, so no hint names it. Its
            // credential recorded the context it ran in, which no pane
            // membership can move.
            if hint.is_some() {
                return Err("caller_identity_conflict".into());
            }
            // What its kind does not allow, a pane agent's own asks among
            // them, is refused before any of it is read (B20-B23).
            let actor =
                self.access_authority(device, connection, crate::access::delivery_need(&command))?;
            (expected.clone(), actor)
        } else {
            let context = self
                .workspace_control_query(device, caller, Query::Info)
                .map_err(|refusal| refusal.reason.to_owned())?
                .context;
            let Caller::Pane(actor_pane) = Caller::parse(caller) else {
                return Err("agent_pane_required".into());
            };
            if hint.is_some_and(|hint| qualify(hint) != actor_pane) {
                return Err("caller_identity_conflict".into());
            }
            let actor = self
                .delivery_observations
                .get(actor_pane)
                .ok_or("agent_pane_required")?
                .actor
                .clone();
            (context, actor)
        };
        if context != *expected {
            return Err("caller_context_changed".into());
        }
        self.prepare_as(device, caller, context, Proven::Now, actor, command)
    }

    /// What `key` names for `caller` on `device`: the one reading of a key
    /// every command that names an agent shares (`coordination::
    /// resolve_key`), or else an agent the engine shows in that pane, or by
    /// the name it gave, before it registered. A name or pane whose only
    /// registration ended stands for the agent the pane shows now, if one.
    /// An address of another core's agent names that agent, which this
    /// ledger and this engine do not hold ([`Target::Core`]).
    pub(crate) fn resolve_target(
        &self,
        caller: Option<&Actor>,
        device: &str,
        key: &str,
    ) -> Result<Option<Target>, String> {
        // An address of another core's agent is no key of this ledger.
        if crate::address::CoreAddress::parse(key).is_some() {
            return Ok(Some(Target::Core(key.to_owned())));
        }
        let pane = crate::address::named_pane_id(self.node.as_str(), device, key);
        let named = match self.delivery_ledger.as_ref() {
            Ok(ledger) => match crate::coordination::resolve_key(ledger, caller, &pane, key)? {
                Some(crate::coordination::Named::Agent(record)) => {
                    Some(Target::Agent(Box::new(record.clone())))
                }
                Some(crate::coordination::Named::Spawn(_)) => Some(Target::Spawn),
                None => None,
            },
            Err(_) => None,
        };
        if let Some(Target::Agent(record)) = &named
            && (!record.ended || record.id == key)
        {
            return Ok(named);
        }
        if let Some(Target::Spawn) = &named {
            return Ok(named);
        }
        let mut seen = self.delivery_observations.values().filter(|observation| {
            observation.actor.pane_id == pane || observation.given_name() == Some(key)
        });
        match (seen.next(), seen.next()) {
            (Some(_), Some(_)) => Err("target_ambiguous".into()),
            (Some(observation), None) => Ok(Some(Target::Observed(Box::new(observation.clone())))),
            (None, _) => Ok(named),
        }
    }

    /// Whether `target` names a live agent that moved its conversation to
    /// its own background session (`Runtime::in_background`).
    fn named_in_background(&self, target: &Target) -> bool {
        match target {
            Target::Agent(record) => !record.ended && self.in_background(&record.actor),
            Target::Observed(observation) => self.in_background(&observation.actor),
            Target::Spawn | Target::Core(_) => false,
        }
    }

    /// The agent `target` reaches now: the one its registration's identity
    /// runs as, and for a letter (`asleep`) one Hide put to sleep, which
    /// takes letters that wait for its wake (PRD mission-worker-sleep B1),
    /// or one closed for Reopen closed, whose letters the store's next pass
    /// ends with no recipient (`Runtime::delivery_closed`). Never another
    /// agent in the same pane.
    pub(super) fn delivery_target(&self, target: &Target, asleep: bool) -> Option<Observation> {
        let record = match target {
            Target::Observed(observation) => return Some((**observation).clone()),
            Target::Spawn | Target::Core(_) => return None,
            Target::Agent(record) if record.ended => return None,
            Target::Agent(record) => record,
        };
        let actor = &record.actor;
        // A Hide Bot thread has no pane: its letters are read by its next
        // turn (`Runtime::desk_letters`), so it is a recipient with no
        // terminal and no turn, as a sleeping agent is (D-33).
        if let Some(thread) = actor.desk_thread_number() {
            return self
                .desk_thread_recipient_current(thread, actor)
                .then(|| super::agent_sleep::letters::asleep_observation(actor.clone()));
        }
        self.delivery_observations
            .values()
            .find(|observation| observation.actor.same_identity(actor))
            .cloned()
            .or_else(|| {
                let ledger = self.delivery_ledger.as_ref().ok()?;
                asleep
                    .then(|| {
                        self.sleeping_target(ledger, Some(actor), &actor.pane_id)
                            .or_else(|| self.closed_target(ledger, Some(actor), &actor.pane_id))
                    })
                    .flatten()
            })
            .filter(|observation| observation.actor.same_identity(actor))
    }

    /// A letter a guest's node kept while this core was away (PRD
    /// device-connect-iroh D-66, B12), as the command its sender would have
    /// run had the core been there. The node proved, when the letter was
    /// written, that its caller ran in the terminal `terminal` of `pane` on
    /// `device`; the agent that is, is this core's own knowledge: the one it
    /// observes in that terminal now, else the one it last registered
    /// there. The second holds whether or not the pane still runs, so a
    /// report written before its pane closed still reaches its recipient.
    pub(crate) fn prepare_kept_letter(
        &mut self,
        device: &str,
        pane: &str,
        terminal: &str,
        command: Command,
    ) -> Result<KeptLetter, String> {
        if !matches!(command, Command::Send { .. }) {
            return Err("invalid_request".into());
        }
        let pane_id = crate::address::pane_for_caller(
            crate::address::Reader::On(self.node.as_str()),
            device,
            pane,
        );
        let observed = self
            .delivery_observations
            .get(&pane_id)
            .filter(|observation| {
                observation.terminal_id.as_deref() == Some(terminal)
                    && observation.actor.session.is_some()
            })
            .map(|observation| observation.actor.clone());
        let ledger = self.delivery_state()?;
        // The terminal names one life of one pane, so the last agent
        // registered in it is the one that wrote from it.
        let registered = ledger.agents.iter().rev().find(|record| {
            record.actor.device_id == device && record.terminal_id.as_deref() == Some(terminal)
        });
        let actor = observed
            .or_else(|| registered.map(|record| record.actor.clone()))
            .ok_or("sender_unknown")?;
        let client = self.delivery_client.clone().ok_or("delivery_unavailable")?;
        let prepared = self.prepare_kept_as(device, &ledger, actor.clone(), command.clone());
        Ok(KeptLetter::new(client, actor, command, prepared))
    }

    /// The kept `command` as the one its sender `actor` would have run.
    fn prepare_kept_as(
        &mut self,
        device: &str,
        ledger: &Ledger,
        actor: Actor,
        mut command: Command,
    ) -> Result<Prepared, String> {
        // `parent` is read here, from the registration whether or not it
        // ended: a sender whose pane closed has no live one to ask.
        if let Command::Send { target, .. } = &mut command
            && target == crate::coordination::PARENT
        {
            *target = ledger
                .agents
                .iter()
                .rev()
                .filter(|record| record.actor.same_identity(&actor))
                .min_by_key(|record| record.ended)
                .ok_or("participant_unavailable")?
                .parent
                .clone()
                .ok_or("no_parent")?;
        }
        // No pane's context holds this authority: it was proven when the
        // letter was written.
        let context = Context {
            device_id: device.to_owned(),
            workspace_id: actor.pane_id.clone(),
            checkout_id: actor.pane_id.clone(),
            checkout_path: String::new(),
        };
        let caller = actor.pane_id.clone();
        self.prepare_as(
            device,
            &caller,
            context,
            Proven::WhenWritten,
            actor,
            command,
        )
    }

    /// Tells the sender of `letter`, which waited while this core was away
    /// and came back (`mailbox::come_back`), why it did not go. A cell
    /// refused for room is not owed again: the letter keeps the reason for
    /// `hide inbox`.
    pub(crate) fn kept_letter_came_back(
        &mut self,
        letter: &crate::delivery::ledger::Letter,
        reason: &str,
    ) {
        let _ = self.post_status(
            &letter.sender,
            super::status_cells::letter_subject(&letter.id),
            format!(
                "Your {} letter {} to {}, queued while its Hide was away, was not delivered ({reason}). It ended and will not be sent again.\nRead who runs now with `hide agent list`, then send it again if it still matters.",
                letter.kind, letter.id, letter.recipient.name
            ),
            true,
            letter.created_at_unix_ms,
        );
    }

    /// What a delivery command of `actor` does, once who that is has been
    /// settled.
    pub(super) fn prepare_as(
        &mut self,
        device: &str,
        caller: &str,
        context: Context,
        proven: Proven,
        actor: Actor,
        mut command: Command,
    ) -> Result<Prepared, String> {
        let node = self.node.as_str().to_owned();
        let qualify = |pane: &str| crate::address::named_pane_id(&node, device, pane);
        // A machine named by a dialed device's SSH alias is that device's id
        // from here on (`machine_named`).
        if let Command::Agents {
            command:
                crate::coordination::Command::Spawn { machine, .. }
                | crate::coordination::Command::Register { machine, .. },
        } = &mut command
            && let Some(name) = machine.as_mut()
        {
            *name = self.machine_named(name)?;
        }
        if let Command::Agents {
            command:
                crate::coordination::Command::Spawn {
                    machine: Some(_),
                    repo: Some(path),
                    branch: None,
                    ..
                },
        } = &mut command
        {
            *path = hide_platform::path::device_folder(std::mem::take(path));
        }
        // A read or a start another machine's core runs is asked of it,
        // and nothing of it is prepared here (D-59, D-72).
        if let Some((forward, start)) = self.core_delivery_forward(&actor, &command)? {
            actor.require_native_identity()?;
            return Ok(Prepared::new(
                self.delivery_client.clone().ok_or("delivery_unavailable")?,
                Authority {
                    caller: caller.to_owned(),
                    context,
                    also_reads: Vec::new(),
                    proven,
                    registers: Vec::new(),
                    written: None,
                },
                actor,
                None,
                command,
            )
            .forwarded(forward, start));
        }
        let actor_pane = actor.pane_id.as_str();
        // A prompt hook's digest is the agent's own record of the prompt it
        // took, and confirms a brief a spawn typed into this pane. It is also
        // the agent's first turn, which ends a task start's waiting prompt's
        // mark. Judged before the native identity: Codex and agy report
        // their session on that very turn, and the engine may not show it
        // yet.
        if let Command::Pull {
            prompt_digest: Some(digest),
            point: hide_node_link::panes::PullPoint::Prompt,
            ..
        } = &command
            && hide_agent_hooks::delivery::valid_prompt_digest(digest)
        {
            self.confirm_brief_by_hook(actor_pane, digest);
            self.end_start_line(actor_pane);
        }
        actor.require_native_identity()?;
        if !actor.code_owned() && crate::delivery::reserved_actor_name(&actor.name) {
            // A pane named like a Factory would read as one (D-14); Hide's
            // own actors, such as Desk's `hide:desk`, carry their reserved
            // names.
            return Err("reserved_name".into());
        }
        let open = matches!(&command, Command::Agents { command } if command.folder_start() == crate::coordination::FolderStart::Open);
        // A Conductor's spawn is one of its mission's workers: refused before
        // the plan is approved or on another machine, and capped in the
        // ledger (PRD software-factory-conductor B4, B11, B12).
        if let Command::Agents {
            command:
                crate::coordination::Command::Spawn {
                    parent,
                    machine,
                    mission,
                    kind,
                    repo,
                    branch,
                    profile,
                    intent,
                    brief,
                    beside,
                    plan_node,
                    plan,
                    pick,
                    args,
                    ..
                },
        } = &mut command
        {
            self.desk_require_work_thread(&actor)?;
            // A plan's child and a mission's worker or checker start no
            // agents, and a step's spawn takes the intent the core makes for
            // its attempt (PRD hide-plan-delegate B1, B7, B8).
            *plan = self
                .plan_spawn_admission(
                    &actor,
                    device,
                    parent.as_deref(),
                    plan_node.as_deref(),
                    self.missions.book.conducted_open(&actor).is_some(),
                )?
                .map(Box::new);
            if let Some(admission) = plan {
                *intent = crate::coordination::plan_intent(&admission.link);
            }
            let ledger = self.delivery_state()?;
            let earlier =
                crate::coordination::earlier_spawn(&ledger, &actor, parent.as_deref(), intent);
            let finished = earlier.is_some_and(|record| record.completed);
            // A folder spawn asked again is the spawn it was: its folder was
            // judged when it was admitted, so one that became a Git
            // repository or lost its row since still answers its agent
            // (engineering 11).
            let admitted = earlier
                .filter(|record| {
                    record.folder
                        && branch.is_none()
                        && repo.as_ref().is_none_or(|repo| *repo == record.repo)
                })
                .map(|record| record.repo.clone());
            // A retry keeps its admitted folder. For a new start, the
            // node's repository comes before any thread default.
            // Even a mission's choice of repository can request a read on
            // the device. Check authority before asking for that choice.
            if admitted.is_none()
                && branch.is_none()
                && let Some(target) = machine.as_deref()
                && target != actor.device_id
            {
                self.spawn_target(&actor.device_id, target)?;
            }
            let asked = match (admitted.as_ref(), repo.take()) {
                (None, asked) => self
                    .prepare_worker_place(&actor, machine.as_deref(), intent, asked)?
                    .or_else(|| self.desk_bot_place(&actor, machine.as_deref())),
                (_, asked) => asked,
            };
            let bot_folder = self.desk_worker_folder(
                &actor,
                machine.as_deref(),
                admitted.as_deref().or(asked.as_deref()),
            )?;
            let place = match admitted {
                Some(folder) => folder,
                None => self.spawn_place(
                    &context,
                    bot_folder.as_ref(),
                    machine.as_deref(),
                    asked,
                    branch.as_deref(),
                    open,
                )?,
            };
            *repo = Some(place);
            // A node's worker named by no `--profile` starts as its plan
            // shows it (PRD agent-profiles-phase2 D-02): that item is picked
            // here, while the spawn keeps the arguments its caller sent, so
            // the same command asked again is the same spawn, and one that
            // finished answers its worker before the plan or the profiles are
            // read again (engineering 11).
            let picked = if profile.is_none() && !finished {
                self.planned_request(&actor, machine.as_deref(), kind, intent)?
            } else {
                None
            };
            // A plan that names no account leaves it to the start, which
            // gives way as any does; words of the caller's own may open a
            // conversation only its account holds.
            let picked = picked.map(|request| {
                if request.profile().is_some() || !args.is_empty() {
                    return request;
                }
                self.start_with_room(machine.as_deref().unwrap_or(&actor.device_id), request)
            });
            *mission = self
                .mission_spawn_admission_in(
                    &actor,
                    machine.as_deref(),
                    intent,
                    brief.is_some(),
                    repo.as_deref(),
                )?
                .map(|mut admission| {
                    admission.bot_folder = bot_folder;
                    Box::new(admission)
                });
            // A mission's worker or checker is its Conductor's child, so it
            // folds under the Conductor; one with no parent would stand in
            // the operator's list as work they started. Only a start beside
            // the caller is the operator's own (`hide agent spawn --beside`).
            if mission.is_some() && parent.is_none() && !*beside {
                return Err("mission_spawn_parent_required".into());
            }
            if mission
                .as_ref()
                .is_some_and(|admission| admission.node_worker)
                && let Some(text) = brief.as_mut()
            {
                self.brief_round_line(&actor, intent, text, earlier)?;
            }
            *pick = picked.map(|request| crate::coordination::Picked(Box::new(request)));
        }
        // Only the pane's own session proves its composer was submitted, so a
        // stray letter pull from a tool in the pane clears no draft.
        // The id is not a secret (D-18 external input stays outside this). The id is checked before it is
        // hashed because this runs under the runtime lock.
        if let Command::Pull {
            session,
            prompt_digest,
            point,
            ..
        } = &command
        {
            if prompt_digest
                .as_deref()
                .is_some_and(|digest| !hide_agent_hooks::delivery::valid_prompt_digest(digest))
            {
                return Err("prompt_digest_invalid".into());
            }
            if let Some(session) = session {
                if !crate::delivery::valid_session(session) {
                    return Err("session_invalid".into());
                }
                let own = crate::engine::tokens::session_digest(session) == actor.session;
                // A tool event's ask submits nothing: the composer may hold
                // a draft while the agent works (D-09). It must come from
                // the pane's own session, since it hands letters over.
                if *point != hide_node_link::panes::PullPoint::Prompt {
                    if !own {
                        return Err("session_mismatch".into());
                    }
                } else if own {
                    self.note_prompt_submitted(&actor.pane_id);
                    if let Some(digest) = prompt_digest {
                        self.halt_words_prompted(&actor, digest);
                    }
                }
            } else if *point != hide_node_link::panes::PullPoint::Prompt {
                return Err("session_mismatch".into());
            }
        }
        let resolves_to_caller = |key: &str| {
            qualify(key) == actor.pane_id
                || key == actor.name
                || self
                    .resolve_target(Some(&actor), device, key)
                    .ok()
                    .flatten()
                    .as_ref()
                    .and_then(Target::actor)
                    .is_some_and(|named| named.same_identity(&actor))
        };
        match &command {
            Command::WatchStart {
                actor: declared,
                observer,
                ..
            } => {
                if declared
                    .as_deref()
                    .is_some_and(|key| !resolves_to_caller(key))
                    || observer
                        .as_deref()
                        .is_some_and(|key| !resolves_to_caller(key))
                {
                    return Err("caller_identity_conflict".into());
                }
            }
            Command::WatchAssign {
                actor: declared, ..
            } if declared
                .as_deref()
                .is_some_and(|key| !resolves_to_caller(key)) =>
            {
                return Err("caller_identity_conflict".into());
            }
            _ => {}
        }
        // The Hide Bot thread a seat's command acts for, read once: the
        // spawn and the letter it hands are that thread's whatever the seat
        // takes next (D-06, B29).
        let desk_thread = self.desk_caller_thread(caller);
        // A spawn of Desk's past its places waits in Desk's queue (B21).
        let queued = self.desk_spawn_admission(&actor, desk_thread, &command)?;
        // `parent` names the sender's own parent, which a child is never told
        // by id, so its report reaches whoever answers for it; it is read
        // before the retry check, so a retry compares the same recipient. A
        // sender Hide cannot find registered is told why, as `here` is.
        if let Command::Send { target, .. } = &mut command
            && target == crate::coordination::PARENT
        {
            let ledger = self.delivery_state()?;
            *target = crate::coordination::here(
                &ledger,
                &actor,
                crate::coordination::running().as_deref(),
            )?
            .parent
            .clone()
            .ok_or("no_parent")?;
        }
        // A send under an intent its sender already used is a retry of the
        // same letter, answered with it: the store is handed that letter's
        // recipient as the target, so it finds the same letter again whoever
        // else got one under the intent. Another recipient, kind or body is
        // a new letter, sent to a target as any other.
        // The one agent the command names, read once (`resolve_target`):
        // the letter, its retry and the watch run on it, never on the key
        // read again.
        let named = match &command {
            Command::Send { target, .. }
                if let Some(recipient) = self.desk_letter_to_work(&actor, target)? =>
            {
                Some(Target::Observed(Box::new(
                    super::agent_sleep::letters::asleep_observation(recipient),
                )))
            }
            Command::Send { target, .. }
            | Command::WatchStart { target, .. }
            | Command::WatchAssign {
                observer: target, ..
            } => self.resolve_target(Some(&actor), device, target)?,
            _ => None,
        };
        let retry = match (&command, self.delivery_ledger.as_ref(), &named) {
            (
                Command::Send {
                    intent, kind, body, ..
                },
                Ok(ledger),
                Some(named),
            ) => crate::delivery::mailbox::retried_send(
                ledger,
                &actor,
                intent,
                kind,
                body,
                None,
                |stored| named.names(stored),
                unix_milliseconds(),
            )
            .map(|letter| (letter.recipient.clone(), letter.waits_for_intake())),
            _ => None,
        };
        let repeated = retry.is_some();
        // Whether the retried letter still waits, so `--force` on this retry
        // reads its recipient's composer as for a new forced letter.
        let retry_waits = retry.as_ref().is_some_and(|(_, waits)| *waits);
        // An agent of another core is no pane of this one: it is the one
        // the key was read as, judged by how its machine stands.
        let core_target = if repeated {
            None
        } else {
            self.core_send_target(&actor, &command, named.as_ref())?
        };
        let target = match &command {
            Command::Send { .. } if repeated => retry.map(|(recipient, _)| Observation {
                status: crate::agent_state::agent_turn::Screen::repeated(),
                ..super::agent_sleep::letters::asleep_observation(recipient)
            }),
            Command::Send { .. } if core_target.is_some() => core_target,
            // A hook's ask is judged by the caller's own pane: whether the
            // bell rings there, whether it works, and since when.
            Command::Pull { .. } => self.delivery_observations.get(actor_pane).cloned(),
            // No letter reaches an agent that moved its conversation to its
            // own background session: it is refused at once with why, never
            // stored to be typed into whatever its pane shows (#4066).
            Command::Send { .. }
                if named
                    .as_ref()
                    .is_some_and(|named| self.named_in_background(named)) =>
            {
                return Err(crate::delivery::IN_BACKGROUND.into());
            }
            Command::Send { .. } | Command::WatchStart { .. } | Command::WatchAssign { .. } => {
                let first = named
                    .as_ref()
                    .and_then(|named| self.delivery_target(named, repeated_kind(&command)));
                if first.is_none() && !self.delivery_overflow.is_empty() {
                    return Err("capacity".into());
                }
                first
            }
            _ => None,
        };
        // A letter that wakes a sleeping plan child, a reply to the child's
        // own among them, waits for a place under its main's cap, and is not
        // kept without one (PRD hide-plan-delegate B6). A retry of a stored
        // letter asks for no new place.
        let waking = match &command {
            Command::Send { kind, .. } if !repeated => target
                .as_ref()
                .map(|target| (kind.as_str(), target.actor.clone())),
            Command::Reply {
                id, intent, body, ..
            } => self.delivery_ledger.as_ref().ok().and_then(|ledger| {
                crate::delivery::mailbox::new_reply_recipient(
                    ledger,
                    &actor,
                    id,
                    intent,
                    body,
                    unix_milliseconds(),
                )
                .map(|recipient| ("reply", recipient))
            }),
            _ => None,
        };
        if let Some((kind, recipient)) = waking
            && crate::delivery::ledger::kind_wakes_a_sleeper(kind)
            && self.asleep_route(&recipient).is_some()
        {
            self.plan_wake_admission(&actor, &recipient)?;
        }
        // Judge the resolved recipient, including a registered alias.
        // A retry of a stored letter starts no new work.
        if !repeated
            && let Command::Send { kind, .. } = &command
            && kind == "request"
            && let Some(recipient) = &target
        {
            self.desk_check_work_request(device, caller, &actor, &recipient.actor)?;
        }
        // A report names the Views its sender opened, so the agent that
        // answers for its work finds them (PRD unseen-agent-views D-21); the
        // letter keeps how much of it the sender wrote (`Letter::written`).
        let mut written = None;
        if !repeated
            && let Command::Send { kind, body, .. } = &mut command
            && kind == "report"
        {
            let sender_wrote = body.len();
            self.list_opened_views(&actor.pane_id, body);
            written = (body.len() > sender_wrote).then_some(sender_wrote);
        }
        // A mission worker's report or progress often follows a push: its
        // project's pull requests are read again (PRD mission-node-simple
        // D-09, B23).
        if !repeated && let Command::Send { kind, .. } = &command {
            let kind = kind.clone();
            self.note_mission_worker_letter(&actor, &kind);
        }
        if (matches!(&command, Command::Send { .. }) && !repeated)
            || matches!(&command, Command::WatchAssign { .. })
        {
            target
                .as_ref()
                .ok_or("target_unavailable")?
                .actor
                .require_native_identity()?;
        }
        let after = if queued.is_some() {
            self.desk_queued_after()
        } else if !repeated {
            self.desk_after(&actor, desk_thread, &command, target.as_ref())
        } else {
            None
        };
        // A forced letter is typed into a pane that runs now, so its
        // composer can be read; a sleeping recipient is woken by an ordinary
        // letter instead (PRD engine-bundle-1 D-14).
        let forced = match (&command, &target) {
            (Command::Send { force: true, .. }, Some(target)) if !repeated || retry_waits => {
                let live = self
                    .delivery_observations
                    .get(&target.actor.pane_id)
                    .is_some_and(|observation| observation.actor.same_identity(&target.actor));
                if !live {
                    return Err("force_target_asleep".into());
                }
                Some(
                    self.delivery_engine(&target.actor.device_id)
                        .ok_or("delivery_unavailable")?,
                )
            }
            _ => None,
        };
        // A letter or a reply to an open mission's Conductor is taken at its
        // next tool call even while it works, as `--now` asks, rather than
        // after five minutes of its work: every worker and checker of the
        // mission waits on it (operator decision 2026-11-14).
        if !repeated {
            let conducting =
                |recipient: &Actor| self.missions.book.conducted_open(recipient).is_some();
            match (&mut command, &target) {
                (
                    Command::Send {
                        now, force: false, ..
                    },
                    Some(target),
                ) if conducting(&target.actor) => *now = true,
                (Command::Reply { id, now, .. }, _)
                    if self.delivery_ledger.as_ref().is_ok_and(|ledger| {
                        ledger
                            .letters
                            .iter()
                            .find(|letter| letter.id == *id)
                            .is_some_and(|original| conducting(&original.sender))
                    }) =>
                {
                    *now = true
                }
                _ => {}
            }
        }
        // The operator stopped its mission: its hooks hand it nothing, so a
        // prompt they type to it moves it alone. `hide inbox` still reads.
        let halted = matches!(command, Command::Pull { .. }) && self.halt_holds(&actor);
        let queued = queued.or_else(|| {
            halted.then(|| serde_json::json!(crate::delivery::mailbox::Intake::default()))
        });
        let also_reads = self.node_exchanges(&actor, &command);
        // Pane agents register automatically once their session is observed
        // (`observe_unregistered_agents`), and the store's upkeep registers
        // queued ones before this command applies; only an unregistered Hide
        // Bot thread (which has no pane) still registers on its first letter.
        let registers = match (&command, self.delivery_ledger.as_ref(), &target) {
            (Command::Send { .. }, Ok(ledger), Some(_)) if !repeated => self
                .sender_thread_registration(ledger, &actor)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        let prepared = Prepared::new(
            self.delivery_client.clone().ok_or("delivery_unavailable")?,
            Authority {
                caller: caller.to_owned(),
                context,
                also_reads,
                proven,
                registers,
                written,
            },
            actor,
            target,
            command,
        )
        .worded_in(self.interface_language())
        .then(after);
        let prepared = match forced {
            Some(engine) => prepared.forced_through(engine),
            None => prepared,
        };
        Ok(match queued {
            Some(answer) => prepared.answered(answer),
            None => prepared,
        })
    }

    /// What a `Show` may read beyond its caller's own letters: when the
    /// caller is bound to a mission node, as its worker or as a checker of
    /// one of its lines (its reviewer or verifier), the letters between the
    /// mission's Conductor and each other agent bound to that node, either
    /// way (docs/delivery.md, Who may read a letter). Only the pairs are
    /// worked out here, from the mission book and the registrations; the
    /// store decides the read (`mailbox::show`). An agent of the node that
    /// has since ended still counts, because its letters were written, but
    /// only a reader that runs reads them.
    fn node_exchanges(&self, reader: &Actor, command: &Command) -> Vec<Exchange> {
        let Command::Show { .. } = command else {
            return Vec::new();
        };
        let Ok(ledger) = self.delivery_ledger.as_ref() else {
            return Vec::new();
        };
        let Some(registration) = ledger
            .agents
            .iter()
            .rev()
            .find(|record| record.actor.same_identity(reader) && !record.ended)
        else {
            return Vec::new();
        };
        self.missions
            .book
            .node_letters_read_by(&registration.id)
            .filter_map(|(other, conductor)| {
                let other = ledger.agents.iter().find(|record| record.id == other)?;
                Some([
                    Exchange {
                        from: other.actor.clone(),
                        to: conductor.clone(),
                    },
                    Exchange {
                        from: conductor.clone(),
                        to: other.actor.clone(),
                    },
                ])
            })
            .flatten()
            .collect()
    }

    pub(crate) fn install_delivery_client(&mut self, client: Client) {
        self.delivery_client = Some(client);
    }

    pub(crate) fn prepare_delivery_human(&mut self) -> Result<PreparedHuman, String> {
        self.delivery_state()?;
        let client = self.delivery_client.clone().ok_or("delivery_unavailable")?;
        Ok(PreparedHuman::new(client))
    }

    /// Restores the panes the last run held as a draft and keeps the store
    /// to save every later change into.
    pub(crate) fn install_composer_store(
        &mut self,
        store: crate::composer_store::ComposerStore,
        restored: Vec<crate::composer_store::Mark>,
    ) {
        self.composer_marks = restored;
        self.composer_store = Some(store);
    }

    /// Makes the pane's mark say what its clocks say now: marked while an
    /// unsent draft stands in a pane the doorbell would ring, unmarked
    /// otherwise. A pane that is not observed keeps its mark until it comes
    /// back or the mark is old (`UNSEEN_TTL_MS`). Memory only here; the
    /// store's thread writes the file.
    fn sync_composer_mark(&mut self, pane_id: &str, now: u64) {
        use crate::composer_store::{MARK_LIMIT, Mark, UNSEEN_TTL_MS};
        let draft = self
            .delivery_observations
            .get(pane_id)
            .and_then(|observation| {
                (observation.unsent_draft()
                    && crate::delivery::doorbell::bell_target(&observation.actor.kind))
                .then(|| observation.actor.clone())
            });
        let held = self
            .composer_marks
            .iter()
            .position(|mark| mark.pane_id == pane_id);
        let mut changed = false;
        match (draft, held) {
            (Some(actor), Some(index)) if self.composer_marks[index].matches(&actor) => {}
            (Some(actor), Some(index)) => {
                self.composer_marks[index] = Mark::of(&actor, now);
                changed = true;
            }
            (Some(actor), None) => {
                self.composer_marks.push(Mark::of(&actor, now));
                changed = true;
            }
            (None, Some(index)) => {
                self.composer_marks.remove(index);
                changed = true;
            }
            (None, None) => {}
        }
        if !changed {
            return;
        }
        let observed = &self.delivery_observations;
        self.composer_marks.retain(|mark| {
            observed.contains_key(&mark.pane_id)
                || now.saturating_sub(mark.since_unix_ms) < UNSEEN_TTL_MS
        });
        if self.composer_marks.len() > MARK_LIMIT {
            self.composer_marks
                .sort_by_key(|mark| std::cmp::Reverse(mark.since_unix_ms));
            self.composer_marks.truncate(MARK_LIMIT);
        }
        if let Some(store) = &self.composer_store {
            store.save(self.composer_marks.clone());
        }
    }

    pub(crate) fn delivery_state(&self) -> Result<Arc<Ledger>, String> {
        self.delivery_ledger.clone()
    }

    pub(crate) fn naming_client(&self) -> Option<Client> {
        self.delivery_client.clone()
    }

    /// The core has no ledger until the store has read its file again
    /// (`delivery::worker::reread`).
    pub(crate) fn invalidate_delivery(&mut self) {
        // The installed bytes decide what was kept. In particular no
        // subsequent pull, tick or bell may acknowledge our old memory image.
        self.delivery_ledger = Err("ledger_unavailable".into());
        self.snapshot.overview_graph.available = false;
    }

    /// Publishes `ledger` with its letter index built here, under the lock;
    /// only tests and a restore before the worker runs may pay that.
    #[cfg(test)]
    pub(crate) fn publish_delivery(&mut self, ledger: Arc<Ledger>, transitions: bool) -> bool {
        let index = Arc::new(Correspondence::of(&ledger));
        self.publish_delivery_indexed(ledger, index, transitions)
    }

    /// Publishes a ledger the delivery worker saved, with the letter index it
    /// built from it outside the lock (`delivery::correspondence`).
    pub(crate) fn publish_delivery_indexed(
        &mut self,
        ledger: Arc<Ledger>,
        index: Arc<Correspondence>,
        transitions: bool,
    ) -> bool {
        let now = unix_milliseconds();
        // The turn cards' letters move only when the index's digest does, so
        // a delivery step that changes no line lays no row again.
        let letters_moved = index.digest() != self.letter_index.digest();
        self.letter_index = index;
        // A new letter may wait on a sleeping recipient (PRD
        // mission-worker-sleep B2).
        self.letter_wakes.touch();
        // Or on a session Hide cannot read, or an input box.
        self.held_letters.touch();
        // One walk of the new letters answers the graph, the newly delivered
        // and the waiters (`ledger_walk`), where each was its own scan and the
        // delivered one scanned the previous ledger per delivered letter.
        let walk = super::ledger_walk::walk(
            self.delivery_ledger
                .as_ref()
                .ok()
                .map(|previous| &**previous),
            &ledger,
            &self.snapshot.overview_graph,
            now,
        );
        let graph_changed = !walk.graph_unchanged;
        if graph_changed {
            let mut graph = crate::model::OverviewGraphSnapshot::from_ledger(&ledger, now);
            graph.sessions = std::mem::take(&mut self.snapshot.overview_graph.sessions);
            self.snapshot.overview_graph = graph;
        }
        let mut reopened = false;
        for pane in &walk.delivered {
            reopened |= self.reopen_resolved_session(pane);
        }
        // The watch views are read only when a transition asked to publish them.
        let changed = transitions && {
            let after = ledger
                .watches
                .iter()
                .map(|watch| watch.view())
                .collect::<Vec<_>>();
            let moved = self.delivery_ledger.as_ref().ok().is_none_or(|before| {
                before.watches.len() != after.len()
                    || before
                        .watches
                        .iter()
                        .zip(&after)
                        .any(|(before, after)| &before.view() != after)
            });
            if moved {
                self.snapshot.delivery_watches = after;
            }
            moved
        };
        if !self.registrations_gone.is_empty() {
            self.registrations_gone.retain(|id, _| {
                ledger
                    .agents
                    .iter()
                    .any(|record| &record.id == id && !record.ended)
            });
        }
        self.registration_rebinds.retain(|id, rebind| {
            ledger.agents.iter().any(|record| {
                &record.id == id
                    && !record.ended
                    && record.actor.same_identity(&rebind.from)
                    && (!record.actor.same_identity(&rebind.to)
                        || record.terminal_id != rebind.terminal_id)
            })
        });
        // A registration the store handed over leaves the map, and its
        // mission roles follow it once the ledger below is the core's; so do
        // roles the first ledger after a start shows handed over, which a
        // stop before the mission book's save left behind.
        let mut succeeded = self.delivery_ledger.is_err();
        let mut handed_over = std::collections::BTreeSet::new();
        self.registration_successions.retain(|id, _| {
            let Some(record) = ledger.agents.iter().find(|record| &record.id == id) else {
                return false;
            };
            if record.ended && record.successor.is_some() {
                succeeded = true;
                handed_over.insert(record.id.clone());
            }
            !record.ended
        });
        // Only a change in who waits for a reply, from whom, and whether that
        // agent took the letter in moves a row's wait, so the lineage is not
        // rebuilt for every other step of a letter's delivery.
        let waiters_moved = walk.waiters_moved;
        // Only a change in what Hide started moves a row's mark or a checkout's
        // group, so a letter's step or a watch never rebuilds the lineage.
        let started = crate::coordination::started::hide_started(&ledger);
        let started_moved = started != self.hide_started;
        // An agent whose kind this build has no home for stays an operator's
        // row (PRD hide-ai-work-home D-19); said once, when it first shows.
        for agent in started.agents.iter().filter(|agent| {
            agent
                .task
                .as_ref()
                .is_none_or(|task| task.kind.home().is_none())
                && !self
                    .hide_started
                    .agents
                    .iter()
                    .any(|known| known.agent_id == agent.agent_id)
        }) {
            crate::diagnostic!(serde_json::json!({
                "component": "coordination",
                "kind": "hide_ai.task_kind_unknown",
                "agent_id": agent.agent_id,
                "task_kind": agent.task.as_ref().map(|task| task.kind.as_str().chars().take(64).collect::<String>()),
            }));
        }
        self.hide_started = started;
        let feedback = self.observe_feedback_letters(&ledger);
        // A person's turn declared, replaced or taken down, or its agent's
        // registration moved to another pane, lays the rows again (PRD
        // ask-human).
        let human_moved = self.read_human_turns(&ledger);
        // A child's report to its parent asks it to sleep at its next rest.
        let previous = self.delivery_ledger.as_ref().ok().map(Arc::clone);
        self.note_reports(previous.as_deref(), &ledger);
        self.note_core_outbox(&ledger);
        self.delivery_ledger = Ok(Arc::clone(&ledger));
        self.owed_ledger_published();
        // A pass without a ledger could not tell which cells were unread.
        // Include them even if a letter starts the turn before the next tick.
        if previous.is_none() {
            self.take_up_owed_notices();
            self.desk_mission_inputs_changed();
        }
        // A Hide Bot thread's letters wake it, read with the ledger it is
        // to read them from (PRD Hide Bot 2 D-33).
        let desk_letters = self.desk_note_letters(&ledger);
        if succeeded {
            self.follow_successors();
        }
        // The panes' lineage tokens name the agent before the successor
        // until each machine's lineage writer, which runs on its session
        // reads, sees the successor with the parent and the children it
        // took; nothing on the engines moves to read them again, so they are
        // asked to (PRD letters-missions-simplify D-24), once per machine.
        if !handed_over.is_empty()
            && let Ok(ledger) = self.delivery_ledger.as_ref().map(Arc::clone)
        {
            for machine in crate::coordination::handover_machines(&ledger, &handed_over) {
                self.read_machine_again(&machine);
            }
        }
        let continued = self.settle_dormant_registrations();
        self.observe_unregistered_agents();
        self.feed_link_parents();
        let lineage =
            (waiters_moved || started_moved || human_moved) && self.refresh_agent_lineage();
        // A plan step's child moved by its letters or its end (PRD
        // hide-plan-delegate B16, B17).
        let plans = self.fold_delegations();
        let grouped = self.place_grouped_spawns(now);
        changed
            | graph_changed
            | grouped
            | reopened
            | feedback
            | desk_letters
            | continued
            | lineage
            | plans
            | (human_moved && self.refresh_pane_read_state())
            | (letters_moved && self.sync_request_rows())
            | self.sync_session_state()
            | self.refresh_agent_scopes()
            | self.settle_temporary_projects()
    }

    /// The authority a code-owned caller acts with: a Factory host's own
    /// recipient, or Hide's own identity for one of its roles; never a pane's.
    pub(crate) fn code_owned_authority_current(&self, caller: &str, actor: &Actor) -> bool {
        if matches!(Caller::parse(caller), Caller::Access {connection,..} if crate::access::is_local(connection))
        {
            return *actor == Actor::operator(self.node.as_str());
        }
        // A bot credential must still name this connection.
        if let Some(connection) = actor.access_connection() {
            return matches!(
                Caller::parse(caller),
                Caller::Access { connection: id, .. } if id == connection
            ) && self
                .access_actor(connection)
                .is_some_and(|(_, current)| current.same_identity(actor));
        }
        // Another core's agent acts as the caller its identity was made
        // of, its machine's connection id and its slot, while the machine
        // on that connection stands (D-72). What it asks is judged again
        // where it applies (`core_command_current`).
        if actor.core_address().is_some() {
            return crate::engine::tokens::session_digest(caller) == actor.session
                && self.core_actor_current(actor);
        }
        // A seat's process acts as the thread sitting in it while its seat
        // holds it, so a command checked again after its seat closed or
        // moved on is refused (D-06); the core's own start of a spawn Hide
        // Bot's queue held acts as that thread's identity (or, for a spawn
        // from before threads were parents, `hide:desk`) itself.
        if let Caller::Desk { grant } = Caller::parse(caller) {
            return self.desk_grant_live(grant)
                && self.desk_grant_thread(grant).is_some_and(|thread| {
                    *actor == Actor::desk_thread(thread, self.node.as_str())
                });
        }
        caller == actor.pane_id
            && (*actor == Actor::hide(crate::delivery::HIDE_MEMORY_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::automations::AUTOMATION_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::missions::CONDUCTOR_ROLE, self.node.as_str())
                || *actor
                    == Actor::hide(super::agent_sleep::letters::WAKE_ROLE, self.node.as_str())
                || *actor == Actor::hide(crate::delivery::typed::INPUT_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::held_letters::DELIVERY_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::blocked_children::BLOCKED_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::heal_letters::HEAL_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::mission_net::SAFETY_NET_ROLE, self.node.as_str())
                || *actor == Actor::hide(super::spawn_group::PLACE_ROLE, self.node.as_str())
                || (*actor == Actor::hide(crate::delivery::HIDE_DESK_ROLE, self.node.as_str())
                    && self.desk_installed())
                || (actor.desk_thread_number().is_some_and(|thread| {
                    *actor == Actor::desk_thread(thread, self.node.as_str())
                        && self.desk_thread_exists(thread)
                }) && self.desk_installed())
                || *actor == Actor::operator(self.node.as_str()))
    }

    /// A delivery command the operator's Send makes, as the operator's own
    /// identity, to the agent in `target` (PRD view-opener-feedback D-17).
    /// Only the shell's `view_feedback_send` reaches this: neither a pane's
    /// scoped connection nor the CLI can represent that event.
    pub(crate) fn operator_prepare(
        &self,
        target: &str,
        command: crate::delivery::Command,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        let target = self
            .delivery_observations
            .get(target)
            .cloned()
            .ok_or("target_unavailable")?;
        self.operator_prepared(target, command)
    }

    /// The operator's letter to the agent in `target`, awake or asleep: a
    /// Done on its person's turn, which wakes it (PRD ask-human B20).
    pub(super) fn operator_prepare_waking(
        &self,
        target: &str,
        command: crate::delivery::Command,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        let target = match self.delivery_observations.get(target) {
            Some(observation) => observation.clone(),
            None => self
                .delivery_ledger
                .as_ref()
                .ok()
                .and_then(|ledger| {
                    let registered = crate::coordination::resolve_registered(ledger, target);
                    self.sleeping_target(ledger, registered, target)
                })
                .ok_or("target_unavailable")?,
        };
        self.operator_prepared(target, command)
    }

    fn operator_prepared(
        &self,
        target: Observation,
        command: crate::delivery::Command,
    ) -> Result<crate::delivery::worker::Prepared, String> {
        let (client, authority, actor) = self.operator_authority()?;
        Ok(crate::delivery::worker::Prepared::new(
            client,
            authority,
            actor,
            Some(target),
            command,
        ))
    }

    /// The delivery client and the operator's own identity and authority,
    /// which only the shell's events act with.
    pub(crate) fn operator_authority(&self) -> Result<(Client, Authority, Actor), String> {
        let actor = Actor::operator(self.node.as_str());
        let context = Context {
            device_id: self.node.as_str().into(),
            workspace_id: actor.pane_id.clone(),
            checkout_id: actor.pane_id.clone(),
            checkout_path: String::new(),
        };
        Ok((
            self.delivery_client.clone().ok_or("delivery_unavailable")?,
            Authority {
                caller: actor.pane_id.clone(),
                context,
                also_reads: Vec::new(),
                proven: crate::delivery::worker::Proven::Now,
                registers: Vec::new(),
                written: None,
            },
            actor,
        ))
    }

    /// A delivery client and authority for Hide's own `role`, the origin of
    /// the agents Hide starts for the operator (PRD project-memory-v2 D-25).
    pub(crate) fn hide_delivery(
        &self,
        role: &str,
    ) -> Result<(crate::delivery::worker::Client, Authority, Actor), String> {
        let actor = Actor::hide(role, self.node.as_str());
        let context = Context {
            device_id: self.node.as_str().into(),
            workspace_id: actor.pane_id.clone(),
            checkout_id: actor.pane_id.clone(),
            checkout_path: String::new(),
        };
        Ok((
            self.delivery_client.clone().ok_or("delivery_unavailable")?,
            Authority {
                caller: actor.pane_id.clone(),
                context,
                also_reads: Vec::new(),
                proven: crate::delivery::worker::Proven::Now,
                registers: Vec::new(),
                written: None,
            },
            actor,
        ))
    }

    pub(crate) fn delivery_identity_current(&self, actor: &Actor) -> bool {
        self.delivery_observations
            .get(&actor.pane_id)
            .is_some_and(|observation| observation.actor.same_identity(actor))
    }

    /// Running input addresses the pane through its owning engine.
    pub(crate) fn input_target(
        &self,
        observed: &Observation,
    ) -> crate::delivery::ladder::InputTarget {
        crate::delivery::ladder::InputTarget {
            pane_id: observed.actor.pane_id.clone(),
            raw_pane_id: observed.raw_pane_id.clone(),
            kind: observed.actor.kind.clone(),
        }
    }

    pub(crate) fn delivery_engine(&self, device: &str) -> Option<crate::engine::SharedEngine> {
        if self.node == device {
            self.live.as_ref().map(|live| live.engine.clone())
        } else {
            self.device_engine(device)
        }
    }

    #[cfg(test)]
    pub(crate) fn delivery_observation(&self, actor: &Actor) -> Option<Observation> {
        self.delivery_observations
            .get(&actor.pane_id)
            .filter(|observation| observation.actor.same_identity(actor))
            .cloned()
    }

    /// The title Hide's screens give `actor` while its pane still hosts it,
    /// for the bell line that names it as a letter's writer. A row with no
    /// title is called by its runtime's name, which tells the operator
    /// nothing about who wrote, so it has none here.
    pub(crate) fn delivery_title(&self, actor: &Actor) -> Option<String> {
        if !self.delivery_identity_current(actor) {
            return None;
        }
        self.agent_row(&actor.pane_id)
            .filter(|row| {
                row.identity_label != crate::sidebar::provider_name(Some(&row.agent_kind))
            })
            .map(|row| row.identity_label.clone())
    }

    /// Whether the core reads `actor`'s own turn as standing asking: a
    /// question or a plan approval of its own waits for an answer
    /// (`TurnProjection::operator_wait`), on the turn laid on its pane's
    /// observation while the pane still hosts it. An agent asleep, or one no
    /// pass laid a turn for, asks nothing here.
    pub(crate) fn turn_asks(&self, actor: &Actor) -> bool {
        self.delivery_observations
            .get(&actor.pane_id)
            .filter(|observation| observation.actor.same_identity(actor))
            .and_then(Observation::projected_turn)
            .is_some_and(|projected| projected.turn.operator_wait)
    }

    /// How `letter` waits for its recipient (`Patience`), with whether its
    /// recipient waits on its sender's answer now (`Ledger::awaited`), read
    /// from the ledger and the turns the core laid, as each bell is judged.
    pub(crate) fn letter_patience(
        &self,
        letter: &crate::delivery::ledger::Letter,
    ) -> crate::delivery::doorbell::Patience {
        crate::delivery::doorbell::Patience {
            answers: self
                .delivery_ledger
                .as_ref()
                .is_ok_and(|ledger| ledger.awaited(letter, |recipient| self.turn_asks(recipient))),
            ..crate::delivery::doorbell::Patience::of(letter)
        }
    }

    /// Whether a bell may be typed now for `letter`, the observation the
    /// verdict was read from and whether the letter answers what its
    /// recipient waits on. A letter no bell rings for is held to ride the
    /// next handover (`Ledger::rings`, `Hold::Rides`).
    pub(crate) fn delivery_letter_verdict(
        &self,
        letter: &crate::delivery::ledger::Letter,
        now: u64,
    ) -> Result<(Observation, bool), crate::delivery::doorbell::Hold> {
        let patience = self.letter_patience(letter);
        if !letter.rings() && !patience.answers {
            return Err(crate::delivery::doorbell::Hold::Rides);
        }
        let observed = self.delivery_bell_verdict(&letter.recipient, patience, now)?;
        // The agent works in the turn its bell opened or went into, by its own
        // record: that turn's hooks bring the letter, asking again for what the
        // prompt's hook missed. A rest without it has the bell typed again, and
        // so has another prompt's turn, or a round of work without the letter,
        // as any bell its agent did not take (B6).
        if observed
            .projected_turn()
            .is_some_and(ProjectedTurn::working)
            && now.saturating_sub(letter.last_bell_at()) < crate::delivery::ledger::BELL_ROUND_MS
            && self.in_the_bells_turn(letter)
        {
            return Err(crate::delivery::doorbell::Hold::InBellTurn);
        }
        Ok((observed, patience.answers))
    }

    /// Whether a bell may be typed into the recipient's pane now for a letter
    /// that waits as `patience` says, and the observation the verdict was
    /// read from. The refusal says which fact
    /// held the letter, for the diagnostic log.
    pub(crate) fn delivery_bell_verdict(
        &self,
        recipient: &Actor,
        patience: crate::delivery::doorbell::Patience,
        now: u64,
    ) -> Result<Observation, crate::delivery::doorbell::Hold> {
        // The operator stopped its mission: a letter and a notice wait as
        // they are until the mission goes on.
        self.line_clear(recipient)?;
        self.delivery_bell_verdict_past_halt(recipient, patience, now)
    }

    /// [`Self::delivery_bell_verdict`] for the operator's own words to a
    /// mission's Conductor, which a stop lets through where it holds the
    /// rest (`mission_events::mission_answers_due` names only those).
    pub(super) fn delivery_bell_verdict_past_halt(
        &self,
        recipient: &Actor,
        patience: crate::delivery::doorbell::Patience,
        now: u64,
    ) -> Result<Observation, crate::delivery::doorbell::Hold> {
        use crate::delivery::doorbell::Hold;
        let current = self
            .delivery_observations
            .get(&recipient.pane_id)
            .filter(|observation| observation.actor.device_id == recipient.device_id)
            .ok_or(Hold::Absent)?;
        if !current.actor.same_identity(recipient) {
            return Err(Hold::Session);
        }
        if self.in_background(recipient) {
            return Err(Hold::Background);
        }
        // The operator's own words that wait for this rest go before it; a
        // bell the doorbell lets into a turn (five minutes, `--now`) rings
        // as it did (PRD desk-queue D-13).
        if self.input_queue_holds_bell(current) {
            return Err(Hold::Queued);
        }
        crate::delivery::doorbell::judge(current, patience, now)?;
        Ok(current.clone())
    }

    /// The pane `recipient` runs in while it still hosts the recipient's
    /// session, with the node of its machine, which keeps what the pane's
    /// hooks could not confirm (`Doorbell::settle_owed`). Asking starts no
    /// helper; the node is asked off the lock.
    pub(crate) fn delivery_owed_source(
        &self,
        recipient: &Actor,
    ) -> Option<(Observation, Arc<dyn crate::node_access::NodeLink>)> {
        let observation =
            self.delivery_observations
                .get(&recipient.pane_id)
                .filter(|observation| {
                    observation.actor.device_id == recipient.device_id
                        && observation.actor.same_identity(recipient)
                })?;
        let (_, link) = self.linked_node(&recipient.device_id).ok()?;
        Some((observation.clone(), link))
    }

    /// The raw pane id and node link for an ended recipient's owed
    /// confirmation (`Doorbell::settle_owed`), only when no other live agent
    /// now occupies that pane (so asking cannot take another live session's
    /// owed record).
    pub(crate) fn delivery_owed_link_for_ended(
        &self,
        recipient: &Actor,
    ) -> Option<(String, Arc<dyn crate::node_access::NodeLink>)> {
        let raw_pane_id = match self.delivery_observations.get(&recipient.pane_id) {
            Some(observation)
                if observation.actor.device_id == recipient.device_id
                    && observation.actor.same_identity(recipient) =>
            {
                observation.raw_pane_id.clone()
            }
            Some(_) => return None,
            None => crate::address::split_pane(self.node.as_str(), &recipient.pane_id)
                .1
                .to_owned(),
        };
        let (_, link) = self.linked_node(&recipient.device_id).ok()?;
        Some((raw_pane_id, link))
    }

    /// The pane as it is now, if nothing moved since `observed`: the same
    /// agent and session, status, state sequence and last input.
    pub(crate) fn delivery_pane_unmoved(
        &self,
        observed: &Observation,
    ) -> Result<&Observation, crate::delivery::doorbell::Hold> {
        use crate::delivery::doorbell::Hold;
        let current = self
            .delivery_observations
            .get(&observed.actor.pane_id)
            .ok_or(Hold::Absent)?;
        if !current.actor.same_identity(&observed.actor) {
            return Err(Hold::Session);
        }
        if self.in_background(&current.actor) {
            return Err(Hold::Background);
        }
        if current.status != observed.status
            || current.state_change_seq != observed.state_change_seq
        {
            return Err(Hold::Moved);
        }
        if current.input_generation != observed.input_generation {
            return Err(Hold::Input);
        }
        Ok(current)
    }

    /// The final memory guard immediately before the off-lock pane write.
    /// The refusal names what moved since the verdict, for the diagnostic
    /// log.
    pub(crate) fn delivery_bell_current(
        &self,
        id: &str,
        observed: &Observation,
        reserved: Option<u8>,
    ) -> Result<crate::engine::Clear, crate::delivery::doorbell::Hold> {
        use crate::delivery::doorbell::Hold;
        let current = self.delivery_pane_unmoved(observed)?;
        let clear = self.line_clear(&observed.actor)?;
        if self.input_queue_holds_bell(current) {
            return Err(Hold::Queued);
        }
        let now = unix_milliseconds();
        let letter = self
            .delivery_ledger
            .as_ref()
            .ok()
            .and_then(|ledger| {
                ledger.letters.iter().find(|letter| {
                    letter.id == id
                        && letter.recipient.same_identity(&observed.actor)
                        && letter.state == crate::delivery::ledger::State::Pending
                        && match reserved {
                            Some(attempt) => {
                                (1..=BELLS).contains(&attempt) && letter.attempts() == attempt
                            }
                            None => letter.attempts() < BELLS,
                        }
                })
            })
            .ok_or(Hold::Letter)?;
        crate::delivery::doorbell::judge(current, self.letter_patience(letter), now)?;
        Ok(clear)
    }

    pub(crate) fn delivery_watch_work(&mut self) -> Vec<crate::delivery::worker::WatchWork> {
        let Ok(ledger) = self.delivery_state() else {
            return Vec::new();
        };
        // A target closed for Reopen closed (`closed_registrations.rs`), or
        // one a restore or a Retry is still to bring back, is neither read nor
        // warned about while it is away: its parent's watch waits for it as it
        // was.
        let away = ledger
            .watches
            .iter()
            .filter(|watch| {
                self.reopen_holds_actor(&watch.target)
                    || self.restore_holds_actor(&ledger, &watch.target)
            })
            .map(|watch| watch.id.clone())
            .collect::<HashSet<_>>();
        ledger
            .watches
            .iter()
            .filter(|watch| !away.contains(&watch.id))
            .map(|watch| {
                let current = self.delivery_observations.get(&watch.target.pane_id);
                let observation = current
                    .filter(|observation| {
                        !observation.telemetry_stale
                            && watch.target.require_native_identity().is_ok()
                            && observation.actor.require_native_identity().is_ok()
                            && observation.actor.same_identity(&watch.target)
                    })
                    .cloned();
                // Acquisition or temporary loss of a native reference does
                // not prove an execution ended. Preserve the original binding
                // and clocks, and withhold unproven status/file metadata.
                let proven_absence_or_replacement = match current {
                    None => true,
                    Some(observation) => matches!(
                        (&watch.target.session, &observation.actor.session),
                        (Some(original), Some(current)) if original != current
                    ),
                };
                let gone = proven_absence_or_replacement
                    && self.delivery_connected.contains(&watch.target.device_id)
                    && !self.delivery_overflow.contains(&watch.target.device_id)
                    && !self.dormant_holds_actor(&watch.target)
                    && !self.archive_holds_actor(&watch.target)
                    && !ledger.agents.iter().any(|agent| {
                        agent.actor.same_identity(&watch.target)
                            && self.registration_rebinds.contains_key(&agent.id)
                    });
                // The folder the target runs in, or the one its sleeping or
                // archived session would open again, which the tick asks its
                // machine about when the target cannot be read.
                let folder = match &observation {
                    Some(observation) => observation
                        .session
                        .as_ref()
                        .and_then(|session| session.cwd.clone()),
                    None if gone => None,
                    None => self.held_actor_folder(&watch.target),
                };
                let source = crate::delivery::worker::ActivitySource {
                    link: if self.node == watch.target.device_id {
                        Some(Arc::clone(&self.own_node))
                    } else {
                        (observation.is_some() || folder.is_some())
                            .then(|| self.node_link(&watch.target.device_id).ok())
                            .flatten()
                    },
                };
                // The target's own row, while its pane still runs the watched
                // session, is the one reading of whether it asks or rests.
                let row = observation
                    .as_ref()
                    .and_then(|_| self.agent_row(&watch.target.pane_id))
                    .filter(|row| row.lineage_session == watch.target.session);
                // Asking: stopped on a question. A working one, such as
                // Codex's async question, has not stopped, and one held at a
                // blocked prompt is told to its parent at once by its own
                // note (`blocked_children.rs`). Input Hide typed and the agent
                // did not confirm is laid on the row as a question
                // (`AskSubject::InputUnconfirmed`), but it is Hide's, which
                // its own notice already told the parent, not one the target
                // asked.
                let asking = row.is_some_and(|row| {
                    row.demand == "question"
                        && row.turn.phase != crate::model::TurnPhase::Working
                        && !row.blocked
                        && !matches!(
                            row.ask_subject,
                            Some(crate::model::AskSubject::InputUnconfirmed { .. })
                        )
                });
                // Resting: on work in progress that will move it on: its row's
                // proven wait (children, subagents, a background task, its
                // pull request's checks, a reply being made,
                // `docs/status-model.md`), or, for a mission worker, its node
                // waiting on someone else (CI, a review, the merge, a decision;
                // PRD mission-node-simple D-06), which no row carries. A target
                // that asks never rests (`watch::Reading::resting`).
                let rests = observation.is_some()
                    && (row.is_some_and(|row| {
                        row.turn.phase == crate::model::TurnPhase::Waiting
                            || row.wait == Some(crate::model::AgentWait::Checks)
                    }) || self.mission_worker_waits(&watch.target));
                crate::delivery::worker::WatchWork {
                    id: watch.id.clone(),
                    observation,
                    gone,
                    status: watch.last_status.clone(),
                    state_change_seq: watch.last_state_change_seq,
                    status_changed_at_unix_ms: watch.status_changed_at_unix_ms,
                    source,
                    folder,
                    asking,
                    rests,
                    held: self.halt_holds(&watch.target),
                }
            })
            .collect()
    }
}

impl Runtime {
    pub(crate) fn coordination_fork_context(
        &self,
        pane: &str,
    ) -> Result<(Client, Authority, Actor), String> {
        let actor = self
            .delivery_observations
            .get(pane)
            .ok_or("parent_unavailable")?
            .actor
            .clone();
        let context = self
            .workspace_control_query(&actor.device_id, pane, Query::Info)
            .map_err(|_| "parent_unavailable")?
            .context;
        Ok((
            self.delivery_client.clone().ok_or("delivery_unavailable")?,
            Authority {
                caller: pane.into(),
                context,
                also_reads: Vec::new(),
                proven: crate::delivery::worker::Proven::Now,
                registers: Vec::new(),
                written: None,
            },
            actor,
        ))
    }
    /// The machine a registration on `device` names as its own: this
    /// node's, or the machine id a device's link reported.
    pub(crate) fn native_machine(&self, device: &str) -> Result<String, String> {
        if self.node == device {
            return Ok(self.node.to_string());
        }
        self.device_machine_ids
            .get(device)
            .cloned()
            .ok_or_else(|| "machine_identity_unavailable".into())
    }

    pub(crate) fn coordination_context(&self, device: &str) -> Result<CoordinationContext, String> {
        let on_node = self.node == device;
        let (connector, scope) = if on_node {
            let live = self.live.as_ref().ok_or("engine_unavailable")?;
            (
                live.engine.clone(),
                live.socket_path
                    .to_str()
                    .ok_or("host_scope_unavailable")?
                    .to_owned(),
            )
        } else {
            (
                self.device_engine(device).ok_or("device_unavailable")?,
                device.to_owned(),
            )
        };
        let machine = self.native_machine(device)?;
        let node = if on_node {
            Some(self.own_node())
        } else {
            self.ready_device_channels()
                .into_iter()
                .find_map(|(ready, node)| (ready == device).then_some(node))
        };
        Ok(CoordinationContext {
            engine: connector,
            host_scope: scope,
            machine,
            codex: self.codex_daemon(device),
            permissions: self.agent_permissions_of(device),
            on_node,
            node,
        })
    }
}

impl Runtime {
    /// The node link of the device a spawn names with `--device`, with the
    /// engine that starts the agent there (its definitions say what the
    /// agent's program is called on that machine), or why it cannot take the
    /// spawn: a refusal code the caller can branch on, with the ids it could
    /// have named when the id is not a device at all. The caller's own device
    /// is never named here (the spawn drops it first), and a caller that is
    /// not on this machine may name no other device.
    pub(crate) fn spawn_target(
        &mut self,
        caller_device: &str,
        device: &str,
    ) -> Result<
        (
            Arc<dyn crate::node_access::NodeLink>,
            crate::engine::SharedEngine,
        ),
        String,
    > {
        // Only an agent on this machine starts work on a device: one on a
        // device would otherwise reach this machine or a third one, and the
        // refusal names no device so it maps nothing.
        if caller_device != self.node.as_str() {
            return Err("machine_not_permitted".into());
        }
        let registered = self
            .snapshot
            .ui_state
            .device_registrations
            .iter()
            .any(|registration| registration.id == device);
        if device != self.node.as_str() && !registered {
            let mut connected: Vec<String> = self
                .snapshot
                .ui_state
                .device_registrations
                .iter()
                .map(|registration| registration.id.clone())
                .chain(std::iter::once(self.node.to_string()))
                .filter(|id| id != caller_device && self.coordination_context(id).is_ok())
                .collect();
            connected.sort();
            return Err(crate::coordination::refusal(
                "machine_unknown",
                &connected.join(", "),
            ));
        }
        let engine = self
            .coordination_context(device)
            .map_err(|_| "machine_unavailable".to_owned())?
            .engine;
        let link = self
            .node_link(device)
            .map_err(|_| "machine_unavailable".to_owned())?;
        Ok((link, engine))
    }
}

/// What a coordination command needs of the machine it acts on.
pub(crate) struct CoordinationContext {
    pub(crate) engine: crate::engine::SharedEngine,
    pub(crate) host_scope: String,
    pub(crate) machine: String,
    pub(crate) codex: crate::codex_launch::CodexDaemon,
    /// The 권한 of each agent on the machine (`agent_permission`), read as
    /// the spawn asked for it.
    pub(crate) permissions: crate::agent_permission::AgentPermissions,
    /// The machine is the core's own node, whose engine the core reaches directly.
    pub(crate) on_node: bool,
    /// The machine's node, which a start with a long line asks whether the
    /// pane's shell is reading; none for a device whose helper is not
    /// connected now, since a spawn starts no helper.
    pub(crate) node: Option<Arc<dyn crate::node_access::NodeLink>>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// A letter whose wait is over, or that never had one: the bell's
    /// verdict for a pane at rest, where the wait plays no part.
    const WAITED: crate::delivery::doorbell::Patience = crate::delivery::doorbell::Patience {
        arrived_at_unix_ms: 0,
        now: false,
        forced: false,
        answers: false,
    };
    use crate::delivery::worker::Worker;
    use crate::handle::ChangeNotifier;
    use crate::model::{CoreOptions, SCHEMA_VERSION};
    use crate::sidebar::SessionSnapshotPayload;
    use hide_node_link::panes::HookTurn;
    use hide_node_link::terminal::TerminalReport;
    use hide_session::turns::Waiting;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub(crate) fn fixture(
        root: &std::path::Path,
    ) -> (Arc<Mutex<Runtime>>, Actor, Observation, PathBuf) {
        fixture_of(root, "codex")
    }

    /// The fixture with a recipient of agent `kind`; the sender is Codex.
    pub(crate) fn fixture_of(
        root: &std::path::Path,
        kind: &str,
    ) -> (Arc<Mutex<Runtime>>, Actor, Observation, PathBuf) {
        fixture_on(root, kind, crate::node::TEST_NODE)
    }

    /// [`fixture_of`] for a core whose own node is `node`, as a second
    /// machine's core runs beside the first.
    pub(crate) fn fixture_on(
        root: &std::path::Path,
        kind: &str,
        node: &str,
    ) -> (Arc<Mutex<Runtime>>, Actor, Observation, PathBuf) {
        let state = root.join("state");
        hide_platform::fs::private::create_dir_all(&state).unwrap();
        let options: CoreOptions = serde_json::from_value(json!({
            "schema_version":SCHEMA_VERSION,"node_id":node,"home":root,
            "app_state_path":state.join("app.json"),
            "workspace_views_path":root.join("views.json"),
        }))
        .unwrap();
        let mut runtime = Runtime::new(
            options,
            crate::environment::EnvironmentReport {
                statuses: Vec::new(),
                home_path: Some(root.to_owned()),
                codex_home: None,
            },
            std::sync::Arc::new(hide_node::Local::new(Some(root.to_owned()))),
            crate::node::test_devices(),
        );
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"recipient","pane_id":"recipient","agent":kind,"agent_status":"working","state_change_seq":1,"lineage_session":"recipient-session"},
        ]})).unwrap();
        runtime.observe_delivery_laid(node, &payload, None, None);
        runtime.snapshot.status.engine.state = "connected".into();
        let panes = ["sender", "recipient"]
            .into_iter()
            .map(|id| crate::model::PaneSnapshot {
                device_id: Default::default(),
                device_pane_id: Default::default(),
                start_claim: None,
                terminal_id: None,
                failed_terminal_id: None,
                conversation_kept: false,
                id: id.into(),
                engine_label: None,
                terminal_title: None,
                cwd: "/checkouts/fixture".into(),
                status_code: crate::model::AgentStatusCode::Attached,
                requires_close_confirmation: false,
                requires_close_status_check: false,
                identity_label: None,
                activity_at_unix_ms: None,
                fork: Default::default(),
                ports: Vec::new(),
                servers: Vec::new(),
                children: None,
                lineage_path: Vec::new(),
                sleep: None,
                sleep_action: None,
            })
            .collect();
        runtime.snapshot.navigator.workspaces = vec![crate::model::WorkspaceSnapshot {
            agent_presence: Default::default(),
            agent_scope: Default::default(),
            home_issues: Default::default(),
            tasks: Default::default(),
            pull_requests: Vec::new(),
            id: "workspace".into(),
            label: "Fixture".into(),
            path: "/checkouts/fixture".into(),
            remote_target_id: None,
            expanded: true,
            device_id: node.into(),
            repo_name: "fixture".into(),
            is_git: false,
            default_branch: None,
            start_base: None,
            branches: Vec::new(),
            registered: true,
            temporary: false,
            session_workspace_ids: Vec::new(),
            last_activity_unix_ms: None,
            pinned: false,
            unlisted: false,
            checkouts: vec![crate::model::CheckoutSnapshot {
                id: "checkout".into(),
                workspace_id: "workspace".into(),
                path: "/checkouts/fixture".into(),
                exists: true,
                has_panes: true,
                tabs: vec![crate::model::TabSnapshot {
                    naming: Default::default(),
                    agent: None,
                    id: Some("tab".into()),
                    workspace_id: Some("workspace".into()),
                    checkout_id: Some("checkout".into()),
                    label: None,
                    empty: false,
                    delegated: false,
                    automation: false,
                    panes,
                }],
                ..Default::default()
            }],
            inactive_checkouts: Default::default(),
            session_folds: Default::default(),
            removal: Default::default(),
            disk: Default::default(),
            cleanup: None,
        }];
        let actor = Actor {
            pane_id: "sender".into(),
            name: "sender".into(),
            kind: "codex".into(),
            device_id: node.into(),
            session: Some("sender-session".into()),
        };
        let target = runtime
            .delivery_observation(&Actor {
                pane_id: "recipient".into(),
                name: "recipient".into(),
                kind: kind.into(),
                device_id: node.into(),
                session: Some("recipient-session".into()),
            })
            .unwrap();
        (
            Arc::new(Mutex::new(runtime)),
            actor,
            target,
            hide_kit::layout::delivery_store(&state),
        )
    }

    pub(crate) fn authority(actor: &Actor) -> Authority {
        Authority {
            caller: actor.pane_id.clone(),
            context: Context {
                device_id: crate::node::TEST_NODE.into(),
                workspace_id: "workspace".into(),
                checkout_id: "checkout".into(),
                checkout_path: "/checkouts/fixture".into(),
            },
            also_reads: Vec::new(),
            proven: crate::delivery::worker::Proven::Now,
            registers: Vec::new(),
            written: None,
        }
    }

    /// The agent rows the sidebar shows on this machine.
    pub(crate) fn show_agents(runtime: &mut Runtime, payload: SessionSnapshotPayload) {
        runtime.snapshot.navigator.agents = crate::sidebar::project_agents(payload).agents;
    }

    /// The agent rows `device` shows, as its connected session carries them,
    /// or this machine's with no device.
    pub(crate) fn show_rows(
        runtime: &mut Runtime,
        device: Option<&str>,
        rows: Vec<crate::model::SidebarAgentSnapshot>,
    ) {
        let Some(device) = device else {
            runtime.snapshot.navigator.agents = rows;
            return;
        };
        runtime.snapshot.status.remote = vec![crate::model::RemoteStatusSnapshot {
            target_id: device.into(),
            state: "connected".into(),
            message: None,
            session: Some(crate::model::RemoteSessionSnapshot {
                workspaces: Vec::new(),
                agents: rows,
                active_tab_ids: Default::default(),
                focused_workspace_id: None,
                focused_checkout_id: None,
                focused_tab_id: None,
                focused_pane_id: None,
                pane_layouts: Vec::new(),
                pane_hook_tokens: Default::default(),
                issue_tokens: Default::default(),
                issue_links: Default::default(),
            }),
            files: crate::model::RemoteFileListSnapshot::idle(),
            catalog: Default::default(),
            unreachable_since_unix_ms: None,
        }];
    }

    /// The agent the delivery observation of `pane` names.
    pub(crate) fn observed_actor(runtime: &Runtime, pane: &str) -> Actor {
        runtime.delivery_observations[pane].actor.clone()
    }

    /// Lays on the row of `pane` the core's question about a brief it typed
    /// and the agent did not confirm, as a doorbell pass does
    /// (`Runtime::publish_input_asks`).
    pub(crate) fn lay_unconfirmed_brief(runtime: &mut Runtime, pane: &str) {
        runtime.plans.input_asks = vec![(
            pane.to_owned(),
            1,
            crate::model::AskSubject::InputUnconfirmed {
                input: crate::delivery::typed::InputKind::Brief,
                spent: false,
                held: false,
            },
            "spawn-1".to_owned(),
        )];
        runtime.plans.input_edit += 1;
        assert!(runtime.refresh_plan_reviews(), "the ask is laid on the row");
    }

    /// An archived session whose one member holds `actor`'s registration and
    /// would resume in `folder`.
    pub(crate) fn archive_holding(runtime: &mut Runtime, actor: &Actor, folder: &str) {
        let record = serde_json::from_value(json!({
            "phase":"archived","revision":1,"archived_at_unix_ms":1,
            "project_root":folder,"project_label":"fixture",
            "members":[{"machine":actor.device_id,"pane_id":actor.pane_id,"kind":actor.kind,
                "native_session_id":"recipient-session","cwd":folder,"checkout_path":folder,
                "title":"recipient","registration":{"id":"agent-1","actor":actor},
                "depth":0,"closed":true,"resume":{"state":"idle"}}],
        }))
        .unwrap();
        runtime
            .snapshot
            .ui_state
            .session_archive
            .records
            .insert(crate::session_archive::ArchiveId::new().unwrap(), record);
    }

    /// A recipient of agent `kind` resting at its prompt.
    pub(crate) fn recipient_at_rest(
        runtime: &mut Runtime,
        native: &str,
        fake: &std::sync::Arc<crate::engine::fake::FakeEngine<'static>>,
        kind: &str,
    ) -> Observation {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"recipient","pane_id":"recipient","agent":kind,"agent_status":"idle","state_change_seq":2,
             "lineage_session":crate::engine::tokens::session_digest(native)},
        ]})).unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        let observation = runtime.delivery_observations.get_mut("recipient").unwrap();
        read_nothing_waits(observation);
        observation.status_changed_at_unix_ms = 0;
        observation.last_input_at_unix_ms = 0;
        observation.last_submit_at_unix_ms = 0;
        observation.turn_started(0);
        let observation = observation.clone();
        runtime.live = Some(crate::live::LiveContext {
            socket_path: fake.scope(),
            runtime: std::sync::Weak::new(),
            notifier: ChangeNotifier::noop(),
            engine: fake.engine(),
            node: Arc::new(hide_node::Local::of_process()),
        });
        observation
    }

    /// `pane` conducts a running mission in `/checkouts/fixture` whose
    /// decision `Which base?` the operator answered `main` from the banner.
    pub(crate) fn answered_mission(runtime: &mut Runtime, pane: &str) {
        runtime
            .worktree_catalog
            .projects
            .push(crate::model::ProjectWorktreesSnapshot {
                root_path: "/checkouts/fixture".into(),
                ..Default::default()
            });
        let context = authority(&observed(runtime, pane).actor).context;
        for command in [
            json!({"op": "create", "title": "Fix the bug"}),
            json!({"op": "plan", "plan": {"nodes": [{"key": "fix", "title": "Fix it", "kind": "change", "criteria": ["it works"], "delivery": "pr"}]}}),
            json!({"op": "start"}),
            json!({"op": "decide", "line": "Which base?"}),
        ] {
            runtime
                .mission_command(
                    crate::node::TEST_NODE,
                    pane,
                    &context,
                    serde_json::from_value(command).unwrap(),
                )
                .unwrap();
        }
        assert!(runtime.mission_answer_event("mission-1", 1, None, Some("main".into()), false));
    }

    /// The banner's answer to that mission's decision.
    pub(crate) fn mission_answer(runtime: &Runtime) -> Option<crate::missions::Answer> {
        runtime.missions.book.missions[0].answer.clone()
    }

    /// The core observes no agent in `pane` any more.
    pub(crate) fn forget_pane(runtime: &mut Runtime, pane: &str) {
        runtime.delivery_observations.remove(pane).unwrap();
    }

    /// The pane as the core observes it now.
    pub(crate) fn observed(runtime: &Runtime, pane: &str) -> Observation {
        runtime.delivery_observations[pane].clone()
    }

    /// The pane as the core observes it working since `since`, confirmed by
    /// the engine, with no key typed since.
    pub(crate) fn observe_working_since(runtime: &mut Runtime, pane: &str, since: u64) {
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.status_changed_at_unix_ms = since;
        observation.last_input_at_unix_ms = since - 1;
        observation.last_submit_at_unix_ms = since - 1;
        observation.engine("working");
        observation.turn_started(since);
    }

    /// The pane as the core observes it after a turn a prompt hook of its
    /// own session started at `hook` has ended, with no key typed since:
    /// its composer is known empty.
    pub(crate) fn observe_turn_ended(runtime: &mut Runtime, pane: &str, hook: u64) {
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.last_input_at_unix_ms = hook - 1;
        observation.last_submit_at_unix_ms = hook;
        observation.hook_submit_at_unix_ms = hook;
        observation.submitted = Some(observation.inputs());
        observation.turn_started(hook + 1);
        observation.turn_moved(hook + 2);
        observation.status_changed_at_unix_ms = hook + 2;
    }

    /// The pane as a core that started since its last prompt first observes
    /// it (`observe_delivery`): its input clocks start at this observation
    /// and no prompt hook has run in this core's life.
    pub(crate) fn observe_after_restart(runtime: &mut Runtime, pane: &str) {
        let now = unix_milliseconds();
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.last_input_at_unix_ms = now;
        observation.last_submit_at_unix_ms = now;
        observation.hook_submit_at_unix_ms = 0;
        observation.hide_typings = 0;
        observation.submitted = None;
        observation.at_work = None;
    }

    /// The engine's state of the pane moves to `status` at `at` without a
    /// read seeing what came between, as a turn that began and ended between
    /// two reads does.
    pub(crate) fn state_moved(runtime: &mut Runtime, pane: &str, status: &str, at: u64) {
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.state_change_seq = Some(observation.state_change_seq.unwrap_or(0) + 2);
        observation.status_changed_at_unix_ms = at;
        observation.engine(status);
    }

    /// The pane's turn ends at `at`: the engine reports it idle from then on.
    pub(crate) fn end_turn(runtime: &mut Runtime, pane: &str, at: u64) {
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.status_changed_at_unix_ms = at;
        observation.engine("idle");
        observation.turn_moved(at);
    }

    /// A prompt hook of the pane's own session reaching the core now.
    pub(crate) fn submit_prompt(runtime: &mut Runtime, pane: &str) {
        runtime.note_prompt_submitted(pane);
    }

    /// The core's engine link, as a device's connection makes and drops it.
    pub(crate) fn set_live(
        runtime: &mut Runtime,
        fake: Option<&std::sync::Arc<crate::engine::fake::FakeEngine<'static>>>,
    ) {
        runtime.live = fake.map(|fake| crate::live::LiveContext {
            socket_path: fake.scope(),
            runtime: std::sync::Weak::new(),
            notifier: ChangeNotifier::noop(),
            engine: fake.engine(),
            node: Arc::new(hide_node::Local::of_process()),
        });
    }

    fn observe_recipient_status(runtime: &mut Runtime, status: &str, sequence: u64) {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":status,"state_change_seq":sequence,"lineage_session":"recipient-session"},
        ]})).unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        read_nothing_waits(runtime.delivery_observations.get_mut("recipient").unwrap());
    }

    /// The recipient's session read says nothing waits for the operator in
    /// its current state, as the label overlay answers once it has read it;
    /// what the read says is tested on its own
    /// (`the_session_read_decides_the_turn_for_the_current_state_only`).
    pub(crate) fn read_nothing_waits(observation: &mut Observation) {
        observation.reads(Waiting::Nothing);
    }

    /// Removes `recipient` from the observed snapshot so the runtime marks its
    /// registration gone and `Effect::Upkeep` ends its pending letters
    /// `no_recipient`.
    pub(crate) fn observe_recipient_gone(runtime: &mut Runtime) {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
        ]})).unwrap();
        let node = runtime.node.clone();
        runtime.observe_delivery_laid(node.as_str(), &payload, None, None);
    }

    /// Observes `sender` plus each `(pane, status, seq, native_session)` at
    /// rest with a turn ended at `turn_at` and nothing waiting for the
    /// operator.
    pub(crate) fn observe_panes_at_rest(
        runtime: &mut Runtime,
        panes: &[(&str, &str, u64, &str)],
        turn_at: u64,
    ) {
        let mut agents = vec![json!({
            "id":"sender","pane_id":"sender","agent":"codex",
            "agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"
        })];
        for (pane, status, seq, native) in panes {
            agents.push(json!({
                "id": pane, "pane_id": pane, "agent": "codex",
                "agent_status": status, "state_change_seq": seq,
                "lineage_session": crate::engine::tokens::session_digest(native),
            }));
        }
        let payload: SessionSnapshotPayload =
            serde_json::from_value(json!({ "agents": agents })).unwrap();
        let node = runtime.node.clone();
        runtime.observe_delivery_laid(node.as_str(), &payload, None, None);
        for (pane, _, _, _) in panes {
            let observation = runtime.delivery_observations.get_mut(*pane).unwrap();
            read_nothing_waits(observation);
            observation.last_input_at_unix_ms = 0;
            observation.last_submit_at_unix_ms = 0;
            observe_turn_ended(runtime, pane, turn_at);
        }
    }

    /// A hook report of `hook` for `pane`'s session, at `at`, laid by the
    /// next ingest while the engine's state stays as observed: the turn moves on
    /// the hook alone.
    pub(crate) fn lay_hook(runtime: &mut Runtime, pane: &str, hook: HookTurn, at: u64) {
        let observation = &runtime.delivery_observations[pane];
        let observation_generation = observation.observed_generation;
        let mut agent: crate::sidebar::SessionAgentPayload = serde_json::from_value(json!({
            "pane_id": observation.raw_pane_id,
            "agent": observation.actor.kind,
            "agent_status": observation.status,
            "state_change_seq": observation.state_change_seq,
        }))
        .unwrap();
        agent.hook = Some(hook).into();
        let turn = (
            observation.raw_pane_id.clone(),
            observation.state_change_seq,
            crate::agent_state::agent_turn::AgentTurn::unkept(&agent),
        );
        let node = runtime.node.clone();
        let pass = ObservedPass(observation_generation);
        runtime.lay_delivery_turns(node.as_str(), pass, [turn]);
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        observation.turn_moved(at);
    }

    /// What the recipient's session read says, as a doorbell test sets it:
    /// `None` for a state no read settled.
    pub(crate) fn recipient_reads(runtime: &mut Runtime, wait: Option<Waiting>) {
        let observation = runtime.delivery_observations.get_mut("recipient").unwrap();
        match wait {
            Some(wait) => observation.reads(wait),
            None => observation.turn = Turn::Unread,
        }
    }

    impl Observation {
        /// The pane with the turn the session ingest lays on it: the core's
        /// projection of an agent in the pane's engine state, with `hook` the
        /// turn its session's hook reported and `wait` what its session read
        /// says for that state, laid first, so the engine's clocks say when it
        /// began.
        pub(crate) fn laid(mut self, hook: Option<HookTurn>, wait: Option<Waiting>) -> Self {
            let mut agent: crate::sidebar::SessionAgentPayload = serde_json::from_value(json!({
                "pane_id": self.actor.pane_id,
                "agent": self.actor.kind,
                "agent_status": self.status,
                "state_change_seq": self.state_change_seq,
            }))
            .unwrap();
            agent.hook = hook.into();
            agent.facts = wait.map(|wait| crate::request_view::RowFacts {
                record: crate::agent_state::agent_turn::Record::default()
                    .awaiting_operator(matches!(wait, Waiting::Question | Waiting::PlanApproval)),
                user_turn: (wait == Waiting::Question).then_some(
                    hide_session::turns::UserTurnFact {
                        kind: hide_session::turns::UserTurnKind::Question,
                        content: None,
                    },
                ),
                ..Default::default()
            });
            let turn = crate::agent_state::agent_turn::AgentTurn::unkept(&agent);
            // The turn's clocks are the pass's to keep: a test sets them
            // (`turn_started`, `turn_moved`) and a new lay keeps them.
            let kept = self.projected;
            self.projected = Some(ProjectedTurn {
                seq: self.state_change_seq,
                turn: turn.projection,
                phase: turn.shown.phase,
                // A state of the screen is one of the turn's here: no core's
                // pass laid it.
                since: self.state_change_seq,
                generation: self.observed_generation,
                started_at_unix_ms: kept.and_then(|kept| kept.started_at_unix_ms),
                took_input_at_unix_ms: kept.and_then(|kept| kept.took_input_at_unix_ms),
                rested_at_unix_ms: kept.and_then(|kept| kept.rested_at_unix_ms),
            });
            self
        }

        /// The pane's turn began at `at`.
        pub(crate) fn turn_started(&mut self, at: u64) {
            if self.projected.is_none() {
                *self = self.clone().laid(None, None);
            }
            if let Some(mut projected) = self.projected {
                projected.started_at_unix_ms = Some(at);
                projected.took_input_at_unix_ms = Some(at);
                self.lay_turn(projected);
            }
        }

        /// The pane's turn moved at `at`: it began, if it works, else it
        /// rested.
        pub(crate) fn turn_moved(&mut self, at: u64) {
            if self.projected.is_none() {
                *self = self.clone().laid(None, None);
            }
            if let Some(mut projected) = self.projected {
                if projected.working() {
                    projected.started_at_unix_ms = Some(at);
                    projected.took_input_at_unix_ms = Some(at);
                } else {
                    projected.rested_at_unix_ms = Some(at);
                }
                self.lay_turn(projected);
            }
        }

        /// The engine reports `status` and the ingest lays the turn again.
        pub(crate) fn engine(&mut self, status: &str) {
            self.status = status.into();
            *self = self.clone().laid(None, None);
        }

        /// The session read settled the state and says `wait`.
        pub(crate) fn reads(&mut self, wait: Waiting) {
            self.turn = Turn::Read;
            *self = self.clone().laid(None, Some(wait));
        }
    }

    /// The three facts the bell reads, per pane, optionally set to zero so a
    /// test sees which of them an event wrote.
    fn clocks(runtime: &mut Runtime, pane: &str, reset: bool) -> (u64, u64, u64) {
        let observation = runtime.delivery_observations.get_mut(pane).unwrap();
        let read = (
            observation.last_input_at_unix_ms,
            observation.last_submit_at_unix_ms,
            observation.took_input_at(),
        );
        if reset {
            observation.last_input_at_unix_ms = 0;
            observation.last_submit_at_unix_ms = 0;
            if let Some(projected) = observation.projected.as_mut() {
                projected.started_at_unix_ms = None;
                projected.took_input_at_unix_ms = None;
            }
        }
        read
    }

    /// Which clocks an event wrote since the last call, as (key, submit, work).
    fn written(runtime: &mut Runtime) -> (bool, bool, bool) {
        let (input, submit, working) = clocks(runtime, "recipient", true);
        (input > 0, submit > 0, working > 0)
    }

    #[test]
    fn a_delayed_agent_read_keeps_drafts_and_holds_bells_through_equal_recovery() {
        use crate::delivery::doorbell::{Hold, Patience, judge};
        for status in ["idle", "working", "done"] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, parent, recipient, _) = fixture(root.path());
            let mut guard = runtime.lock().unwrap();
            let mut ledger = Ledger::default();
            crate::delivery::watch::start(&mut ledger, &parent, &recipient.actor, 1).unwrap();
            guard.publish_delivery(Arc::new(ledger), false);
            observe_recipient_status(&mut guard, status, 2);
            clocks(&mut guard, "recipient", true);
            crate::runtime::tests::typed_into(&mut guard, "recipient", false);
            let before = clocks(&mut guard, "recipient", false);
            let mut payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":status,
                 "state_change_seq":2,"lineage_session":"recipient-session"}
            ]}))
            .unwrap();
            payload.agents[0].telemetry_stale = true;
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
            assert_eq!(clocks(&mut guard, "recipient", false), before);
            let work = guard.delivery_watch_work();
            assert_eq!(work.len(), 1);
            assert!(
                work[0].observation.is_none(),
                "watch cannot confirm retained telemetry"
            );
            assert!(!work[0].gone, "a delayed read is no proof of absence");
            let patience = Patience {
                arrived_at_unix_ms: 0,
                now: true,
                forced: false,
                answers: false,
            };
            assert_eq!(
                judge(&observed(&guard, "recipient"), patience, u64::MAX),
                Err(Hold::Status)
            );
            crate::runtime::tests::typed_into(&mut guard, "recipient", false);
            let during = clocks(&mut guard, "recipient", false);
            assert!(during.0 > 0);
            payload.agents[0].telemetry_stale = false;
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
            read_nothing_waits(guard.delivery_observations.get_mut("recipient").unwrap());
            assert_eq!(clocks(&mut guard, "recipient", false), during);
            assert_eq!(
                judge(&observed(&guard, "recipient"), patience, u64::MAX),
                Err(Hold::Draft),
                "{status}"
            );
        }
    }

    #[test]
    fn no_hide_key_ends_a_draft_not_even_the_enter_that_opens_a_picker() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        clocks(&mut guard, "recipient", true);
        clocks(&mut guard, "sender", true);

        // `/model` and Enter: the picker is open and the engine reads the pane
        // `done`, so the bell must keep holding on a draft.
        // The node reports `/model`, Esc and Esc-Return as typing and the
        // Return as a submit; none of them is a delivery submit.
        for submitted in [false, false, false, true] {
            crate::runtime::tests::typed_into(&mut guard, "recipient", submitted);
            assert_eq!(written(&mut guard), (true, false, false), "{submitted}");
        }
        let observation = guard.delivery_observations.get_mut("recipient").unwrap();
        observation.last_input_at_unix_ms = unix_milliseconds().saturating_sub(120_000);
        observation.status_changed_at_unix_ms = unix_milliseconds().saturating_sub(120_000);
        let held = guard
            .delivery_observations
            .get("recipient")
            .map(|observation| {
                crate::delivery::doorbell::judge(observation, WAITED, unix_milliseconds())
            });
        assert_eq!(held, Some(Err(crate::delivery::doorbell::Hold::Draft)));
        assert_eq!(
            clocks(&mut guard, "sender", false),
            (0, 0, 0),
            "another pane's clocks do not move"
        );

        // The phone's reply is a hide key and a submit.
        observe_recipient_status(&mut guard, "idle", 4);
        clocks(&mut guard, "recipient", true);
        guard.dispatch_json(
            &serde_json::to_vec(&json!({
                "schema_version": SCHEMA_VERSION, "kind": "pane_input_submitted",
                "payload": {"pane_id": "recipient"},
            }))
            .unwrap(),
        );
        assert_eq!(written(&mut guard), (true, true, false));
    }

    /// A key's report as the pane's node sends it.
    fn key_report(pane: &str, at_unix_ms: u64, submitted: bool) -> TerminalReport {
        TerminalReport::Input {
            pane: pane.to_owned(),
            at_unix_ms,
            submitted,
            focus: false,
        }
    }

    /// PRD core-host-node-terminal B5: a node reports a key without waiting
    /// for the runtime lock, however long it is held, and a key into the
    /// pane the keyboard is already in publishes nothing.
    #[test]
    fn keys_are_reported_while_the_runtime_lock_is_held_and_publish_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let (channel, reports) = crate::terminal_reports::terminal_reports();
        let pump = crate::terminal_reports::ReportPump::spawn(
            reports,
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        )
        .unwrap();
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        clocks(&mut guard, "recipient", true);
        let (sent, done) = std::sync::mpsc::channel();
        let node = std::thread::spawn(move || {
            for at in 1..=10_000 {
                hide_node_link::terminal::ReportSink::report(
                    &channel,
                    key_report("recipient", at, false),
                );
            }
            sent.send(()).unwrap();
        });
        // Every report went out while this test still holds the lock.
        done.recv_timeout(Duration::from_secs(30))
            .expect("a report waited for the runtime lock");
        node.join().unwrap();
        assert_eq!(clocks(&mut guard, "recipient", false), (0, 0, 0));
        drop(guard);
        drop(pump);
        let mut guard = runtime.lock().unwrap();
        assert_eq!(clocks(&mut guard, "recipient", false).0, 10_000);
        // Keys into the pane that has the keyboard, Enter included, change
        // nothing a screen draws.
        guard.snapshot.terminal.pane_id = Some("recipient".to_owned());
        let typed = |at, submitted| TerminalReport::Input {
            pane: "recipient".to_owned(),
            at_unix_ms: at,
            submitted,
            focus: true,
        };
        assert!(!guard.ingest_terminal_reports(vec![typed(10_001, false)]));
        assert!(!guard.ingest_terminal_reports(vec![typed(10_002, false)]));
        assert!(!guard.ingest_terminal_reports(vec![typed(10_003, true)]));
    }

    /// A runtime lock held long enough to fill the report queue loses no
    /// pane's state: past the limit a report takes the place of the waiting
    /// one about the same pane, so the core still ends at the node's last
    /// word and the last key's time. The queue fills before its pump starts,
    /// as it does behind a held lock.
    #[test]
    fn reports_past_the_waiting_limit_keep_a_panes_last_state_and_key() {
        use hide_node_link::terminal::{PaneTerminalState, ReportSink};
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        {
            let mut guard = runtime.lock().unwrap();
            observe_recipient_status(&mut guard, "idle", 2);
            clocks(&mut guard, "recipient", true);
            // The core keeps the state only of a pane it knows of.
            guard.ensure_terminal_pane("recipient");
        }
        let (channel, reports) = crate::terminal_reports::terminal_reports();
        let state = |state: &str| TerminalReport::State {
            pane: "recipient".to_owned(),
            state: PaneTerminalState {
                state: state.to_owned(),
                generation: 2,
                attempt: 1,
                message: None,
                exit_category: None,
                retry_decision: "none".to_owned(),
                last_attempt_at_unix_ms: None,
            },
        };
        for at in 1..=20_000 {
            channel.report(key_report("recipient", at, false));
        }
        channel.report(state("controlling"));
        for at in 20_001..=20_100 {
            channel.report(key_report("recipient", at, false));
        }
        channel.report(state("closing"));
        let pump = crate::terminal_reports::ReportPump::spawn(
            reports,
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
        )
        .unwrap();
        drop(pump);
        let mut guard = runtime.lock().unwrap();
        assert_eq!(
            guard
                .terminal_states
                .get("recipient")
                .map(|state| state.state.as_str()),
            Some("closing")
        );
        assert_eq!(clocks(&mut guard, "recipient", false).0, 20_100);
    }

    /// PRD core-host-node-terminal B7: the node reports the first key after
    /// a quiet pane at once and folds the keys behind it into one report a
    /// second later, so a letter that arrives inside that second is held
    /// like one that arrives after it.
    #[test]
    fn a_letter_right_after_the_first_key_on_a_quiet_pane_is_held() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        let observation = guard.delivery_observations.get_mut("recipient").unwrap();
        let long_ago = unix_milliseconds().saturating_sub(120_000);
        observation.last_input_at_unix_ms = long_ago;
        observation.last_submit_at_unix_ms = long_ago;
        observation.status_changed_at_unix_ms = long_ago;
        observation.turn_started(long_ago);
        let judge = |runtime: &Runtime, now: u64| {
            crate::delivery::doorbell::judge(
                &runtime.delivery_observations["recipient"],
                WAITED,
                now,
            )
        };
        assert_eq!(judge(&guard, unix_milliseconds()), Ok(()));

        // The first key after the quiet spell is reported as it is typed.
        let first = unix_milliseconds();
        guard.ingest_terminal_reports(vec![key_report("recipient", first, false)]);
        // A second key 200 ms later waits at the node; a letter at 500 ms
        // finds the pane typed into a moment ago and a draft on it.
        assert_eq!(
            judge(&guard, first + 500),
            Err(crate::delivery::doorbell::Hold::Draft)
        );
        // The folded report lands a second after the first key, and the
        // draft still holds the letter once the pane is quiet again.
        guard.ingest_terminal_reports(vec![key_report("recipient", first + 200, false)]);
        assert_eq!(
            judge(&guard, first + 60_000),
            Err(crate::delivery::doorbell::Hold::Draft)
        );
    }

    /// A key's time comes from another clock: one far ahead of the core's
    /// counts as typed now, so the submit after it ends the draft instead
    /// of the pane holding every letter forever.
    #[test]
    fn a_key_from_a_clock_ahead_counts_as_typed_now() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        guard.ingest_terminal_reports(vec![key_report("recipient", u64::MAX, false)]);
        let typed = guard.delivery_observations["recipient"].last_input_at_unix_ms;
        assert!(typed <= unix_milliseconds(), "{typed}");
        guard
            .delivery_observations
            .get_mut("recipient")
            .unwrap()
            .last_submit_at_unix_ms = unix_milliseconds();
        assert_eq!(
            crate::delivery::doorbell::judge(
                &guard.delivery_observations["recipient"],
                WAITED,
                unix_milliseconds() + 120_000
            ),
            Ok(())
        );
    }

    #[test]
    fn a_phone_write_is_input_and_only_a_reply_is_a_submit() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        clocks(&mut guard, "recipient", true);
        guard.dispatch_json(
            &serde_json::to_vec(&json!({
                "schema_version": SCHEMA_VERSION, "kind": "pane_input_sent",
                "payload": {"pane_id": "recipient"},
            }))
            .unwrap(),
        );
        assert_eq!(written(&mut guard), (true, false, false));
    }

    /// The overlay a label worker would publish for a Codex pane whose
    /// session read, under engine state `seq`, found a finished plan turn.
    fn plan_overlay(pane: &str, native: &str, seq: u64) -> LabelOverlay {
        use hide_session::turns::TurnMark;
        let turn = Some("turn-1".to_owned());
        read_overlay(
            pane,
            native,
            seq,
            &[
                TurnMark::Started {
                    turn: turn.clone(),
                    mode: hide_session::turns::TurnMode::Plan,
                },
                TurnMark::Plan { turn: turn.clone() },
                TurnMark::Completed { turn },
            ],
        )
    }

    /// The overlay for a Codex pane whose session read, under engine state
    /// `seq`, found these records.
    fn read_overlay(
        pane: &str,
        native: &str,
        seq: u64,
        marks: &[hide_session::turns::TurnMark],
    ) -> LabelOverlay {
        let mut turns = hide_session::turns::TurnTracker::default();
        for (offset, mark) in marks.iter().enumerate() {
            turns.fold(offset as u64 * 10, mark);
        }
        let record = crate::labels::store::PaneRecord {
            owner: hide_session::label_reference_token("codex", "id", native),
            turns: Some(turns),
            turns_seq: Some(seq),
            ..Default::default()
        };
        LabelOverlay::of_records([(&pane.to_owned(), &record)], true, false)
    }

    /// PRD codex-plan-approval-hold D-04, D-06, D-07: the bell's turn fact is
    /// the overlay's read for the agent's current state and session; another
    /// state, another session or no overlay is not known for an agent whose
    /// read reports turns, and an agent whose read reports none is unchanged.
    #[test]
    fn the_session_read_decides_the_turn_for_the_current_state_only() {
        use crate::delivery::doorbell::Turn;
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let overlay = plan_overlay("recipient", "recipient-native", 2);
        let observe = |guard: &mut Runtime, agent: &str, seq: u64, native: &str, labels| {
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"recipient","pane_id":"recipient","agent":agent,"agent_status":"done",
                 "state_change_seq":seq,"lineage_session":"recipient-session",
                 "agent_session":{"kind":"id","value":native}},
            ]}))
            .unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, labels);
            let observation = &guard.delivery_observations["recipient"];
            (
                observation.turn,
                observation
                    .projected_turn()
                    .is_some_and(|projected| projected.turn.operator_wait),
            )
        };
        assert_eq!(
            observe(&mut guard, "codex", 2, "recipient-native", Some(&overlay)),
            (Turn::Read, true)
        );
        assert_eq!(
            observe(&mut guard, "codex", 3, "recipient-native", Some(&overlay)),
            (Turn::Unread, false),
            "a newer state than the read"
        );
        assert_eq!(
            observe(&mut guard, "codex", 2, "another-native", Some(&overlay)),
            (Turn::Unread, false),
            "another session in the pane"
        );
        assert_eq!(
            observe(&mut guard, "codex", 2, "recipient-native", None),
            (Turn::Unread, false)
        );
        assert_eq!(
            observe(&mut guard, "claude", 2, "recipient-native", None),
            (Turn::Unread, false),
            "a supported question reader must finish before the bell rings"
        );
        assert_eq!(
            observe(&mut guard, "grok", 2, "recipient-native", None),
            (Turn::Unread, false),
            "Grok's question and plan reader finishes before a bell too"
        );
        assert_eq!(
            observe(&mut guard, "cursor", 2, "recipient-native", None),
            (Turn::NotReported, false)
        );
        // Adapter D-08/B5: every spelling of one agent reads the same turn.
        for kind in [" Codex", "CODEX", "cOdEx"] {
            assert_eq!(
                observe(&mut guard, kind, 2, "recipient-native", Some(&overlay)),
                (Turn::Read, true),
                "the normalized kind as the bell target and session reader read it"
            );
        }
    }

    /// B5: the engine can read Codex done before its session file records the end
    /// of the turn. Only a plan-mode turn can end waiting for approval, so an
    /// ordinary turn still running in the file rings as before; an unfinished
    /// plan-mode turn is not known and holds until the next state is read.
    #[test]
    fn a_turn_not_yet_ended_in_the_file_rings_unless_it_runs_in_plan_mode() {
        use crate::delivery::doorbell::Hold;
        use hide_session::turns::{TurnMark, TurnMode};
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let verdict = |guard: &mut Runtime, mode: TurnMode| {
            let started = TurnMark::Started {
                turn: Some("turn-1".to_owned()),
                mode,
            };
            let overlay = read_overlay("recipient", "recipient-native", 2, &[started]);
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"done",
                 "state_change_seq":2,"lineage_session":"recipient-session",
                 "agent_session":{"kind":"id","value":"recipient-native"}},
            ]}))
            .unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, Some(&overlay));
            let long_ago = unix_milliseconds().saturating_sub(10 * 60_000);
            let observation = guard.delivery_observations.get_mut("recipient").unwrap();
            observation.last_input_at_unix_ms = long_ago;
            observation.last_submit_at_unix_ms = long_ago;
            observation.status_changed_at_unix_ms = long_ago;
            // The turn changed from the fixture's work with the engine's state.
            observation.turn_moved(long_ago);
            guard
                .delivery_bell_verdict(&target.actor, WAITED, unix_milliseconds())
                .err()
        };
        assert_eq!(
            verdict(&mut guard, TurnMode::Other),
            None,
            "a default-mode turn rings"
        );
        assert_eq!(
            verdict(&mut guard, TurnMode::Plan),
            Some(Hold::SessionUnread)
        );
        assert_eq!(
            verdict(&mut guard, TurnMode::Unknown),
            Some(Hold::SessionUnread)
        );
    }

    #[test]
    fn the_bell_verdict_names_a_replaced_session_and_an_absent_pane() {
        use crate::delivery::doorbell::Hold;
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        observe_recipient_status(&mut guard, "idle", 2);
        let long_ago = unix_milliseconds().saturating_sub(10 * 60_000);
        for observation in guard.delivery_observations.values_mut() {
            observation.last_input_at_unix_ms = long_ago;
            observation.last_submit_at_unix_ms = long_ago;
            observation.status_changed_at_unix_ms = long_ago;
        }
        let now = unix_milliseconds();
        assert!(
            guard
                .delivery_bell_verdict(&target.actor, WAITED, now)
                .is_ok()
        );
        assert_eq!(
            guard
                .delivery_bell_verdict(&target.actor, WAITED, long_ago)
                .err(),
            Some(Hold::Quiet)
        );
        let replaced: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":2,"lineage_session":"replacement-session"},
        ]})).unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &replaced, None, None);
        assert_eq!(
            guard
                .delivery_bell_verdict(&target.actor, WAITED, now)
                .err(),
            Some(Hold::Session)
        );
        let empty: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[]})).unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &empty, None, None);
        assert_eq!(
            guard
                .delivery_bell_verdict(&target.actor, WAITED, now)
                .err(),
            Some(Hold::Absent)
        );
    }

    /// `hide agent show here` answers who the caller is, so only a
    /// pane-bound credential can ask, as for every delivery command, and a
    /// pane-bound one whose hint names another pane is refused. What it
    /// answers is the caller's own record and never another pane's, with no
    /// renderer connected.
    #[test]
    fn only_the_attested_pane_asks_who_it_is() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let context = authority(&target.actor).context;
        let show = |id: &str| Command::Agents {
            command: crate::coordination::Command::Show { id: id.into() },
        };
        let checkout =
            crate::workspace_control::checkout_caller_id(&"a".repeat(32), "/checkouts/fixture");
        let ask = |caller: &str, hint: Option<&str>, id: &str| {
            let prepared = runtime.lock().unwrap().prepare_delivery(
                crate::node::TEST_NODE,
                caller,
                &context,
                hint,
                show(id),
            )?;
            prepared.run(Duration::from_secs(5))
        };
        assert_eq!(
            ask(&checkout, Some("recipient"), "here").err().as_deref(),
            Some("agent_pane_required")
        );
        assert_eq!(
            ask("sender", Some("recipient"), "here").err().as_deref(),
            Some("caller_identity_conflict")
        );
        assert_eq!(
            ask("recipient", None, "here").err().as_deref(),
            Some("participant_unavailable")
        );
        {
            let mut guard = runtime.lock().unwrap();
            let actor = guard.delivery_observations["recipient"].actor.clone();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger.agents.push(crate::coordination::AgentRecord {
                id: "agent-7".into(),
                name: Some("recipient".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture-scope".into(),
                native_machine: "fixture-machine".into(),
                session: "recipient-session".into(),
                instance: "terminal-recipient".into(),
                pane: "recipient".into(),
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
            });
            guard.delivery_ledger = Ok(Arc::new(ledger));
        }
        let own = ask("recipient", Some("recipient"), "here").unwrap();
        assert_eq!(
            (&own["id"], &own["pane"]),
            (&json!("agent-7"), &json!("recipient"))
        );
        // Another pane of the same checkout is not that participant.
        assert_eq!(
            ask("sender", None, "here").err().as_deref(),
            Some("participant_unavailable")
        );
        // Another pane shows the agent by name; a checkout-bound credential
        // shows none, since every agent command needs a pane-bound caller.
        assert_eq!(ask("sender", None, "agent-7").unwrap()["id"], "agent-7");
        assert_eq!(
            ask(&checkout, Some("sender"), "agent-7").err().as_deref(),
            Some("agent_pane_required")
        );
        drop(worker);
    }

    /// The panes a read of the host's session shows, each running Codex under
    /// its own session in its own terminal.
    fn observe_panes(guard: &mut Runtime, panes: &[&str]) {
        let agent = |pane: &str| {
            json!({"id":pane,"pane_id":pane,"agent":"codex","agent_status":"idle","state_change_seq":1,
                "lineage_session":crate::engine::tokens::session_digest(&format!("{pane}-session"))})
        };
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({
            "agents": panes.iter().map(|pane| agent(pane)).collect::<Vec<_>>(),
            "panes": panes.iter().map(|pane| json!({"pane_id": pane, "terminal_id": format!("{pane}-terminal")})).collect::<Vec<_>>(),
        }))
        .unwrap();
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &payload,
            Some("fixture-scope"),
            None,
        );
    }

    /// Registers `recipient` as agent-1 and `sender` as its child agent-2,
    /// each in its own terminal, in the core and in the store at `path`.
    fn register_parent_and_child(runtime: &Mutex<Runtime>, path: &std::path::Path) {
        let mut guard = runtime.lock().unwrap();
        observe_panes(&mut guard, &["sender", "recipient"]);
        let mut ledger = crate::delivery::ledger::Ledger::default();
        for (id, pane, parent) in [
            ("agent-1", "recipient", None),
            ("agent-2", "sender", Some("agent-1")),
        ] {
            ledger.agents.push(crate::coordination::AgentRecord {
                id: id.into(),
                name: Some(format!("{pane}-agent")),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture-scope".into(),
                native_machine: "fixture-machine".into(),
                session: format!("{pane}-session"),
                instance: format!("terminal-{pane}"),
                pane: pane.into(),
                parent: parent.map(str::to_owned),
                origin: None,
                project: None,
                actor: guard.delivery_observations[pane].actor.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: Some(format!("{pane}-terminal")),
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            });
        }
        ledger.next_id = 3;
        ledger.validate().unwrap();
        crate::delivery::store::save(path, &ledger).unwrap();
        guard.delivery_ledger = Ok(Arc::new(crate::delivery::store::load(path).unwrap()));
    }

    /// A worker on another machine wrote its report while this core was
    /// away, and its pane closed before the core came back (PRD
    /// device-connect-iroh D-66, B12). The node that kept the letter proved
    /// the terminal it was written in, and the core registered its worker
    /// in that terminal, so the report is the worker's and reaches its
    /// parent; a second delivery of the same event is the same letter, and
    /// a terminal the core never knew an agent in names no sender.
    #[test]
    fn a_kept_report_reaches_the_parent_after_its_senders_pane_closed() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        register_parent_and_child(&runtime, &path);
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let kept = |terminal: &str, intent: &str| {
            let prepared = runtime.lock().unwrap().prepare_kept_letter(
                crate::node::TEST_NODE,
                "sender",
                terminal,
                report_to("parent", intent),
            )?;
            prepared.run(Duration::from_secs(5), false)
        };
        // While the pane runs the letter is its agent's, as any send is.
        let live = kept("sender-terminal", "while-running").unwrap();
        assert_eq!(live["recipient"]["pane_id"], "recipient");

        // The host closed the pane, and the core has read that.
        observe_panes(&mut runtime.lock().unwrap(), &["recipient"]);
        assert!(
            !runtime
                .lock()
                .unwrap()
                .delivery_observations
                .contains_key("sender")
        );
        let report = kept("sender-terminal", "after-close").unwrap();
        assert_eq!(report["recipient"]["pane_id"], "recipient");
        let letters = crate::delivery::store::load(&path).unwrap().letters;
        let written = letters
            .iter()
            .find(|letter| letter.intent == "after-close")
            .expect("the report is recorded");
        assert_eq!(written.sender.pane_id, "sender");
        assert_eq!(
            written.sender.session,
            crate::engine::tokens::session_digest("sender-session")
        );
        assert_eq!(written.recipient.pane_id, "recipient");
        // The event applied again is the letter it was.
        assert_eq!(
            kept("sender-terminal", "after-close").unwrap()["id"],
            report["id"]
        );
        // A pane that took the same id later is another terminal.
        assert_eq!(
            kept("another-terminal", "from-no-one").err().as_deref(),
            Some("sender_unknown")
        );
        drop(worker);
    }

    /// Two sends under one intent from a pane whose core was away are judged
    /// as two sends here are: another body to the same agent takes the place
    /// of the one that still waits, another agent gets a letter of its own,
    /// and either applied again changes nothing.
    #[test]
    fn kept_letters_under_one_intent_leave_one_waiting_for_each_agent() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        register_parent_and_child(&runtime, &path);
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let kept = |target: &str, body: &str| {
            let command = Command::Send {
                target: target.into(),
                intent: "plan".into(),
                body: body.into(),
                kind: "report".into(),
                now: false,
                force: false,
            };
            let prepared = runtime.lock().unwrap().prepare_kept_letter(
                crate::node::TEST_NODE,
                "sender",
                "sender-terminal",
                command,
            );
            prepared.unwrap().run(Duration::from_secs(5), false)
        };
        let first = kept("parent", "first").unwrap();
        let second = kept("parent", "second").unwrap();
        assert_eq!(kept("parent", "second").unwrap()["id"], second["id"]);
        let own = kept("sender", "second").unwrap();
        drop(worker);
        let letters = crate::delivery::store::load(&path).unwrap().letters;
        let states: Vec<_> = letters
            .iter()
            .map(|letter| (json!(letter.id), letter.state))
            .collect();
        use crate::delivery::ledger::State;
        assert_eq!(
            states,
            [
                (first["id"].clone(), State::Superseded),
                (second["id"].clone(), State::Pending),
                (own["id"].clone(), State::Pending),
            ]
        );
    }

    /// A letter answered `queued` while this core was away, whose agent
    /// nobody can find when the core is back, used to be dropped with a line
    /// in the log. It comes back to its sender as any letter with no
    /// recipient does, once however often it is applied, with a cell that
    /// says why; and the same send made again once the agent runs goes.
    #[test]
    fn a_kept_letter_nobody_can_take_comes_back_to_its_sender_with_why() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        register_parent_and_child(&runtime, &path);
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime
            .lock()
            .unwrap()
            .install_delivery_client(client.stopped());
        let kept = |target: &str, last: bool| {
            let prepared = runtime.lock().unwrap().prepare_kept_letter(
                crate::node::TEST_NODE,
                "sender",
                "sender-terminal",
                report_to(target, "queued"),
            )?;
            prepared.run(Duration::from_secs(5), last)
        };
        // A store that cannot write keeps the letter waiting, however long.
        for target in ["late-agent", "parent"] {
            let waits = kept(target, true).unwrap_err();
            assert!(KeptLetter::waits(&waits), "{target}: {waits}");
        }
        runtime.lock().unwrap().install_delivery_client(client);

        let back = kept("late-agent", false).unwrap();
        assert_eq!(back["state"], "no_recipient");
        assert_eq!(back["bell_failure"]["code"], "target_unavailable");
        assert_eq!(kept("late-agent", false).unwrap()["id"], back["id"]);
        let ledger = crate::delivery::store::load(&path).unwrap();
        assert_eq!(ledger.letters.len(), 1);
        let sender = ledger.letters[0].sender.clone();
        let told = runtime
            .lock()
            .unwrap()
            .take_status(&sender.device_id, &sender.pane_id, None, false)
            .unwrap();
        assert_eq!(told.len(), 1, "{told:?}");
        let id = back["id"].as_str().unwrap();
        assert_eq!(told[0].subject, format!("letter:{id}"));
        for part in [id, "late-agent", "target_unavailable", "not delivered"] {
            assert!(told[0].line.contains(part), "{part}: {}", told[0].line);
        }
        // `hide inbox` keeps it, so a restart before the sender's next turn
        // loses nothing.
        let mut ledger = ledger;
        let inbox = crate::delivery::mailbox::apply(
            &mut ledger,
            &sender,
            None,
            &Command::Inbox { bundle: true },
            1,
        )
        .unwrap();
        assert_eq!(inbox["returned"][0]["id"], back["id"]);

        let sent = kept("recipient", false).unwrap();
        assert_ne!(sent["id"], back["id"]);
        assert_eq!(sent["state"], "pending");
        drop(worker);
    }

    /// A child is never told its parent's id, so `parent` names the sender's
    /// own parent as a recipient; a sender with no parent is told it has
    /// none, not that nobody answers.
    #[test]
    fn a_letter_to_parent_reaches_the_senders_own_parent() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, path) = fixture(root.path());
        {
            let mut guard = runtime.lock().unwrap();
            // A registration keeps its native session, which the pane's
            // observation carries as its digest.
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,
                 "lineage_session":crate::engine::tokens::session_digest("sender-session")},
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":1,
                 "lineage_session":crate::engine::tokens::session_digest("recipient-session")},
            ]}))
            .unwrap();
            guard.observe_delivery_laid(
                crate::node::TEST_NODE,
                &payload,
                Some("fixture-scope"),
                None,
            );
            let mut ledger = crate::delivery::ledger::Ledger::default();
            for (id, pane, parent) in [
                ("agent-1", "recipient", None),
                ("agent-2", "sender", Some("agent-1")),
            ] {
                ledger.agents.push(crate::coordination::AgentRecord {
                    id: id.into(),
                    name: Some(format!("{pane}-agent")),
                    machine: crate::node::TEST_NODE.into(),
                    host_scope: "fixture-scope".into(),
                    native_machine: "fixture-machine".into(),
                    session: format!("{pane}-session"),
                    instance: format!("terminal-{pane}"),
                    pane: pane.into(),
                    parent: parent.map(str::to_owned),
                    origin: None,
                    project: None,
                    actor: guard.delivery_observations[pane].actor.clone(),
                    ended: false,
                    ended_explicitly: false,
                    terminal_id: None,
                    forked: false,
                    successor: None,
                    end: None,
                    said_at: None,
                    child_turn: None,
                });
            }
            ledger.next_id = 3;
            ledger.validate().unwrap();
            crate::delivery::store::save(&path, &ledger).unwrap();
            guard.delivery_ledger = Ok(Arc::new(crate::delivery::store::load(&path).unwrap()));
        }
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let context = authority(&target.actor).context;
        let send = |caller: &str, intent: &str| {
            let prepared = runtime.lock().unwrap().prepare_delivery(
                crate::node::TEST_NODE,
                caller,
                &context,
                None,
                report_to("parent", intent),
            )?;
            prepared.run(Duration::from_secs(5))
        };
        let result = send("sender", "to-parent").unwrap();
        assert_eq!(result["recipient"]["pane_id"], "recipient");
        // The same letter again is its retry, not a second letter.
        let again = send("sender", "to-parent").unwrap();
        assert_eq!(again["id"], result["id"]);
        assert_eq!(
            send("recipient", "no-parent").err().as_deref(),
            Some("no_parent")
        );
        drop(worker);
    }

    /// A child its spawn started and has not registered yet writes to
    /// `parent` (with-hide/hide#2482). While the start is going, here a
    /// wait owing its registration, the child is told its registration is
    /// under way, a refusal that passes; a start that failed with no child
    /// bound is not going to answer, so the child is no one, as before.
    /// Neither records a letter.
    #[test]
    fn a_letter_to_parent_from_a_child_its_spawn_is_still_registering_is_refused_once_the_start_failed()
     {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, path) = fixture(root.path());
        // The parent in `sender` started the agent in `recipient`, which the
        // engine lists under the spawn's name: its pane placed and its start
        // typed, nothing bound, and a wait owing its registration while
        // `going`.
        let started = |going: bool| {
            use crate::coordination::{AgentRecord, Mutation, apply};
            let mut guard = runtime.lock().unwrap();
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,
                 "lineage_session":crate::engine::tokens::session_digest("sender-session")},
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":1,
                 "lineage_session":crate::engine::tokens::session_digest("recipient-session")},
            ]}))
            .unwrap();
            guard.observe_delivery_laid(
                crate::node::TEST_NODE,
                &payload,
                Some("fixture-scope"),
                None,
            );
            let parent = guard.delivery_observations["sender"].actor.clone();
            let mut ledger = crate::delivery::ledger::Ledger::default();
            ledger.agents.push(AgentRecord {
                id: "agent-1".into(),
                name: Some("lead".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture-scope".into(),
                native_machine: "fixture-machine".into(),
                session: "sender-session".into(),
                instance: "terminal-sender".into(),
                pane: "sender".into(),
                parent: None,
                origin: None,
                project: None,
                actor: parent.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            });
            ledger.next_id = 2;
            let reserve = Mutation::Reserve {
                parent: "agent-1".into(),
                command: crate::coordination::Command::Spawn {
                    pick: None,
                    mission: None,
                    plan_node: None,
                    plan: None,
                    parent: Some("agent-1".into()),
                    machine: None,
                    name: "recipient".into(),
                    intent: "task-1".into(),
                    kind: "codex".into(),
                    repo: Some("/checkouts/fixture".into()),
                    branch: Some("topic".into()),
                    path: None,
                    args: Vec::new(),
                    launch: Default::default(),
                    task: None,
                    brief: Some("write to your parent first".into()),
                    beside: false,
                    group: None,
                    profile: None,
                },
            };
            let spawn = apply(&mut ledger, &parent, &reserve, 1).unwrap()["id"]
                .as_str()
                .unwrap()
                .to_owned();
            let mut steps = vec![
                Mutation::Advance {
                    open_folder: false,
                    seed_tab: None,
                    id: spawn.clone(),
                    path: Some("/checkouts/fixture.worktrees/topic".into()),
                    made: true,
                    pane: Some("recipient".into()),
                    terminal: Some("terminal-recipient".into()),
                    shell: None,
                    child: None,
                },
                Mutation::Typed {
                    id: spawn.clone(),
                    profile: None,
                },
            ];
            if going {
                steps.push(Mutation::AwaitIdentity {
                    wait: crate::coordination::identity_wait::IdentityWait {
                        id: String::new(),
                        machine: crate::node::TEST_NODE.into(),
                        pane: "recipient".into(),
                        name: "recipient".into(),
                        kind: "codex".into(),
                        owed: crate::coordination::identity_wait::Owed::Spawn { spawn },
                    },
                });
            }
            for step in steps {
                apply(&mut ledger, &parent, &step, 1).unwrap();
            }
            ledger.validate().unwrap();
            crate::delivery::store::save(&path, &ledger).unwrap();
            guard.delivery_ledger = Ok(Arc::new(crate::delivery::store::load(&path).unwrap()));
        };
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let context = authority(&target.actor).context;
        let send = || {
            let prepared = runtime.lock().unwrap().prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &context,
                None,
                report_to("parent", "plan"),
            )?;
            prepared.run(Duration::from_secs(5))
        };
        started(true);
        assert_eq!(send().err().as_deref(), Some("participant_registering"));
        started(false);
        assert_eq!(send().err().as_deref(), Some("participant_unavailable"));
        drop(worker);
        assert!(
            crate::delivery::store::load(&path)
                .unwrap()
                .letters
                .is_empty(),
            "a refusal records nothing"
        );
    }

    /// `hide agent show` names an agent as a letter names its recipient, by
    /// its id, its name or its pane, and an agent that ended there is
    /// answered `ended` however it is named. Of several registrations a name
    /// or a pane has named, the live one is answered, else the last that
    /// ended; a key that names no agent and no spawn is `agent_unavailable`
    /// (with-hide/hide#2299).
    #[test]
    fn an_agent_that_ended_is_shown_ended_by_its_id_name_or_pane() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let context = authority(&target.actor).context;
        let ask = |id: &str| {
            let prepared = runtime.lock().unwrap().prepare_delivery(
                crate::node::TEST_NODE,
                "sender",
                &context,
                None,
                Command::Agents {
                    command: crate::coordination::Command::Show { id: id.into() },
                },
            )?;
            prepared.run(Duration::from_secs(5))
        };
        let shown = |key: &str| {
            let shown = ask(key).unwrap();
            (
                shown["id"].as_str().unwrap().to_owned(),
                shown["runtime"].as_str().unwrap().to_owned(),
                shown["state"]["lifecycle"].as_str().unwrap().to_owned(),
            )
        };
        let ended = |id: &str| (id.to_owned(), "ended".to_owned(), "ended".to_owned());
        let register = |id: &str, pane: &str, ended: bool| {
            let mut guard = runtime.lock().unwrap();
            let actor = guard.delivery_observations[pane].actor.clone();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger.agents.push(crate::coordination::AgentRecord {
                id: id.into(),
                name: Some("reviewer".into()),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "fixture-scope".into(),
                native_machine: "fixture-machine".into(),
                session: format!("{pane}-session"),
                instance: format!("terminal-{pane}"),
                pane: pane.into(),
                parent: None,
                origin: None,
                project: None,
                actor,
                ended,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            });
            guard.delivery_ledger = Ok(Arc::new(ledger));
        };
        register("agent-7", "recipient", true);
        for key in ["agent-7", "reviewer", "recipient"] {
            assert_eq!(shown(key), ended("agent-7"), "{key}");
        }
        // The name and the pane went to a later agent that ended too: they
        // answer the last, and the earlier stays shown by its id.
        register("agent-8", "recipient", true);
        assert_eq!(shown("reviewer"), ended("agent-8"));
        assert_eq!(shown("recipient"), ended("agent-8"));
        assert_eq!(shown("agent-7"), ended("agent-7"));
        // A live agent of the name is the one the name answers.
        register("agent-9", "sender", false);
        assert_eq!(shown("reviewer").0, "agent-9");
        assert_ne!(shown("reviewer").1, "ended");
        assert_eq!(shown("recipient"), ended("agent-8"));
        // The number alone is no id.
        assert_eq!(ask("7").err().as_deref(), Some("agent_unavailable"));
        drop(worker);
    }

    #[test]
    fn only_a_prompt_hook_of_the_panes_own_session_is_a_submission() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, target, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        let own = crate::engine::tokens::session_digest("hook-session");
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":2,"lineage_session":own},
        ]})).unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        let context = authority(&target.actor).context;
        clocks(&mut guard, "recipient", true);
        guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &context,
                None,
                Command::Inbox { bundle: true },
            )
            .unwrap();
        assert_eq!(written(&mut guard), (false, false, false));
        let digest = hide_agent_hooks::delivery::prompt_digest("prompt");
        for (prompt_digest, session, submitted) in [
            (None, Some("hook-session"), true),
            (Some(digest.clone()), Some("hook-session"), true),
            // Any process in the pane can run the hook command; a session
            // that is not the pane's own, or none, clears no draft.
            (None, Some("another-session"), false),
            (Some(digest.clone()), None, false),
        ] {
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &context,
                    None,
                    Command::Pull {
                        prompt_digest: prompt_digest.clone(),
                        session: session.map(str::to_owned),
                        point: hide_node_link::panes::PullPoint::Prompt,
                        bundle: true,
                    },
                )
                .unwrap();
            assert_eq!(
                written(&mut guard),
                (false, submitted, false),
                "digest {prompt_digest:?} session {session:?}"
            );
        }
        // A digest the hook could not have made is refused, not compared.
        assert_eq!(
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &context,
                    None,
                    Command::Pull {
                        prompt_digest: Some("prompt".into()),
                        session: None,
                        point: hide_node_link::panes::PullPoint::Prompt,
                        bundle: true,
                    },
                )
                .err()
                .as_deref(),
            Some("prompt_digest_invalid")
        );
        let pull = |session: String| Command::Pull {
            prompt_digest: None,
            session: Some(session),
            point: hide_node_link::panes::PullPoint::Prompt,
            bundle: true,
        };
        // An id past the session bound is refused before it is hashed under the lock.
        assert_eq!(
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &context,
                    None,
                    pull("x".repeat(crate::delivery::SESSION_LIMIT + 1))
                )
                .err()
                .as_deref(),
            Some("session_invalid")
        );
        // A hook that runs while the pane works is a queued prompt being taken
        // up; it must not clear a draft typed after the turn began.
        guard
            .delivery_observations
            .get_mut("recipient")
            .unwrap()
            .engine("working");
        guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &context,
                None,
                pull("hook-session".into()),
            )
            .unwrap();
        assert_eq!(written(&mut guard), (false, false, false));
        drop(guard);
        drop(worker);
    }

    /// #4077 review: a prompt hook that arrives after the core saw the turn
    /// take input counts as that turn's submission only while nothing reached
    /// the pane since, in the order the core saw it. A key reported in
    /// between, stamped before the turn by a clock that runs behind the
    /// core's, keeps the pane touched; and a core that started since the
    /// agent's last prompt knows of no submission at all.
    #[test]
    fn a_late_prompt_hook_counts_only_while_nothing_reached_the_pane_since_the_turn_began() {
        for key in [false, true] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, _, _, _) = fixture(root.path());
            let mut guard = runtime.lock().unwrap();
            let actor = observed(&guard, "recipient").actor;
            observe_after_restart(&mut guard, "recipient");
            assert!(
                !guard.untouched_since_submission(&actor),
                "a restarted core knows no submission"
            );
            let now = unix_milliseconds();
            observe_turn_ended(&mut guard, "recipient", now - 120_000);
            let started = now - 2_000;
            {
                let observation = guard.delivery_observations.get_mut("recipient").unwrap();
                observation.engine("working");
                observation.turn_started(started);
            }
            if key {
                guard.note_delivery_key_at("recipient", started - 60_000);
            }
            submit_prompt(&mut guard, "recipient");
            assert_eq!(guard.untouched_since_submission(&actor), !key, "key {key}");
        }
    }

    /// A letter to an agent whose session read refused for a reason reading
    /// again cannot clear is held as unread, and its sender is told once;
    /// the refusal's session being replaced and a read that lands each leave
    /// nothing to tell.
    #[test]
    fn a_letter_held_on_an_unreadable_session_tells_its_sender_once() {
        use crate::delivery::doorbell::{Hold, Patience, Turn};
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        let reason = "session_capacity:line_bytes:262144";
        let refused = LabelOverlay::default().with_refusals([(
            "recipient".to_owned(),
            hide_session::label_reference_token("codex", "id", "recipient-native"),
            reason.to_owned(),
        )]);
        let observe = |guard: &mut Runtime, native: &str, labels: &LabelOverlay| {
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working",
                 "state_change_seq":1,"lineage_session":"sender-session"},
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle",
                 "state_change_seq":2,"lineage_session":"recipient-session",
                 "agent_session":{"kind":"id","value":native}},
            ]}))
            .unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, Some(labels));
        };
        observe(&mut guard, "recipient-native", &refused);
        let recipient = guard.delivery_observations["recipient"].actor.clone();
        assert_eq!(guard.delivery_unreadable(&recipient), Some(reason));

        let context = authority(&sender).context;
        let mut letters = Vec::new();
        for intent in ["held", "second"] {
            let prepared = guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &context,
                    None,
                    Command::Send {
                        target: "recipient".into(),
                        intent: intent.into(),
                        body: format!("{intent} body"),
                        kind: "request".into(),
                        now: false,
                        force: false,
                    },
                )
                .unwrap();
            drop(guard);
            let letter = prepared.run(Duration::from_secs(5)).unwrap();
            letters.push(letter["id"].as_str().unwrap().to_owned());
            guard = runtime.lock().unwrap();
        }
        let ledger = guard.delivery_state().unwrap();
        let held = ledger
            .letters
            .iter()
            .find(|letter| letter.id == letters[0])
            .unwrap();
        assert_eq!(
            guard
                .delivery_bell_verdict(&recipient, Patience::of(held), unix_milliseconds())
                .err(),
            Some(Hold::SessionUnread)
        );

        letters.sort();
        guard.drive_held_letters(unix_milliseconds());
        assert_eq!(guard.held_letters_noted(), letters);
        guard.held_letters.touch();
        guard.drive_held_letters(unix_milliseconds());
        assert_eq!(guard.held_letters_noted(), letters, "told once");

        // The refusal was for the session the pane ran; another one is not
        // known to be unreadable.
        observe(&mut guard, "another-native", &refused);
        assert_eq!(guard.delivery_observations["recipient"].turn, Turn::Unread);
        assert_eq!(guard.delivery_unreadable(&recipient), None);
        // A read that lands takes the refusal away.
        observe(&mut guard, "recipient-native", &LabelOverlay::default());
        assert_eq!(guard.delivery_unreadable(&recipient), None);
        drop(guard);
        drop(worker);
    }

    /// with-hide/hide#4054 and its review: a letter held by its recipient's
    /// input box for the two minutes a pane's waiting mark rests is told to
    /// its sender and, when the agent it is addressed to works a node of an
    /// open mission another agent conducts, to that Conductor, each by the
    /// letter's standing cell in its own words. A new reason reaches the
    /// sender as an update of its cell, before and after a restart, while
    /// the same reason judged again after one is no news; a Conductor that
    /// handed the mission on loses its cell to the one that took it; and
    /// every cell goes once the letter is held no more.
    #[test]
    fn a_letter_held_by_a_mission_workers_input_box_is_told_to_its_sender_and_conductor() {
        use crate::delivery::doorbell::{Hold, WAITING_MARK_REST_MS};
        use crate::delivery::held::HoldsMoved;
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        let prepared = guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "sender",
                &authority(&sender).context,
                None,
                Command::Send {
                    target: "recipient".into(),
                    intent: "held".into(),
                    body: "held body".into(),
                    kind: "request".into(),
                    now: false,
                    force: false,
                },
            )
            .unwrap();
        drop(guard);
        let sent = prepared.run(Duration::from_secs(5)).unwrap();
        let id = sent["id"].as_str().unwrap().to_owned();
        let mut guard = runtime.lock().unwrap();
        answered_mission(&mut guard, "sender");
        // The recipient as a mission's worker: a registration a node binds,
        // which the letter is addressed to. The lock is held from here on,
        // so no publish of the store's copy comes between.
        let mut ledger = (*guard.delivery_state().unwrap()).clone();
        let letter = ledger
            .letters
            .iter_mut()
            .find(|letter| letter.id == id)
            .unwrap();
        letter.to = Some("agent-worker".into());
        let created = letter.created_at_unix_ms;
        guard.delivery_ledger = Ok(Arc::new(ledger));
        let conductor = Actor {
            pane_id: "conductor".into(),
            name: "conductor".into(),
            ..sender.clone()
        };
        {
            let mission = &mut guard.missions.book.missions[0];
            mission.conductor.actor = conductor.clone();
            mission.conductor.agent_id = None;
            mission.nodes[0].agent_id = Some("agent-worker".into());
        }
        let held = |hold: Option<Hold>| HoldsMoved {
            letters: Some(hold.map(|hold| (id.clone(), hold)).into_iter().collect()),
            notices: None,
        };
        let subject = format!("letter:{id}");
        let key = |guard: &Runtime, actor: &Actor| {
            crate::runtime::status_recipient(guard.delivery_state().ok().as_deref(), actor)
        };
        // What stands for `actor` now, seen or not, and what it is given.
        let standing = |guard: &Runtime, actor: &Actor| -> Vec<String> {
            guard
                .cells_of(&key(guard, actor))
                .into_iter()
                .filter(|cell| cell.subject == subject)
                .map(|cell| cell.line)
                .collect()
        };
        let take = |guard: &mut Runtime, actor: &Actor| -> Vec<String> {
            let ledger = guard.delivery_state().unwrap();
            let recipient = crate::runtime::status_recipient(Some(&*ledger), actor);
            guard
                .take_status_of(&recipient, Some(&*ledger), None)
                .into_iter()
                .filter(|cell| cell.subject == subject)
                .map(|cell| cell.line)
                .collect()
        };
        let rested = created + WAITING_MARK_REST_MS;
        guard.publish_delivery_holds(held(Some(Hold::ComposerUnreadable)), created);
        guard.drive_held_letters(created);
        assert!(
            standing(&guard, &sender).is_empty(),
            "not before the mark's rest"
        );
        guard.drive_held_letters(rested);
        for (actor, opens) in [
            (&sender, "Your request letter"),
            (&conductor, "sender's request letter"),
        ] {
            let lines = standing(&guard, actor);
            assert_eq!(lines.len(), 1, "{opens}");
            assert!(
                lines[0].starts_with(opens) && lines[0].contains("cannot see"),
                "{}",
                lines[0]
            );
        }
        assert_eq!(take(&mut guard, &sender).len(), 1);
        // A new reason reaches the sender that read the last one.
        guard.publish_delivery_holds(held(Some(Hold::Draft)), created);
        guard.drive_held_letters(rested);
        let lines = take(&mut guard, &sender);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("input box holds text"), "{}", lines[0]);
        // A restart: the notes and the posted cells are memory only, what the
        // sender saw is kept. The same reason judged again is no news, and
        // the next new one reaches it.
        guard.held_letters = Default::default();
        guard.retract_status(&subject);
        guard.held_letters.touch();
        guard.drive_held_letters(rested);
        assert_eq!(standing(&guard, &sender).len(), 1, "it stands again");
        assert!(take(&mut guard, &sender).is_empty(), "the same reason");
        guard.publish_delivery_holds(held(Some(Hold::ComposerUnreadable)), created);
        guard.drive_held_letters(rested);
        let lines = take(&mut guard, &sender);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("cannot see"), "{}", lines[0]);
        // The mission is handed to another Conductor: the one that handed it
        // on loses its cell, the one that took it is given it.
        let taker = Actor {
            pane_id: "taker".into(),
            name: "taker".into(),
            ..sender.clone()
        };
        guard.missions.book.missions[0].conductor.actor = taker.clone();
        guard.save_missions();
        guard.drive_held_letters(rested);
        assert!(standing(&guard, &conductor).is_empty());
        assert_eq!(standing(&guard, &taker).len(), 1);
        // The letter is held no more: every cell goes.
        guard.publish_delivery_holds(held(None), created);
        guard.drive_held_letters(rested);
        for actor in [&sender, &conductor, &taker] {
            assert!(standing(&guard, actor).is_empty(), "{}", actor.pane_id);
        }
        assert!(guard.held_letters_noted().is_empty());
        drop(guard);
        drop(worker);
    }

    /// The Conductor's own prompt hook, run for the line with the operator's
    /// words, says it has them; another session's or another prompt's does
    /// not (hide-private docs/missions-stop.md).
    #[test]
    fn a_conductors_prompt_hook_takes_the_operators_words() {
        use crate::mission_halt::HaltStage;
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) =
            Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        let own = crate::engine::tokens::session_digest("hook-session");
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"recipient","pane_id":"recipient","agent":"claude","agent_status":"working",
             "state_change_seq":2,"lineage_session":own},
        ]}))
        .unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        let conductor = guard.delivery_observations["recipient"].actor.clone();
        guard.stopped_mission_for_test(&conductor);
        guard.missions.book.missions[0].halt.as_mut().unwrap().stage =
            serde_json::from_value(json!({"at": "telling", "typed": true,
                "words": {"key": 1, "text": "Only the token table", "at_unix_ms": 5}}))
            .unwrap();
        let line = super::super::mission_halt::words_line(
            "Only the token table",
            guard.interface_language(),
        );
        let context = authority(&conductor).context;
        // An agent that asks for letters at a tool asks as it starts one, which
        // says nothing of the words (Grok, Antigravity).
        use hide_node_link::panes::PullPoint;
        for (prompt, session, point, stands) in [
            (
                "Only the token table",
                "hook-session",
                PullPoint::Prompt,
                None,
            ),
            (line.as_str(), "another-session", PullPoint::Prompt, None),
            (line.as_str(), "hook-session", PullPoint::Prompt, Some(true)),
            ("", "hook-session", PullPoint::Tool, Some(true)),
        ] {
            drop(guard.prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &context,
                None,
                Command::Pull {
                    prompt_digest: Some(hide_agent_hooks::delivery::prompt_digest(prompt)),
                    session: Some(session.into()),
                    point,
                    bundle: true,
                },
            ));
            let stage = &guard.missions.book.missions[0].halt.as_ref().unwrap().stage;
            let queued = match stage {
                HaltStage::Planning {
                    since_unix_ms: 5,
                    queued,
                } => Some(*queued),
                _ => None,
            };
            assert_eq!(queued, stands, "{prompt} of {session} at {point:?}");
        }
        drop(guard);
        drop(worker);
    }

    /// No turn of Hide's own brings the letters of a pane the bell does not
    /// ring, such as an older omp's or one whose extension is older than the
    /// word, so the prompt the operator types there does. Where the bell rings
    /// that prompt only hears that letters wait.
    #[test]
    fn a_prompt_in_a_pane_no_bell_rings_for_brings_its_letters() {
        for (kind, tells_cover, brought) in [
            ("pi", false, true),
            ("omp", false, true),
            ("pi", true, false),
            ("claude", false, false),
        ] {
            let what = format!("{kind} {tells_cover}");
            let root = tempfile::tempdir().unwrap();
            let (runtime, sender, _, path) = fixture(root.path());
            let (worker, client) =
                Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            let own = crate::engine::tokens::session_digest("hook-session");
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
                {"id":"recipient","pane_id":"recipient","agent":kind,"agent_status":"idle","state_change_seq":2,"lineage_session":own},
            ]})).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
            let observation = guard.delivery_observations.get_mut("recipient").unwrap();
            observation.projected.as_mut().unwrap().turn.tells_cover = tells_cover;
            let recipient = observation.actor.clone();
            let ask = |guard: std::sync::MutexGuard<'_, Runtime>, caller: &Actor, command| {
                let mut guard = guard;
                let prepared = guard
                    .prepare_delivery(
                        crate::node::TEST_NODE,
                        &caller.pane_id,
                        &authority(caller).context,
                        None,
                        command,
                    )
                    .unwrap();
                drop(guard);
                prepared.run(Duration::from_secs(5)).unwrap()
            };
            let send = Command::Send {
                target: "recipient".into(),
                intent: "read".into(),
                body: "read this".into(),
                kind: "request".into(),
                now: false,
                force: false,
            };
            let letter = ask(guard, &sender, send);
            let digest = hide_agent_hooks::delivery::prompt_digest("the operator's own words");
            let pull = Command::Pull {
                prompt_digest: Some(digest),
                session: Some("hook-session".into()),
                point: hide_node_link::panes::PullPoint::Prompt,
                bundle: true,
            };
            let given = ask(runtime.lock().unwrap(), &recipient, pull);
            let context = given["context"].as_str().unwrap();
            assert_eq!(context.contains("read this"), brought, "{what}: {given}");
            assert_eq!(context.contains("letters waiting"), !brought, "{what}");
            let ids = if brought {
                json!([letter["id"]])
            } else {
                json!([])
            };
            assert_eq!(given["ids"], ids, "{what}");
            drop(worker);
        }
    }

    /// A bell's turn whose prompt hook ran out of time asks again at its next
    /// tool call or its end, naming that prompt: through the core's own
    /// command, every agent a bell rings for gets the bell's letter, whatever
    /// its mid-turn wait. Another session's ask is refused, a stopped mission's
    /// agent and a prompt that was no bell get nothing, and nothing counts as
    /// submitted.
    #[test]
    fn a_later_hook_that_names_the_bell_gets_its_letter() {
        use hide_node_link::panes::PullPoint;
        const LINE: &str = "🦉 sender request: read this";
        let belled = hide_agent_adapter::ADAPTERS
            .iter()
            .filter(|row| row.bell.is_some());
        for (row, point) in
            belled.flat_map(|row| [(row, PullPoint::Tool), (row, PullPoint::TurnEnd)])
        {
            let root = tempfile::tempdir().unwrap();
            let (runtime, sender, _, path) = fixture(root.path());
            let (worker, client) =
                Worker::store(Arc::downgrade(&runtime), ChangeNotifier::noop(), path).unwrap();
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            let own = crate::engine::tokens::session_digest("hook-session");
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
                {"id":"recipient","pane_id":"recipient","agent":row.engine_kind,"agent_status":"working","state_change_seq":2,"lineage_session":own},
            ]})).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
            let recipient = guard.delivery_observations["recipient"].actor.clone();
            let sent = guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &authority(&sender).context,
                    None,
                    Command::Send {
                        target: "recipient".into(),
                        intent: "read".into(),
                        body: "read this".into(),
                        kind: "request".into(),
                        now: false,
                        force: false,
                    },
                )
                .unwrap();
            drop(guard);
            let letter = sent.run(Duration::from_secs(5)).unwrap();
            let mut guard = runtime.lock().unwrap();
            let mut ledger = (*guard.delivery_state().unwrap()).clone();
            ledger.letters[0].reserve_bell(LINE.into()).unwrap();
            guard.publish_delivery(Arc::new(ledger), false);
            clocks(&mut guard, "recipient", true);
            guard.stopped_mission_for_test(&recipient);
            drop(guard);
            let ask = |prompt: &str, session: &str| {
                let prepared = runtime.lock().unwrap().prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &authority(&recipient).context,
                    None,
                    Command::Pull {
                        prompt_digest: Some(hide_agent_hooks::delivery::prompt_digest(prompt)),
                        session: Some(session.into()),
                        point,
                        bundle: true,
                    },
                )?;
                prepared.run(Duration::from_secs(5))
            };
            let none =
                |answer: &serde_json::Value| answer["ids"].as_array().is_none_or(Vec::is_empty);
            let what = format!("{} {point:?}", row.id);
            assert!(none(&ask(LINE, "hook-session").unwrap()), "{what}: stopped");
            runtime.lock().unwrap().missions.book.missions.clear();
            assert_eq!(
                ask(LINE, "another-session").unwrap_err(),
                "session_mismatch",
                "{what}"
            );
            assert!(
                none(&ask("please run the tests", "hook-session").unwrap()),
                "{what}"
            );
            let given = ask(LINE, "hook-session").unwrap();
            assert_eq!(given["ids"], json!([letter["id"]]), "{what}");
            assert!(
                given["context"].as_str().unwrap().contains("read this"),
                "{what}: {given}"
            );
            let (_, submitted, _) = clocks(&mut runtime.lock().unwrap(), "recipient", false);
            assert_eq!(submitted, 0, "{what}: nothing submitted");
            drop(worker);
        }
    }

    /// PRD letters-to-busy-agents D-02, D-05, D-09: a tool event's ask from
    /// the pane's own session is answered from that pane as the core
    /// observes it, with a `--now` letter at once and one still waiting left
    /// pending; it submits no prompt, and another session's ask is refused.
    #[test]
    fn a_tool_events_ask_hands_a_working_agent_its_due_letters_and_submits_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        let own = crate::engine::tokens::session_digest("hook-session");
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"recipient","pane_id":"recipient","agent":"pi","agent_status":"working","state_change_seq":2,"lineage_session":own},
        ]})).unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        let recipient = guard.delivery_observations["recipient"].actor.clone();
        let send = |intent: &str, now: bool| Command::Send {
            target: "recipient".into(),
            intent: intent.into(),
            body: format!("{intent} body"),
            kind: "request".into(),
            now,
            force: false,
        };
        let sender_context = authority(&sender).context;
        let mut sent = Vec::new();
        for (intent, now) in [("waits", false), ("urgent", true)] {
            let prepared = guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &sender_context,
                    None,
                    send(intent, now),
                )
                .unwrap();
            drop(guard);
            let letter = prepared.run(Duration::from_secs(5)).unwrap();
            assert_eq!(letter["immediate"], now, "{intent}");
            sent.push(letter["id"].as_str().unwrap().to_owned());
            guard = runtime.lock().unwrap();
        }
        let recipient_context = authority(&recipient).context;
        let pull = |session: &str| Command::Pull {
            prompt_digest: None,
            session: Some(session.into()),
            point: hide_node_link::panes::PullPoint::Tool,
            bundle: true,
        };
        clocks(&mut guard, "recipient", true);
        // While the operator holds its mission stopped, its hooks are handed
        // nothing and the letters stay as they are.
        guard.stopped_mission_for_test(&recipient);
        let held = guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &recipient_context,
                None,
                pull("hook-session"),
            )
            .unwrap();
        drop(guard);
        let handed = held.run(Duration::from_secs(5)).unwrap();
        assert!(
            handed["ids"].as_array().is_none_or(Vec::is_empty),
            "{handed}"
        );
        assert!(
            handed["context"].as_str().is_none_or(str::is_empty),
            "{handed}"
        );
        let mut guard = runtime.lock().unwrap();
        guard.missions.book.missions.clear();
        let prepared = guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "recipient",
                &recipient_context,
                None,
                pull("hook-session"),
            )
            .unwrap();
        assert_eq!(
            written(&mut guard),
            (false, false, false),
            "nothing submitted"
        );
        drop(guard);
        let intake = prepared.run(Duration::from_secs(5)).unwrap();
        assert_eq!(intake["ids"], json!([sent[1]]));
        let context = intake["context"].as_str().unwrap();
        assert!(context.contains("urgent body") && !context.contains("waits body"));
        let mut guard = runtime.lock().unwrap();
        assert_eq!(
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &recipient_context,
                    None,
                    pull("another-session"),
                )
                .err()
                .as_deref(),
            Some("session_mismatch")
        );
        assert_eq!(
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "recipient",
                    &recipient_context,
                    None,
                    Command::Pull {
                        prompt_digest: None,
                        session: None,
                        point: hide_node_link::panes::PullPoint::Tool,
                        bundle: true,
                    },
                )
                .err()
                .as_deref(),
            Some("session_mismatch")
        );
        drop(guard);
        drop(worker);
    }

    /// with-hide/hide-private#560: a sync pass observes a pane for delivery
    /// only in the step under the lock that lays its turn, so a tool or
    /// turn-end ask the agent's hook makes at any moment of the pass is
    /// judged against a laid turn and takes the due letter, rather than
    /// reading the agent as not working and leaving it to the bell.
    #[test]
    fn a_tool_or_turn_end_ask_anywhere_in_a_sync_pass_hands_over_the_due_letter() {
        use hide_node_link::panes::PullPoint;
        for point in [PullPoint::Tool, PullPoint::TurnEnd] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, sender, _, path) = fixture(root.path());
            let (worker, client) = Worker::store(
                Arc::downgrade(&runtime),
                ChangeNotifier::noop(),
                path.clone(),
            )
            .unwrap();
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            let own = crate::engine::tokens::session_digest("hook-session");
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
                {"id":"recipient","pane_id":"recipient","agent":"grok","agent_status":"working","state_change_seq":2,"lineage_session":own},
            ]})).unwrap();
            // The fixture's checkouts are drawn by hand, and an ingest of a
            // payload with no layout would take the callers' context away.
            let drawn = guard.snapshot.navigator.workspaces.clone();
            let ingest = |guard: &mut Runtime| {
                let _ = guard.ingest_observed_session(payload.clone(), None, None, None);
                guard.snapshot.navigator.workspaces = drawn.clone();
            };
            ingest(&mut guard);
            let recipient = guard.delivery_observations["recipient"].actor.clone();
            let prepared = guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &authority(&sender).context,
                    None,
                    Command::Send {
                        target: "recipient".into(),
                        intent: "urgent".into(),
                        body: "urgent body".into(),
                        kind: "request".into(),
                        now: true,
                        force: false,
                    },
                )
                .unwrap();
            drop(guard);
            let letter = prepared.run(Duration::from_secs(5)).unwrap();
            let ask = || {
                let prepared = runtime
                    .lock()
                    .unwrap()
                    .prepare_delivery(
                        crate::node::TEST_NODE,
                        "recipient",
                        &authority(&recipient).context,
                        None,
                        Command::Pull {
                            prompt_digest: None,
                            session: Some("hook-session".into()),
                            point,
                            bundle: true,
                        },
                    )
                    .unwrap();
                prepared.run(Duration::from_secs(5)).unwrap()["ids"].clone()
            };
            // The next pass has read the engine and takes its catalog inputs
            // under the lock before it ingests.
            runtime.lock().unwrap().begin_catalog_coordinator();
            assert_eq!(ask(), json!([letter["id"]]), "{point:?} before the ingest");
            let observed = runtime.lock().unwrap().delivery_observe_generation;
            ingest(&mut runtime.lock().unwrap());
            assert!(
                runtime.lock().unwrap().delivery_observe_generation > observed,
                "the ingest observed the pane again"
            );
            assert_eq!(ask(), json!([letter["id"]]), "{point:?} after the ingest");
            drop(worker);
        }
    }

    /// with-hide/hide-private#560, a device's side: its coordinator's first
    /// step under the lock observes the device's panes and lays their turns
    /// from the overlay and the hook's facts, so nothing it releases the
    /// lock for (the projection, the ingest) leaves an observation unlaid.
    #[test]
    fn a_device_pass_lays_each_turn_in_the_step_that_observes_it() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"worker","pane_id":"worker","agent":"grok","agent_status":"working","state_change_seq":3,"lineage_session":"worker-session"},
        ]})).unwrap();
        for _ in 0..2 {
            let mut read = payload.clone();
            let _ = guard.observe_device_session("device", &mut read, None);
            let observation =
                &guard.delivery_observations[&crate::address::scoped_pane_id("device", "worker")];
            let projected = observation
                .projected_turn()
                .expect("the step that observed the pane laid its turn");
            assert_eq!(projected.generation, observation.observed_generation);
            assert_eq!(
                projected.turn.activity,
                crate::agent_state::AgentActivity::Working
            );
        }
    }

    #[test]
    fn only_hide_and_the_operator_can_use_their_own_delivery_authority() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let guard = runtime.lock().unwrap();
        // Hide's own Memory identity answers as itself, and only that role.
        let hide = Actor::hide(crate::delivery::HIDE_MEMORY_ROLE, crate::node::TEST_NODE);
        assert!(guard.code_owned_authority_current("hide:memory", &hide));
        assert!(!guard.code_owned_authority_current("sender", &hide));
        assert!(!guard.code_owned_authority_current(
            "hide:other",
            &Actor::hide("other", crate::node::TEST_NODE)
        ));
        assert!(crate::delivery::reserved_name("hide:memory"));
        // The operator's identity answers only as itself, and no pane can
        // take its name (PRD view-opener-feedback D-17, B35).
        let operator = Actor::operator(crate::node::TEST_NODE);
        assert!(guard.code_owned_authority_current(&operator.pane_id, &operator));
        assert!(!guard.code_owned_authority_current("sender", &operator));
        assert!(crate::delivery::reserved_name("operator"));
        assert!(crate::delivery::reserved_name(" Operator "));
        assert!(crate::delivery::reserved_name("OPERATOR:x"));
        assert!(!crate::delivery::reserved_name("operators"));
        assert!(crate::delivery::reserved_name(&operator.pane_id));
    }

    #[test]
    fn remote_delivery_uses_attested_pane_and_native_kind_without_a_remote_store() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let caller = "remote:device:pane:sender";
        let context;
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            let mut remote = guard.snapshot.navigator.workspaces[0].clone();
            remote.device_id = "device".into();
            remote.id = "remote-workspace".into();
            remote.remote_target_id = Some("device".into());
            for tab in &mut remote.checkouts[0].tabs {
                for pane in &mut tab.panes {
                    pane.id = format!("remote:device:pane:{}", pane.id);
                }
            }
            guard.snapshot.navigator.workspaces.push(remote);
            guard
                .snapshot
                .status
                .remote
                .push(crate::model::RemoteStatusSnapshot {
                    target_id: "device".into(),
                    state: "connected".into(),
                    message: None,
                    session: None,
                    files: crate::model::RemoteFileListSnapshot::idle(),
                    catalog: Default::default(),
                    unreachable_since_unix_ms: None,
                });
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[{"id":"remote-sender","pane_id":"sender","agent":"claude","agent_status":"working","state_change_seq":1,"lineage_session":"remote-session"}]})).unwrap();
            guard.observe_delivery_laid("device", &payload, Some("fixture-device"), None);
            // The core's recipient has a name of its own, which is how a
            // device's agent reaches a pane on another machine.
            let core: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
                {"id":"recipient-agent","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"recipient-session"},
            ]})).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &core, None, None);
            context = guard
                .workspace_control_query("device", caller, Query::Info)
                .unwrap()
                .context;
            assert!(
                guard
                    .prepare_delivery(
                        "device",
                        caller,
                        &context,
                        Some("recipient"),
                        Command::Inbox { bundle: true }
                    )
                    .is_err()
            );
            assert!(
                guard
                    .prepare_delivery(
                        "device",
                        caller,
                        &context,
                        Some("remote:other:pane:sender"),
                        Command::Inbox { bundle: true }
                    )
                    .is_err()
            );
        }
        let prepared = runtime
            .lock()
            .unwrap()
            .prepare_delivery(
                "device",
                caller,
                &context,
                Some("sender"),
                Command::Send {
                    target: "recipient-agent".into(),
                    intent: "remote-once".into(),
                    body: "done".into(),
                    kind: "report".into(),
                    now: false,
                    force: false,
                },
            )
            .unwrap();
        let result = prepared.run(Duration::from_secs(5)).unwrap();
        assert_eq!(result["sender"]["kind"], "claude");
        assert_eq!(result["sender"]["device_id"], "device");
        // The device's agent is handed its own pane bare, as it names it.
        assert_eq!(result["sender"]["pane_id"], "sender");
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let stored = crate::delivery::store::load(&path).unwrap();
        assert_eq!(stored.letters.len(), 1);
        assert_eq!(
            stored.letters[0].sender.session.as_deref(),
            Some("remote-session")
        );
    }

    /// A core with its own `w1:p2`, `w1:p9` and unnamed `w1:p5`, `w1:p6`, and a
    /// connected device whose agents sit in `sender` (the caller), a `w1:p2` and
    /// an unnamed `w1:p5` of its own, and an unnamed `w1:p7`.
    fn two_machines_with_one_pane_id(guard: &mut Runtime) -> (String, String) {
        let local: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"sender-session"},
            {"id":"core-agent","pane_id":"w1:p2","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"core-session"},
            {"id":"core-only","pane_id":"w1:p9","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"core-only-session"},
            {"id":"w1:p5","pane_id":"w1:p5","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"core-unnamed-session"},
            {"id":"w1:p6","pane_id":"w1:p6","agent":"codex","agent_status":"working","state_change_seq":1,"lineage_session":"core-unnamed-only-session"},
        ]})).unwrap();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &local, None, None);
        let mut remote = guard.snapshot.navigator.workspaces[0].clone();
        remote.device_id = "device".into();
        remote.id = "remote-workspace".into();
        remote.remote_target_id = Some("device".into());
        for tab in &mut remote.checkouts[0].tabs {
            for pane in &mut tab.panes {
                pane.id = format!("remote:device:pane:{}", pane.id);
            }
        }
        guard.snapshot.navigator.workspaces.push(remote);
        guard
            .snapshot
            .status
            .remote
            .push(crate::model::RemoteStatusSnapshot {
                target_id: "device".into(),
                state: "connected".into(),
                message: None,
                session: None,
                files: crate::model::RemoteFileListSnapshot::idle(),
                catalog: Default::default(),
                unreachable_since_unix_ms: None,
            });
        let device: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"device-sender","pane_id":"sender","agent":"claude","agent_status":"working","state_change_seq":1,"lineage_session":"device-sender-session"},
            {"id":"device-agent","pane_id":"w1:p2","agent":"claude","agent_status":"working","state_change_seq":1,"lineage_session":"device-session"},
            {"id":"w1:p5","pane_id":"w1:p5","agent":"claude","agent_status":"working","state_change_seq":1,"lineage_session":"device-unnamed-session"},
            {"id":"w1:p7","pane_id":"w1:p7","agent":"claude","agent_status":"working","state_change_seq":1,"lineage_session":"device-unnamed-only-session"},
        ]})).unwrap();
        guard.observe_delivery_laid("device", &device, Some("fixture-device"), None);
        ("sender".to_owned(), "remote:device:pane:sender".to_owned())
    }

    fn report_to(target: &str, intent: &str) -> Command {
        Command::Send {
            target: target.into(),
            intent: intent.into(),
            body: "done".into(),
            kind: "report".into(),
            now: false,
            force: false,
        }
    }

    /// Every pane an answer hands a caller is taken back as written
    /// (with-hide/hide#3037): for this machine's agent and for a device's
    /// agent, the address each is handed for the core's `w1:p2` and for the
    /// device's `w1:p2` reaches that pane in `hide letter send` (which
    /// hands the same address back), `hide agent read` and `hide pane read`;
    /// `hide agent show`'s reading is `coordination`'s
    /// `show_reads_back_the_address_each_caller_is_handed`, since this
    /// fixture registers no agent.
    #[test]
    fn an_address_an_answer_hands_a_caller_reaches_the_same_pane_in_every_command() {
        use crate::pane_command::{PaneCommand, Step};
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (_worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let fake = crate::engine::fake::FakeEngine::start(|method, _| {
            panic!("admission calls no engine method, got {method}")
        });
        let (local_caller, device_caller) = {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            guard.live = Some(fake.live());
            two_machines_with_one_pane_id(&mut guard)
        };
        let context = |device: &str, caller: &str| {
            runtime
                .lock()
                .unwrap()
                .workspace_control_query(device, caller, Query::Info)
                .unwrap()
                .context
        };
        // (caller's machine, caller, address it is handed, the core's id for
        // the pane, the machine the pane is on)
        let node = crate::node::TEST_NODE;
        for (device, caller, handed, core_id, machine) in [
            (node, local_caller.as_str(), "w1:p2", "w1:p2", node),
            (
                node,
                local_caller.as_str(),
                "remote:device:pane:w1:p2",
                "remote:device:pane:w1:p2",
                "device",
            ),
            (
                "device",
                device_caller.as_str(),
                "remote:test-node:pane:w1:p2",
                "w1:p2",
                node,
            ),
            (
                "device",
                device_caller.as_str(),
                "w1:p2",
                "remote:device:pane:w1:p2",
                "device",
            ),
        ] {
            let case = format!("{handed} from {device}");
            let run = |command: Command| {
                let context = context(device, caller);
                let prepared = runtime
                    .lock()
                    .unwrap()
                    .prepare_delivery(device, caller, &context, None, command);
                prepared.and_then(|prepared| prepared.run(Duration::from_secs(5)))
            };
            let sent = run(report_to(handed, &format!("round-{device}-{handed}"))).unwrap();
            assert_eq!(
                (
                    sent["recipient"]["pane_id"].as_str(),
                    sent["recipient"]["device_id"].as_str()
                ),
                (Some(handed), Some(machine)),
                "{case}"
            );
            let stored = runtime.lock().unwrap().delivery_state().unwrap();
            let kept = stored
                .letters
                .iter()
                .find(|letter| letter.id == sent["id"].as_str().unwrap())
                .unwrap();
            assert_eq!(kept.recipient.pane_id, core_id, "{case}");
            for command in [
                PaneCommand::AgentRead {
                    agent: handed.into(),
                    lines: 10,
                },
                PaneCommand::Read {
                    pane: handed.into(),
                    lines: 10,
                },
            ] {
                // The context is read before the lock is taken: `context`
                // takes the same lock, and a std mutex taken twice on one
                // thread never returns.
                let context = context(device, caller);
                let prepared = runtime
                    .lock()
                    .unwrap()
                    .prepare_pane_command(device, caller, &context, command);
                if machine == node {
                    match prepared.map(|prepared| prepared.step) {
                        Ok(Step::Read { pane, raw, .. }) => {
                            assert_eq!((pane.as_str(), raw.as_str()), (handed, "w1:p2"), "{case}")
                        }
                        other => panic!("{case}: a read, got {:?}", other.err()),
                    }
                } else {
                    // Found on the device, whose engine this fixture does not
                    // run.
                    assert_eq!(
                        prepared.err().as_deref(),
                        Some("engine_unavailable"),
                        "{case}"
                    );
                }
            }
        }

        // A letter's sender is handed the same way: the device's agent reads
        // the letter this machine's agent wrote it with the sender's pane in
        // full, and a letter to that address reaches the sender's pane.
        let run = |device: &str, caller: &str, command: Command| {
            let context = context(device, caller);
            let prepared = runtime
                .lock()
                .unwrap()
                .prepare_delivery(device, caller, &context, None, command);
            prepared.and_then(|prepared| prepared.run(Duration::from_secs(5)))
        };
        let letter = run(
            node,
            &local_caller,
            Command::Send {
                target: device_caller.clone(),
                intent: "to-the-device".into(),
                body: "look".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
        )
        .unwrap();
        let shown = run(
            "device",
            &device_caller,
            Command::Show {
                id: letter["id"].as_str().unwrap().into(),
            },
        )
        .unwrap();
        assert_eq!(shown["sender"]["pane_id"], "remote:test-node:pane:sender");
        let inbox = run("device", &device_caller, Command::Inbox { bundle: true }).unwrap();
        let listed = inbox["letters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|listed| listed["id"] == letter["id"])
            .expect("the letter in the device agent's inbox");
        assert_eq!(listed["sender"]["pane_id"], "remote:test-node:pane:sender");
        let back = run(
            "device",
            &device_caller,
            report_to("remote:test-node:pane:sender", "back-to-the-sender"),
        )
        .unwrap();
        let stored = runtime.lock().unwrap().delivery_state().unwrap();
        let kept = stored
            .letters
            .iter()
            .find(|letter| letter.id == back["id"].as_str().unwrap())
            .unwrap();
        assert_eq!(
            (
                kept.recipient.pane_id.as_str(),
                kept.recipient.device_id.as_str()
            ),
            ("sender", node)
        );
    }

    #[test]
    fn a_bare_pane_id_names_a_pane_on_the_callers_own_machine() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let (local_caller, device_caller) = {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            two_machines_with_one_pane_id(&mut guard)
        };
        let prepare = |device: &str, caller: &str, command: Command| {
            let mut guard = runtime.lock().unwrap();
            let context = guard
                .workspace_control_query(device, caller, Query::Info)
                .unwrap()
                .context;
            guard.prepare_delivery(device, caller, &context, None, command)
        };

        // The device's agent writes `w1:p2`, the number its own engine shows,
        // and the core has a different agent under the same number; the
        // answer names the recipient's pane as the device's agent does.
        let result = prepare("device", &device_caller, report_to("w1:p2", "from-device"))
            .unwrap()
            .run(Duration::from_secs(5))
            .unwrap();
        assert_eq!(result["recipient"]["pane_id"], "w1:p2");
        assert_eq!(result["recipient"]["device_id"], "device");

        // The core's own agent writes the same number and gets its own pane.
        let result = prepare(
            crate::node::TEST_NODE,
            &local_caller,
            report_to("w1:p2", "from-core"),
        )
        .unwrap()
        .run(Duration::from_secs(5))
        .unwrap();
        assert_eq!(result["recipient"]["pane_id"], "w1:p2");
        assert_eq!(result["recipient"]["device_id"], crate::node::TEST_NODE);

        // A pane of another machine is reached by its full address.
        let result = prepare(
            crate::node::TEST_NODE,
            &local_caller,
            report_to("remote:device:pane:w1:p2", "full-address"),
        )
        .unwrap()
        .run(Duration::from_secs(5))
        .unwrap();
        assert_eq!(result["recipient"]["device_id"], "device");

        // An agent with no name of its own is called by its pane id, which is
        // still a pane address: the caller's machine wins when both have it,
        // and the other machine's agent is not reached when only it has it.
        let result = prepare(
            "device",
            &device_caller,
            report_to("w1:p5", "unnamed-device"),
        )
        .unwrap()
        .run(Duration::from_secs(5))
        .unwrap();
        assert_eq!(
            (
                result["recipient"]["pane_id"].as_str(),
                result["recipient"]["device_id"].as_str()
            ),
            (Some("w1:p5"), Some("device"))
        );
        let result = prepare(
            crate::node::TEST_NODE,
            &local_caller,
            report_to("w1:p5", "unnamed-core"),
        )
        .unwrap()
        .run(Duration::from_secs(5))
        .unwrap();
        assert_eq!(result["recipient"]["pane_id"], "w1:p5");
        assert_eq!(
            prepare("device", &device_caller, report_to("w1:p6", "core-unnamed"))
                .err()
                .as_deref(),
            Some("target_unavailable"),
            "the core's unnamed agent is no pane of the device"
        );
        assert_eq!(
            prepare(
                crate::node::TEST_NODE,
                &local_caller,
                report_to("w1:p7", "device-unnamed"),
            )
            .err()
            .as_deref(),
            Some("target_unavailable"),
            "the device's unnamed agent is no pane of the core"
        );

        // A number that exists only on the core is no pane of the device, and
        // the refusal is the one a target nobody holds gets.
        for (command, what) in [
            (report_to("w1:p9", "core-only"), "send"),
            (
                Command::WatchStart {
                    target: "w1:p9".into(),
                    observer: None,
                    actor: None,
                },
                "watch",
            ),
        ] {
            let prepared = prepare("device", &device_caller, command);
            let refused = match prepared {
                Ok(prepared) => prepared.run(Duration::from_secs(5)).err(),
                Err(reason) => Some(reason),
            };
            assert_eq!(
                refused.as_deref(),
                Some("target_unavailable"),
                "{what} to a pane id only the core has"
            );
        }

        // The caller's own bare pane id declares it, as its hint does.
        assert!(
            prepare(
                "device",
                &device_caller,
                Command::WatchStart {
                    target: "w1:p2".into(),
                    observer: Some("sender".into()),
                    actor: Some("sender".into()),
                },
            )
            .is_ok()
        );
        // The core's pane under that number is not the device caller's.
        assert_eq!(
            prepare(
                "device",
                &device_caller,
                Command::WatchStart {
                    target: "w1:p2".into(),
                    observer: Some("w1:p2".into()),
                    actor: None,
                },
            )
            .err()
            .as_deref(),
            Some("caller_identity_conflict")
        );
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let stored = crate::delivery::store::load(&path).unwrap();
        assert_eq!(stored.letters.len(), 5);
    }

    #[test]
    fn a_checkout_bound_caller_is_refused_delivery_and_agent_commands_with_or_without_a_hint() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, actor, _, path) = fixture(root.path());
        let before = crate::delivery::store::read_value(&path).unwrap();
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let caller = crate::workspace_control::checkout_caller_id("cap", "/checkouts/fixture");
        let context = authority(&actor).context;
        let commands = [
            Command::Send {
                target: "recipient".into(),
                intent: "checkout-send".into(),
                body: "hello".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
            Command::Inbox { bundle: true },
            Command::WatchStart {
                target: "recipient".into(),
                observer: None,
                actor: None,
            },
            Command::Agents {
                command: crate::coordination::Command::List {
                    live: false,
                    machine: None,
                },
            },
        ];
        let mut guard = runtime.lock().unwrap();
        guard.install_delivery_client(client);
        for hint in [None, Some("sender"), Some("recipient")] {
            for command in commands.clone() {
                assert_eq!(
                    guard
                        .prepare_delivery(
                            crate::node::TEST_NODE,
                            &caller,
                            &context,
                            hint,
                            command.clone()
                        )
                        .err()
                        .as_deref(),
                    Some("agent_pane_required"),
                    "hint {hint:?} command {command:?}"
                );
            }
        }
        // The pane-bound caller is unchanged: its own pane, and a hint that
        // names another pane is a conflict.
        assert_eq!(
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    "sender",
                    &context,
                    Some("recipient"),
                    Command::Inbox { bundle: true }
                )
                .err()
                .as_deref(),
            Some("caller_identity_conflict")
        );
        let prepared = guard
            .prepare_delivery(
                crate::node::TEST_NODE,
                "sender",
                &context,
                Some("sender"),
                commands[0].clone(),
            )
            .unwrap();
        drop(guard);
        assert_eq!(crate::delivery::store::read_value(&path).unwrap(), before);
        let result = prepared.run(Duration::from_secs(5)).unwrap();
        assert_eq!(result["sender"]["pane_id"], "sender");
        drop(worker);
    }

    #[test]
    fn prepared_command_refuses_a_changed_pane_context_without_saving() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, actor, _, path) = fixture(root.path());
        let before = crate::delivery::store::read_value(&path).unwrap();
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let context = authority(&actor).context;
        let prepared = {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            guard
                .prepare_delivery(
                    crate::node::TEST_NODE,
                    &actor.pane_id,
                    &context,
                    None,
                    Command::Send {
                        target: "recipient".into(),
                        intent: "must-refuse".into(),
                        body: "private".into(),
                        kind: "request".into(),
                        now: false,
                        force: false,
                    },
                )
                .unwrap()
        };
        runtime.lock().unwrap().snapshot.navigator.workspaces[0].checkouts[0].path =
            "/checkouts/moved".into();
        assert_eq!(
            prepared.run(Duration::from_secs(5)).unwrap_err(),
            "caller_context_changed"
        );
        assert!(
            runtime
                .lock()
                .unwrap()
                .delivery_state()
                .unwrap()
                .letters
                .is_empty()
        );
        assert_eq!(crate::delivery::store::read_value(&path).unwrap(), before);
        drop(worker);
    }

    /// Two agents in panes `lead` and `child` on this machine's engine at
    /// `scope`, each registered, with `lead` watching `child`.
    fn registered_pair(runtime: &mut Runtime) -> Ledger {
        let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"lead","pane_id":"lead","agent":"claude","agent_status":"idle","state_change_seq":1,
             "lineage_session":crate::engine::tokens::session_digest("lead-native")},
            {"id":"child","pane_id":"child","agent":"codex","agent_status":"working","state_change_seq":1,
             "lineage_session":crate::engine::tokens::session_digest("child-native")},
        ]}))
        .unwrap();
        runtime.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
        let mut ledger = (*runtime.delivery_state().unwrap()).clone();
        for (id, pane) in [("agent-1", "lead"), ("agent-2", "child")] {
            ledger.agents.push(crate::coordination::AgentRecord {
                id: id.into(),
                // A name that is not the pane id: a pane id is no name.
                name: Some(format!("{pane}-agent")),
                machine: crate::node::TEST_NODE.into(),
                host_scope: "scope".into(),
                native_machine: "fixture-machine".into(),
                session: format!("{pane}-native"),
                instance: format!("terminal-{pane}"),
                pane: pane.into(),
                parent: (pane == "child").then(|| "agent-1".into()),
                origin: None,
                project: None,
                actor: runtime.delivery_observations[pane].actor.clone(),
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            });
        }
        ledger.next_id = 3;
        let lead = ledger.agents[0].actor.clone();
        let child = ledger.agents[1].actor.clone();
        crate::delivery::watch::start(&mut ledger, &lead, &child, 1).unwrap();
        ledger.validate().unwrap();
        runtime.delivery_ledger = Ok(Arc::new(ledger.clone()));
        ledger
    }

    /// Cross-workspace moves change the public address, while the native
    /// terminal, conversation, registration and responsibility remain live.
    #[test]
    fn moved_terminal_keeps_registration_letters_and_watch_after_restart() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let old_child;
        {
            let mut guard = runtime.lock().unwrap();
            let mut ledger = registered_pair(&mut guard);
            ledger.agents[1].terminal_id = Some("terminal-child".into());
            old_child = ledger.agents[1].actor.clone();
            let lead = ledger.agents[0].actor.clone();
            crate::delivery::mailbox::send(
                &mut ledger,
                &lead,
                &old_child,
                "keep-request",
                "continue",
                "request",
                None,
                1,
            )
            .unwrap();
            crate::delivery::store::save(&path, &ledger).unwrap();
            guard.delivery_ledger = Ok(Arc::new(crate::delivery::store::load(&path).unwrap()));
            // A restarted core has no old in-memory observation to guess from.
            guard.delivery_observations.clear();
            let payload = serde_json::from_value(json!({
            "panes":[{"pane_id":"moved-child","terminal_id":"terminal-child"}],
            "agents":[
                {"id":"lead","pane_id":"lead","agent":"claude","agent_status":"idle",
                    "lineage_session":crate::engine::tokens::session_digest("lead-native")},
                {"id":"child","pane_id":"moved-child","agent":"codex","agent_status":"working",
                    "lineage_session":crate::engine::tokens::session_digest("child-native")}
            ]}))
            .unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some("scope"), None);
            assert!(!guard.delivery_registrations_gone().contains_key("agent-2"));
        }
        // Started once its file is written: the store's own thread is the
        // file's only writer while it runs.
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let persisted = crate::delivery::store::load(&path).unwrap();
        let child = &persisted.agents[1];
        assert_eq!(child.id, "agent-2");
        assert_eq!(child.pane, "moved-child");
        assert_eq!(child.parent.as_deref(), Some("agent-1"));
        assert_eq!(child.terminal_id.as_deref(), Some("terminal-child"));
        assert!(!child.ended);
        assert_eq!(persisted.watches.len(), 1);
        assert!(persisted.watches[0].target.same_identity(&child.actor));
        assert!(persisted.letters[0].recipient.same_identity(&child.actor));
        assert!(!child.actor.same_identity(&old_child));
        persisted.validate().unwrap();
    }

    #[test]
    fn a_reused_address_or_terminal_does_not_continue_another_session() {
        for (terminal, session, scope) in [
            ("replacement", "child-native", "scope"),
            ("terminal-child", "another-session", "scope"),
            ("terminal-child", "child-native", "another-herdr"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, _, _, _) = fixture(root.path());
            let mut guard = runtime.lock().unwrap();
            let mut ledger = registered_pair(&mut guard);
            ledger.agents[1].terminal_id = Some("terminal-child".into());
            guard.delivery_ledger = Ok(Arc::new(ledger));
            let payload = serde_json::from_value(json!({
                "panes":[{"pane_id":"moved-child","terminal_id":terminal}],
                "agents":[{"id":"child","pane_id":"moved-child","agent":"codex",
                    "agent_status":"working","lineage_session":crate::engine::tokens::session_digest(session)}]
            })).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, Some(scope), None);
            assert!(
                !guard
                    .delivery_registration_rebinds()
                    .contains_key("agent-2")
            );
        }
    }

    #[test]
    fn remote_pane_move_keeps_the_registered_session_its_letters_and_watch() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        {
            let mut guard = runtime.lock().unwrap();
            let mut ledger = registered_pair(&mut guard);
            let child = &mut ledger.agents[1];
            child.actor.device_id = "device".into();
            child.machine = "device".into();
            child.actor.pane_id = "remote:device:pane:child".into();
            child.host_scope = "device".into();
            child.terminal_id = Some("terminal-child".into());
            let actor = child.actor.clone();
            ledger.watches[0].target = actor.clone();
            let lead = ledger.agents[0].actor.clone();
            crate::delivery::mailbox::send(
                &mut ledger,
                &lead,
                &actor,
                "keep-request",
                "continue",
                "request",
                None,
                1,
            )
            .unwrap();
            crate::delivery::store::save(&path, &ledger).unwrap();
            guard.delivery_ledger = Ok(Arc::new(crate::delivery::store::load(&path).unwrap()));
            guard.delivery_observations.clear();
            let payload = serde_json::from_value(json!({
                "panes":[{"pane_id":"moved-child","terminal_id":"terminal-child"}],
                "agents":[{"id":"child","pane_id":"moved-child","agent":"codex","agent_status":"working",
                    "lineage_session":crate::engine::tokens::session_digest("child-native")}]
            })).unwrap();
            // This is the Remote coordinator's actual calling convention.
            guard.observe_delivery_laid("device", &payload, None, None);
            assert!(!guard.delivery_registrations_gone().contains_key("agent-2"));
            // Until the store moves the registration, the watch on it still
            // names the old pane, which a watch tick must not read as gone.
            assert!(guard.delivery_watch_work().iter().all(|work| !work.gone));
        }
        // Started once its file is written: the store's own thread is the
        // file's only writer while it runs.
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let persisted = crate::delivery::store::load(&path).unwrap();
        let child = &persisted.agents[1];
        assert_eq!(child.actor.pane_id, "remote:device:pane:moved-child");
        assert_eq!(child.parent.as_deref(), Some("agent-1"));
        assert!(!child.ended);
        assert!(persisted.watches[0].target.same_identity(&child.actor));
        assert_eq!(persisted.letters.len(), 1);
        assert!(persisted.letters[0].recipient.same_identity(&child.actor));
        persisted.validate().unwrap();
    }

    fn only_lead() -> SessionSnapshotPayload {
        serde_json::from_value(json!({"agents":[
            {"id":"lead","pane_id":"lead","agent":"claude","agent_status":"idle","state_change_seq":1,
             "lineage_session":crate::engine::tokens::session_digest("lead-native")},
        ]}))
        .unwrap()
    }

    /// The engine closing a registered agent's pane ends its registration and the
    /// watches on it in the durable ledger, and frees its name; the agent
    /// whose pane is still open stays registered.
    #[test]
    fn the_engine_closing_a_registered_pane_ends_the_registration_and_its_watches() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        registered_pair(&mut runtime.lock().unwrap());
        runtime.lock().unwrap().observe_delivery_laid(
            crate::node::TEST_NODE,
            &only_lead(),
            Some("scope"),
            None,
        );
        // Any transaction commits the pending ends with it.
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let persisted = crate::delivery::store::load(&path).unwrap();
        let ended = |ledger: &Ledger| {
            ledger
                .agents
                .iter()
                .map(|record| (record.id.clone(), record.ended))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ended(&persisted),
            [("agent-1".to_owned(), false), ("agent-2".to_owned(), true)]
        );
        assert!(persisted.watches.is_empty());
        let guard = runtime.lock().unwrap();
        assert_eq!(*guard.delivery_state().unwrap(), persisted);
        assert!(guard.delivery_registrations_gone().is_empty());
        assert!(crate::coordination::resolve_actor(&persisted, "child").is_none());
        drop(guard);
    }

    /// The lead's pane with an agent, and the child's pane a shell: its
    /// engine restored it after a restart and did not resume the agent.
    fn lead_with_the_child_a_shell() -> SessionSnapshotPayload {
        serde_json::from_value(json!({
            "agents": [
                {"id":"lead","pane_id":"lead","agent":"claude","agent_status":"idle","state_change_seq":1,
                 "lineage_session":crate::engine::tokens::session_digest("lead-native")},
            ],
            "panes": [{"pane_id": "lead"}, {"pane_id": "child"}],
        }))
        .unwrap()
    }

    fn not_resumed(pane: &str, session: &str) -> crate::session_sync::NotResumed {
        crate::session_sync::NotResumed {
            pane_id: pane.into(),
            agent: "codex".into(),
            session: Some(session.into()),
            why: "its resume could not be typed (fixture)".into(),
        }
    }

    /// Issue 653: after a reboot a pane can be a shell with the agent's
    /// registration still live, and nothing ever ended it, so `hide agent show`
    /// read it running. The engine names the agent it did not resume, and the
    /// store ends its registration and the watches on it as a closed pane's
    /// would; the agent whose pane runs one stays registered.
    #[test]
    fn an_agent_a_restore_did_not_resume_ends_its_registration_though_its_pane_stays() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        registered_pair(&mut runtime.lock().unwrap());
        {
            let mut guard = runtime.lock().unwrap();
            let shown = lead_with_the_child_a_shell();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &shown, Some("scope"), None);
            assert!(
                guard.delivery_registrations_gone().is_empty(),
                "both panes are there, so no read lists one gone"
            );
            guard.observe_delivery_laid(
                crate::node::TEST_NODE,
                &restored_as_shell(not_resumed("child", "child-native")),
                Some("scope"),
                None,
            );
            assert_eq!(
                guard
                    .delivery_registrations_gone()
                    .into_iter()
                    .map(|(id, reason)| (id, reason.reason()))
                    .collect::<Vec<_>>(),
                [("agent-2".to_owned(), "agent_not_resumed")]
            );
        }
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        drop(worker);
        let persisted = crate::delivery::store::load(&path).unwrap();
        let ended = |ledger: &Ledger| {
            ledger
                .agents
                .iter()
                .map(|record| (record.id.clone(), record.ended))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ended(&persisted),
            [("agent-1".to_owned(), false), ("agent-2".to_owned(), true)]
        );
        assert!(persisted.watches.is_empty());
        // Said again by the next read, which still names it: nothing is left to end.
        let mut guard = runtime.lock().unwrap();
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &restored_as_shell(not_resumed("child", "child-native")),
            Some("scope"),
            None,
        );
        assert!(guard.delivery_registrations_gone().is_empty());
    }

    /// The lead's pane with its agent, and the child's pane a shell its
    /// engine restored and did not resume an agent in (`left`).
    fn restored_as_shell(left: crate::session_sync::NotResumed) -> SessionSnapshotPayload {
        let mut payload = lead_with_the_child_a_shell();
        for pane in &mut payload.panes {
            if pane.pane_id == left.pane_id {
                pane.no_agent = Some(crate::session_sync::NoAgent::NotResumed(left.clone()));
            }
        }
        payload
    }

    /// A registration on another engine or device is not this read's to
    /// end; one of another conversation than the one the restore did not
    /// resume is not that agent's, and ends as any whose pane is a shell
    /// alone (`agent_exited`); one whose conversation the save did not name
    /// is the pane's.
    #[test]
    fn a_registration_of_another_conversation_or_engine_is_not_ended_by_a_restore() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        registered_pair(&mut guard);
        let left = |session: &str| restored_as_shell(not_resumed("child", session));
        // Another engine of this machine, and another machine, judge their own.
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &left("child-native"),
            Some("another-herdr"),
            None,
        );
        guard.observe_delivery_laid("device", &left("child-native"), None, None);
        assert!(gone_reasons(&guard).is_empty());
        // The pane's registration was made for another conversation.
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &left("another"),
            Some("scope"),
            None,
        );
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_exited")]
        );

        // Nor does a pane that holds another conversation for a Retry keep it;
        // one that holds its own does.
        for (session, ends) in [("another", true), ("child-native", false)] {
            let root = tempfile::tempdir().unwrap();
            let (runtime, _, _, _) = fixture(root.path());
            let mut guard = runtime.lock().unwrap();
            registered_pair(&mut guard);
            let mut held = left(session);
            for pane in &mut held.panes {
                pane.no_agent = pane
                    .no_agent
                    .take()
                    .map(|_| crate::session_sync::NoAgent::Kept(not_resumed("child", session)));
            }
            guard.observe_delivery_laid(crate::node::TEST_NODE, &held, Some("scope"), None);
            assert_eq!(!gone_reasons(&guard).is_empty(), ends, "{session}");
        }

        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        registered_pair(&mut guard);
        // A conversation the save did not name matches the pane's registration.
        let unnamed = crate::session_sync::NotResumed {
            session: None,
            ..not_resumed("child", "")
        };
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &restored_as_shell(unnamed),
            Some("scope"),
            None,
        );
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_not_resumed")]
        );
    }

    /// The lead's pane with its agent, and the child's pane with no agent in
    /// it, as its engine reads it: `runs_no_agent` its shell alone (the
    /// child's program ended there), otherwise its shell holding the
    /// terminal while the child's process may still run under it (a job
    /// the shell stopped).
    fn lead_with_the_child_gone_from_its_pane(runs_no_agent: bool) -> SessionSnapshotPayload {
        let mut payload = lead_with_the_child_a_shell();
        for pane in &mut payload.panes {
            pane.no_agent = (runs_no_agent && pane.pane_id == "child")
                .then_some(crate::session_sync::NoAgent::Exited);
        }
        payload
    }

    fn gone_reasons(runtime: &Runtime) -> Vec<(String, &'static str)> {
        runtime
            .delivery_registrations_gone()
            .into_iter()
            .map(|(id, reason)| (id, reason.reason()))
            .collect()
    }

    /// The operator's report of 2026-12-18: an agent whose program ended in
    /// its pane, cleanly, with a failure or after its resume, left its pane
    /// a shell and its registration running for days, so the Hide Bot thread
    /// that started it stood among 작업 중. The engine reads such a pane as
    /// its shell alone, and once the core saw the agent leave it, the store
    /// ends the registration and the watches on it as a closed pane's; one
    /// an earlier run left there ends on the first read (the next test).
    #[test]
    fn an_agent_whose_program_ended_in_its_pane_ends_its_registration() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        registered_pair(&mut runtime.lock().unwrap());
        {
            let mut guard = runtime.lock().unwrap();
            guard.observe_delivery_laid(
                crate::node::TEST_NODE,
                &lead_with_the_child_gone_from_its_pane(true),
                Some("scope"),
                None,
            );
            assert_eq!(
                gone_reasons(&guard),
                [("agent-2".to_owned(), "agent_exited")]
            );
        }
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        drop(worker);
        let persisted = crate::delivery::store::load(&path).unwrap();
        let ended: Vec<_> = persisted
            .agents
            .iter()
            .map(|record| (record.id.clone(), record.ended))
            .collect();
        assert_eq!(
            ended,
            [("agent-1".to_owned(), false), ("agent-2".to_owned(), true)]
        );
        assert!(persisted.watches.is_empty());
    }

    /// The operator's three registrations of 2026-12-18 (review of #4135):
    /// made by an earlier run, their agents never seen by this one, their
    /// panes shells already. The machine's first read ends them, with
    /// nothing else to do.
    #[test]
    fn a_registration_an_earlier_run_left_in_a_shell_ends_on_the_first_read() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        registered_pair(&mut guard);
        // A new run: no agent observed yet, and its first snapshot asked for.
        guard.delivery_observations.clear();
        guard.delivery_panes.clear();
        guard.begin_delivery_pane_read(crate::node::TEST_NODE);
        guard.observe_delivery_laid(
            crate::node::TEST_NODE,
            &lead_with_the_child_gone_from_its_pane(true),
            Some("scope"),
            None,
        );
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_exited")]
        );
    }

    /// A pane whose shell holds the terminal while the agent may still run
    /// under it (Ctrl+Z), a pane another program holds (a long command the
    /// agent runs, Claude Code's `!` mode), and a pane a sleep record holds
    /// asleep all keep their registration.
    #[test]
    fn an_agent_that_may_still_run_or_sleeps_in_its_pane_keeps_its_registration() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        registered_pair(&mut guard);
        let stopped = lead_with_the_child_gone_from_its_pane(false);
        guard.observe_delivery_laid(crate::node::TEST_NODE, &stopped, Some("scope"), None);
        assert!(gone_reasons(&guard).is_empty(), "a stopped job may run");
        let mut busy = lead_with_the_child_gone_from_its_pane(false);
        for pane in &mut busy.panes {
            pane.foreground_process = (pane.pane_id == "child").then(|| "cargo".to_owned());
        }
        guard.observe_delivery_laid(crate::node::TEST_NODE, &busy, Some("scope"), None);
        assert!(gone_reasons(&guard).is_empty(), "another program holds it");
        guard.snapshot.ui_state.agent_sleep.records.insert(
            "child".into(),
            serde_json::from_value(json!({
                "phase": "sleeping", "kind": "codex", "session_id": "child-native",
                "identity_label": "child", "last_activity": "0", "workspace_label": "Fixture",
                "since_unix_ms": 1_000, "cwd": "/checkouts/fixture",
            }))
            .unwrap(),
        );
        let asleep = lead_with_the_child_gone_from_its_pane(true);
        guard.observe_delivery_laid(crate::node::TEST_NODE, &asleep, Some("scope"), None);
        assert!(gone_reasons(&guard).is_empty(), "its wake resumes it there");
        // Once it wakes no longer, the same read ends it.
        guard.snapshot.ui_state.agent_sleep.records.clear();
        guard.observe_delivery_laid(crate::node::TEST_NODE, &asleep, Some("scope"), None);
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_exited")]
        );
    }

    /// Review of #4135 (S1, S2, O4): a connected device's pane whose agent
    /// sleeps there or has a Reopen on its way, and a registration the store
    /// still has to move, keep their registration while the pane is its
    /// shell alone; the sleep record and the Reopen are kept under the core's
    /// id for the device's pane, not the device's own. Once none holds it,
    /// the same read ends it.
    #[test]
    fn a_device_pane_held_for_its_agent_keeps_its_registration() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let mut ledger = registered_pair(&mut guard);
        let child = &mut ledger.agents[1];
        child.actor.device_id = "device".into();
        child.machine = "device".into();
        child.actor.pane_id = "remote:device:pane:child".into();
        child.host_scope = "device".into();
        let actor = child.actor.clone();
        ledger.watches[0].target = actor.clone();
        guard.delivery_ledger = Ok(Arc::new(ledger));
        guard.snapshot.ui_state.device_registrations = vec![crate::model::DeviceRegistration {
            id: "device".into(),
            label: "Device".into(),
            origin: crate::model::LinkOrigin::Dialed {
                ssh_alias: "device".into(),
                naming: crate::model::DeviceNaming::Named,
            },
            host_consent: None,
        }];
        let read: SessionSnapshotPayload = serde_json::from_value(json!({
            "panes": [{"pane_id": "child"}], "agents": [],
        }))
        .unwrap();
        let mut shell = read.clone();
        shell.panes[0].no_agent = Some(crate::session_sync::NoAgent::Exited);
        let running: SessionSnapshotPayload = serde_json::from_value(json!({
            "panes": [{"pane_id": "child"}],
            "agents": [{"id": "child", "pane_id": "child", "agent": "codex", "agent_status": "working",
                "state_change_seq": 1,
                "lineage_session": crate::engine::tokens::session_digest("child-native")}],
        }))
        .unwrap();
        let key = "remote:device:pane:child";
        // The core sees the device's agent in its pane, then leave it.
        guard.observe_delivery_laid("device", &running, None, None);
        guard.observe_delivery_laid("device", &read, None, None);
        guard.snapshot.ui_state.agent_sleep.records.insert(
            key.into(),
            serde_json::from_value(json!({
                "phase": "sleeping", "kind": "codex", "session_id": "child-native",
                "identity_label": "child", "last_activity": "0", "workspace_label": "Fixture",
                "since_unix_ms": 1_000, "cwd": "/checkouts/fixture",
            }))
            .unwrap(),
        );
        guard.observe_delivery_laid("device", &shell, None, None);
        assert!(gone_reasons(&guard).is_empty(), "asleep on the device");
        guard.snapshot.ui_state.agent_sleep.records.clear();
        guard
            .pane_reopens
            .insert(key.into(), crate::model::PaneReopenSnapshot::Pending);
        guard.observe_delivery_laid("device", &shell, None, None);
        assert!(gone_reasons(&guard).is_empty(), "its Reopen is on its way");
        guard.pane_reopens.clear();
        guard.registration_rebinds.insert(
            "agent-2".into(),
            crate::coordination::Rebind {
                from: actor.clone(),
                to: actor,
                pane: "child".into(),
                terminal_id: None,
                session: None,
            },
        );
        guard.observe_delivery_laid("device", &shell, None, None);
        assert!(gone_reasons(&guard).is_empty(), "the store still moves it");
        guard.registration_rebinds.clear();
        guard.observe_delivery_laid("device", &read, None, None);
        guard.observe_delivery_laid("device", &shell, None, None);
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_exited")]
        );
    }

    /// A device's pane its restore did not resume an agent in ends the
    /// registration once, with the restore's reason, by the same judgement
    /// as this machine's: the device's read names it in the pane, and no
    /// second rule ends the same registration again with another reason.
    #[test]
    fn a_device_pane_a_restore_did_not_resume_ends_its_registration_by_the_one_rule() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let mut ledger = registered_pair(&mut guard);
        let child = &mut ledger.agents[1];
        child.actor.device_id = "device".into();
        child.machine = "device".into();
        child.actor.pane_id = "remote:device:pane:child".into();
        child.host_scope = "device".into();
        ledger.watches[0].target = ledger.agents[1].actor.clone();
        guard.delivery_ledger = Ok(Arc::new(ledger));
        guard.snapshot.ui_state.device_registrations = vec![crate::model::DeviceRegistration {
            id: "device".into(),
            label: "Device".into(),
            origin: crate::model::LinkOrigin::Dialed {
                ssh_alias: "device".into(),
                naming: crate::model::DeviceNaming::Named,
            },
            host_consent: None,
        }];
        // A new run of the device's engine: its first snapshot asked for.
        guard.begin_delivery_pane_read("device");
        let mut read: SessionSnapshotPayload = serde_json::from_value(json!({
            "panes": [{"pane_id": "child"}], "agents": [],
        }))
        .unwrap();
        read.panes[0].no_agent = Some(crate::session_sync::NoAgent::NotResumed(not_resumed(
            "child",
            "child-native",
        )));
        guard.observe_delivery_laid("device", &read, None, None);
        assert_eq!(
            gone_reasons(&guard),
            [("agent-2".to_owned(), "agent_not_resumed")]
        );
    }

    /// Review of #4135 (M2): a read projected before a spawn's agent started,
    /// its pane a fresh shell, and laid after the spawn registered the agent
    /// ends nothing: the core never saw that agent leave the pane, and the
    /// registration is newer than the snapshot.
    #[test]
    fn a_fresh_shell_read_laid_after_its_registration_ends_nothing() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let mut ledger = registered_pair(&mut guard);
        guard.begin_delivery_pane_read(crate::node::TEST_NODE);
        // Registered after the snapshot was asked for, in a pane no read named
        // its agent in: the spawn read the engine's own list.
        // The snapshot's floor is the ledger's next id as it was asked for.
        let newer = format!("agent-{}", ledger.next_id);
        ledger.agents[1].id.clone_from(&newer);
        ledger.agents[1].pane = "fresh".into();
        ledger.agents[1].actor.pane_id = "fresh".into();
        ledger.agents[1].actor.session = crate::engine::tokens::session_digest("fresh-native");
        ledger.watches.clear();
        ledger.next_id += 1;
        guard.delivery_ledger = Ok(Arc::new(ledger));
        let mut read = lead_with_the_child_gone_from_its_pane(false);
        read.panes
            .push(serde_json::from_value(json!({"pane_id": "fresh"})).unwrap());
        read.panes.last_mut().unwrap().no_agent = Some(crate::session_sync::NoAgent::Exited);
        guard.observe_delivery_laid(crate::node::TEST_NODE, &read, Some("scope"), None);
        assert!(
            gone_reasons(&guard).iter().all(|(id, _)| *id != newer),
            "{:?}",
            gone_reasons(&guard)
        );
    }

    /// The same close ends the answer wait of a request the closed pane's agent
    /// held, in the durable ledger, and its sender reads why through `show`.
    #[test]
    fn the_engine_closing_a_pane_ends_the_answer_wait_of_the_requests_it_held() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = fixture(root.path());
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        let (lead, child, request) = {
            let mut guard = runtime.lock().unwrap();
            let mut ledger = registered_pair(&mut guard);
            let lead = ledger.agents[0].actor.clone();
            let child = ledger.agents[1].actor.clone();
            let at = crate::delivery::worker::now();
            let sent = crate::delivery::mailbox::send(
                &mut ledger,
                &lead,
                &child,
                "ask",
                "body",
                "request",
                None,
                at,
            )
            .unwrap();
            crate::delivery::mailbox::apply(
                &mut ledger,
                &child,
                None,
                &crate::delivery::Command::Confirm {
                    ids: vec![sent.id.clone()],
                },
                at,
            )
            .unwrap();
            guard.delivery_ledger = Ok(Arc::new(ledger));
            guard.observe_delivery_laid(crate::node::TEST_NODE, &only_lead(), Some("scope"), None);
            (lead, child, sent.id)
        };
        client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
        // Stopped before its file is read: the store passes on its own too.
        drop(worker);
        let mut persisted = crate::delivery::store::load(&path).unwrap();
        let shown = crate::delivery::mailbox::apply(
            &mut persisted,
            &lead,
            None,
            &crate::delivery::Command::Show { id: request },
            2,
        )
        .unwrap();
        assert_eq!(shown["waiting_answer"], false);
        assert_eq!(shown["answer_wait_ended"], "party_ended");
        assert_eq!(shown["state"], "delivered");
        assert!(!persisted.letters[0].open());
        // The ended agent can no longer be the one who answers it.
        assert!(crate::coordination::resolve_actor(&persisted, &child.name).is_none());
    }

    /// A pane read ends only this engine's registrations it can vouch for:
    /// none made after its snapshot was asked for, none on another engine or
    /// device, and never a Factory's code-owned one, all of whose panes the
    /// snapshot lacks; a registration made before it whose pane it lacks
    /// does end.
    #[test]
    fn a_pane_read_never_ends_a_registration_it_cannot_vouch_for() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, _) = fixture(root.path());
        let mut guard = runtime.lock().unwrap();
        let mut ledger = registered_pair(&mut guard);
        let child = ledger.agents[1].clone();
        let variant = |id: u64, pane: &str| {
            let mut record = child.clone();
            record.id = format!("agent-{id}");
            record.name = Some(format!("{pane}-agent"));
            record.pane = pane.into();
            record.actor.pane_id = pane.into();
            record.parent = None;
            record
        };
        let next = ledger.next_id;
        let mut elsewhere = variant(next, "elsewhere");
        elsewhere.host_scope = "another-herdr".into();
        let mut device = variant(next + 1, "device-pane");
        device.machine = "device".into();
        device.actor.device_id = "device".into();
        device.actor.pane_id = "remote:device:pane:device-pane".into();
        let factory = Actor::hide("fixture", crate::node::TEST_NODE);
        let mut owned = variant(next + 2, &factory.pane_id);
        owned.actor = factory;
        ledger.agents.extend([elsewhere, device, owned]);
        ledger.next_id = next + 3;
        guard.delivery_ledger = Ok(Arc::new(ledger.clone()));
        // A reconnect asks for a fresh snapshot, and an agent registers
        // while it is out.
        guard.begin_delivery_pane_read(crate::node::TEST_NODE);
        let late = variant(ledger.next_id, "late");
        ledger.agents.push(late);
        ledger.next_id += 1;
        guard.delivery_ledger = Ok(Arc::new(ledger));
        // The snapshot lists only the lead.
        guard.observe_delivery_laid(crate::node::TEST_NODE, &only_lead(), Some("scope"), None);
        assert_eq!(
            guard
                .delivery_registrations_gone()
                .into_iter()
                .map(|(id, reason)| (id, reason.reason()))
                .collect::<Vec<_>>(),
            [("agent-2".to_owned(), "pane_absent")]
        );
    }

    /// The recipient idle for good, the way an update finds it: a native
    /// session, nothing waiting, no change of status for long.
    fn idle_recipient() -> SessionSnapshotPayload {
        serde_json::from_value(json!({"agents":[
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"idle","state_change_seq":2,
             "lineage_session":"recipient-session"},
        ]}))
        .unwrap()
    }

    /// A runtime whose first look at the recipient is `payload`, with the
    /// composer store at `path` installed before it, as a daemon starts.
    fn started_with_store(
        root: &std::path::Path,
        path: &std::path::Path,
        payload: &SessionSnapshotPayload,
    ) -> Arc<Mutex<Runtime>> {
        let (runtime, _, _, _) = fixture(root);
        {
            let mut guard = runtime.lock().unwrap();
            guard.delivery_observations.clear();
            let store = crate::composer_store::ComposerStore::new(path.to_owned());
            let marks = store.restore(unix_milliseconds());
            guard.install_composer_store(store, marks);
            guard.observe_delivery_laid(crate::node::TEST_NODE, payload, None, None);
        }
        runtime
    }

    /// The doorbell's verdict for the recipient, `ago` milliseconds after the
    /// pane last changed, with the session read saying nothing waits.
    fn verdict_for_recipient(
        runtime: &Arc<Mutex<Runtime>>,
    ) -> Result<(), crate::delivery::doorbell::Hold> {
        let mut guard = runtime.lock().unwrap();
        let observation = guard.delivery_observations.get_mut("recipient").unwrap();
        read_nothing_waits(observation);
        observation.status_changed_at_unix_ms = 0;
        let observation = observation.clone();
        crate::delivery::doorbell::judge(&observation, WAITED, unix_milliseconds() + 600_000)
    }

    #[test]
    fn a_draft_the_last_run_held_is_held_by_the_next_and_a_submission_releases_it() {
        use crate::delivery::doorbell::Hold;
        let root = tempfile::tempdir().unwrap();
        let marks = root.path().join("composer-marks.json");
        // The first run: the operator types into an idle pane.
        {
            let runtime = started_with_store(&root.path().join("one"), &marks, &idle_recipient());
            {
                let mut guard = runtime.lock().unwrap();
                let observation = guard.delivery_observations.get_mut("recipient").unwrap();
                observation.last_input_at_unix_ms = 0;
                observation.last_submit_at_unix_ms = 0;
                observation.turn_started(0);
                guard.note_delivery_key_at("recipient", unix_milliseconds());
            }
            assert_eq!(verdict_for_recipient(&runtime), Err(Hold::Draft));
        }
        // The app is replaced: a new runtime sees the pane for the first time.
        let runtime = started_with_store(&root.path().join("two"), &marks, &idle_recipient());
        assert_eq!(
            verdict_for_recipient(&runtime),
            Err(Hold::Draft),
            "the restarted daemon still knows the composer holds a draft"
        );
        // The prompt hook of the pane's own session ends it, and the file
        // stops naming the pane.
        runtime.lock().unwrap().note_prompt_submitted("recipient");
        assert_eq!(verdict_for_recipient(&runtime), Ok(()));
        drop(runtime);
        let restarted = started_with_store(&root.path().join("three"), &marks, &idle_recipient());
        assert_eq!(
            verdict_for_recipient(&restarted),
            Ok(()),
            "a pane that was submitted is not held again"
        );
    }

    #[test]
    fn a_pane_the_last_run_knew_no_draft_in_is_not_held_after_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let marks = root.path().join("composer-marks.json");
        let runtime = started_with_store(&root.path().join("one"), &marks, &idle_recipient());
        assert_eq!(verdict_for_recipient(&runtime), Ok(()));
        assert!(!marks.exists(), "nothing to remember, nothing written");
    }

    #[test]
    fn a_pane_that_is_working_when_the_daemon_returns_drops_the_kept_draft() {
        let root = tempfile::tempdir().unwrap();
        let marks = root.path().join("composer-marks.json");
        {
            let runtime = started_with_store(&root.path().join("one"), &marks, &idle_recipient());
            let mut guard = runtime.lock().unwrap();
            let observation = guard.delivery_observations.get_mut("recipient").unwrap();
            observation.last_input_at_unix_ms = 0;
            observation.last_submit_at_unix_ms = 0;
            observation.turn_started(0);
            guard.note_delivery_key_at("recipient", unix_milliseconds());
        }
        let working: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
            {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":3,
             "lineage_session":"recipient-session"},
        ]}))
        .unwrap();
        let runtime = started_with_store(&root.path().join("two"), &marks, &working);
        // The turn that started while the daemon was away took the draft.
        runtime.lock().unwrap().observe_delivery_laid(
            crate::node::TEST_NODE,
            &idle_recipient(),
            None,
            None,
        );
        assert_eq!(verdict_for_recipient(&runtime), Ok(()));
    }

    /// Letters stand on the state folder's durable files on every system:
    /// the core opens its ledger from a real folder, two agents register,
    /// one sends and the other finds the letter in its inbox, and the ledger
    /// read back from disk holds both agents and the letter. The Windows
    /// check runs it, where the ledger once refused to open (`Unsupported`).
    #[test]
    fn agents_register_and_a_letter_reaches_the_inbox_through_the_saved_ledger() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, sender, _, path) = fixture(root.path());
        assert!(runtime.lock().unwrap().delivery_ledger.is_ok());
        let native = |pane: &str, session: &str| {
            json!({"pane_id":pane,"workspace_id":"workspace","tab_id":"tab",
                "terminal_id":format!("terminal-{pane}"),"revision":1,"focused":false,
                "agent_status":"working","agent":"codex",
                "agent_session":{"source":"herdr:codex","agent":"codex","kind":"id","value":session}})
        };
        let fake = crate::engine::fake::FakeEngine::start(move |method, _| {
            assert_eq!(method, "session");
            crate::engine::fake::reply(crate::engine::fake::session(json!({"agents":[
                native("sender", "writer-session"), native("recipient", "reader-session")]})))
        });
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        {
            let mut guard = runtime.lock().unwrap();
            guard.install_delivery_client(client);
            set_live(&mut guard, Some(&fake));
            let payload: SessionSnapshotPayload = serde_json::from_value(json!({"agents":[
                {"id":"sender","pane_id":"sender","agent":"codex","agent_status":"working","state_change_seq":1,
                    "lineage_session":crate::engine::tokens::session_digest("writer-session")},
                {"id":"recipient","pane_id":"recipient","agent":"codex","agent_status":"working","state_change_seq":1,
                    "lineage_session":crate::engine::tokens::session_digest("reader-session")},
            ]})).unwrap();
            guard.observe_delivery_laid(crate::node::TEST_NODE, &payload, None, None);
        }
        let context = authority(&sender).context;
        let run = |pane: &str, command: Command| {
            let prepared = runtime.lock().unwrap().prepare_delivery(
                crate::node::TEST_NODE,
                pane,
                &context,
                None,
                command,
            )?;
            prepared.run(Duration::from_secs(5))
        };
        let scope = fake.scope().to_str().unwrap().to_owned();
        for (pane, name, session) in [
            ("sender", "writer", "writer-session"),
            ("recipient", "reader", "reader-session"),
        ] {
            let registered = run(
                pane,
                Command::Agents {
                    command: crate::coordination::Command::Register {
                        check: false,
                        machine: None,
                        host_scope: scope.clone(),
                        session: session.into(),
                        instance: format!("terminal-{pane}"),
                        name: name.into(),
                        pane: pane.into(),
                        parent: None,
                        project: None,
                    },
                },
            )
            .unwrap();
            assert_eq!(registered["pane"], pane);
        }

        let letter = run(
            "sender",
            Command::Send {
                target: "reader".into(),
                intent: "durable-letter".into(),
                body: "read me after a restart".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
        )
        .unwrap();
        let inbox = run("recipient", Command::Inbox { bundle: true }).unwrap();
        let letters = &inbox["letters"];
        assert_eq!(letters.as_array().map(Vec::len), Some(1), "{inbox}");
        assert_eq!(letters[0]["id"], letter["id"]);
        assert_eq!(letters[0]["body"], "read me after a restart");
        drop(worker);

        let mut saved = crate::delivery::ledger::recover(&path).unwrap();
        let mut names: Vec<_> = saved
            .agents
            .iter()
            .filter_map(|agent| agent.name.clone())
            .collect();
        names.sort();
        assert_eq!(names, ["reader", "writer"]);
        assert_eq!(saved.letters.len(), 1);
        assert_eq!(saved.letters[0].body, "read me after a restart");

        // The ledger of an earlier version could already name the sender Hide.
        let legacy = saved
            .agents
            .iter_mut()
            .find(|agent| agent.pane == "sender")
            .unwrap();
        legacy.name = Some("Hide".into());
        legacy.actor.name = "Hide".into();
        let sender_id = legacy.id.clone();
        {
            let mut guard = runtime.lock().unwrap();
            guard
                .delivery_observations
                .get_mut("sender")
                .unwrap()
                .actor
                .name = "Hide".into();
            crate::delivery::store::save(&path, &saved).unwrap();
            guard.delivery_ledger = Ok(Arc::new(saved));
        }
        let (worker, client) = Worker::store(
            Arc::downgrade(&runtime),
            ChangeNotifier::noop(),
            path.clone(),
        )
        .unwrap();
        runtime.lock().unwrap().install_delivery_client(client);
        let letter = run(
            "sender",
            Command::Send {
                target: "reader".into(),
                intent: "legacy-sender-letter".into(),
                body: "mail from the earlier registration".into(),
                kind: "request".into(),
                now: false,
                force: false,
            },
        )
        .unwrap();
        let inbox = run("recipient", Command::Inbox { bundle: true }).unwrap();
        assert!(
            inbox["letters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["id"] == letter["id"])
        );
        drop(worker);
        let saved = crate::delivery::ledger::recover(&path).unwrap();
        let letter = saved
            .letters
            .iter()
            .find(|item| Some(item.id.as_str()) == letter["id"].as_str())
            .unwrap();
        assert_eq!(letter.from.as_deref(), Some(sender_id.as_str()));
        assert_eq!(letter.sender.name, sender_id);
    }

    /// A registered device `id`, reached over SSH, with no helper consent.
    fn register_device(runtime: &mut Runtime, id: &str) {
        runtime
            .snapshot
            .ui_state
            .device_registrations
            .push(crate::model::DeviceRegistration {
                id: id.to_owned(),
                label: id.to_owned(),
                origin: crate::model::LinkOrigin::Dialed {
                    ssh_alias: id.to_owned(),
                    naming: crate::model::DeviceNaming::Named,
                },
                host_consent: None,
            });
    }

    /// The hook diagnosis of a machine whose Claude Code is `version`.
    pub(crate) fn claude_at(version: &str) -> hide_agent_hooks::Diagnosis {
        use hide_agent_hooks::{
            AgentRuntime, Diagnosis, HOOK_ENTRY_VERSION, HookStatus, MemoryCompatibility,
            RuntimeDiagnosis,
        };
        Diagnosis {
            runtimes: vec![RuntimeDiagnosis {
                runtime: AgentRuntime::ClaudeCode,
                label: "Claude Code".into(),
                path: String::new(),
                status: HookStatus::Installed {
                    version: HOOK_ENTRY_VERSION,
                },
                current_version: HOOK_ENTRY_VERSION,
                memory_compatibility: MemoryCompatibility::Supported {
                    version: version.into(),
                },
            }],
            last_report_failure: None,
            versions: Default::default(),
            records_error: None,
        }
    }

    /// This machine's Claude Code at `version`, whose composer check passed:
    /// Hide reads its panes' terminal input (`Runtime::composer_trusted`).
    pub(crate) fn trust_claude(runtime: &mut Runtime, version: &str) {
        runtime.hook_diagnosis = Some(claude_at(version));
        let agent = hide_agent_adapter::adapter("claude").unwrap().id;
        runtime.record_composer_check(agent, version, None, unix_milliseconds());
    }

    /// A Claude Code pane on `device` whose composer may hold a draft: a key
    /// came after its last submission, long enough ago for the input to be
    /// quiet, and the engine reports it at rest.
    fn draft_on_device(runtime: &mut Runtime, device: &str) -> Actor {
        let mut observation = observed(runtime, "recipient");
        observation.actor.device_id = device.to_owned();
        observation.actor.pane_id = format!("remote:{device}:pane:p1");
        observation.actor.kind = "claude".into();
        observation.status = "idle".into();
        observation.state_change_seq = Some(2);
        observation.status_changed_at_unix_ms = 0;
        observation.last_input_at_unix_ms = 1;
        observation.last_submit_at_unix_ms = 0;
        observation.turn_started(0);
        observation.released_input_at_unix_ms = 0;
        assert!(observation.unsent_draft());
        let actor = observation.actor.clone();
        runtime
            .delivery_observations
            .insert(actor.pane_id.clone(), observation);
        actor
    }

    /// Pi and omp have no hook runtime: the version their draft is read by is
    /// the one the diagnosis carries beside the runtimes', and like any other
    /// it is read by once its check passed.
    #[test]
    fn a_draft_in_pi_is_read_by_the_version_the_diagnosis_carries_for_it() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, ..) = fixture(root.path());
        let mut runtime = runtime.lock().unwrap();
        register_device(&mut runtime, "mini");
        let actor = draft_on_device(&mut runtime, "mini");
        let actor = {
            let pane = runtime
                .delivery_observations
                .get_mut(&actor.pane_id)
                .unwrap();
            pane.actor.kind = "pi".into();
            pane.actor.clone()
        };
        let now = unix_milliseconds();
        let due = |runtime: &Runtime| {
            runtime
                .composer_release_due(&actor, now)
                .map(|(_, read)| read.map(|read| read.version))
        };
        assert!(runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.319")));
        assert_eq!(due(&runtime), Some(Err("version_unknown")));
        let diagnosis = hide_agent_hooks::Diagnosis {
            versions: [("pi".to_owned(), "1.9.1".to_owned())].into(),
            ..claude_at("2.1.319")
        };
        assert!(runtime.ingest_device_hook_diagnosis("mini", diagnosis));
        assert_eq!(due(&runtime), Some(Err("version_unchecked")));
        runtime.record_composer_check("pi", "1.9.1", None, now);
        assert_eq!(due(&runtime), Some(Ok("1.9.1".to_owned())));
    }

    /// A read lets a held draft go only where the agent's pickers were seen
    /// not to read as its empty prompt, whatever version its machine answers.
    #[test]
    fn a_draft_is_let_go_by_a_read_only_where_the_agents_pickers_were_measured() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, ..) = fixture(root.path());
        let mut runtime = runtime.lock().unwrap();
        register_device(&mut runtime, "mini");
        let actor = draft_on_device(&mut runtime, "mini");
        let now = unix_milliseconds();
        let version = "9.9.9".to_owned();
        let diagnosis = hide_agent_hooks::Diagnosis {
            versions: hide_agent_adapter::ADAPTERS
                .iter()
                .map(|row| (row.id.to_owned(), version.clone()))
                .collect(),
            ..claude_at("2.1.319")
        };
        assert!(runtime.ingest_device_hook_diagnosis("mini", diagnosis));
        let mut held = Vec::new();
        for row in hide_agent_adapter::ADAPTERS {
            if row.bell.is_none() {
                continue;
            }
            runtime.record_composer_check(row.id, &version, None, now);
            let pane = runtime
                .delivery_observations
                .get_mut(&actor.pane_id)
                .unwrap();
            pane.actor.kind = row.id.into();
            let actor = pane.actor.clone();
            match runtime.composer_release_due(&actor, now) {
                Some((_, Ok(read))) => assert_eq!(read.version, version, "{}", row.id),
                Some((_, Err(reason))) => {
                    assert_eq!(reason, "pickers_unmeasured", "{}", row.id);
                    held.push(row.id);
                }
                None => panic!("{}: no draft due", row.id),
            }
        }
        assert_eq!(held, ["antigravity", "grok"]);
    }

    /// A pane on a device is read by the agent version its own machine
    /// reported, the hook diagnosis the device's coordinator reads there
    /// (`ingest_device_hook_diagnosis`): never this machine's, and never
    /// another device's. Without a version the draft such a pane may hold is
    /// never read, so a letter for it waits out its 60 minutes
    /// (docs/delivery.md, Catching an agent's screen change), for a letter
    /// and for a send's read of the terminal's input alike.
    #[test]
    fn a_device_pane_is_read_by_the_version_its_own_machine_reported() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, ..) = fixture(root.path());
        let mut runtime = runtime.lock().unwrap();
        register_device(&mut runtime, "mini");
        register_device(&mut runtime, "box");
        let actor = draft_on_device(&mut runtime, "mini");
        let now = unix_milliseconds();
        let due = |runtime: &Runtime| {
            runtime
                .composer_release_due(&actor, now)
                .map(|(_, read)| read.map(|read| read.version))
        };

        assert_eq!(due(&runtime), Some(Err("version_unknown")));
        // This machine's Claude Code says nothing about the device's.
        runtime.hook_diagnosis = Some(claude_at("9.9.9"));
        assert_eq!(due(&runtime), Some(Err("version_unknown")));
        // Nor does another device's.
        assert!(runtime.ingest_device_hook_diagnosis("box", claude_at("1.0.0")));
        assert_eq!(due(&runtime), Some(Err("version_unknown")));

        // The device's own: known, then checked on a screen that read empty.
        assert!(runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.319")));
        assert_eq!(due(&runtime), Some(Err("version_unchecked")));
        // A send to the device's pane reads its terminal input first only
        // from here on, by the same answer (words-back).
        assert_eq!(
            runtime.composer_trusted(&actor.pane_id),
            Err("version_unchecked")
        );
        let agent = hide_agent_adapter::adapter("claude").unwrap().id;
        runtime.record_composer_check(agent, "2.1.319", None, now);
        assert_eq!(due(&runtime), Some(Ok("2.1.319".to_owned())));
        assert_eq!(
            runtime.composer_trusted(&actor.pane_id),
            Ok("claude".to_owned())
        );

        // The same answer read again is no change, and an update is a new
        // version to check.
        assert!(!runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.319")));
        assert!(runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.320")));
        assert_eq!(due(&runtime), Some(Err("version_unchecked")));
        assert_eq!(
            runtime.composer_trusted(&actor.pane_id),
            Err("version_unchecked")
        );
    }

    /// What a device reported is kept only for a registered device and goes
    /// with it, so an answer that lands after the device was removed leaves
    /// nothing behind and the table is bounded by the device list.
    #[test]
    fn a_device_s_agent_versions_go_with_the_device() {
        let root = tempfile::tempdir().unwrap();
        let (runtime, ..) = fixture(root.path());
        let mut runtime = runtime.lock().unwrap();
        register_device(&mut runtime, "mini");

        assert!(!runtime.ingest_device_hook_diagnosis("ghost", claude_at("2.1.319")));
        assert!(runtime.device_hook_diagnoses.is_empty());

        assert!(runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.319")));
        assert_eq!(runtime.device_hook_diagnoses.len(), 1);
        runtime.forget_device_host("mini", super::super::devices::Retiring::Removed);
        assert!(runtime.device_hook_diagnoses.is_empty());
        runtime
            .snapshot
            .ui_state
            .device_registrations
            .retain(|device| device.id != "mini");
        assert!(!runtime.ingest_device_hook_diagnosis("mini", claude_at("2.1.319")));
        assert!(runtime.device_hook_diagnoses.is_empty());
    }
}
