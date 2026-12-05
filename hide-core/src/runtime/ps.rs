//! `hide ps`: every live pane by project, checkout and tab, the agent each
//! holds, and the registered agents no pane holds. It reads what the core
//! already publishes (the navigator, its agent rows, the mission map) and
//! the delivery ledger, and asks the engine nothing. Only owned rows are taken
//! under the lock (`Runtime::ps_rows`); the ledger join runs after it
//! (`PsRows::answer`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crate::coordination::{RegistrationFacts, life};
use crate::delivery::answer::{Ps, PsAgent, PsMission, PsPane, PsState, Runtime as Life};
use crate::delivery::ledger::Ledger;
use crate::model::SidebarAgentSnapshot;

use super::Runtime;

/// What `hide ps` takes from the runtime under its lock.
pub(crate) struct PsRows {
    panes: Vec<PsPane>,
    /// Agent rows whose pane is in no tab: a sleeping agent's, or one whose
    /// pane the navigator has not placed.
    loose: Vec<PsAgent>,
    /// The lineage session each pane's agent runs, which tells its
    /// registration from an older one on the same pane.
    sessions: HashMap<(String, String), String>,
    disconnected: HashSet<String>,
    /// Open missions' workers, by registration id.
    workers: HashMap<String, PsMission>,
    missions_unreadable: bool,
    ledger: Arc<Ledger>,
    /// The registrations Hide holds asleep, read with the ledger.
    sleeping: RegistrationFacts,
    /// For an own-mode bot, the registrations of its own work, the only
    /// ones it lists (mission-87); `None` lists every one.
    only: Option<HashSet<String>>,
    /// The caller's machine, which the answer names each pane relative to.
    device: String,
}

/// A pane id as the navigator spells it, as its machine and its own id.
fn split_pane(node: &str, scoped: &str) -> (String, String) {
    let (machine, pane) = crate::address::split_pane(node, scoped);
    (machine.to_owned(), pane.to_owned())
}

impl Runtime {
    /// The rows `hide ps` answers from, for a caller on `device` in `pane`.
    pub(crate) fn ps_rows(&self, device: &str, pane: &str) -> Result<PsRows, String> {
        let ledger = self.delivery_state()?;
        let only = self.own_work(pane).map(|own| own.agents);
        let sleeping = self.sleeping_registrations(&ledger.agents);
        let node = self.node.as_str();
        let navigator = &self.snapshot.navigator;
        let disconnected: HashSet<String> = self
            .snapshot
            .status
            .remote
            .iter()
            .filter(|remote| remote.state != "connected")
            .map(|remote| remote.target_id.clone())
            .collect();
        let you = split_pane(device, pane);
        let mut conductors = HashMap::new();
        let mut workers = HashMap::new();
        for mission in self
            .snapshot
            .missions
            .items
            .iter()
            .filter(|mission| mission.status.open())
        {
            let role = |role: &str| PsMission {
                id: mission.id.clone(),
                title: mission.title.clone(),
                role: role.to_owned(),
            };
            // Only while the Conductor's pane runs its session: another
            // agent in that pane is not the Conductor. A Conductor's pane id
            // is scoped unless the pane is on this machine.
            if mission.conductor.present {
                conductors.insert(
                    split_pane(node, &mission.conductor.pane_id),
                    role("conductor"),
                );
            }
            for node in &mission.nodes {
                if let Some(agent) = &node.agent_id {
                    workers.insert(agent.clone(), role(&node.key));
                }
            }
        }
        let row = |row: &SidebarAgentSnapshot, machine: &str, pane: &str| PsAgent {
            id: None,
            name: row.given_name.clone(),
            kind: row.definition_id().to_owned(),
            state: if disconnected.contains(machine) {
                PsState::Disconnected
            } else {
                row.mark.into()
            },
            label: Some(row.identity_label.clone()).filter(|label| !label.is_empty()),
            line: row.detail.clone(),
            machine: machine.to_owned(),
            pane: pane.to_owned(),
            parent_machine: None,
            parent_pane: None,
            parent: None,
            origin_tool: None,
            watched_by: None,
            mission: conductors
                .get(&(machine.to_owned(), pane.to_owned()))
                .cloned(),
            project: None,
        };
        // This machine's projects and agent rows are the navigator's; each
        // device's are its remote session's, kept while it does not answer.
        let label = |device: &str| {
            navigator
                .devices
                .iter()
                .find(|row| row.id == device)
                .and_then(|row| row.label.clone())
                .unwrap_or_else(|| device.to_owned())
        };
        let sources: Vec<_> = std::iter::once((None, &navigator.workspaces, &navigator.agents))
            .chain(self.snapshot.status.remote.iter().filter_map(|remote| {
                let session = remote.session.as_ref()?;
                Some((
                    Some(label(&remote.target_id)),
                    &session.workspaces,
                    &session.agents,
                ))
            }))
            .collect();
        let mut panes = Vec::new();
        let mut loose = Vec::new();
        let mut sessions = HashMap::new();
        for (machine_label, workspaces, agents) in sources {
            let rows: HashMap<&str, &SidebarAgentSnapshot> = agents
                .iter()
                .map(|agent| (agent.pane_id.as_str(), agent))
                .collect();
            let mut placed = HashSet::new();
            for workspace in workspaces {
                for checkout in &workspace.checkouts {
                    for tab in &checkout.tabs {
                        for pane in &tab.panes {
                            let (machine, raw) = split_pane(node, &pane.id);
                            let agent = rows.get(pane.id.as_str()).map(|agent| {
                                placed.insert(pane.id.as_str());
                                let mut found = row(agent, &machine, &raw);
                                if let Some(parent) = &agent.lineage_parent_pane_id {
                                    let (machine, pane) = split_pane(node, parent);
                                    found.parent_machine = Some(machine);
                                    found.parent_pane = Some(pane);
                                }
                                found
                            });
                            panes.push(PsPane {
                                you: (machine.as_str(), raw.as_str())
                                    == (you.0.as_str(), you.1.as_str()),
                                machine,
                                machine_label: machine_label.clone(),
                                project: workspace.label.clone(),
                                project_path: workspace.path.clone(),
                                checkout: checkout
                                    .branch
                                    .clone()
                                    .unwrap_or_else(|| checkout.label.clone()),
                                checkout_path: checkout.path.clone(),
                                worktree: checkout.is_worktree,
                                tab: tab.label.clone(),
                                tab_id: tab.id.clone(),
                                pane: raw,
                                title: agent
                                    .is_none()
                                    .then(|| {
                                        pane.engine_label
                                            .clone()
                                            .or_else(|| pane.terminal_title.clone())
                                    })
                                    .flatten(),
                                agent,
                            });
                        }
                    }
                }
            }
            for agent in agents {
                let key = split_pane(node, &agent.pane_id);
                if let Some(session) = &agent.lineage_session {
                    sessions.insert(key.clone(), session.clone());
                }
                if !placed.contains(agent.pane_id.as_str()) {
                    loose.push(row(agent, &key.0, &key.1));
                }
            }
        }
        Ok(PsRows {
            panes,
            loose,
            sessions,
            disconnected,
            workers,
            missions_unreadable: self.snapshot.missions.failed.is_some(),
            ledger,
            sleeping,
            only,
            device: device.to_owned(),
        })
    }
}

impl PsRows {
    /// The answer, joined with the delivery ledger off the runtime's lock;
    /// `all` adds the ended registrations.
    pub(crate) fn answer(self, all: bool) -> Ps {
        let Self {
            mut panes,
            loose,
            sessions,
            disconnected,
            workers,
            missions_unreadable,
            ledger,
            sleeping,
            only,
            device,
        } = self;
        let mut used = HashSet::new();
        let mut join = |agent: &mut PsAgent| {
            let key = (agent.machine.clone(), agent.pane.clone());
            let session = sessions.get(&key);
            // The newest live registration of the agent the pane runs now.
            let Some(record) = ledger.agents.iter().rev().find(|record| {
                !record.ended
                    && record.machine == agent.machine
                    && record.pane == agent.pane
                    && session.is_none_or(|session| record.actor.session.as_ref() == Some(session))
            }) else {
                return;
            };
            used.insert(record.id.clone());
            agent.state = registered(
                life(record, &sleeping),
                disconnected.contains(&agent.machine),
                Some(agent.state),
            );
            agent.id = Some(record.id.clone());
            agent.name = Some(record.wire_name().to_owned());
            agent.parent = record.parent.clone();
            agent.origin_tool = crate::coordination::origin_tool(record, &ledger);
            agent.project = record.project.clone();
            agent.watched_by = watcher(&ledger, record);
            if agent.mission.is_none() {
                agent.mission = workers.get(&record.id).cloned();
            }
        };
        for pane in &mut panes {
            if let Some(agent) = &mut pane.agent {
                join(agent);
            }
        }
        let mut agents: Vec<PsAgent> = loose
            .into_iter()
            .map(|mut agent| {
                join(&mut agent);
                agent
            })
            .collect();
        let shown = |id: &str| only.as_ref().is_none_or(|only| only.contains(id));
        let own = |agent: &PsAgent| agent.id.as_deref().is_some_and(shown);
        if only.is_some() {
            panes.retain(|pane| pane.agent.as_ref().is_some_and(own));
            agents.retain(own);
        }
        agents.extend(
            ledger
                .agents
                .iter()
                .filter(|record| {
                    !used.contains(&record.id) && (all || !record.ended) && shown(&record.id)
                })
                .map(|record| PsAgent {
                    id: Some(record.id.clone()),
                    name: Some(record.wire_name().to_owned()),
                    kind: record.actor.kind.clone(),
                    state: registered(
                        life(record, &sleeping),
                        disconnected.contains(&record.machine),
                        None,
                    ),
                    label: None,
                    line: None,
                    machine: record.machine.clone(),
                    pane: record.pane.clone(),
                    parent_machine: None,
                    parent_pane: None,
                    parent: record.parent.clone(),
                    origin_tool: crate::coordination::origin_tool(record, &ledger),
                    watched_by: (!record.ended).then(|| watcher(&ledger, record)).flatten(),
                    mission: workers.get(&record.id).cloned(),
                    project: record.project.clone(),
                }),
        );
        // Rows are joined by machine and engine id above; the answer names
        // each pane as the caller uses it, a parent's pane the same way, so
        // `(machine, pane)` still links a child to its parent.
        let address = |machine: &str, pane: &mut String| {
            *pane =
                crate::address::pane_for_caller(crate::address::Reader::On(&device), machine, pane);
        };
        let address_agent = |agent: &mut PsAgent| {
            address(&agent.machine, &mut agent.pane);
            if let (Some(machine), Some(pane)) = (&agent.parent_machine, &mut agent.parent_pane) {
                address(machine, pane);
            }
        };
        for pane in &mut panes {
            address(&pane.machine, &mut pane.pane);
            if let Some(agent) = &mut pane.agent {
                address_agent(agent);
            }
        }
        agents.iter_mut().for_each(address_agent);
        Ps {
            panes,
            agents,
            missions_unreadable,
        }
    }
}

/// A registered agent's state: its life (`coordination::life`, the answer
/// `hide agent list` gives too) first, then a machine that does not answer,
/// then the mark of the row that draws it while it runs, `unknown` with none.
fn registered(life: Life, disconnected: bool, mark: Option<PsState>) -> PsState {
    match life {
        Life::Ended => PsState::Ended,
        _ if disconnected => PsState::Disconnected,
        Life::Asleep => PsState::Asleep,
        Life::Closed => PsState::Closed,
        Life::Running => mark.unwrap_or(PsState::Unknown),
    }
}

fn watcher(ledger: &Ledger, record: &crate::coordination::AgentRecord) -> Option<String> {
    ledger
        .watches
        .iter()
        .find(|watch| watch.target.same_identity(&record.actor))
        .map(|watch| crate::coordination::wire_name(ledger, &watch.parent))
}
