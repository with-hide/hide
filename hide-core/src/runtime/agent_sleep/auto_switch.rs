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
//! A start nobody named an account for follows the same list: it goes to the
//! account it would take while that has room, else to the next one that has
//! (`start_with_room`).
//!
//! While it moves the row reads as an agent at work (`read_as_moving`), so a
//! mission, an automation, a parent and the operator hear of no stop that ends
//! by itself.

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::json;

use super::super::start_hook::StartHook;
use super::super::{Runtime, unix_milliseconds};
use super::switch::Began;
use crate::launch::Request;
use crate::model::{AgentTurnSnapshot, AskSubject, SidebarAgentSnapshot, TurnEnd, TurnPhase};
use hide_agent_adapter::{AccountKey, ProfileId};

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

/// The accounts that refused an agent since a turn of it last finished, and
/// when it was told to go on in the last one it moved to: none while it moves.
#[derive(Debug, Default)]
pub(in crate::runtime) struct Tried {
    refused: BTreeSet<AccountKey>,
    pub(super) went_on_unix_ms: Option<u64>,
}

/// A profile an agent may go on in by itself: its id, its name (none for the
/// built-in default) and the account it runs in.
struct NextAccount {
    profile: String,
    name: Option<String>,
    account: AccountKey,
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
        self.refresh_start_profiles();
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

    /// The profile `agent` goes on in by itself, by id and by name, when its
    /// account's limit stopped it: none with the switch off or no other
    /// account its conversation can go to, after a move from
    /// here that did not happen, while a stopped mission holds it or its
    /// machine does not answer, and once every account it may use refused it.
    pub(super) fn next_account(
        &self,
        agent: &SidebarAgentSnapshot,
        stop: &crate::model::LimitStopSnapshot,
    ) -> Option<(String, Option<String>)> {
        let device = crate::address::pane_device(&agent.pane_id);
        let machine = device.unwrap_or(self.node.as_str());
        if stop.failed.is_some()
            || stop.elsewhere.is_empty()
            || !self.switches_by_itself(&agent.agent_kind)
            || !self.device_answers(machine)
            || self.halted_panes().contains(&agent.pane_id)
        {
            return None;
        }
        let tried = self.auto_switch_tried.get(&agent.pane_id);
        // A stop from before the go-on line is the last account's, on a row not
        // read again since; until a turn of this one is, the button is there.
        if tried
            .and_then(|tried| tried.went_on_unix_ms)
            .is_some_and(|went_on| agent.turn.number <= went_on)
        {
            return None;
        }
        let refused = tried.map(|tried| &tried.refused);
        self.accounts_after(agent)
            .into_iter()
            .find(|to| !refused.is_some_and(|refused| refused.contains(&to.account)))
            .map(|to| (to.profile, to.name))
    }

    fn switches_by_itself(&self, kind: &str) -> bool {
        hide_agent_adapter::adapter(kind).is_some_and(|adapter| {
            self.snapshot
                .ui_state
                .auto_switch
                .agents
                .contains(adapter.id)
        })
    }

    /// `start` of an agent on `machine` that nobody named an account for, in
    /// the account it takes while that has room, else in the next one that has,
    /// for an agent the operator lets go on by itself. One whose hook would
    /// refuse the start is no place to go. With none left, or nothing read of
    /// the account, it stays: its limit moves it later.
    pub(crate) fn start_with_room(&self, machine: &str, start: Request) -> Request {
        let kind = start.kind().to_owned();
        let kind = kind.as_str();
        let own = start
            .profile()
            .map_or_else(ProfileId::default_profile, |(id, _)| id);
        if !self.switches_by_itself(kind) || !self.nearly_spent(machine, kind, &own.0) {
            return start;
        }
        let profiles = self.listed_accounts(machine, kind);
        let Some(account) = profiles
            .iter()
            .find(|(id, _)| *id == own.0)
            .and_then(|(_, key)| key.clone())
        else {
            return start;
        };
        self.next_accounts(machine, kind, profiles, account)
            .into_iter()
            .find(|to| {
                !self.nearly_spent(machine, kind, &to.profile)
                    && !matches!(
                        self.start_hook(
                            machine,
                            kind,
                            to.name.as_ref().map(|_| to.profile.as_str())
                        ),
                        StartHook::Refused(_)
                    )
            })
            .map_or(start, |to| {
                Request::new(kind, to.name.map(|name| (ProfileId(to.profile), name)))
            })
    }

    /// Whether the account of `kind`'s profile `id` on `machine` is all but
    /// used up, as its last read said. Only this machine's accounts are read.
    fn nearly_spent(&self, machine: &str, kind: &str, id: &str) -> bool {
        let profile = (id != crate::model::BUILT_IN_PROFILE).then_some(id);
        machine == self.node.as_str()
            && hide_agent_adapter::adapter(kind).is_some_and(|adapter| {
                self.snapshot.usage.nearly_spent(
                    adapter.engine_kind,
                    profile,
                    unix_milliseconds() / 1000,
                )
            })
    }

    /// The profiles `agent` may go on in by itself, each with its account.
    fn accounts_after(&self, agent: &SidebarAgentSnapshot) -> Vec<NextAccount> {
        let machine = crate::address::pane_device(&agent.pane_id).unwrap_or(self.node.as_str());
        let (profiles, account) = self.agent_accounts(agent);
        self.next_accounts(machine, &agent.agent_kind, profiles, account)
    }

    /// The profiles among `profiles`, `agent`'s on `machine`, that one in the
    /// account `account` may go on in by itself: the one after its own first,
    /// then from the top of the list. An account is kept out by any profile of
    /// it the operator kept out, is known to be signed out by its machine's
    /// list, or, the default one here, by Hide AI's read, and is no other when
    /// it is signed in as the same one.
    fn next_accounts(
        &self,
        machine: &str,
        agent: &str,
        profiles: Vec<(String, Option<AccountKey>)>,
        account: AccountKey,
    ) -> Vec<NextAccount> {
        let Some(kind) = hide_agent_adapter::adapter(agent).map(|adapter| adapter.id) else {
            return Vec::new();
        };
        let settings = &self.snapshot.ui_state.auto_switch;
        let here = machine == self.node.as_str();
        let own = profiles
            .iter()
            .position(|(_, key)| key.as_ref() == Some(&account));
        let same = |id: &str| {
            own.zip(self.machine_profiles(machine))
                .is_some_and(|(own, listed)| listed.one_sign_in(kind, &profiles[own].0, id))
        };
        let mut out: BTreeSet<AccountKey> = profiles
            .iter()
            .filter(|(id, _)| {
                settings.skips(kind, id) || (here && self.default_signed_out(kind, id)) || same(id)
            })
            .filter_map(|(_, key)| key.clone())
            .collect();
        out.insert(account);
        let (before, after) = profiles.split_at(own.map_or(0, |at| at + 1));
        after
            .iter()
            .chain(before)
            .filter_map(|(id, key)| {
                let account = key.clone().filter(|key| !out.contains(key))?;
                let to = self.switch_profile_by_id(machine, agent, id).ok()?;
                Some(NextAccount {
                    profile: id.clone(),
                    name: to.map(|to| to.name),
                    account,
                })
            })
            .collect()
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

    /// Whether every account `agent` may go on in by itself refused it too.
    pub(super) fn accounts_spent(&self, agent: &SidebarAgentSnapshot) -> bool {
        self.switches_by_itself(&agent.agent_kind)
            && self
                .auto_switch_tried
                .get(&agent.pane_id)
                .is_some_and(|tried| {
                    let accounts = self.accounts_after(agent);
                    !accounts.is_empty()
                        && accounts
                            .iter()
                            .all(|to| tried.refused.contains(&to.account))
                })
    }

    /// Begins the move of each agent its limit stopped that goes on by itself,
    /// lays again what a limit leaves an agent where that moved since its row
    /// was laid (its subagents ended, a mission's stop ended, its device came
    /// back), and forgets which accounts refused one once a turn of it
    /// finished. Run by the coordinator's tick: two tests a row but for the
    /// rows a limit holds.
    pub(in crate::runtime) fn drive_auto_switches(&mut self) -> bool {
        let mut due = Vec::new();
        let mut settled = Vec::new();
        let mut moved = Vec::new();
        for row in self.reachable_agent_rows() {
            // A turn begun since the go-on line that finished at no limit: the
            // account works, and every one counts again for the next stop.
            if !row.at_limit
                && row.turn.ended == Some(TurnEnd::Done)
                && row.turn.phase == TurnPhase::Resting
                && self
                    .auto_switch_tried
                    .get(&row.pane_id)
                    .and_then(|tried| tried.went_on_unix_ms)
                    .is_some_and(|went_on| row.turn.number > went_on)
            {
                settled.push(row.pane_id.clone());
            }
            if !row.at_limit && row.limit_stop.is_none() {
                continue;
            }
            let stop = self.limit_stop(row);
            if stop != row.limit_stop {
                moved.push(row.pane_id.clone());
            }
            if row.at_limit
                && !self.agent_switch_runs(&row.pane_id)
                && let Some((next, _)) = stop.and_then(|stop| self.next_account(row, &stop))
            {
                let (_, account) = self.agent_accounts(row);
                due.push((row.pane_id.clone(), row.agent_kind.clone(), account, next));
            }
        }
        for pane in settled {
            self.auto_switch_tried.remove(&pane);
        }
        let mut changed = !due.is_empty();
        for pane in moved {
            changed |= self.refresh_sleep_rows_of(&pane);
        }
        for (pane, kind, account, next) in due {
            let tried = self.auto_switch_tried.entry(pane.clone()).or_default();
            tried.refused.insert(account);
            tried.went_on_unix_ms = None;
            let began = Began {
                at_unix_ms: unix_milliseconds(),
                pressed: false,
            };
            self.continue_in(&pane, &kind, None, &next, began);
        }
        changed
    }
}

/// What a row said before it was drawn as moving, which it says again once
/// the move ends however it does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct BeforeMove {
    activity: String,
    turn: AgentTurnSnapshot,
    demand: String,
    blocked: bool,
    ask_subject: Option<AskSubject>,
}

/// Draws `agent` as at work while its conversation moves to another account,
/// and as it was once it does not: the row is laid from the same one more
/// than once.
pub(super) fn read_as_moving(agent: &mut SidebarAgentSnapshot) {
    let moving = agent
        .limit_stop
        .as_ref()
        .is_some_and(|stop| stop.moving.is_some());
    if !moving {
        if let Some(before) = agent.before_move.take() {
            agent.activity = before.activity;
            agent.turn = before.turn;
            agent.demand = before.demand;
            agent.blocked = before.blocked;
            agent.ask_subject = before.ask_subject;
        }
        return;
    }
    if agent.before_move.is_none() {
        agent.before_move = Some(Box::new(BeforeMove {
            activity: agent.activity.clone(),
            turn: agent.turn,
            demand: agent.demand.clone(),
            blocked: agent.blocked,
            ask_subject: agent.ask_subject.clone(),
        }));
    }
    agent.activity = "working".into();
    agent.turn.phase = TurnPhase::Working;
    agent.turn.asks = None;
    agent.demand = "none".into();
    agent.blocked = false;
    agent.ask_subject = None;
    // The pane is woken on the other account: it sleeps for no one. The
    // records say so again each time a row is laid.
    agent.sleep = None;
}

/// The id a switch's end goes to: its profile's, or the built-in default's.
pub(super) fn profile_id(to: Option<&crate::launch::LaunchProfile>) -> String {
    to.map_or_else(ProfileId::default_profile, |to| to.id.clone())
        .0
}
