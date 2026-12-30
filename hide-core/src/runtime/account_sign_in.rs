//! `계정 추가` in Settings › Agents by the agent's own sign-in: one at a time,
//! asked of the machine's node by a worker off the lock
//! (`Call::AccountSignIn`), and told to the window in the `account_sign_in`
//! slot. A signed-in account waits in its folder for its name, which the
//! window gives by the ordinary add of a profile (`agent_profile_change`), or
//! is given up by [`AccountSignInPayload::End`], a next start, or this
//! process's end, after which its node removes it at a later sign-in.
//!
//! An operator who sits at another machine than the one that signs in (a
//! connected device, or this one from a window elsewhere) opens the page
//! themselves, and a code goes between the page and the agent.
//!
//! The page's address, the code, the email and the folder are the operator's,
//! so none of them reaches a log line.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hide_agent_adapter::AccountRef;
use hide_agent_adapter::definition::SignInRule;
use hide_node_link::account_sign_in::{SIGN_IN_WITHIN, SignInAnswer, SignInFailure, SignInReport};
use hide_node_link::protocol::Call;
use serde::Deserialize;

use super::*;
use crate::agent_profiles::Change;
use crate::model::{AccountSignInSnapshot, AccountSignInState, SignInElsewhere};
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
        /// The window sits at another machine than this one.
        #[serde(default)]
        away: bool,
    },
    /// The code the page gave the operator.
    Code { request_id: String, code: String },
    /// The window is done with it: one that waits ends, and an account with no
    /// name yet is removed.
    End { request_id: String },
}

/// The sign-in in the slot, and how its worker is told to end.
pub(super) struct SignInJob {
    node: Arc<dyn NodeLink>,
    ended: Arc<AtomicBool>,
}

/// An account whose add, the one change of profiles that runs, is on its way,
/// so nothing takes the account away until that is answered.
pub(super) struct AddedAccount {
    node: Arc<dyn NodeLink>,
    agent: String,
    folder: String,
    /// The window let go of it meanwhile: a refused add gives it up.
    let_go: bool,
}

impl Runtime {
    pub(super) fn account_sign_in(&mut self, payload: AccountSignInPayload) -> bool {
        match payload {
            AccountSignInPayload::Start {
                request_id,
                device_id,
                agent,
                away,
            } => self.start_account_sign_in(request_id, device_id, agent, away),
            AccountSignInPayload::Code { request_id, code } => {
                self.paste_account_code(&request_id, code.trim())
            }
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
        away: bool,
    ) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_ref();
        if shown.is_some_and(|shown| shown.request_id == request_id) {
            return false;
        }
        self.end_account_sign_in();
        let rule = sign_in_rule(&agent);
        // An agent whose page never comes back to it goes this way here too.
        let never_back = rule.is_some_and(|rule| rule.run.is_none());
        let elsewhere = (away || never_back || device_id != self.node.as_str()).then(|| match rule
            .and_then(|rule| rule.elsewhere.pasted_code_has.as_ref())
        {
            Some(_) => SignInElsewhere::PasteCode,
            None => SignInElsewhere::TypeCode,
        });
        let node = self.profiles_node(&device_id);
        let mut slot = AccountSignInSnapshot {
            request_id: request_id.clone(),
            device_id,
            agent,
            state: AccountSignInState::Waiting,
            address: None,
            elsewhere,
            page_code: None,
            folder: None,
            who: None,
            profile: None,
            code: None,
        };
        let node = match node {
            Ok(node) if self.worker_context.is_some() => node,
            refused => {
                slot.state = AccountSignInState::Failed;
                slot.code = Some(refused.err().unwrap_or("unanswered").to_owned());
                self.snapshot.status.account_sign_in = Some(slot);
                return true;
            }
        };
        let ended = Arc::new(AtomicBool::new(false));
        log_sign_in(&slot.agent, "started", None);
        let kind = slot.agent.clone();
        self.snapshot.status.account_sign_in = Some(slot);
        self.account_sign_in_job = Some(SignInJob {
            node: Arc::clone(&node),
            ended: Arc::clone(&ended),
        });
        let call = Call::AccountSignIn {
            kind,
            elsewhere: elsewhere.is_some(),
        };
        if let Err(error) = self.spawn_account_sign_in(node, call, request_id.clone(), ended) {
            crate::diagnostic!(serde_json::json!({
                "component": "agent_profiles", "kind": "account_sign_in.not_started",
                "reason": error,
            }));
            self.settle_account_sign_in(&request_id, Err("unanswered"));
        }
        true
    }

    /// Lets go of the sign-in in the slot. An account whose add is on its way
    /// is given up only by that add's refusal.
    fn end_account_sign_in(&mut self) -> bool {
        let Some(shown) = self.snapshot.status.account_sign_in.take() else {
            return false;
        };
        if let Some(job) = self.account_sign_in_job.take() {
            job.ended.store(true, Ordering::SeqCst);
            if let Some(folder) = shown.folder {
                match &mut self.account_added {
                    Some(added) if added.folder == folder => added.let_go = true,
                    _ => discard(job.node, shown.agent, folder),
                }
            }
        }
        true
    }

    /// Hands the code the page gave to the agent. One that is not whole never
    /// reaches it: a wrong code ends the sign-in, and a new one is needed.
    fn paste_account_code(&mut self, request_id: &str, code: &str) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_mut();
        let shown = shown.filter(|shown| {
            shown.request_id == request_id && shown.state == AccountSignInState::Waiting
        });
        let (Some(shown), Some(job)) = (shown, &self.account_sign_in_job) else {
            return false;
        };
        if !sign_in_rule(&shown.agent).is_some_and(|rule| rule.elsewhere.takes(code)) {
            shown.code = Some("code_not_whole".to_owned());
            return true;
        }
        shown.state = AccountSignInState::Checking;
        shown.code = None;
        let call = Call::AccountSignInCode {
            kind: shown.agent.clone(),
            code: code.to_owned(),
        };
        let node = Arc::clone(&job.node);
        let request = request_id.to_owned();
        let context = self.worker_context.as_ref();
        let context = context.map(|context| (context.runtime.clone(), context.notifier.clone()));
        let spawned = std::thread::Builder::new()
            .name("hide-core-account-code".to_owned())
            .spawn(move || {
                // Taken or not, how the sign-in ends says the rest; one that
                // did not arrive can be pasted again.
                let sent = call_as::<bool>(node.as_ref(), call, DISCARD_WITHIN);
                if matches!(sent, Ok(true)) {
                    return;
                }
                let Some((runtime, notifier)) = context else {
                    return;
                };
                if let Some(runtime) = runtime.upgrade()
                    && lock(&runtime).account_code_unsent(&request)
                {
                    notifier.notify();
                }
            });
        if spawned.is_err() {
            self.account_code_unsent(request_id);
        }
        true
    }

    fn account_code_unsent(&mut self, request_id: &str) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_mut();
        let Some(shown) = shown.filter(|shown| {
            shown.request_id == request_id && shown.state == AccountSignInState::Checking
        }) else {
            return false;
        };
        shown.state = AccountSignInState::Waiting;
        shown.code = Some("code_unsent".to_owned());
        true
    }

    /// The machine named the page the agent signs in on, and the code that
    /// page asks for.
    pub(crate) fn note_account_sign_in(
        &mut self,
        request_id: &str,
        address: String,
        code: Option<String>,
    ) -> bool {
        let shown = self.snapshot.status.account_sign_in.as_mut();
        let Some(shown) = shown.filter(|shown| shown.request_id == request_id) else {
            return false;
        };
        shown.address = Some(address);
        shown.page_code = code;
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
        shown.page_code = None;
        let pasted = shown.state == AccountSignInState::Checking;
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
            Ok(SignInAnswer::Failed {
                failure: SignInFailure::Refused,
            }) if pasted => (AccountSignInState::Failed, Some("code_refused")),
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

    /// A change of profiles begins: one that names the account in the slot
    /// holds it until it is answered.
    pub(super) fn account_add_begins(&mut self, change: &Change) {
        let Change::Add {
            account: Some(AccountRef::Folder(folder)),
            ..
        } = change
        else {
            return;
        };
        let shown = self.snapshot.status.account_sign_in.as_ref();
        let shown = shown.filter(|shown| shown.folder.as_ref() == Some(folder));
        if let (Some(shown), Some(job)) = (shown, &self.account_sign_in_job) {
            self.account_added = Some(AddedAccount {
                node: Arc::clone(&job.node),
                agent: shown.agent.clone(),
                folder: folder.clone(),
                let_go: false,
            });
        }
    }

    /// That change was answered: `added` when the machine made it, `Some(false)`
    /// when it refused it, `None` when nobody knows. An account that may have
    /// its name is not given up here: its machine knows, at a later sign-in.
    pub(super) fn account_add_ended(&mut self, added: Option<bool>) -> bool {
        let Some(account) = self.account_added.take() else {
            return false;
        };
        if added == Some(false) && account.let_go {
            discard(account.node, account.agent, account.folder);
            return false;
        }
        let shown = self.snapshot.status.account_sign_in.as_ref();
        let named = added == Some(true)
            && shown.is_some_and(|shown| shown.folder.as_ref() == Some(&account.folder));
        if named {
            self.snapshot.status.account_sign_in = None;
            self.account_sign_in_job = None;
        }
        named
    }

    /// Runs the sign-in on its own thread; each report and the answer take
    /// the lock only to write the slot.
    fn spawn_account_sign_in(
        &self,
        node: Arc<dyn NodeLink>,
        call: Call,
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
                    ask(node.as_ref(), &call, &mut |report| {
                        if let SignInReport::Address { address, code } = report {
                            publish(&mut |guard| {
                                guard.note_account_sign_in(
                                    &request_id,
                                    address.clone(),
                                    code.clone(),
                                )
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
                if !taken
                    && let Some(Ok(SignInAnswer::SignedIn { folder, .. })) = left
                    && let Call::AccountSignIn { kind, .. } = call
                {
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
    call: &Call,
    report: &mut dyn FnMut(SignInReport) -> bool,
) -> Result<SignInAnswer, &'static str> {
    let began = Instant::now();
    loop {
        let answer = call_as_with_progress::<SignInAnswer, SignInReport>(
            node,
            call.clone(),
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

/// How `agent` signs a new account in.
fn sign_in_rule(agent: &str) -> Option<&'static SignInRule> {
    let rule = hide_agent_adapter::adapter(agent)?.account_rule()?;
    rule.sign_in.as_ref()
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
