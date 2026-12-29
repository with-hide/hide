//! `계정 추가` in Settings › Agents by the agent's own sign-in: one at a time,
//! asked of the machine's node by a worker off the lock
//! (`Call::AccountSignIn`), and told to the window in the `account_sign_in`
//! slot. A signed-in account waits in its folder for its name, which the
//! window gives by the ordinary add of a profile (`agent_profile_change`), or
//! is given up by [`AccountSignInPayload::End`], a next start, or this
//! process's end, after which its node removes it at a later sign-in.
//!
//! The page's address, the email and the folder are the operator's, so none
//! of them reaches a log line.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hide_agent_adapter::AccountRef;
use hide_node_link::account_sign_in::{SIGN_IN_WITHIN, SignInAnswer, SignInFailure, SignInReport};
use hide_node_link::protocol::Call;
use serde::Deserialize;

use super::*;
use crate::agent_profiles::Change;
use crate::model::{AccountSignInSnapshot, AccountSignInState};
use crate::node_access::{NodeLink, call_as, call_as_with_progress};
use crate::recover::lock;

/// The node ends the sign-in itself within [`SIGN_IN_WITHIN`]; this is past
/// its own way out.
const ASK_WITHIN: Duration = Duration::from_secs(SIGN_IN_WITHIN.as_secs() + 60);
const DISCARD_WITHIN: Duration = Duration::from_secs(60);
/// How long a start waits for the sign-in it replaced to leave its machine.
const REPLACED_WITHIN: Duration = Duration::from_secs(10);
const REPLACED_POLL: Duration = Duration::from_millis(250);

/// `agent_account_sign_in`.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum AccountSignInPayload {
    /// Signs a new account of `agent` in on the machine `device_id`, in place
    /// of the sign-in in the slot.
    Start {
        request_id: String,
        device_id: String,
        agent: String,
    },
    /// The window is done with it: one that waits ends, and an account with no
    /// name yet is signed out and removed.
    End { request_id: String },
}

/// The sign-in in the slot, and how its worker is told to end.
pub(super) struct SignInJob {
    node: Arc<dyn NodeLink>,
    ended: Arc<AtomicBool>,
}

impl Runtime {
    pub(super) fn account_sign_in(&mut self, payload: AccountSignInPayload) -> bool {
        match payload {
            AccountSignInPayload::Start {
                request_id,
                device_id,
                agent,
            } => self.start_account_sign_in(request_id, device_id, agent),
            AccountSignInPayload::End { request_id } => {
                let shown = self.snapshot.status.account_sign_in.as_ref();
                shown.is_some_and(|shown| shown.request_id == request_id)
                    && self.end_account_sign_in()
            }
        }
    }

    fn start_account_sign_in(
        &mut self,
        request_id: String,
        device_id: String,
        agent: String,
    ) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_ref();
        if shown.is_some_and(|shown| shown.request_id == request_id) {
            return false;
        }
        self.end_account_sign_in();
        let mut slot = AccountSignInSnapshot {
            request_id: request_id.clone(),
            device_id,
            agent,
            state: AccountSignInState::Waiting,
            address: None,
            folder: None,
            who: None,
            profile: None,
            code: None,
        };
        // The browser's answer comes back to the machine that signs in, so a
        // connected device's cannot be made from here.
        let refused = if slot.device_id != self.node.as_str() {
            Some("other_machine")
        } else if self.worker_context.is_none() {
            Some("unanswered")
        } else {
            None
        };
        if let Some(code) = refused {
            slot.state = AccountSignInState::Failed;
            slot.code = Some(code.to_owned());
            self.snapshot.status.account_sign_in = Some(slot);
            return true;
        }
        let node = self.own_node();
        let ended = Arc::new(AtomicBool::new(false));
        log_sign_in(&slot.agent, "started", None);
        let kind = slot.agent.clone();
        self.snapshot.status.account_sign_in = Some(slot);
        self.account_sign_in_job = Some(SignInJob {
            node: Arc::clone(&node),
            ended: Arc::clone(&ended),
        });
        if let Err(error) = self.spawn_account_sign_in(node, kind, request_id.clone(), ended) {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_profiles", "kind": "account_sign_in.not_started",
                "reason": error,
            }));
            self.settle_account_sign_in(&request_id, Err("unanswered"));
        }
        true
    }

    /// Lets go of the sign-in in the slot. An account whose add is on its way
    /// stays there: the add's answer takes it out.
    fn end_account_sign_in(&mut self) -> bool {
        let named = self
            .snapshot
            .status
            .account_sign_in
            .as_ref()
            .is_some_and(|shown| shown.state == AccountSignInState::SignedIn);
        if named && self.agent_profile_busy {
            return false;
        }
        let Some(shown) = self.snapshot.status.account_sign_in.take() else {
            return false;
        };
        if let Some(job) = self.account_sign_in_job.take() {
            job.ended.store(true, Ordering::SeqCst);
            if let Some(folder) = shown.folder {
                discard(job.node, shown.agent, folder);
            }
        }
        true
    }

    /// The machine named the page the agent signs in on.
    pub(crate) fn note_account_sign_in(&mut self, request_id: &str, address: String) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_mut();
        let Some(shown) = shown.filter(|shown| shown.request_id == request_id) else {
            return false;
        };
        shown.address = Some(address);
        true
    }

    /// Takes how the sign-in `request_id` ended, or the code of why nobody
    /// knows. One the window let go of leaves nothing behind.
    pub(crate) fn settle_account_sign_in(
        &mut self,
        request_id: &str,
        answer: Result<SignInAnswer, &'static str>,
    ) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_mut();
        let Some(shown) = shown.filter(|shown| shown.request_id == request_id) else {
            return false;
        };
        shown.address = None;
        let (state, code) = match answer {
            Ok(SignInAnswer::SignedIn { folder, who }) => {
                shown.folder = Some(folder);
                shown.who = who;
                (AccountSignInState::SignedIn, None)
            }
            Ok(SignInAnswer::SameAccount { profile, who }) => {
                shown.profile = Some(profile.0);
                shown.who = who;
                (AccountSignInState::SameAccount, None)
            }
            Ok(SignInAnswer::Failed { failure }) => {
                (AccountSignInState::Failed, Some(failure.code()))
            }
            Err(code) => (AccountSignInState::Failed, Some(code)),
        };
        shown.state = state;
        shown.code = code.map(str::to_owned);
        log_sign_in(&shown.agent, "ended", Some((state, code)));
        true
    }

    /// An add of a profile came out: the account in the slot has its name.
    pub(super) fn account_sign_in_named(&mut self, change: &Change) -> bool {
        let Change::Add {
            account: Some(AccountRef::Folder(added)),
            ..
        } = change
        else {
            return false;
        };
        let shown = self.snapshot.status.account_sign_in.as_ref();
        if shown.and_then(|shown| shown.folder.as_ref()) != Some(added) {
            return false;
        }
        self.snapshot.status.account_sign_in = None;
        self.account_sign_in_job = None;
        true
    }

    /// Runs the sign-in on its own thread; each report and the answer take
    /// the lock only to write the slot.
    fn spawn_account_sign_in(
        &self,
        node: Arc<dyn NodeLink>,
        kind: String,
        request_id: String,
        ended: Arc<AtomicBool>,
    ) -> Result<(), String> {
        let context = self.worker_context.as_ref().ok_or("no worker context")?;
        let (runtime, notifier) = (context.runtime.clone(), context.notifier.clone());
        std::thread::Builder::new()
            .name("hide-core-account-sign-in".to_owned())
            .spawn(move || {
                let publish = |apply: &mut dyn FnMut(&mut Runtime) -> bool| {
                    let Some(runtime) = runtime.upgrade() else {
                        return false;
                    };
                    let changed = apply(&mut lock(&runtime));
                    drop(runtime);
                    if changed {
                        notifier.notify();
                    }
                    changed
                };
                let answer = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    ask(node.as_ref(), &kind, &mut |report| {
                        if let SignInReport::Address { address } = report {
                            publish(&mut |guard| {
                                guard.note_account_sign_in(&request_id, address.clone())
                            });
                        }
                        // The runtime going away ends the sign-in with it.
                        !ended.load(Ordering::SeqCst) && runtime.strong_count() > 0
                    })
                }))
                .unwrap_or(Err("unanswered"));
                let mut left = Some(answer);
                let taken = publish(&mut |guard| {
                    let shown = guard.snapshot.status.account_sign_in.as_ref();
                    shown.is_some_and(|shown| shown.request_id == request_id)
                        && left
                            .take()
                            .is_some_and(|answer| guard.settle_account_sign_in(&request_id, answer))
                });
                // Signed in just as the window let go of it.
                if !taken && let Some(Ok(SignInAnswer::SignedIn { folder, .. })) = left {
                    discard(node, kind, folder);
                }
            })
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

/// Asks the node for the sign-in, again while the one it replaces is still on
/// its way out.
#[allow(clippy::disallowed_methods)] // a production wait, not test code
fn ask(
    node: &dyn NodeLink,
    kind: &str,
    report: &mut dyn FnMut(SignInReport) -> bool,
) -> Result<SignInAnswer, &'static str> {
    let began = Instant::now();
    loop {
        let call = Call::AccountSignIn {
            kind: kind.to_owned(),
        };
        let answer = call_as_with_progress::<SignInAnswer, SignInReport>(
            node,
            call,
            ASK_WITHIN,
            &mut *report,
        )
        .map_err(|error| {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_profiles", "kind": "account_sign_in.unanswered",
                "reason": crate::node_access::link_failure_code(&error),
            }));
            "unanswered"
        })?;
        let busy = SignInAnswer::Failed {
            failure: SignInFailure::Busy,
        };
        if answer != busy || began.elapsed() >= REPLACED_WITHIN {
            return Ok(answer);
        }
        std::thread::sleep(REPLACED_POLL);
        if !report(SignInReport::Waiting) {
            return Ok(SignInAnswer::Failed {
                failure: SignInFailure::Cancelled,
            });
        }
    }
}

/// Has the node take the account in `folder` away again. One it cannot now it
/// removes at a later sign-in, by the mark the folder carries.
fn discard(node: Arc<dyn NodeLink>, kind: String, folder: String) {
    let failed = |reason: String| {
        crate::diagnostic!(serde_json::json!({
            "component": "agent_profiles", "kind": "account_sign_in.not_discarded",
            "reason": reason,
        }));
    };
    let spawned = std::thread::Builder::new()
        .name("hide-core-account-discard".to_owned())
        .spawn(move || {
            let call = Call::AccountSignInDiscard { kind, folder };
            if let Err(error) = call_as::<()>(node.as_ref(), call, DISCARD_WITHIN) {
                failed(crate::node_access::link_failure_code(&error));
            }
        });
    if let Err(error) = spawned {
        failed(error.to_string());
    }
}

fn log_sign_in(agent: &str, step: &str, ended: Option<(AccountSignInState, Option<&'static str>)>) {
    crate::diagnostic!(serde_json::json!({
        "component": "agent_profiles", "kind": format!("account_sign_in.{step}"),
        "agent": agent,
        "state": ended.map(|(state, _)| state),
        "code": ended.and_then(|(_, code)| code),
    }));
}
