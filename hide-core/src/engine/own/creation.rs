//! One admitted creation through durable reserve, start and cancellation.
//! The same bounded intent retains its request and placement while an answer
//! is unknown, without holding a start admission slot past the start worker.
//! Resolution is caller driven, never a retry timer.

use std::ops::Deref;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};

use hide_node_link::holders::{HolderRequest, HolderReservation, HolderStart, PaneHolders};

use super::{EngineError, OwnEngine, Shared, holder_error, starts};
use crate::engine::Placement;

/// Stored in `Shared::pending` while a creation is in flight or unresolved.
/// Never owns a [`starts::Turn`], so an unresolved pane holds back only its
/// own pane (with-hide/hide#3646) and never leaks a start slot (#4197).
pub(super) type Pending = Arc<Intent>;

/// An admitted creation carrying its active [`starts::Turn`]. Dropping the
/// ticket when the start worker returns releases the start slot whatever the
/// outcome, while `Pending` may stay in `Shared::pending` if unresolved.
pub(super) struct Ticket {
    intent: Arc<Intent>,
    _turn: starts::Turn,
}

impl Deref for Ticket {
    type Target = Intent;

    fn deref(&self) -> &Self::Target {
        &self.intent
    }
}

pub(super) struct Intent {
    pub start: HolderStart,
    request: HolderRequest,
    state: Mutex<State>,
    placement_done: Condvar,
    retiring: AtomicBool,
    reserved: OnceLock<HolderReservation>,
    placements: Vec<Arc<dyn Placement>>,
    parent: Option<String>,
    unresolved: Mutex<Unresolved>,
    resolving: AtomicBool,
}

/// Why an intent's outcome is unknown, `None` while every answer it had was
/// definite, and the reason last logged for it. It stays unknown until the
/// intent is retired.
#[derive(Default)]
struct Unresolved {
    why: Option<String>,
    logged: Option<String>,
}

/// This intent alone owns placement callbacks. No mutex is held while they
/// run, and cancellation waits for their actual completion before withdrawal.
/// Publication takes this lock before the topology lock; closers release
/// topology before claiming cancellation here.
#[derive(Default)]
struct State {
    submission_closed: bool,
    drawn: bool,
    accepted: bool,
    canceled: bool,
    cancellation_confirmed: bool,
    placement: PlacementState,
}

#[derive(Default)]
enum PlacementState {
    #[default]
    Pending,
    Running,
    Ready(usize),
    Withdrawing,
    Withdrawn,
}

impl Intent {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn unresolve(&self, why: &dyn std::fmt::Display) {
        self.unresolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .why = Some(why.to_string());
    }

    fn unresolved(&self) -> Option<String> {
        self.unresolved
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .why
            .clone()
    }

    /// Logs why this intent is still unresolved, once per reason: a leftover
    /// that lives for hours is tried again at every create and close.
    fn log_unresolved(&self) {
        let why = {
            let mut unresolved = self
                .unresolved
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let Unresolved { why, logged } = &mut *unresolved;
            if why == logged {
                return;
            }
            logged.clone_from(why);
            why.clone()
        };
        crate::diagnostic!(serde_json::json!({
            "component": "own_engine",
            "kind": "engine.creation_unresolved",
            "pane_id": self.start.pane,
            "message": why,
        }));
    }

    fn submit(&self) -> Result<(), EngineError> {
        if self.state().submission_closed {
            Err(EngineError::Unanswered(
                "the pane request has closed submission".to_owned(),
            ))
        } else {
            Ok(())
        }
    }

    fn cancelled(&self) -> EngineError {
        super::refused(
            "pane_creation_cancelled",
            format!(
                "pane {} was cancelled while being reserved",
                self.start.pane
            ),
        )
    }

    fn place(&self) -> Result<(), EngineError> {
        {
            let mut state = self.state();
            if state.canceled || state.submission_closed {
                return Err(self.cancelled());
            }
            state.placement = PlacementState::Running;
        }
        let mut placed = 0;
        let result = self.placements.iter().try_for_each(|placement| {
            self.check_open()?;
            placement.place(&self.start.pane)?;
            placed += 1;
            Ok(())
        });
        self.state().placement = PlacementState::Ready(placed);
        self.placement_done.notify_all();
        result.and_then(|()| self.check_open())
    }

    fn withdraw(&self) -> Result<(), EngineError> {
        let placed = {
            let state = self.state();
            let (mut state, _) = self
                .placement_done
                .wait_timeout_while(state, hide_kit::panes::START_LIMIT, |state| {
                    matches!(
                        state.placement,
                        PlacementState::Running | PlacementState::Withdrawing
                    )
                })
                .unwrap_or_else(PoisonError::into_inner);
            match state.placement {
                PlacementState::Ready(placed) => {
                    state.placement = PlacementState::Withdrawing;
                    placed
                }
                PlacementState::Pending | PlacementState::Withdrawn => {
                    state.placement = PlacementState::Withdrawn;
                    return Ok(());
                }
                PlacementState::Running | PlacementState::Withdrawing => {
                    let error = EngineError::Unanswered(
                        "the pane placement has not finished its cleanup".to_owned(),
                    );
                    self.unresolve(&error);
                    return Err(error);
                }
            }
        };
        for placement in &self.placements[..placed] {
            placement.withdraw(&self.start.pane);
        }
        self.state().placement = PlacementState::Withdrawn;
        self.placement_done.notify_all();
        Ok(())
    }

    /// Selection and the cancellation claim are one transition, not a read
    /// of drawn followed later by an unconditional cancellation.
    fn claim_cancel(&self, only_unpublished: bool) -> bool {
        let mut state = self.state();
        if only_unpublished && state.drawn {
            return false;
        }
        state.canceled = true;
        true
    }

    pub fn check_open(&self) -> Result<(), EngineError> {
        if self.state().canceled {
            Err(self.cancelled())
        } else {
            Ok(())
        }
    }

    pub fn accepted(&self) -> bool {
        self.state().accepted
    }

    pub fn publish<R>(
        &self,
        accepted: bool,
        add: impl FnOnce() -> Result<R, EngineError>,
    ) -> Result<R, EngineError> {
        let mut state = self.state();
        if state.canceled || state.submission_closed {
            return Err(self.cancelled());
        }
        let result = add()?;
        state.drawn = true;
        state.accepted = accepted;
        Ok(result)
    }
}

fn finish(shared: &Weak<Shared>, pane: &str) {
    if let Some(shared) = shared.upgrade() {
        let removed = shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(pane);
        drop(removed);
    }
}

pub(super) fn retire(
    holders: &dyn PaneHolders,
    ticket: &Intent,
    shared: &Weak<Shared>,
) -> Result<(), EngineError> {
    // Requests already admitted locally may still reach the node, but its
    // matching retire transition refuses them before storage work. Actual
    // node guards keep the slot until their final mutation and cleanup.
    ticket.state().submission_closed = true;
    ticket.retiring.store(true, Ordering::Release);
    match holders.retire(ticket.request) {
        Ok(()) => {
            finish(shared, &ticket.start.pane);
            Ok(())
        }
        Err(error) => {
            let error = EngineError::Unanswered(format!(
                "the pane request retirement is unresolved: {error:?}"
            ));
            ticket.unresolve(&error);
            Err(error)
        }
    }
}

fn cancel(holders: &dyn PaneHolders, ticket: &Intent) -> Result<(), EngineError> {
    ticket.claim_cancel(false);
    if ticket.state().cancellation_confirmed {
        return ticket.withdraw();
    }
    ticket.submit()?;
    let result = holders.cancel(
        &ticket.start.intent().map_err(holder_error)?,
        ticket.request,
    );
    let mut state = ticket.state();
    // Another cancellation may have confirmed and retired while this call
    // was at the node. Its confirmed decision remains authoritative.
    if !state.cancellation_confirmed {
        result.map_err(holder_error)?;
        state.cancellation_confirmed = true;
    }
    drop(state);
    ticket.withdraw()
}

pub(super) fn run(
    ticket: Ticket,
    holders: &dyn PaneHolders,
    shared: &Weak<Shared>,
) -> Result<(), EngineError> {
    let Some(reserved) = ticket.reserved.get().copied() else {
        let error = EngineError::Unanswered("the reservation has not answered".to_owned());
        ticket.unresolve(&error);
        return Err(error);
    };
    let result = ticket
        .check_open()
        .and_then(|()| ticket.submit())
        .and_then(|()| {
            holders
                .start_reserved(&ticket.start, reserved, ticket.request)
                .map_err(holder_error)
        });
    if let Err(error) = &result
        && error.reply_unknown()
    {
        ticket.unresolve(error);
        if ticket.state().drawn {
            ticket.log_unresolved();
        }
        return result;
    }
    let Err(failed) = result else {
        return retire(holders, &ticket, shared);
    };
    // No holder runs, whatever becomes of the record: a cancel that did not
    // land (another program holds the record's file) or a retirement that did
    // not answer is tried again as an unpublished creation's is
    // ([`OwnEngine::resolve_unpublished`]), and the caller hears why the
    // holder did not start rather than an unknown outcome.
    let settled = if ticket.accepted() {
        Ok(())
    } else {
        cancel(holders, &ticket)
    };
    match settled {
        // One that does not answer is kept as unresolved by the call itself.
        Ok(()) => drop(retire(holders, &ticket, shared)),
        Err(error) => {
            ticket.unresolve(&error);
            ticket.state().drawn = false;
            // The placement names a pane that never ran.
            drop(ticket.withdraw());
            ticket.log_unresolved();
        }
    }
    Err(failed)
}

impl OwnEngine<'_> {
    pub(super) fn reserve_start(
        &self,
        start: HolderStart,
        previous: Option<u64>,
        place: bool,
        parent: Option<&str>,
    ) -> Result<Ticket, EngineError> {
        let ticket = self.admit_start(start, place, parent)?;
        self.reserve_admitted(ticket, previous)
    }

    pub(super) fn admit_start(
        &self,
        start: HolderStart,
        place: bool,
        parent: Option<&str>,
    ) -> Result<Ticket, EngineError> {
        let mut turn = self.shared.starts.reserve()?;
        turn.enter()?;
        let mut pending = self
            .shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if pending.contains_key(&start.pane) {
            return Err(EngineError::Unanswered(format!(
                "pane {} still has its earlier request",
                start.pane
            )));
        }
        // request() only issues a local number; it never sends or blocks.
        let request = self.shared.holders.request().map_err(holder_error)?;
        let intent = Arc::new(Intent {
            start,
            request,
            state: Mutex::default(),
            placement_done: Condvar::new(),
            retiring: AtomicBool::new(false),
            reserved: OnceLock::new(),
            placements: if place {
                self.gates
                    .iter()
                    .filter_map(|gate| gate.placement.clone())
                    .collect()
            } else {
                Vec::new()
            },
            parent: parent.map(str::to_owned),
            unresolved: Mutex::default(),
            resolving: AtomicBool::new(false),
        });
        pending.insert(intent.start.pane.clone(), Arc::clone(&intent));
        drop(pending);
        Ok(Ticket {
            intent,
            _turn: turn,
        })
    }

    pub(super) fn reserve_admitted(
        &self,
        ticket: Ticket,
        previous: Option<u64>,
    ) -> Result<Ticket, EngineError> {
        if let Err(error) = ticket.place() {
            ticket.withdraw()?;
            retire(
                &*self.shared.holders,
                &ticket,
                &Arc::downgrade(&self.shared),
            )?;
            return Err(error);
        }
        ticket.submit()?;
        match self
            .shared
            .holders
            .reserve(&ticket.start, previous, ticket.request)
            .map_err(holder_error)
        {
            Ok(reserved) => {
                let _ = ticket.reserved.set(reserved);
                Ok(ticket)
            }
            Err(error) => {
                if error.reply_unknown() {
                    ticket.unresolve(&error);
                } else {
                    ticket.withdraw()?;
                    retire(
                        &*self.shared.holders,
                        &ticket,
                        &Arc::downgrade(&self.shared),
                    )?;
                }
                Err(error)
            }
        }
    }

    pub(super) fn cancel_start(&self, ticket: Ticket) -> Result<(), EngineError> {
        self.cancel_intent(&ticket.intent)
    }

    fn cancel_intent(&self, intent: &Intent) -> Result<(), EngineError> {
        match cancel(&*self.shared.holders, intent) {
            Ok(()) => retire(&*self.shared.holders, intent, &Arc::downgrade(&self.shared)),
            Err(error) => {
                let error = EngineError::Unanswered(format!(
                    "the pane cancellation is unresolved: {error}"
                ));
                intent.unresolve(&error);
                Err(error)
            }
        }
    }

    /// Tries once more each creation whose outcome is unknown and that no
    /// layout shows, or whose retirement is under way, before a create or a
    /// close: resolution is caller driven, never a retry timer. One that
    /// stays unresolved holds back only what involves its own pane, where
    /// that already waits: a second start of its id ([`Self::admit_start`]),
    /// a close of its parent or its whole workspace
    /// ([`Self::cancel_unpublished_for`]) and a close of its pane
    /// ([`Self::release_closed`]); every other create and close goes on
    /// (with-hide/hide#3615, where one such cancel held back every one).
    /// Entries stay in the registry through a cancellation, so concurrent
    /// callers cannot mistake an in-flight resolution for absence.
    pub(super) fn resolve_unpublished(&self) {
        let pending: Vec<_> = self
            .shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .cloned()
            .collect();
        for intent in pending {
            if intent.unresolved().is_none()
                || (!intent.retiring.load(Ordering::Acquire) && intent.state().drawn)
            {
                continue;
            }
            // Another caller is resolving it now.
            if intent.resolving.swap(true, Ordering::AcqRel) {
                continue;
            }
            let result = if intent.retiring.load(Ordering::Acquire) {
                retire(
                    &*self.shared.holders,
                    &intent,
                    &Arc::downgrade(&self.shared),
                )
            } else {
                self.cancel_intent(&intent)
            };
            intent.resolving.store(false, Ordering::Release);
            if result.is_err() {
                intent.log_unresolved();
            }
        }
    }

    /// Closing a parent includes creations not yet published in its layout.
    /// A cancel that reaches the node before such a creation's reserve fences
    /// its request number in the connection's request state, so that reserve
    /// writes nothing when it arrives (`pane_request_cancelled`).
    pub(super) fn cancel_unpublished_for(&self, panes: &[String]) -> Result<(), EngineError> {
        let closing: Vec<String> = {
            let topology = self.topology();
            panes
                .iter()
                .filter_map(|pane| {
                    topology
                        .pane_place(pane)
                        .ok()
                        .map(|(workspace, _)| workspace)
                })
                .filter(|workspace| {
                    topology
                        .workspace_panes(workspace)
                        .is_ok_and(|held| held.iter().all(|pane| panes.contains(pane)))
                })
                .collect()
        };
        let pending: Vec<_> = self
            .shared
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .filter(|entry| {
                entry
                    .parent
                    .as_ref()
                    .is_some_and(|parent| panes.contains(parent))
                    || entry
                        .start
                        .pane
                        .split_once(':')
                        .is_some_and(|(workspace, _)| closing.iter().any(|id| id == workspace))
            })
            .cloned()
            .collect();
        for intent in pending {
            if intent.claim_cancel(true) {
                self.cancel_intent(&intent)?;
            }
        }
        Ok(())
    }

    pub(super) fn release_closed(&self, panes: &[String]) -> Result<(), EngineError> {
        let released: Vec<_> = {
            let pending = self
                .shared
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            panes
                .iter()
                .filter_map(|pane| pending.get(pane).cloned())
                .collect()
        };
        for ticket in released {
            let accepted = {
                let mut state = ticket.state();
                state.canceled = true;
                state.cancellation_confirmed = true;
                state.accepted
            };
            if !accepted {
                ticket.withdraw()?;
            }
            retire(
                &*self.shared.holders,
                &ticket,
                &Arc::downgrade(&self.shared),
            )?;
        }
        Ok(())
    }
}
