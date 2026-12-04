//! `hide agent sleep <id> [--actor <id>]` (PRD mission-worker-sleep D-04,
//! D-20): the pane menu's Sleep agent for a registered agent, asked by the
//! agent itself or by its parent, as `hide agent end` is. It runs under the
//! lock like a mission command, because the end it starts is the runtime's.

use serde_json::{Value, json};

use super::super::Runtime;
use super::SleepRefused;
use super::letters::Stage;
use crate::delivery::Actor;
use crate::model::AgentActionRefusal;
use crate::workspace_control::{Caller, Context, Query};

impl Runtime {
    /// Who `caller` is and the registration `id` it may act on, for a command
    /// that acts on another agent's pane (`hide agent sleep`, `hide agent
    /// archive`): the registration's actor, or why not.
    ///
    /// A pane's command may act on the agent itself or on its child, as `hide
    /// agent end` does. Desk (`desk_may_act`) has no pane: it acts as Hide's
    /// own `hide:desk` while it runs, on any live registration, because the
    /// operator approves each such command on its card before Desk runs it.
    pub(in crate::runtime) fn registered_agent_for(
        &self,
        device: &str,
        caller: &str,
        expected: &Context,
        id: &str,
        acting: Option<&str>,
        desk_may_act: bool,
    ) -> Result<Actor, String> {
        // Desk, and a bot, which does what the operator does (PRD
        // hide-external-control D-27), act as their own identity on any live
        // registration, an own-mode bot on one of its own work (mission-87).
        let desk_authority = match Caller::parse(caller) {
            Caller::Access { connection, .. } => {
                let (actor, _) =
                    self.access_authority(device, connection, crate::access::Need::Work)?;
                // The id is the registration's exact id, which is what runs.
                if let Some(own) = self.own_work(caller) {
                    super::super::access::hold(own.agents.contains(id))?;
                }
                Some((expected.clone(), actor))
            }
            Caller::Desk { grant } if desk_may_act => Some(self.desk_authority(device, grant)?),
            _ => None,
        };
        let desk = desk_authority.is_some();
        let context = match &desk_authority {
            Some((context, _)) => context.clone(),
            None => {
                self.workspace_control_query(device, caller, Query::Info)
                    .map_err(|refusal| refusal.reason.to_owned())?
                    .context
            }
        };
        if context != *expected {
            return Err("caller_context_changed".into());
        }
        let me = match desk_authority {
            Some((_, actor)) => actor,
            None => {
                let Caller::Pane(pane) = Caller::parse(caller) else {
                    return Err("agent_pane_required".into());
                };
                let pane = crate::address::named_pane_id(self.node.as_str(), device, pane);
                self.delivery_observations
                    .get(&pane)
                    .ok_or("agent_pane_required")?
                    .actor
                    .clone()
            }
        };
        me.require_native_identity()?;
        let ledger = self.delivery_state()?;
        let record = ledger
            .agents
            .iter()
            .find(|record| record.id == id)
            .ok_or("agent_unavailable")?;
        // The same authority as `hide agent end`: the agent itself or its
        // parent (D-20).
        let parent = record
            .parent
            .as_deref()
            .and_then(|parent| crate::coordination::resolve_actor(&ledger, parent));
        if !desk
            && !record.actor.same_identity(&me)
            && !parent.is_some_and(|parent| parent.same_identity(&me))
        {
            return Err("parent_authority_required".into());
        }
        if acting.is_some_and(|acting| {
            !crate::coordination::resolve_actor(&ledger, acting)
                .is_some_and(|actor| actor.same_identity(&me))
        }) {
            return Err("actor_identity_conflict".into());
        }
        if record.ended {
            return Err("agent_ended".into());
        }
        Ok(record.actor.clone())
    }

    /// Puts registration `id` to sleep for the agent in `caller`'s pane, or
    /// says why not; asking again while it ends or sleeps answers the same
    /// (B14, B15). Returns the answer and whether anything changed.
    pub(crate) fn agent_sleep_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        id: &str,
        acting: Option<&str>,
    ) -> Result<(Value, bool), String> {
        let actor = self.registered_agent_for(device, caller, expected, id, acting, false)?;
        if let Caller::Access { connection, .. } = Caller::parse(caller) {
            // Who put it to sleep, by the tool's connection (B31).
            crate::diagnostic!(json!({
                "component": "agent_sleep",
                "kind": "agent.sleep_by_tool",
                "agent_id": id,
                "connection_id": connection,
            }));
        }
        let answer = |state: &str| json!({"id": id, "state": state});
        match self.asleep_route(&actor).map(|(_, stage)| stage) {
            Some(Stage::Ending) => return Ok((answer("ending"), false)),
            Some(Stage::Sleeping | Stage::Failed(_)) => return Ok((answer("asleep"), false)),
            Some(Stage::Waking) => return Err("agent_sleep_waking".into()),
            None => {}
        }
        let target = &actor.pane_id;
        let device = crate::address::pane_device(target);
        let row = self
            .sleep_agents(device)
            .iter()
            .find(|agent| &agent.pane_id == target)
            .ok_or("agent_unavailable")?;
        // The pane hosts another conversation than the registration's.
        if row
            .session_id
            .as_deref()
            .and_then(crate::engine::tokens::session_digest)
            != actor.session
        {
            return Err("agent_unavailable".into());
        }
        if self.agent_sleep_on_screen(device).contains(target) {
            return Err("agent_sleep_on_screen".into());
        }
        let changed = self
            .sleep_pane(target, "command")
            .map_err(|refused| refusal_code(refused).to_owned())?;
        match self.asleep_route(&actor).map(|(_, stage)| stage) {
            Some(Stage::Ending) => Ok((answer("ending"), true)),
            Some(Stage::Sleeping | Stage::Failed(_)) => Ok((answer("asleep"), true)),
            _ => Err(if changed {
                "agent_sleep_not_started"
            } else {
                "agent_sleep_busy"
            }
            .into()),
        }
    }
}

impl Runtime {
    /// Wakes registration `id`, asleep in its pane, for the agent in
    /// `caller`'s pane (`hide agent wake <id> [--profile <name>]`,
    /// with-hide/hide#3359): the same authority as `hide agent sleep`, and
    /// the same wake as the pane's Wake agent. With `profile`, the agent
    /// wakes on that profile of its agent, its conversation carried to the
    /// profile's account first, so an agent whose account reached its usage
    /// limit goes on in another with its history, in the same pane and
    /// under the same registration. Returns the answer and whether anything
    /// changed.
    pub(crate) fn agent_wake_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        id: &str,
        acting: Option<&str>,
        profile: Option<&str>,
    ) -> Result<(Value, bool), String> {
        let actor = self.registered_agent_for(device, caller, expected, id, acting, false)?;
        let answer = |state: &str| json!({"id": id, "state": state});
        let pane = match self.asleep_route(&actor) {
            Some((super::letters::Route::Pane(pane), Stage::Sleeping | Stage::Failed(_))) => pane,
            // A wake already running keeps the profile it started with: a
            // `--profile` for another one would be answered as done while
            // the agent wakes in the account it slept in.
            Some((super::letters::Route::Pane(pane), Stage::Waking)) => {
                let same = profile.is_none_or(|name| {
                    let shown = self.snapshot.ui_state.agent_sleep.records[&pane]
                        .profile
                        .as_ref()
                        .map_or("default", |profile| profile.name.as_str());
                    shown.eq_ignore_ascii_case(name)
                });
                return if same {
                    Ok((answer("waking"), false))
                } else {
                    Err("agent_wake_waking".into())
                };
            }
            Some((super::letters::Route::Pane(_), Stage::Ending)) => {
                return Err("agent_wake_ending".into());
            }
            Some((super::letters::Route::Dormant(_), _)) => {
                return Err("agent_wake_pane_closed".into());
            }
            None => return Err("agent_wake_not_asleep".into()),
        };
        if let Some(name) = profile {
            self.wake_on_profile(&pane, name)?;
        }
        let changed = self.request_agent_wake(super::AgentWakePayload {
            pane_id: pane,
            fresh: false,
            profile: None,
        });
        // Only this call's wake answers: a wake that did not begin leaves an
        // earlier failure on the record, and a record gone because another
        // pane runs the conversation woke nothing here.
        match self.asleep_route(&actor).map(|(_, stage)| stage) {
            Some(Stage::Waking) if changed => Ok((answer("waking"), true)),
            // The screen's `agent_wake.*` reason, with an underscore for the
            // dot, as every refusal of a command is spelled; a wake refused
            // before its worker started (its launch choice) lands here.
            Some(Stage::Failed(reason))
                if changed
                    && matches!(
                        reason.as_str(),
                        "agent_wake.launch_choice_refused" | "agent_wake.not_ready"
                    ) =>
            {
                Err(reason.replace('.', "_"))
            }
            _ => Err("agent_wake_not_started".into()),
        }
    }
}

fn refusal_code(refused: SleepRefused) -> &'static str {
    match refused {
        SleepRefused::NoAgent => "agent_unavailable",
        SleepRefused::Unreachable => "agent_sleep_unreachable",
        SleepRefused::Agent(refusal) => match refusal {
            AgentActionRefusal::Unsupported => "agent_sleep_unsupported",
            AgentActionRefusal::CoreMachineOnly => "agent_sleep_core_machine_only",
            // Never reached: an asleep agent is answered before the check.
            AgentActionRefusal::Asleep => "agent_sleep_waking",
            AgentActionRefusal::Working => "agent_sleep_working",
            AgentActionRefusal::WaitingForYou => "agent_sleep_waiting_for_you",
            AgentActionRefusal::UnknownActivity => "agent_sleep_activity_unknown",
            AgentActionRefusal::NoConversation => "agent_sleep_no_conversation",
        },
    }
}
