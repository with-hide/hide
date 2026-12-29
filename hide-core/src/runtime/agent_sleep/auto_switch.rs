//! `자동 계정 전환`: an agent its account's usage limit stopped goes on in the
//! next account of its agent by itself, by the same move as `이어하기`
//! (`switch.rs`), for the agents the operator turned it on for.
//!
//! The next account is the one after its own in the machine's list, from the
//! top again past the end, leaving out the ones the operator kept out and the
//! ones known to be signed out. Turning it on is the operator's word for all
//! the others, so it asks nothing. An account that refuses the agent too is
//! passed over in turn, each once, until a turn of the agent finishes: with
//! none left the agent stands at its limit with `이어하기`, so no agent goes
//! round its accounts for ever.
//!
//! While it moves the row reads as an agent at work (`read_as_moving`), so a
//! mission, an automation, a parent and the operator hear of no stop that ends
//! by itself.

use std::collections::{BTreeSet, HashSet};

use serde::Deserialize;
use serde_json::json;

use super::super::{Runtime, unix_milliseconds};
use super::switch::Began;
use crate::model::{AskSubject, SidebarAgentSnapshot, TurnEnd, TurnPhase};
use hide_agent_adapter::ProfileId;

/// `auto_switch_set`: one change of Settings › Agents' `자동 계정 전환`.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(in crate::runtime) enum AutoSwitchSetPayload {
    /// Turns it on or off for the agent `agent`, by its adapter's id.
    Enable { agent: String, enabled: bool },
    /// Keeps the agent's profile `profile` out of it, or lets it in again.
    Skip {
        agent: String,
        profile: String,
        skipped: bool,
    },
}

/// The profiles an agent tried by itself since a turn of it last finished, by
/// id, and when it last moved.
#[derive(Debug, Default)]
pub(in crate::runtime) struct Tried {
    profiles: BTreeSet<String>,
    moved_unix_ms: u64,
}

impl Runtime {
    pub(in crate::runtime) fn set_auto_switch(&mut self, payload: AutoSwitchSetPayload) -> bool {
        let settings = &mut self.snapshot.ui_state.auto_switch;
        let moved = match &payload {
            AutoSwitchSetPayload::Enable { agent, enabled } => match enabled {
                true => settings.agents.insert(agent.clone()),
                false => settings.agents.remove(agent),
            },
            AutoSwitchSetPayload::Skip {
                agent,
                profile,
                skipped,
            } => {
                let key = crate::model::AutoSwitchSettings::key(agent, profile);
                match skipped {
                    true => settings.skipped.insert(key),
                    false => settings.skipped.remove(&key),
                }
            }
        };
        if !moved {
            return false;
        }
        crate::diagnostic!(json!({
            "component": "agent_sleep", "kind": "auto_switch.set",
            "change": format!("{payload:?}"),
        }));
        self.persist_ui_state();
        // An agent that stands at its limit now goes on, or stands again.
        self.refresh_agent_sleep_rows();
        let devices: Vec<String> = self
            .snapshot
            .status
            .remote
            .iter()
            .map(|status| status.target_id.clone())
            .collect();
        for device in devices {
            self.refresh_node_sleep_rows(&device);
        }
        true
    }

    /// The profile `agent` goes on in by itself, by id and by name, when its account's
    /// limit stopped it: none with the switch off, after a move from here that
    /// did not happen, and once every account it may use was tried.
    pub(super) fn next_account(
        &self,
        agent: &SidebarAgentSnapshot,
        stop: &crate::model::LimitStopSnapshot,
    ) -> Option<(String, Option<String>)> {
        let kind = hide_agent_adapter::adapter(&agent.agent_kind)?.id;
        let settings = &self.snapshot.ui_state.auto_switch;
        if stop.failed.is_some() || !settings.agents.contains(kind) {
            return None;
        }
        let tried = self.auto_switch_tried.get(&agent.pane_id);
        let device = crate::address::pane_device(&agent.pane_id);
        let own_machine = device.is_none();
        let machine = device.unwrap_or(self.node.as_str());
        // The one after its own first, then from the top of the list.
        let (profiles, _) = self.agent_accounts(agent);
        let own = profiles
            .iter()
            .position(|(id, _)| Some(id) == stop.current.as_ref())
            .map_or(0, |at| at + 1);
        let (before, after) = profiles.split_at(own);
        after
            .iter()
            .chain(before)
            .map(|(id, _)| id)
            .filter(|id| {
                stop.elsewhere.contains(id)
                    && !settings.skips(kind, id)
                    && !(own_machine && self.default_signed_out(kind, id))
                    && !tried.is_some_and(|tried| tried.profiles.contains(id.as_str()))
            })
            .find_map(|id| {
                let to = self
                    .switch_profile_by_id(machine, &agent.agent_kind, id)
                    .ok()?;
                Some((id.clone(), to.map(|to| to.name)))
            })
    }

    /// Whether `profile` is the built-in default of the agent `kind`, whose own
    /// account Hide AI's read of this machine found signed out: nothing would
    /// go on there. The machine's list says it of every other profile.
    fn default_signed_out(&self, kind: &str, profile: &str) -> bool {
        ProfileId(profile.to_owned()).is_default()
            && self
                .snapshot
                .status
                .background_ai
                .providers
                .iter()
                .any(|provider| {
                    provider.agent == kind
                        && provider.device_id.is_none()
                        && provider.state == "needs_login"
                })
    }

    /// Whether `agent` stands at its limit because every account it may go on
    /// in by itself refused it too.
    pub(super) fn accounts_spent(&self, agent: &SidebarAgentSnapshot) -> bool {
        self.auto_switch_tried.contains_key(&agent.pane_id)
            && hide_agent_adapter::adapter(&agent.agent_kind).is_some_and(|adapter| {
                self.snapshot
                    .ui_state
                    .auto_switch
                    .agents
                    .contains(adapter.id)
            })
    }

    /// Begins the move of each agent whose limit stopped it, and forgets which
    /// accounts one tried once a turn of it finished. Run by the coordinator's
    /// tick; with the switch off for every agent it is two tests.
    pub(in crate::runtime) fn drive_auto_switches(&mut self) -> bool {
        if self.snapshot.ui_state.auto_switch.agents.is_empty() && self.auto_switch_tried.is_empty()
        {
            return false;
        }
        let mut due = Vec::new();
        let mut settled = Vec::new();
        let mut panes = HashSet::new();
        for row in self.agent_rows() {
            panes.insert(row.pane_id.clone());
            // A turn begun since the move that finished at no limit: the
            // account works, and every one counts again for the next stop.
            if !row.at_limit
                && row.turn.ended == Some(TurnEnd::Done)
                && row.turn.phase == TurnPhase::Resting
                && self
                    .auto_switch_tried
                    .get(&row.pane_id)
                    .is_some_and(|tried| row.last_prompt_at_unix_ms > Some(tried.moved_unix_ms))
            {
                settled.push(row.pane_id.clone());
            }
            if let Some(stop) = &row.limit_stop
                && !self.agent_switch_runs(&row.pane_id)
                && let Some((next, _)) = self.next_account(row, stop)
            {
                due.push((
                    row.pane_id.clone(),
                    row.agent_kind.clone(),
                    stop.current.clone(),
                    next,
                ));
            }
        }
        for pane in settled {
            self.auto_switch_tried.remove(&pane);
        }
        self.auto_switch_tried
            .retain(|pane, _| panes.contains(pane));
        let changed = !due.is_empty();
        for (pane, kind, current, next) in due {
            let now = unix_milliseconds();
            let tried = self.auto_switch_tried.entry(pane.clone()).or_default();
            tried.profiles.extend(current);
            tried.profiles.insert(next.clone());
            tried.moved_unix_ms = now;
            let began = Began {
                at_unix_ms: now,
                pressed: false,
            };
            self.continue_in(&pane, &kind, &next, began);
        }
        changed
    }
}

/// Draws `agent` as at work while its conversation moves to another account,
/// and as stopped at its limit again when it does not: the row is laid from
/// the same one more than once.
pub(super) fn read_as_moving(agent: &mut SidebarAgentSnapshot) {
    let limit = AskSubject::Screen {
        asks: hide_agent_adapter::definition::Asks::UsageLimit,
    };
    let moving = agent
        .limit_stop
        .as_ref()
        .is_some_and(|stop| stop.moving.is_some());
    if moving {
        agent.activity = "working".into();
        agent.turn.phase = TurnPhase::Working;
        agent.demand = "none".into();
        agent.blocked = false;
        // The pane is woken on the other account: it sleeps for no one.
        agent.sleep = None;
        if agent.ask_subject.as_ref() == Some(&limit) {
            agent.ask_subject = None;
        }
    } else if agent.at_limit {
        agent.activity = "stopped".into();
        agent.turn.phase = TurnPhase::Resting;
        agent.demand = "error".into();
        if agent.ask_subject.is_none() {
            agent.ask_subject = Some(limit);
        }
    }
}

/// The id a switch's end goes to: its profile's, or the built-in default's.
pub(super) fn profile_id(to: Option<&crate::launch::LaunchProfile>) -> String {
    to.map_or_else(ProfileId::default_profile, |to| to.id.clone())
        .0
}
