//! `hide agent switch <id> --profile <name>` (with-hide/hide#3359): the
//! registered agent goes on in another profile of its agent, in the same pane
//! and under the same registration, with its conversation carried to that
//! profile's account. It is an end and a wake of agent sleep run as one: the
//! end by the pane menu's rules but for the two a switch exists for, an agent
//! on the operator's screen and one stopped at its account's usage limit, and
//! the wake once the end lands. The command answers `switching` at once, and
//! its caller asks again until the conversation is open there or the switch
//! failed ([`AgentSwitch`]).

use serde_json::{Value, json};

use super::super::{Runtime, unix_milliseconds};
use super::SleepRefused;
use super::command::refusal_code;
use super::letters::{Route, Stage};
use crate::agent_sleep::{SleepPhase, WakeMode};
use crate::agent_sleep_engine::{EndError, EndRule};
use crate::delivery::Actor;
use crate::launch::LaunchProfile;
use crate::workspace_control::Context;

/// One pane's switch, from the command that began it until its end is told
/// to whoever asks. One a pane, dropped with it, so bounded by the panes.
#[derive(Clone, Debug)]
pub(in crate::runtime) struct AgentSwitch {
    /// The profile it moves to; `None` for the built-in default.
    to: Option<LaunchProfile>,
    /// The state sequence the agent stopped at its usage limit with.
    limited_at: Option<u64>,
    /// How it ended: open on the profile, or the code of why not.
    ended: Option<Result<(), String>>,
}

impl Runtime {
    /// Moves registration `id` to the profile `name` of its agent for the
    /// agent in `caller`'s pane, by the same authority as `hide agent sleep`,
    /// or says why not before anything is ended. Asking again while it moves
    /// there answers the same. Returns the answer and whether anything
    /// changed.
    pub(crate) fn agent_switch_command(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        id: &str,
        acting: Option<&str>,
        name: &str,
    ) -> Result<(Value, bool), String> {
        let actor = self.registered_agent_for(device, caller, expected, id, acting, false)?;
        let pane = actor.pane_id.clone();
        if !hide_session::Agent::from_kind(&actor.kind)
            .is_some_and(hide_session::session_carry::carries)
        {
            return Err("agent_switch_unsupported".into());
        }
        let machine = crate::address::pane_device(&pane)
            .unwrap_or(self.node.as_str())
            .to_owned();
        let to = self
            .switch_profile(&machine, &actor.kind, name)
            .map_err(|refusal| refusal.code.to_owned())?;
        if let Some(running) = self
            .agent_switches
            .get(&pane)
            .filter(|switch| switch.ended.is_none())
        {
            return if running.to == to {
                Ok((answer(id, "switching"), false))
            } else {
                Err("agent_switch_running".into())
            };
        }
        match self
            .asleep_route(&actor)
            .map(|(route, stage)| (route, stage))
        {
            None => {
                if self.runs_on(&actor, to.as_ref())? {
                    return Ok((answer(id, "switched"), false));
                }
                self.switch_awake(&actor, to)?;
            }
            Some((Route::Dormant(_), _)) => return Err("agent_switch_unsupported".into()),
            Some((Route::Pane(_), Stage::Waking)) => return Err("agent_switch_waking".into()),
            Some((Route::Pane(_), stage)) => {
                self.begin_switch(&pane, to, None);
                if stage != Stage::Ending {
                    self.wake_for_switch(&pane);
                }
            }
        }
        // A switch that could not start its wake has ended already.
        match self.agent_switches.get(&pane).map(|switch| &switch.ended) {
            Some(Some(Err(_))) => self.agent_switch_state(&actor, id, name),
            _ => Ok((answer(id, "switching"), true)),
        }
    }

    /// How the switch of registration `id` to the profile `name` stands, for
    /// the caller that began it: `switching` while it runs, `switched` once
    /// the conversation is open there, or the code of why it is not, told
    /// once.
    pub(crate) fn agent_switch_check(
        &mut self,
        device: &str,
        caller: &str,
        expected: &Context,
        id: &str,
        acting: Option<&str>,
        name: &str,
    ) -> Result<(Value, bool), String> {
        let actor = self.registered_agent_for(device, caller, expected, id, acting, false)?;
        self.agent_switch_state(&actor, id, name)
    }

    fn agent_switch_state(
        &mut self,
        actor: &Actor,
        id: &str,
        name: &str,
    ) -> Result<(Value, bool), String> {
        let pane = &actor.pane_id;
        match self.agent_switches.get(pane).map(|switch| &switch.ended) {
            Some(None) => return Ok((answer(id, "switching"), false)),
            Some(Some(_)) => {
                let ended = self
                    .agent_switches
                    .remove(pane)
                    .and_then(|switch| switch.ended);
                return match ended {
                    Some(Err(code)) => Err(code),
                    _ => Ok((answer(id, "switched"), false)),
                };
            }
            None => {}
        }
        // Told already, or begun before the daemon started again: the row
        // says where the agent runs.
        let machine = crate::address::pane_device(pane)
            .unwrap_or(self.node.as_str())
            .to_owned();
        let to = self
            .switch_profile(&machine, &actor.kind, name)
            .map_err(|refusal| refusal.code.to_owned())?;
        if self.asleep_route(actor).is_none() && self.runs_on(actor, to.as_ref())? {
            Ok((answer(id, "switched"), false))
        } else {
            Err("agent_switch_not_started".into())
        }
    }

    /// Whether `actor`'s pane runs its conversation with the profile `to`;
    /// refused when the pane runs another conversation or none.
    fn runs_on(&self, actor: &Actor, to: Option<&LaunchProfile>) -> Result<bool, String> {
        let row = self
            .sleep_agents(crate::address::pane_device(&actor.pane_id))
            .iter()
            .find(|agent| agent.pane_id == actor.pane_id)
            .filter(|row| {
                crate::engine::tokens::session_holds(row.session_digest(), actor.session.as_deref())
            })
            .ok_or("agent_unavailable")?;
        Ok(self.launch_profile_of(row).as_ref() == to)
    }

    /// Starts the end of `actor`'s awake agent for its move to `to`.
    fn switch_awake(&mut self, actor: &Actor, to: Option<LaunchProfile>) -> Result<(), String> {
        let pane = &actor.pane_id;
        let device = crate::address::pane_device(pane);
        let machine = self.sleep_machine_of_pane(pane);
        let row = self
            .sleep_agents(device)
            .iter()
            .find(|agent| &agent.pane_id == pane)
            .ok_or("agent_unavailable")?;
        let limited = crate::agent_state::stopped_at_limit(row);
        let limited_at = row.state_change_seq.filter(|_| limited);
        if let Some(refusal) = crate::agent_sleep::sleep_refusal(row, machine)
            .filter(|refusal| !(limited && crate::agent_sleep::is_about_the_turn(*refusal)))
        {
            return Err(switch_code(refusal_code(SleepRefused::Agent(refusal))));
        }
        if self.sleep_target(pane).is_none() {
            return Err("agent_switch_unreachable".into());
        }
        // The end reads the rule from the switch, so it is there first.
        self.agent_switches.insert(
            pane.clone(),
            AgentSwitch {
                to: to.clone(),
                limited_at,
                ended: None,
            },
        );
        self.begin_agent_sleep(pane, "switch", None, unix_milliseconds());
        if !self
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .contains_key(pane)
        {
            // The pane is moving or reopening, or its end failed at once.
            return Err(self
                .agent_switches
                .remove(pane)
                .and_then(|switch| switch.ended)
                .and_then(Result::err)
                .unwrap_or_else(|| "agent_switch_busy".to_owned()));
        }
        self.move_to_profile(pane, to);
        Ok(())
    }

    /// Notes the switch of the agent asleep in `pane`, whose record then
    /// names the profile it wakes on.
    fn begin_switch(&mut self, pane: &str, to: Option<LaunchProfile>, limited_at: Option<u64>) {
        self.agent_switches.insert(
            pane.to_owned(),
            AgentSwitch {
                to: to.clone(),
                limited_at,
                ended: None,
            },
        );
        self.move_to_profile(pane, to);
    }

    /// Has the agent that sleeps in `pane`, or is being put to sleep there,
    /// wake on the profile `to` rather than the one it slept with: its record
    /// keeps the profile, and the account its conversation is in until a wake
    /// carries it there (`SleepRecord::carry_from`). The profile it was moved
    /// from takes the move back. One still being ended wakes once its end
    /// lands.
    fn move_to_profile(&mut self, pane: &str, to: Option<LaunchProfile>) {
        let Some(record) = self.snapshot.ui_state.agent_sleep.records.get_mut(pane) else {
            return;
        };
        let now = LaunchProfile::account_of(record.profile.as_ref());
        let account = LaunchProfile::account_of(to.as_ref());
        let held = record.carry_from.take().unwrap_or(now);
        record.carry_from = (held != account).then_some(held);
        record.profile = to;
        if record.phase == SleepPhase::Ending {
            record.pending_wake = Some(WakeMode::Resume);
        }
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_switch.begun",
            "pane_id": pane,
            "provider": record.kind,
            "carries": record.carry_from.is_some(),
        }));
        self.persist_ui_state();
    }

    /// Wakes `pane`'s sleeper for its switch; one whose wake did not begin
    /// has failed.
    pub(super) fn wake_for_switch(&mut self, pane: &str) {
        self.begin_agent_wake(pane, WakeMode::Resume, "switch");
        let waking = self
            .snapshot
            .ui_state
            .agent_sleep
            .records
            .get(pane)
            .is_some_and(|record| record.phase == SleepPhase::Waking);
        if !waking {
            self.end_agent_switch(pane, Err("agent_switch_not_resumed"));
        }
    }

    /// Whether `pane` is being switched to another profile.
    pub(crate) fn agent_switch_runs(&self, pane: &str) -> bool {
        self.agent_switches
            .get(pane)
            .is_some_and(|switch| switch.ended.is_none())
    }

    /// What the end of `pane`'s agent does beside a sleep's.
    pub(super) fn end_rule(&self, pane: &str) -> EndRule {
        self.agent_switches
            .get(pane)
            .filter(|switch| switch.ended.is_none())
            .map(|switch| EndRule {
                limited_at: switch.limited_at,
                keeps_unsent: true,
            })
            .unwrap_or_default()
    }

    /// Keeps how `pane`'s running switch ended, for whoever asked for it.
    pub(crate) fn end_agent_switch(&mut self, pane: &str, ended: Result<(), &'static str>) {
        let Some(switch) = self
            .agent_switches
            .get_mut(pane)
            .filter(|switch| switch.ended.is_none())
        else {
            return;
        };
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_switch.ended",
            "pane_id": pane,
            "outcome": ended.err().unwrap_or("switched"),
        }));
        switch.ended = Some(ended.map_err(str::to_owned));
    }

    /// Why `pane`'s agent was not ended for its switch.
    pub(super) fn switch_end_failed(&mut self, pane: &str, error: &EndError) {
        let code = match error {
            EndError::Busy(_) => "agent_switch_working",
            EndError::Unsent(_) => "agent_switch_unsent_text",
            EndError::Unread(_) | EndError::Failed(_) => "agent_switch_not_ended",
        };
        self.end_agent_switch(pane, Err(code));
    }
}

fn answer(id: &str, state: &str) -> Value {
    json!({"id": id, "state": state})
}

/// A sleep's refusal code as a switch says it.
fn switch_code(code: &str) -> String {
    code.replacen("agent_sleep_", "agent_switch_", 1)
}
