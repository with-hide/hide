//! `hide agent switch <id> --profile <name>` (with-hide/hide#3359): the
//! registered agent goes on in another profile of its agent, in the same pane
//! and under the same registration, with its conversation carried to that
//! profile's account. It is an end and a wake of agent sleep run as one: the
//! end by the pane menu's rules but for the two a switch exists for, an agent
//! on the operator's screen and one stopped at its account's usage limit, and
//! the wake once the end lands. The command answers `switching` at once, and
//! its caller asks again until the conversation is open there or the switch
//! failed ([`AgentSwitch`]). A move that fails before its start is typed is
//! taken back: the agent wakes again on the profile it came from.
//!
//! `이어하기` on a pane its account's usage limit stopped is the same move by
//! the operator's own press ([`AgentContinuePayload`]). Nobody asks how it
//! went: once the conversation is open Hide types the line that has the agent
//! go on, and a move that failed stays on the row with its reason until the
//! next press or the agent works again.

use serde::Deserialize;
use serde_json::{Value, json};

use super::super::{Runtime, unix_milliseconds};
use super::SleepRefused;
use super::auto_switch::profile_id;
use super::command::refusal_code;
use super::letters::{Route, Stage};
use crate::agent_sleep::{MovedFrom, SleepPhase, WakeMode};
use crate::agent_sleep_engine::{EndError, EndFor, WAKE_DIVERGED};
use crate::delivery::Actor;
use crate::launch::LaunchProfile;
use crate::model::AgentActionRefusal;
use crate::workspace_control::Context;
use hide_agent_adapter::ProfileId;

/// One pane's switch, from the command that began it until its end is told
/// to whoever asks. One a pane, dropped with it, so bounded by the panes.
#[derive(Clone, Debug)]
pub(in crate::runtime) struct AgentSwitch {
    /// The profile it moves to; `None` for the built-in default.
    to: Option<LaunchProfile>,
    /// How it ended: open on the profile, or the code of why not.
    ended: Option<Result<(), String>>,
    /// Set for a move no command waits on: the agent is told to go on once it
    /// is open there, and until its next prompt the row says why it is not.
    began: Option<Began>,
}

/// When a move nobody asks about began, and whether the operator pressed
/// `이어하기` for it or it began by itself (`auto_switch.rs`).
#[derive(Clone, Copy, Debug)]
pub(super) struct Began {
    pub at_unix_ms: u64,
    pub pressed: bool,
}

/// `agent_continue`: `이어하기` on the agent in `pane_id`, to the profile
/// `profile` of its agent by id, `default` being the built-in one.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::runtime) struct AgentContinuePayload {
    pane_id: String,
    profile: String,
}

impl Runtime {
    /// Moves the agent in the pane to the profile the operator picked. A
    /// second press while it moves changes nothing.
    pub(in crate::runtime) fn request_agent_continue(
        &mut self,
        payload: AgentContinuePayload,
    ) -> bool {
        let AgentContinuePayload { pane_id, profile } = payload;
        if self.agent_switch_runs(&pane_id) {
            return false;
        }
        let Some(kind) = self.agent_row(&pane_id).map(|row| row.agent_kind.clone()) else {
            self.set_error(
                "agent_continue.no_agent",
                format!("Pane {pane_id} holds no agent to go on with"),
                false,
            );
            return true;
        };
        // The operator chose: every account counts again for the next stop.
        self.auto_switch_tried.remove(&pane_id);
        let began = Began {
            at_unix_ms: unix_milliseconds(),
            pressed: true,
        };
        self.continue_in(&pane_id, &kind, &profile, began);
        true
    }

    /// Moves the `kind` agent in `pane` to the profile `profile` by id, or
    /// keeps on its row why it did not.
    pub(super) fn continue_in(&mut self, pane: &str, kind: &str, profile: &str, began: Began) {
        let machine = crate::address::pane_device(pane)
            .unwrap_or(self.node.as_str())
            .to_owned();
        let to = match self.switch_profile_by_id(&machine, kind, profile) {
            Ok(to) => to,
            Err(refusal) => return self.refuse_continue(pane, None, refusal.code, began),
        };
        if let Err(code) = self.switch_awake(pane, to.clone()) {
            return self.refuse_continue(pane, to, &code, began);
        }
        if let Some(switch) = self.agent_switches.get_mut(pane) {
            switch.began = Some(began);
        }
        self.refresh_sleep_rows_of(pane);
    }

    /// Keeps why the move of `pane` to `to` did not begin, for its row.
    fn refuse_continue(&mut self, pane: &str, to: Option<LaunchProfile>, code: &str, began: Began) {
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_continue.refused",
            "pane_id": pane,
            "reason": code,
        }));
        self.agent_switches.insert(
            pane.to_owned(),
            AgentSwitch {
                to,
                ended: Some(Err(code.to_owned())),
                began: Some(began),
            },
        );
        self.refresh_sleep_rows_of(pane);
    }

    /// Lays again what `이어하기` offers on `machine`'s rows, once its list of
    /// profiles moved; answers whether a row did.
    pub(in crate::runtime) fn lay_limit_stops(&mut self, machine: &str) -> bool {
        if machine == self.node.as_str() {
            self.refresh_agent_sleep_rows()
        } else {
            self.refresh_node_sleep_rows(machine)
        }
    }

    /// Lays on `agent` what its usage limit leaves it, and draws it as at work
    /// while it moves to another account.
    pub(in crate::runtime) fn lay_limit_stop(
        &self,
        agent: &mut crate::model::SidebarAgentSnapshot,
    ) {
        agent.limit_stop = self.limit_stop(agent);
        super::auto_switch::read_as_moving(agent);
    }

    /// What `이어하기` on `agent` has to know: none unless Hide can carry its
    /// conversation and its usage limit holds it, or a move from it did not
    /// happen and it took no prompt since. An agent whose move was taken back
    /// opened again at rest, with nothing of the limit on its row.
    pub(in crate::runtime) fn limit_stop(
        &self,
        agent: &crate::model::SidebarAgentSnapshot,
    ) -> Option<crate::model::LimitStopSnapshot> {
        if !hide_session::Agent::from_kind(&agent.agent_kind)
            .is_some_and(|kind| kind.carries().is_some())
        {
            return None;
        }
        let own = self
            .agent_switches
            .get(&agent.pane_id)
            .and_then(|switch| Some((switch, switch.began?)));
        if let Some((switch, _)) = own.filter(|(switch, _)| switch.ended.is_none()) {
            return Some(crate::model::LimitStopSnapshot {
                moving: Some(crate::model::AccountMoveSnapshot {
                    to: switch.to.as_ref().map(|to| to.name.clone()),
                }),
                ..Default::default()
            });
        }
        let failed = own
            .filter(|(_, began)| Some(began.at_unix_ms) > agent.last_prompt_at_unix_ms)
            .and_then(|(switch, _)| {
                let code = switch.ended.as_ref()?.as_ref().err()?;
                Some(crate::model::AgentSwitchFailedSnapshot {
                    to: switch.to.as_ref().map(|profile| profile.name.clone()),
                    code: code.clone(),
                })
            });
        // A row being laid has no subagents yet: the row in its place says how
        // many there were, and the next tick lays it again once they ended.
        let subagents = self
            .agent_row(&agent.pane_id)
            .is_some_and(|row| row.subagents > 0);
        if failed.is_none() && (subagents || !crate::agent_state::limit_holds(agent)) {
            return None;
        }
        let (profiles, account) = self.agent_accounts(agent);
        let here = crate::address::pane_device(&agent.pane_id).is_none();
        let current = profiles
            .iter()
            .find(|(_, key)| key.as_ref() == Some(&account))
            .map(|(id, _)| id.clone());
        // One whose account its machine has not keyed cannot be moved to.
        let elsewhere: Vec<String> = profiles
            .into_iter()
            .filter(|(_, key)| key.as_ref().is_some_and(|key| *key != account))
            .map(|(id, _)| id)
            .collect();
        let sleeps = &self.snapshot.ui_state.agent_sleep;
        let mut stop = crate::model::LimitStopSnapshot {
            current,
            known: elsewhere
                .iter()
                .filter(|id| sleeps.continued_to(here, &agent.agent_kind, id))
                .cloned()
                .collect(),
            elsewhere,
            failed,
            moving: None,
            spent: false,
        };
        stop.moving = self
            .next_account(agent, &stop)
            .map(|(_, to)| crate::model::AccountMoveSnapshot { to });
        stop.spent = stop.moving.is_none() && self.accounts_spent(agent);
        Some(stop)
    }

    /// The profiles of `agent`'s agent on its machine, the built-in default
    /// first and the rest in the machine's order, each with its account, and
    /// the account the agent runs in.
    pub(super) fn agent_accounts(
        &self,
        agent: &crate::model::SidebarAgentSnapshot,
    ) -> (
        Vec<(String, Option<hide_agent_adapter::AccountKey>)>,
        hide_agent_adapter::AccountKey,
    ) {
        let machine = crate::address::pane_device(&agent.pane_id).unwrap_or(self.node.as_str());
        let account = self.pane_account(
            &agent.pane_id,
            &agent.agent_kind,
            agent.started_name.as_deref(),
            agent.session_id.as_deref(),
        );
        let kind = hide_agent_adapter::adapter(&agent.agent_kind).map(|adapter| adapter.id);
        let builtin = (
            ProfileId::default_profile().0,
            Some(hide_agent_adapter::AccountKey::Default),
        );
        let listed = self.machine_profiles(machine);
        let profiles = std::iter::once(builtin)
            .chain(
                listed
                    .iter()
                    .flat_map(|listed| &listed.profiles)
                    .filter(|profile| Some(profile.kind.as_str()) == kind)
                    .map(|profile| (profile.id.clone(), profile.account_key.clone())),
            )
            .collect();
        (profiles, account)
    }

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
            .is_some_and(|agent| agent.carries().is_some())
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
        if matches!(
            self.pane_reopens.get(&pane),
            Some(crate::model::PaneReopenSnapshot::Pending)
        ) {
            // The Reopen's worker ends and starts the agent itself.
            return Err("agent_switch_busy".into());
        }
        match self.asleep_route(&actor) {
            None => {
                if self.opened_on(&actor, to.as_ref())? {
                    return Ok((answer(id, "switched"), false));
                }
                self.switch_awake(&pane, to)?;
            }
            Some((Route::Dormant(_), _)) => return Err("agent_switch_unsupported".into()),
            Some((Route::Pane(_), Stage::Waking)) => return Err("agent_switch_waking".into()),
            Some((Route::Pane(_), stage)) => {
                if self.sleep_target(&pane).is_none() {
                    return Err("agent_switch_unreachable".into());
                }
                self.note_switch(&pane, &to);
                self.move_to_profile(&pane, to);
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
        if self.asleep_route(actor).is_none() && self.opened_on(actor, to.as_ref())? {
            Ok((answer(id, "switched"), false))
        } else {
            Err("agent_switch_not_started".into())
        }
    }

    /// Whether `actor`'s pane runs its conversation open with the profile
    /// `to`. Refused when the pane runs another conversation or none, and
    /// with what stops it when the agent stands there at a question of its
    /// start, before its conversation.
    fn opened_on(&self, actor: &Actor, to: Option<&LaunchProfile>) -> Result<bool, String> {
        use hide_agent_adapter::definition::Asks;
        let row = self
            .sleep_agents(crate::address::pane_device(&actor.pane_id))
            .iter()
            .find(|agent| agent.pane_id == actor.pane_id)
            .filter(|row| {
                crate::engine::tokens::session_holds(row.session_digest(), actor.session.as_deref())
            })
            .ok_or("agent_unavailable")?;
        if self.launch_profile_of(row).as_ref() != to {
            return Ok(false);
        }
        match row.ask_subject {
            Some(crate::model::AskSubject::Screen { asks }) => match asks {
                Asks::FolderTrust => Err("agent_switch_folder_trust".into()),
                Asks::SignIn => Err("agent_switch_sign_in".into()),
                Asks::AnotherAccount => Err("agent_switch_question".into()),
                Asks::RefusedSend | Asks::UsageLimit => Ok(true),
            },
            // A question no rule names, such as a menu of its start.
            _ if row.blocked => Err("agent_switch_question".into()),
            _ => Ok(true),
        }
    }

    /// Starts the end of the awake agent in `pane` for its move to `to`.
    fn switch_awake(&mut self, pane: &str, to: Option<LaunchProfile>) -> Result<(), String> {
        let device = crate::address::pane_device(pane);
        let machine = self.sleep_machine_of_pane(pane);
        let row = self
            .sleep_agents(device)
            .iter()
            .find(|agent| agent.pane_id == pane)
            .ok_or("agent_unavailable")?;
        // A used-up limit reads as waiting for the operator, or, for a move
        // that begins by itself, as at work already.
        let limited = crate::agent_state::limit_holds(row);
        if let Some(refusal) = crate::agent_sleep::sleep_refusal(row, machine).filter(|refusal| {
            !(limited
                && matches!(
                    refusal,
                    AgentActionRefusal::WaitingForYou | AgentActionRefusal::Working
                ))
        }) {
            return Err(switch_code(refusal_code(SleepRefused::Agent(refusal))));
        }
        if self.sleep_target(pane).is_none() {
            return Err("agent_switch_unreachable".into());
        }
        // The end reads what it is for from the switch, so it is there first.
        self.note_switch(pane, &to);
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

    /// Notes that `pane`'s agent moves to `to`.
    fn note_switch(&mut self, pane: &str, to: &Option<LaunchProfile>) {
        self.agent_switches.insert(
            pane.to_owned(),
            AgentSwitch {
                to: to.clone(),
                ended: None,
                began: None,
            },
        );
    }

    /// Has the agent that sleeps in `pane`, or is being put to sleep there,
    /// wake on the profile `to` rather than the one it slept with: its record
    /// keeps both until the start there is typed (`SleepRecord::moved_from`),
    /// and naming the one it came from takes the move back. One still being
    /// ended wakes once its end lands.
    fn move_to_profile(&mut self, pane: &str, to: Option<LaunchProfile>) {
        let Some(record) = self.snapshot.ui_state.agent_sleep.records.get_mut(pane) else {
            return;
        };
        let from = match record.moved_from.take() {
            Some(from) => from.profile,
            None => record.profile.take(),
        };
        record.moved_from = (from != to).then_some(MovedFrom { profile: from });
        record.profile = to;
        if record.phase == SleepPhase::Ending {
            record.pending_wake = Some(WakeMode::Resume);
        }
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_switch.begun",
            "pane_id": pane,
            "provider": record.kind,
            "moves": record.moved_from.is_some(),
        }));
        self.persist_ui_state();
    }

    /// Wakes `pane`'s sleeper for its switch; one whose wake did not begin
    /// has failed.
    pub(super) fn wake_for_switch(&mut self, pane: &str) {
        // The operator let the conversation go there, and it goes now.
        if let Some(switch) = self
            .agent_switches
            .get(pane)
            .filter(|switch| switch.began.is_some_and(|began| began.pressed))
        {
            let profile = profile_id(switch.to.as_ref());
            let store = &mut self.snapshot.ui_state.agent_sleep;
            if let Some(kind) = store.records.get(pane).map(|record| record.kind.clone()) {
                let here = crate::address::pane_device(pane).is_none();
                store.note_continued(here, &kind, &profile);
            }
        }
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

    /// What the agent in `pane` is ended for.
    pub(super) fn ends_for(&self, pane: &str) -> EndFor {
        if self.agent_switch_runs(pane) {
            EndFor::Switch
        } else {
            EndFor::Rest
        }
    }

    /// Keeps how `pane`'s running switch ended, for whoever asked for it, and
    /// answers whether that moved the row: a move the operator pressed says on
    /// it why it did not happen.
    pub(crate) fn end_agent_switch(&mut self, pane: &str, ended: Result<(), &'static str>) -> bool {
        let Some(switch) = self
            .agent_switches
            .get_mut(pane)
            .filter(|switch| switch.ended.is_none())
        else {
            return false;
        };
        crate::diagnostic!(json!({
            "component": "agent_sleep",
            "kind": "agent_switch.ended",
            "pane_id": pane,
            "outcome": ended.err().unwrap_or("switched"),
        }));
        let told_on_row = switch.began.is_some();
        switch.ended = Some(ended.map_err(str::to_owned));
        if told_on_row && ended.is_ok() {
            self.agent_switches.remove(pane);
            if let Some(tried) = self.auto_switch_tried.get_mut(pane) {
                tried.went_on_unix_ms = Some(unix_milliseconds());
            }
            let line = crate::runtime::heal_letters::go_on_line(self.interface_language());
            if let Err(reason) = self.queue_go_on(pane, line.to_owned()) {
                crate::diagnostic!(json!({
                    "component": "agent_sleep",
                    "kind": "agent_continue.not_told",
                    "pane_id": pane,
                    "reason": reason,
                }));
            }
        }
        told_on_row && self.refresh_sleep_rows_of(pane)
    }

    /// Why `pane`'s agent was not ended for its switch. An end nobody could
    /// read goes on: the pane's next session says whether the agent ended,
    /// which wakes it on its new profile, or runs on
    /// (`settle_agent_sleep_in`). Answers whether that moved the row.
    pub(super) fn switch_end_failed(&mut self, pane: &str, error: &EndError) -> bool {
        let code = match error {
            EndError::Unread(_) => return false,
            EndError::Busy(_) => "agent_switch_working",
            EndError::Unsent(_) => "agent_switch_unsent_text",
            EndError::Failed(_) => "agent_switch_not_ended",
        };
        self.end_agent_switch(pane, Err(code))
    }
}

/// The code of a move that failed with `reason` before its start and was
/// taken back (`agent_sleep_engine::stayed`): the profile's own, or why its
/// conversation was not copied.
pub(super) fn stayed_code(reason: &str) -> &'static str {
    use crate::agent_profiles::{GONE, REFUSED, UNANSWERED, UNSUPPORTED};
    match reason {
        GONE => GONE,
        REFUSED => REFUSED,
        UNANSWERED => UNANSWERED,
        UNSUPPORTED => UNSUPPORTED,
        WAKE_DIVERGED => "agent_switch_diverged",
        _ => "agent_switch_not_copied",
    }
}

fn answer(id: &str, state: &str) -> Value {
    json!({"id": id, "state": state})
}

/// A sleep's refusal code as a switch says it.
fn switch_code(code: &str) -> String {
    code.replacen("agent_sleep_", "agent_switch_", 1)
}
