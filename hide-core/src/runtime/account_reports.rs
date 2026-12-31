//! The account a pane's agent runs in, as its hook reported it at the
//! session's start (PRD agent-profiles D-03, D-35, B24, B25;
//! docs/ARCHITECTURE.md, Agent profiles and accounts).
//!
//! An agent the operator starts by hand with an alias that sets a profile's
//! account variable runs in that account; so does one whose program (a
//! wrapper) sets another account than its profile's. The hook in that
//! account reports the variables it runs with, and the machine's node lists
//! the variables each of its profiles sets, both exactly as set: an account
//! is its variables' values as set (D-15), and Claude Code keys its login by
//! the string, so another spelling of a folder is another account. The core
//! only compares the two: it never looks at a path, which may be a
//! connected device's.
//!
//! The answer is kept per pane and worked out again only when a report
//! moves, a machine's list comes in, or the saved facts are installed, so a
//! projection reads one map entry a row and nothing more.

use std::collections::{BTreeMap, BTreeSet};

use hide_agent_adapter::{AccountKey, ProfileId};

use super::Runtime;

/// The account one pane's agent runs in, as its hook reported it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ReportedAccount {
    /// The agent's adapter id.
    pub kind: String,
    pub session: Option<String>,
    pub key: AccountKey,
    /// The one profile of the machine in that account, which the row names
    /// (B24); none for the default account and for one several profiles
    /// share, whose row shows the agent's name alone.
    pub named: Option<(ProfileId, String)>,
    /// The profile a start in that account takes again (a wake, a reopen):
    /// the agent's default among several, then the list's order; none for
    /// the default account.
    pub start: Option<(ProfileId, String)>,
}

/// The adapter id of `kind`, in any of its spellings.
fn agent_id(kind: &str) -> Option<&'static str> {
    hide_agent_adapter::adapter(kind).map(|adapter| adapter.id)
}

impl Runtime {
    /// The account the `kind` agent in `pane` runs in, when its hook
    /// reported one the machine keeps.
    pub(crate) fn reported_account(&self, pane: &str, kind: &str) -> Option<&ReportedAccount> {
        self.reported_accounts
            .get(pane)
            .filter(|reported| Some(reported.kind.as_str()) == agent_id(kind))
    }

    /// Lays the hook facts on `payload`'s agents (`HookFacts::lay`, whose
    /// `key` and `owns` it passes on) and works out the panes' accounts again
    /// when that moved the session a pane's account is read from: a pane's
    /// agent the engine now names with another session than the one its last
    /// account report was worked out under (#2889), or a pane that closed.
    /// Then it lays each agent's running turn's start, which reads the
    /// activity those facts decide (`agent_state::turn_start`).
    pub(super) fn lay_hook_facts(
        &mut self,
        payload: &mut crate::sidebar::SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
    ) -> BTreeMap<String, crate::agent_hooks::PaneHookTokens> {
        let (tokens, moved) = {
            let mut facts = self
                .hook_facts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let tokens = facts.lay(payload, &key, &owns);
            (tokens, facts.take_laid_moved())
        };
        self.lay_turns(payload, key, owns, crate::links::now_ms());
        if moved {
            self.refresh_reported_accounts();
        }
        tokens
    }

    /// Where the turn of each of `payload`'s agents stands now
    /// (`AgentTurnSnapshot::phase`, `since_unix_ms`), by `payload`'s own pane
    /// id: this machine's agents, or those of `device`. The pass that
    /// publishes them lays the same turns again.
    pub(crate) fn turns_stand(
        &mut self,
        device: Option<&str>,
        mut payload: crate::sidebar::SessionSnapshotPayload,
    ) -> std::collections::HashMap<String, crate::labels::worker::TurnStands> {
        let key = |pane: &str| {
            device.map_or_else(
                || pane.to_owned(),
                |device| crate::address::scoped_pane_id(device, pane),
            )
        };
        // The payload speaks for no pane it does not list.
        self.lay_hook_facts(&mut payload, key, |_| false);
        payload
            .agents
            .into_iter()
            .filter_map(|agent| {
                let turn = agent.turn?.shown;
                Some((
                    agent.pane_id.or(agent.id)?,
                    crate::labels::worker::TurnStands {
                        phase: turn.phase,
                        since: turn.since_unix_ms,
                    },
                ))
            })
            .collect()
    }

    pub(in crate::runtime) fn lay_turns(
        &mut self,
        payload: &mut crate::sidebar::SessionSnapshotPayload,
        key: impl Fn(&str) -> String,
        owns: impl Fn(&str) -> bool,
        now: u64,
    ) {
        let waited = self.panes_shown_waiting();
        let observations = &self.delivery_observations;
        let ledger = self.delivery_ledger.as_ref().ok();
        let node = self.node.as_str();
        self.turns.lay(
            payload,
            key,
            owns,
            |pane| waited.contains(pane),
            |pane| {
                observations
                    .get(pane)
                    .map_or(0, |observation| observation.last_input_at_unix_ms)
            },
            |pane, agent| {
                let session = agent.lineage_session.as_deref()?;
                let record = ledger?.agents.iter().find(|record| {
                    !record.ended
                        && record.parent.is_some()
                        && record.actor.session.as_deref() == Some(session)
                        && record.pane_on(node) == pane
                })?;
                record.child_turn.or_else(|| {
                    // Candidates before the checkpoint stored the start as the
                    // end key. Reuse it and the saved end's rest boundary.
                    let end = record.end?;
                    Some(crate::agent_state::agent_turn::TurnCheckpoint {
                        number: end.turn,
                        started_at: Some(end.began_at.unwrap_or(end.turn)),
                        request: None,
                        previous_request: None,
                        previous_rest: None,
                        report_at_rest: None,
                        rested_at: Some(end.at.max(end.turn)),
                        waiting: false,
                    })
                })
            },
            now,
        );
    }

    /// The panes whose rows were last published waiting
    /// (`agent_state::agent_turn::settle`), this machine's and every
    /// device's, by the address the turns are kept under: their turn goes
    /// on when they work again.
    fn panes_shown_waiting(&self) -> std::collections::HashSet<String> {
        let waiting = |row: &&crate::model::SidebarAgentSnapshot| {
            row.turn.phase == crate::model::TurnPhase::Waiting
        };
        let local = self
            .snapshot
            .navigator
            .agents
            .iter()
            .filter(waiting)
            .map(|row| row.pane_id.clone());
        let devices = self.snapshot.status.remote.iter().flat_map(|remote| {
            remote
                .session
                .iter()
                .flat_map(|session| session.agents.iter())
                .filter(waiting)
                .map(|row| {
                    if crate::address::is_device_scoped(&row.pane_id) {
                        row.pane_id.clone()
                    } else {
                        crate::address::scoped_pane_id(&remote.target_id, &row.pane_id)
                    }
                })
        });
        local.chain(devices).collect()
    }

    /// Works out every pane's reported account again from the hook facts and
    /// the machines' lists, and which profiles' last start ran in another
    /// account (D-35); lays the warnings on the lists. Whether anything a
    /// row or a list shows moved.
    pub(crate) fn refresh_reported_accounts(&mut self) -> bool {
        // The panes that run a copy with a folder of its own: with no
        // variable set, its program works in that folder, not in the copied
        // agent's default account.
        let copies: BTreeMap<String, ProfileId> = self
            .agent_rows()
            .filter_map(|row| {
                let (_, (id, _)) = hide_agent_adapter::started_copy(&row.agent_kind)?;
                Some((row.pane_id.clone(), id))
            })
            .collect();
        let mut starts: BTreeMap<String, u64> = BTreeMap::new();
        let reported: Vec<(String, ReportedAccount)> = {
            let facts = self
                .hook_facts
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            facts
                .reported_accounts()
                .filter_map(|report| {
                    let kind = agent_id(report.runtime)?;
                    let device =
                        crate::address::pane_device(report.pane).unwrap_or(self.node.as_str());
                    let copy = copies.get(report.pane);
                    let account = self.account_reported(device, kind, report.variables, copy)?;
                    starts.insert(report.pane.to_owned(), report.start);
                    Some((
                        report.pane.to_owned(),
                        ReportedAccount {
                            kind: kind.to_owned(),
                            session: report.session.map(str::to_owned),
                            ..account
                        },
                    ))
                })
                .collect()
        };
        let reported: BTreeMap<String, ReportedAccount> = reported.into_iter().collect();
        // A start Hide made with a profile whose hook reports another
        // account: its program set a folder of its own. The profile's last
        // start decides, whatever its pane is called: one that reports its
        // own account again lifts the warning.
        let mut wrapper = self.wrapper_folders.clone();
        for (pane, account) in &reported {
            let Some(profile) = self
                .snapshot
                .ui_state
                .pane_launches
                .get(pane)
                .filter(|launch| agent_id(&launch.kind) == Some(account.kind.as_str()))
                .filter(|launch| {
                    launch.session.is_none()
                        || account.session.is_none()
                        || launch.session == account.session
                })
                .and_then(|launch| launch.profile.as_ref())
            else {
                continue;
            };
            let device = crate::address::pane_device(pane).unwrap_or(self.node.as_str());
            // A removed profile keeps no warning, even while an old pane
            // still reports the account it was started with.
            if !self
                .machine_profiles(device)
                .is_some_and(|list| list.profiles.iter().any(|listed| listed.id == profile.id.0))
            {
                continue;
            }
            let start = starts.get(pane).copied().unwrap_or(0);
            let elsewhere = profile.account != account.key;
            wrapper
                .entry((device.to_owned(), profile.id.0.clone()))
                .and_modify(|kept| {
                    if start > kept.0 {
                        *kept = (start, elsewhere);
                    }
                })
                .or_insert((start, elsewhere));
        }
        let rows_moved = reported != self.reported_accounts;
        if rows_moved {
            self.reported_edit = self.reported_edit.wrapping_add(1);
            // The rows of each machine whose panes moved are laid again.
            let machines: BTreeSet<Option<String>> = reported
                .iter()
                .filter(|(pane, account)| self.reported_accounts.get(*pane) != Some(account))
                .map(|(pane, _)| pane)
                .chain(
                    self.reported_accounts
                        .keys()
                        .filter(|pane| !reported.contains_key(*pane)),
                )
                .map(|pane| crate::address::pane_device(pane).map(str::to_owned))
                .collect();
            for machine in machines {
                match machine {
                    None => self.request_republish(),
                    Some(device) => {
                        if let Some(sync) = self
                            .remote_connections
                            .get(&device)
                            .and_then(|connection| connection.sync.as_ref())
                        {
                            sync.republish_waker().wake();
                        }
                    }
                }
            }
        }
        self.reported_accounts = reported;
        let warned_moved = wrapper != self.wrapper_folders;
        self.wrapper_folders = wrapper;
        // A list that came in since has none of the marks yet.
        let mut lists_moved = false;
        let devices: Vec<String> = self.kit_states.keys().cloned().collect();
        for device in devices {
            lists_moved |= self.lay_wrapper_folders(&device);
        }
        rows_moved || warned_moved || lists_moved
    }

    /// Marks each profile of `device`'s list whose last start ran in another
    /// account. Whether the list moved.
    pub(crate) fn lay_wrapper_folders(&mut self, device: &str) -> bool {
        let warned: BTreeSet<&str> = self
            .wrapper_folders
            .iter()
            .filter(|((machine, _), (_, warning))| machine == device && *warning)
            .map(|((_, id), _)| id.as_str())
            .collect();
        let Some(mut state) = self.kit_states.get(device).cloned() else {
            return false;
        };
        let Some(profiles) = state.profiles.as_mut() else {
            return false;
        };
        let mut moved = false;
        for profile in &mut profiles.profiles {
            let warn = warned.contains(profile.id.as_str());
            moved |= profile.wrapper_folder != warn;
            profile.wrapper_folder = warn;
        }
        moved && self.set_kit_state(device, state)
    }

    /// The account on `device` whose variables are `variables`, as the
    /// machine lists its profiles' (`ProfileSnapshot::account_variables`):
    /// the default account for none; `None` for variables no profile of the
    /// machine sets, an account Hide keeps nothing of (an unregistered
    /// folder, or the node's own default the variable already names). An
    /// agent that is `copy`, a copy with a folder of its own by its profile's
    /// id, runs there with no variable set, as a person types it.
    fn account_reported(
        &self,
        device: &str,
        kind: &str,
        variables: &[(String, String)],
        copy: Option<&ProfileId>,
    ) -> Option<ReportedAccount> {
        let blank = |key| ReportedAccount {
            kind: kind.to_owned(),
            session: None,
            key,
            named: None,
            start: None,
        };
        if variables.is_empty() {
            let own = copy.and_then(|id| {
                let own = self.machine_profiles(device)?.listed(kind, &id.0)?;
                let start = (ProfileId(own.id.clone()), own.name.clone());
                Some(ReportedAccount {
                    named: Some(start.clone()),
                    start: Some(start),
                    ..blank(own.account_key.clone()?)
                })
            });
            return Some(own.unwrap_or_else(|| blank(AccountKey::Default)));
        }
        let profiles = self.machine_profiles(device)?;
        let mut wanted = variables.to_vec();
        wanted.sort();
        // The account those variables name, as its node keyed it.
        let key = profiles
            .profiles
            .iter()
            .find(|profile| {
                agent_id(&profile.kind) == Some(kind)
                    && profile.startable
                    && !profile.account_variables.is_empty()
                    && {
                        let mut listed = profile.account_variables.clone();
                        listed.sort();
                        listed == wanted
                    }
            })?
            .account_key
            .clone()?;
        let matches = profiles.in_account(kind, &key);
        let first = matches.first()?;
        let pair = |profile: &crate::model::ProfileSnapshot| {
            (ProfileId(profile.id.clone()), profile.name.clone())
        };
        Some(ReportedAccount {
            named: (matches.len() == 1).then(|| pair(first)),
            start: Some(pair(first)),
            ..blank(key)
        })
    }
}
