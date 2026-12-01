//! The runtime's half of copying one machine's settings onto another
//! (mission-121, `crate::settings_copy`).
//!
//! On the machine whose Settings show the copy (B): a view of B that a
//! machine opening B seats asks for that machine's settings
//! (`settings_copy_ask`), a worker asks its core off the lock and settles
//! the preview under it, and the chosen items are written by the methods
//! their Settings pages' events use (`settings_copy_apply`), so each keeps
//! its own checks. The profiles go first, through the node as `hide agent
//! profile` changes them and off the lock, since the models and Hide AI name
//! profiles by name. The store of skills and MCP servers is asked for once
//! it is chosen, off the lock (`CoreLink::store`), and taken in by this
//! machine's own kit worker as one pass; its row, and the copy, end when
//! that pass answers. What is left to do here is read again before each
//! publish from what this machine already knows.
//!
//! On the machine copied from (A): its core hands [`Settings`] and its
//! store only to a machine it holds an active grant to open
//! (`access::settings_admit`).

use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use super::Runtime;
use super::appearance::AppearanceSet;
use super::look::LookScreen;
use crate::agent_profiles::ProfileCommand;
use crate::settings_copy::{
    AgentOn, AiItem, Appearance, Applying, CopyRow, CopyState, FollowUp, HideAi, IssueLink, Item,
    Labs, Mission, Model, NotCopied, Outcome, Profile, RowFailure, Settings, SettingsCopy,
    SleepAfter, StoreItem,
};

/// How long the other machine's core has to hand its settings: a read
/// crossing two machines (`peer_core::READ_WITHIN`).
const ASK_WITHIN: Duration = Duration::from_secs(15);

/// How long the other machine has to read its store and hand it over: its
/// kit worker reads it after any work it has (a store pass may fetch for
/// three minutes, `kit::STORE_TIMEOUT`), and up to the 30 MiB one copy
/// carries crosses after.
const STORE_WITHIN: Duration = Duration::from_secs(6 * 60);

/// `settings_copy_ask`: a view asks for its machine's settings. It names
/// nothing: the machine is the view's own, which hided says.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsCopyAskPayload {}

/// `settings_copy_apply`: the items the operator chose, a retry included.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SettingsCopyApplyPayload {
    items: Vec<Item>,
}

fn log(kind: &str, key: &str, detail: Value) {
    crate::diagnostic!(json!({
        "component": "settings_copy",
        "kind": kind,
        "peer": key.get(..16).unwrap_or(key),
        "detail": detail,
    }));
}

impl Runtime {
    /// This machine's settings for machine `key` to copy: answered only to a
    /// machine this one holds an active grant to open.
    pub(crate) fn core_settings(&self, key: &str) -> Result<Value, String> {
        let machine = self.peer_keyed(key)?;
        crate::access::settings_admit(machine)?;
        serde_json::to_value(self.copyable_settings()).map_err(|_| "invalid_response".to_owned())
    }

    /// What this machine's settings are, as another machine may copy them:
    /// the one value A hands and B compares with. An item this machine
    /// cannot say now is left out.
    pub(super) fn copyable_settings(&self) -> Settings {
        let ui = &self.snapshot.ui_state;
        let conductor = &ui.conductor_settings;
        let profiles = self.machine_profiles(self.node.as_str());
        let profile_name = |agent: &str, id: &hide_agent_adapter::ProfileId| {
            crate::launch::listed(agent, id, profiles).map(|(_, name)| name)
        };
        let models = conductor
            .candidates
            .iter()
            .map(|candidate| {
                let profile = match &candidate.profile {
                    Some(id) if !id.is_default() => Some(profile_name(&candidate.agent, id)?),
                    _ => None,
                };
                Some(Model {
                    agent: candidate.agent.clone(),
                    profile,
                    model: candidate.model.clone(),
                    effort: candidate.effort.clone(),
                    purpose: candidate.purpose.clone(),
                })
            })
            .collect::<Option<Vec<_>>>();
        let hide_ai = self.ai_settings.as_ref().and_then(|ai| {
            let item = |item: &hide_ai::Item| {
                let profile = match &item.profile {
                    Some(id) => Some(profile_name(item.provider.agent(), id)?),
                    None => None,
                };
                Some(AiItem {
                    agent: item.provider.as_str().to_owned(),
                    profile,
                    model: ai.effective_model(item).to_owned(),
                })
            };
            Some(HideAi {
                enabled: ai.enabled,
                runs_on: match ai.chosen {
                    true => Some(item(&ai.runs_on)?),
                    false => None,
                },
                fallback: ai
                    .fallback
                    .iter()
                    .map(|entry| item(&entry.item))
                    .collect::<Option<_>>()?,
            })
        });
        // Only an installed agent's switch is a choice: one this machine
        // does not have says nothing of the other's.
        let agents = Some(self.own_kit_agents())
            .filter(|agents| !agents.is_empty())
            .map(|agents| {
                agents
                    .iter()
                    .filter(|agent| agent.availability == hide_kit::Availability::Available)
                    .map(|agent| AgentOn {
                        agent: agent.id.clone(),
                        on: agent.enabled,
                    })
                    .collect()
            });
        let profiles = profiles
            .filter(|listed| listed.state == crate::model::ProfilesState::Listed)
            .map(|listed| {
                listed
                    .profiles
                    .iter()
                    .filter(|profile| profile.startable)
                    .map(|profile| Profile {
                        agent: profile.kind.clone(),
                        name: profile.name.clone(),
                        account: profile
                            .account
                            .as_deref()
                            .map(|account| self.portable(account)),
                        program: profile.program.clone(),
                        variables: profile.env_keys.clone(),
                    })
                    .collect()
            });
        Settings {
            appearance: Some(Appearance {
                color_theme: ui.color_theme,
                theme: ui.theme,
                accent_hex: ui.accent_hex.clone(),
                font_size: ui.font_size,
                terminal_font_size: ui.terminal_font_size,
                terminal_font_family: ui.terminal_font_family.clone(),
                rail_counts_shown: ui.rail_counts_shown,
            }),
            mission: Some(Mission {
                concurrency: conductor.concurrency,
                default_scope: conductor.default_scope,
                clean_merged: conductor.clean_merged,
                default_strength: conductor.default_strength,
            }),
            models,
            hide_ai,
            sleep_after: Some(SleepAfter {
                hours: ui.agent_sleep_after_hours,
            }),
            issue_link: Some(IssueLink {
                closes_instruction: ui.issue_settings.closes_instruction,
            }),
            labs: self.desk_enabled().map(|desk| Labs { desk }),
            skills: self.copyable_store(),
            agents,
            profiles,
        }
    }

    /// This machine's store of skills and MCP servers as its last report
    /// lists it; nothing while it was not read.
    fn copyable_store(&self) -> Option<Vec<StoreItem>> {
        let report = self
            .kit_states
            .get(self.node.as_str())?
            .store
            .as_ref()
            .filter(|report| report.refused.is_none())?;
        Some(
            report
                .items
                .iter()
                .map(|item| StoreItem {
                    kind: item.kind,
                    name: item.name.clone(),
                    source: item.source.carried(),
                    on: item.on,
                    off_for: item.off_for.clone(),
                    digest: item.digest.clone(),
                })
                .collect(),
        )
    }

    /// A folder written so it names the same place on another machine:
    /// under this machine's home as `~/…` by the wire rule
    /// (`hide_platform::path::wire_relative`), which a profile's add expands
    /// there, with a final `/` kept as Claude keys its sign-in by it; an omp
    /// name, or a folder anywhere else, as it is.
    fn portable(&self, account: &str) -> String {
        let Ok(wire) = hide_platform::path::to_wire(std::path::Path::new(account)) else {
            return account.to_owned();
        };
        let (folder, slash) = match wire.strip_suffix('/') {
            Some(folder) if !folder.is_empty() => (folder, "/"),
            _ => (wire.as_str(), ""),
        };
        self.machine_homes(self.node.as_str())
            .iter()
            .find_map(|home| hide_platform::path::wire_relative(home, folder).ok())
            .map_or_else(
                || account.to_owned(),
                |below| match below.is_root() {
                    true => format!("~{slash}"),
                    false => format!("~/{below}{slash}"),
                },
            )
    }

    fn own_kit_agents(&self) -> &[crate::model::KitAgentSnapshot] {
        self.kit_states
            .get(self.node.as_str())
            .map_or(&[], |kit| kit.agents.as_slice())
    }

    /// `settings_copy_ask`: the view this event came from asks for its
    /// machine's settings. Only a view of a connected machine that opens
    /// this one, and whose build copies, asks; anything else is logged.
    pub(super) fn ask_settings_copy(&mut self, _: SettingsCopyAskPayload) -> bool {
        let Some(LookScreen::View(key)) = self.look.pressed_on() else {
            log("settings_copy.not_a_view", "", json!({}));
            return false;
        };
        let offered = self.peer_keyed(&key).is_ok_and(|machine| {
            machine.connected
                && machine.settings_copy
                && machine.opened_by == Some(crate::peer_machines::PeerOpenedBy::Active)
        });
        if !offered {
            log("settings_copy.not_offered", &key, json!({}));
            return false;
        }
        let copies = &self.snapshot.status.settings_copy;
        if copies
            .get(&key)
            .is_some_and(|copy| matches!(copy.state, CopyState::Asking | CopyState::Applying))
        {
            return false;
        }
        // One copy per machine that opens this one, and those are capped
        // where they are paired; the cap here only bounds memory.
        if !copies.contains_key(&key) && copies.len() >= crate::peer_machines::MAX_PEERS {
            log("settings_copy.too_many", &key, json!({}));
            return false;
        }
        self.snapshot.status.settings_copy.insert(
            key.clone(),
            SettingsCopy {
                state: CopyState::Asking,
                from: None,
                rows: Vec::new(),
                follow_ups: Vec::new(),
                applying: None,
            },
        );
        let (Some(link), Some(context)) = (self.core_link(), self.worker_context.clone()) else {
            self.settle_settings_offer(&key, Err("machine_unavailable".to_owned()));
            return true;
        };
        let asked = key.clone();
        let spawned = std::thread::Builder::new()
            .name("hide-core-settings-copy".to_owned())
            .spawn(move || {
                let answer = link.settings(&asked, ASK_WITHIN);
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = runtime
                    .lock()
                    .map(|mut runtime| runtime.settle_settings_offer(&asked, answer))
                    .unwrap_or(false);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            self.settle_settings_offer(&key, Err(error.to_string()));
        }
        true
    }

    /// What machine `key` answered: its settings, each item compared with
    /// this machine's, or the refusal, which is logged.
    pub(super) fn settle_settings_offer(
        &mut self,
        key: &str,
        answer: Result<Value, String>,
    ) -> bool {
        if self
            .snapshot
            .status
            .settings_copy
            .get(key)
            .is_none_or(|copy| copy.state != CopyState::Asking)
        {
            return false;
        }
        let offered = answer.and_then(|answer| {
            let (from, left_out) =
                Settings::read(answer).ok_or_else(|| "invalid_response".to_owned())?;
            if !left_out.is_empty() {
                let left_out: Vec<&str> = left_out.iter().map(|item| item.as_str()).collect();
                log(
                    "settings_copy.items_left_out",
                    key,
                    json!({"items": left_out}),
                );
            }
            Ok(from)
        });
        let copy = match offered {
            Ok(from) => {
                let here = self.copyable_settings();
                let own = self.own_kit_agents();
                SettingsCopy {
                    state: CopyState::Offered,
                    rows: from
                        .items()
                        .map(|item| CopyRow {
                            item,
                            same: same(item, &from, &here),
                            outcome: None,
                            not_installed: not_installed(item, &from, own),
                            not_copied: Vec::new(),
                            failure: None,
                        })
                        .collect(),
                    from: Some(from),
                    follow_ups: Vec::new(),
                    applying: None,
                }
            }
            Err(code) => {
                log("settings_copy.ask_failed", key, json!({"code": code}));
                SettingsCopy {
                    state: CopyState::Failed,
                    from: None,
                    rows: Vec::new(),
                    follow_ups: Vec::new(),
                    applying: None,
                }
            }
        };
        self.snapshot
            .status
            .settings_copy
            .insert(key.to_owned(), copy);
        true
    }

    /// `settings_copy_apply`: writes the chosen items of the view's copy.
    pub(super) fn apply_settings_copy(&mut self, payload: SettingsCopyApplyPayload) -> bool {
        let Some(LookScreen::View(key)) = self.look.pressed_on() else {
            log("settings_copy.not_a_view", "", json!({}));
            return false;
        };
        let Some(copy) = self.snapshot.status.settings_copy.get_mut(&key) else {
            log("settings_copy.nothing_offered", &key, json!({}));
            return false;
        };
        let (Some(from), CopyState::Offered | CopyState::Applied) = (copy.from.clone(), copy.state)
        else {
            return false;
        };
        let chosen: Vec<Item> = Item::ALL
            .into_iter()
            .filter(|item| payload.items.contains(item))
            .filter(|item| copy.rows.iter().any(|row| row.item == *item))
            .collect();
        if chosen.is_empty() {
            return false;
        }
        copy.state = CopyState::Applying;
        for row in copy
            .rows
            .iter_mut()
            .filter(|row| chosen.contains(&row.item))
        {
            row.outcome = None;
            row.not_copied.clear();
            row.failure = None;
        }
        copy.applying = Some(Applying {
            chosen: chosen.clone(),
            ..Applying::default()
        });
        let profiles = match chosen.contains(&Item::Profiles) {
            true => self.profile_commands(from.profiles.as_deref().unwrap_or_default()),
            false => Vec::new(),
        };
        let store = chosen.contains(&Item::Skills);
        if profiles.is_empty() && !store {
            self.finish_settings_copy(&key, &chosen, Vec::new(), None);
            return true;
        }
        let link = self.core_link();
        let Some(context) = self.worker_context.clone() else {
            let unavailable = "runtime_unavailable".to_owned();
            let refused = match profiles.is_empty() {
                true => Vec::new(),
                false => vec![unavailable.clone()],
            };
            let store = store.then_some(Err(unavailable));
            self.finish_settings_copy(&key, &chosen, refused, store);
            return true;
        };
        let node = self.node.as_str().to_owned();
        let applying = key.clone();
        let items = chosen.clone();
        let spawned = std::thread::Builder::new()
            .name("hide-core-settings-copy".to_owned())
            .spawn(move || {
                // One profile change at a time, each through the node as
                // `hide agent profile` runs it, off the lock.
                let mut refused = Vec::new();
                for command in profiles {
                    let Some(runtime) = context.runtime.upgrade() else {
                        return;
                    };
                    let prepared = runtime
                        .lock()
                        .map_err(|_| "runtime_unavailable".to_owned())
                        .and_then(|mut runtime| {
                            runtime.prepare_agent_profile_command(&node, command)
                        });
                    drop(runtime);
                    if let Err(code) = prepared.and_then(|prepared| prepared.run().map(drop)) {
                        refused.push(code);
                    }
                }
                // The other machine's store, read there, handed over a
                // stream of its own and read here as its export once, off
                // the lock.
                let store = store.then(|| {
                    let bytes = match &link {
                        Some(link) => link.store(&applying, STORE_WITHIN),
                        None => Err("machine_unavailable".to_owned()),
                    }?;
                    serde_json::from_slice::<hide_kit::store::StoreExport>(&bytes)
                        .map_err(|_| "invalid_response".to_owned())
                });
                let Some(runtime) = context.runtime.upgrade() else {
                    return;
                };
                let changed = runtime
                    .lock()
                    .map(|mut runtime| {
                        runtime.finish_settings_copy(&applying, &items, refused, store)
                    })
                    .unwrap_or(false);
                if changed {
                    context.notifier.notify();
                }
            });
        if let Err(error) = spawned {
            log(
                "settings_copy.not_started",
                &key,
                json!({"reason": error.to_string()}),
            );
            let store = chosen
                .contains(&Item::Skills)
                .then(|| Err("thread_unavailable".to_owned()));
            self.finish_settings_copy(&key, &chosen, vec![error.to_string()], store);
        }
        true
    }

    /// The `hide agent profile` changes that make this machine's profiles
    /// hold each of `wanted`: an add for one it lacks, each variable named
    /// with no value, and for one it has an edit of its program and of the
    /// variables it lacks, which leaves every value it holds as it is.
    fn profile_commands(&self, wanted: &[Profile]) -> Vec<ProfileCommand> {
        let listed = self.machine_profiles(self.node.as_str());
        let empty = |names: Vec<&String>| -> Vec<String> {
            names.into_iter().map(|name| format!("{name}=")).collect()
        };
        wanted
            .iter()
            .filter_map(|profile| {
                let have = listed.and_then(|listed| {
                    listed
                        .profiles
                        .iter()
                        .find(|have| have.kind == profile.agent && have.name == profile.name)
                });
                let Some(have) = have else {
                    return Some(ProfileCommand::Add {
                        machine: None,
                        kind: profile.agent.clone(),
                        name: profile.name.clone(),
                        account: profile.account.clone(),
                        program: profile.program.clone(),
                        env: empty(profile.variables.iter().collect()),
                        default: false,
                    });
                };
                let missing = empty(
                    profile
                        .variables
                        .iter()
                        .filter(|name| !have.env_keys.contains(name))
                        .collect(),
                );
                (have.program != profile.program || !missing.is_empty()).then(|| {
                    ProfileCommand::Edit {
                        machine: None,
                        kind: profile.agent.clone(),
                        name: profile.name.clone(),
                        rename: None,
                        program: profile.program.clone(),
                        no_program: profile.program.is_none(),
                        env: missing,
                        unset_env: Vec::new(),
                    }
                })
            })
            .collect()
    }

    /// Writes the chosen items other than the profiles, which went first,
    /// and says how each ended: it now reads as the other machine's, or it
    /// failed, and why is logged. The other machine's store, when it was
    /// chosen and came, is queued for this machine's kit worker, and the
    /// copy ends when that pass answers ([`Runtime::settings_copy_store_ended`]).
    pub(super) fn finish_settings_copy(
        &mut self,
        key: &str,
        chosen: &[Item],
        refused: Vec<String>,
        store: Option<Result<hide_kit::store::StoreExport, String>>,
    ) -> bool {
        let Some(from) = self
            .snapshot
            .status
            .settings_copy
            .get(key)
            .filter(|copy| copy.state == CopyState::Applying)
            .and_then(|copy| copy.from.clone())
        else {
            return false;
        };
        let mut failed: Vec<(Item, String)> = Vec::new();
        if !refused.is_empty() {
            failed.push((Item::Profiles, refused.join(",")));
        }
        for item in chosen
            .iter()
            .filter(|item| !matches!(item, Item::Profiles | Item::Skills))
        {
            if let Err(code) = self.write_item(*item, &from) {
                failed.push((*item, code));
            }
        }
        let skills = store.map(|store| self.take_in_store(key, store));
        let here = self.copyable_settings();
        let own = self.own_kit_agents().to_vec();
        let Some(copy) = self.snapshot.status.settings_copy.get_mut(key) else {
            return true;
        };
        for row in copy.rows.iter_mut() {
            row.same = same(row.item, &from, &here);
            row.not_installed = not_installed(row.item, &from, &own);
            if !chosen.contains(&row.item) {
                continue;
            }
            if row.item == Item::Skills {
                // Its store pass answers it, unless it ended here.
                if let Some(Some(ended)) = &skills {
                    settle_skills(row, ended.clone());
                }
                continue;
            }
            let refused = failed.iter().any(|(item, _)| *item == row.item);
            // The kit's switch is queued, and its row says when it is done.
            let written = !refused && (row.item == Item::Agents || row.same);
            row.outcome = Some(match written {
                true => Outcome::Copied,
                false => {
                    if !refused {
                        failed.push((row.item, "differs_after_write".to_owned()));
                    }
                    Outcome::Failed
                }
            });
        }
        if !failed.is_empty() {
            let failed: Vec<Value> = failed
                .iter()
                .map(|(item, code)| json!({"item": item.as_str(), "code": code}))
                .collect();
            log("settings_copy.items_failed", key, json!(failed));
        }
        if !matches!(skills, Some(None)) {
            self.close_settings_copy(key);
        }
        true
    }

    /// The other machine's store as it came: queued for this machine's kit
    /// worker as one pass (`None`, the row waits for it), or how the row
    /// ends now: every item the other machine left out failing alone, or
    /// the whole row with why.
    fn take_in_store(
        &mut self,
        key: &str,
        store: Result<hide_kit::store::StoreExport, String>,
    ) -> Option<Result<Vec<NotCopied>, RowFailure>> {
        let export = match store {
            Ok(export) => export,
            Err(code) => {
                log("settings_copy.store_not_handed", key, json!({"code": code}));
                // A link that dropped, a wait that ran out or a machine that
                // no longer lets this one in says the copy did not get
                // through; anything else (no kit there, a store past what
                // one copy carries, one this build cannot read, no room)
                // says it failed, since trying the link again changes
                // nothing.
                let failure = match code.as_str() {
                    "machine_unavailable"
                    | "delivery_timeout"
                    | "store_timeout"
                    | "store_unavailable"
                    | "machine_not_permitted" => RowFailure::ConnectionEnded,
                    _ => RowFailure::Failed,
                };
                return Some(Err(failure));
            }
        };
        if let Some(refusal) = export.refused {
            log(
                "settings_copy.store_refused",
                key,
                json!({"cause": refusal.cause, "reason": refusal.reason}),
            );
            return Some(Err(RowFailure::Failed));
        }
        let left_out: Vec<NotCopied> = export
            .left_out
            .into_iter()
            .map(|left| NotCopied {
                kind: left.kind,
                name: left.name,
                cause: left.refusal.cause,
            })
            .collect();
        if export.items.is_empty() {
            return Some(Ok(left_out));
        }
        let request = format!(
            "settings-copy-{}-{}",
            key.get(..16).unwrap_or(key),
            super::kit_store::kit_store_now_ms()
        );
        if let Err(code) = self.receive_store(&request, export.items) {
            log("settings_copy.store_not_queued", key, json!({"code": code}));
            return Some(Err(RowFailure::Failed));
        }
        if let Some(applying) = self
            .snapshot
            .status
            .settings_copy
            .get_mut(key)
            .and_then(|copy| copy.applying.as_mut())
        {
            applying.store_request = Some(request);
            applying.left_out = left_out;
        }
        None
    }

    /// A store pass reached its end: when it is the one a copy waits on,
    /// its row says what did not arrive, and the copy ends.
    pub(super) fn settings_copy_store_ended(&mut self, answer: &crate::model::StoreAnswer) {
        let Some((key, left_out)) =
            self.snapshot
                .status
                .settings_copy
                .iter()
                .find_map(|(key, copy)| {
                    let applying = copy.applying.as_ref()?;
                    (applying.store_request.as_deref() == Some(answer.request_id.as_str()))
                        .then(|| (key.clone(), applying.left_out.clone()))
                })
        else {
            return;
        };
        let ended = match (&answer.refused, answer.state) {
            (Some(refusal), _) => {
                log(
                    "settings_copy.store_pass_refused",
                    &key,
                    json!({"cause": refusal.cause, "reason": refusal.reason}),
                );
                Err(RowFailure::Failed)
            }
            (None, _) => {
                let mut not_copied = left_out;
                for outcome in &answer.outcomes {
                    if let (hide_kit::store::StoreChange::Receive { item }, Some(refusal)) =
                        (&outcome.change, &outcome.refused)
                    {
                        not_copied.push(NotCopied {
                            kind: item.kind,
                            name: item.name.clone(),
                            cause: refusal.cause,
                        });
                    }
                }
                Ok(not_copied)
            }
        };
        if let Some(row) = self
            .snapshot
            .status
            .settings_copy
            .get_mut(&key)
            .and_then(|copy| copy.rows.iter_mut().find(|row| row.item == Item::Skills))
        {
            settle_skills(row, ended);
        }
        self.close_settings_copy(&key);
    }

    /// Every chosen row has ended: the copy is applied, counted once, and
    /// what is left to do here is read.
    fn close_settings_copy(&mut self, key: &str) {
        let Some(copy) = self.snapshot.status.settings_copy.get_mut(key) else {
            return;
        };
        let chosen = copy
            .applying
            .take()
            .map(|applying| applying.chosen)
            .unwrap_or_default();
        copy.state = CopyState::Applied;
        let ended = |outcome: Outcome| {
            copy.rows
                .iter()
                .filter(|row| chosen.contains(&row.item) && row.outcome == Some(outcome))
                .count()
        };
        let (copied, not_copied) = (ended(Outcome::Copied), ended(Outcome::Failed));
        let not_arrived: Vec<Value> = copy
            .rows
            .iter()
            .flat_map(|row| &row.not_copied)
            .map(|item| json!({"kind": item.kind, "name": item.name, "cause": item.cause}))
            .collect();
        if !not_arrived.is_empty() {
            log("settings_copy.store_items_failed", key, json!(not_arrived));
        }
        if let Some(sink) = &self.product_analytics {
            // Ten items at most, so a count always fits.
            sink.capture(crate::product_analytics::Event::SettingsCopied {
                copied: u8::try_from(copied).unwrap_or(u8::MAX),
                failed: u8::try_from(not_copied).unwrap_or(u8::MAX),
            });
        }
        // The sign-ins the follow-ups read are asked again now.
        self.ask_ai_catalog_read();
        self.refresh_settings_copy();
    }

    /// Writes one item by the method its Settings page's event uses. An
    /// owner's refusal is the item's failure: it is logged with the copy and
    /// not shown, since the row already says the item failed.
    fn write_item(&mut self, item: Item, from: &Settings) -> Result<(), String> {
        let before = self.snapshot.status.last_error.clone();
        let written = self.write_through(item, from);
        let refusal = match self.snapshot.status.last_error != before {
            true => std::mem::replace(&mut self.snapshot.status.last_error, before),
            false => None,
        };
        match (written, refusal) {
            (Err(code), _) => Err(code),
            (Ok(()), Some(error)) => Err(error.kind),
            (Ok(()), None) => Ok(()),
        }
    }

    fn write_through(&mut self, item: Item, from: &Settings) -> Result<(), String> {
        let absent = || "absent".to_owned();
        let node = self.node.as_str().to_owned();
        match item {
            Item::Appearance => {
                let appearance = from.appearance.clone().ok_or_else(absent)?;
                self.set_appearance_saved(AppearanceSet {
                    color_theme: Some(appearance.color_theme),
                    theme: Some(appearance.theme),
                    accent_hex: Some(appearance.accent_hex),
                    font_size: Some(appearance.font_size),
                    terminal_font_size: Some(appearance.terminal_font_size),
                    terminal_font_family: Some(appearance.terminal_font_family),
                    rail_counts_shown: Some(appearance.rail_counts_shown),
                });
                Ok(())
            }
            Item::Mission => {
                let mission = from.mission.as_ref().ok_or_else(absent)?;
                let mut settings = self.snapshot.ui_state.conductor_settings.clone();
                settings.concurrency = mission.concurrency;
                settings.default_scope = mission.default_scope;
                settings.clean_merged = mission.clean_merged;
                settings.default_strength = mission.default_strength;
                self.set_conductor_settings(settings);
                Ok(())
            }
            Item::Models => {
                let models = from.models.as_ref().ok_or_else(absent)?;
                let profiles = self.machine_profiles(&node);
                let candidates = models
                    .iter()
                    .map(|model| {
                        let profile = match &model.profile {
                            Some(name) => {
                                Some(crate::launch::chosen(&model.agent, name, profiles)?.0)
                            }
                            None => None,
                        };
                        Ok(crate::missions::Candidate {
                            agent: model.agent.clone(),
                            profile,
                            model: model.model.clone(),
                            effort: model.effort.clone(),
                            purpose: model.purpose.clone(),
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let mut settings = self.snapshot.ui_state.conductor_settings.clone();
                settings.candidates = candidates;
                self.set_conductor_settings(settings);
                Ok(())
            }
            Item::HideAi => self.copy_hide_ai(from.hide_ai.as_ref().ok_or_else(absent)?),
            Item::SleepAfter => {
                let sleep = from.sleep_after.ok_or_else(absent)?;
                self.set_agent_sleep_after(super::agent_sleep::AgentSleepSetPayload {
                    after_hours: sleep.hours,
                });
                Ok(())
            }
            Item::IssueLink => {
                let link = from.issue_link.ok_or_else(absent)?;
                self.set_issue_settings(super::events::IssueSettingsSetPayload {
                    ai_worktree_name: None,
                    closes_instruction: Some(link.closes_instruction),
                });
                Ok(())
            }
            Item::Labs => {
                let labs = from.labs.ok_or_else(absent)?;
                if self.desk_enabled().is_none() {
                    return Err("desk_unavailable".to_owned());
                }
                self.set_desk_enabled(labs.desk);
                Ok(())
            }
            Item::Agents => {
                let installed: Vec<String> = self
                    .own_kit_agents()
                    .iter()
                    .filter(|agent| agent.availability == hide_kit::Availability::Available)
                    .map(|agent| agent.id.clone())
                    .collect();
                for agent in from.agents.iter().flatten() {
                    if installed.contains(&agent.agent) {
                        self.request_kit_agent_set(&node, &agent.agent, agent.on);
                    }
                }
                Ok(())
            }
            // Written first and last, off the lock.
            Item::Profiles | Item::Skills => Ok(()),
        }
    }

    /// Hide AI as the other machine has it, every item run on this machine.
    /// An item is not refused for being unable to answer here yet: the
    /// follow-ups ask for its sign-in.
    fn copy_hide_ai(&mut self, ai: &HideAi) -> Result<(), String> {
        let profiles = self.machine_profiles(self.node.as_str());
        let item = |item: &AiItem| -> Result<hide_ai::Item, String> {
            let provider =
                hide_ai::ProviderId::from_id(&item.agent).ok_or("ai_settings.unknown_provider")?;
            let profile = match &item.profile {
                Some(name) => Some(crate::launch::chosen(provider.agent(), name, profiles)?.0),
                None => None,
            };
            Ok(hide_ai::Item::of(provider, profile))
        };
        let mut next = self.ai_settings.clone().unwrap_or_default();
        next.enabled = ai.enabled;
        next.fallback.clear();
        match &ai.runs_on {
            Some(wanted) => {
                let runs_on = item(wanted)?;
                next.place(&runs_on, None);
                next.set_runs_on(runs_on.clone());
                next.set_model(&runs_on, wanted.model.clone());
            }
            None => next.chosen = false,
        }
        for wanted in &ai.fallback {
            let entry = item(wanted)?;
            next.place(&entry, None);
            next.add_fallback(entry, Some(wanted.model.clone()))
                .map_err(|_| "ai_settings.fallback_refused".to_owned())?;
        }
        self.set_ai_settings(next);
        Ok(())
    }

    /// Before each publish: forgets the copy of a machine no longer
    /// connected, and reads again what is left to do after each applied
    /// copy. It reads only what this machine holds in memory, and with no
    /// copy it reads nothing.
    pub(super) fn refresh_settings_copy(&mut self) {
        if self.snapshot.status.settings_copy.is_empty() {
            return;
        }
        let peers = &self.snapshot.navigator.peers;
        self.snapshot.status.settings_copy.retain(|key, _| {
            peers
                .iter()
                .any(|machine| machine.key == *key && machine.connected)
        });
        if !self
            .snapshot
            .status
            .settings_copy
            .values()
            .any(|copy| copy.state == CopyState::Applied)
        {
            return;
        }
        let follow_ups: Vec<(String, Vec<FollowUp>)> = self
            .snapshot
            .status
            .settings_copy
            .iter()
            .filter(|(_, copy)| copy.state == CopyState::Applied)
            .map(|(key, copy)| (key.clone(), self.follow_ups(copy)))
            .collect();
        for (key, follow_ups) in follow_ups {
            if let Some(copy) = self.snapshot.status.settings_copy.get_mut(&key)
                && copy.follow_ups != follow_ups
            {
                copy.follow_ups = follow_ups;
            }
        }
    }

    /// What is left to do here after `copy`, each from a fact this machine
    /// already reads; a fact it does not read lists nothing.
    fn follow_ups(&self, copy: &SettingsCopy) -> Vec<FollowUp> {
        let Some(from) = &copy.from else {
            return Vec::new();
        };
        let copied = |item: Item| {
            copy.rows
                .iter()
                .any(|row| row.item == item && row.outcome == Some(Outcome::Copied))
        };
        let node = self.node.as_str();
        let mut follow_ups: Vec<FollowUp> = Vec::new();
        let mut push = |follow_up: FollowUp| {
            if !follow_ups.contains(&follow_up) {
                follow_ups.push(follow_up);
            }
        };

        // An agent the copy turned on or set Hide AI to run, which this
        // machine reads as signed out, and whose definition says how it
        // signs in.
        let turned_on = from
            .agents
            .iter()
            .flatten()
            .filter(|_| copied(Item::Agents))
            .filter(|agent| agent.on)
            .map(|agent| agent.agent.clone());
        let hide_ai = from
            .hide_ai
            .iter()
            .filter(|_| copied(Item::HideAi))
            .flat_map(|ai| ai.runs_on.iter().chain(&ai.fallback))
            .filter_map(|item| hide_ai::ProviderId::from_id(&item.agent))
            .map(|provider| provider.agent().to_owned());
        for agent in turned_on.chain(hide_ai) {
            let signed_out = self.background_ai_providers.iter().any(|provider| {
                provider.agent == *agent
                    && provider.device_id.is_none()
                    && provider.state == "needs_login"
            });
            let signs_in = hide_agent_adapter::definition::builtin(&agent)
                .is_some_and(|definition| definition.sign_in.is_some());
            if signed_out && signs_in {
                push(FollowUp::AgentSignIn { agent });
            }
        }

        // A variable of a profile the copy wrote that holds no value here.
        if copied(Item::Profiles)
            && let Some(listed) = self.machine_profiles(node)
        {
            for wanted in from.profiles.iter().flatten() {
                let Some(have) = listed
                    .profiles
                    .iter()
                    .find(|have| have.kind == wanted.agent && have.name == wanted.name)
                else {
                    continue;
                };
                for variable in &have.empty_env_keys {
                    if wanted.variables.contains(variable) {
                        push(FollowUp::ProfileVariable {
                            agent: wanted.agent.clone(),
                            profile: wanted.name.clone(),
                            variable: variable.clone(),
                        });
                    }
                }
            }
        }

        // A key of an MCP server the copy brought that holds no value here.
        let store = self.kit_states.get(node).and_then(|kit| kit.store.as_ref());
        let brought = copy
            .rows
            .iter()
            .any(|row| row.item == Item::Skills && row.outcome.is_some());
        if brought && let Some(store) = store {
            for wanted in from.skills.iter().flatten() {
                if wanted.kind != hide_kit::store::ItemKind::Mcp {
                    continue;
                }
                let have = store
                    .items
                    .iter()
                    .find(|have| have.kind == wanted.kind && have.name == wanted.name);
                for key in have.iter().flat_map(|have| &have.empty_keys) {
                    push(FollowUp::McpKey {
                        server: wanted.name.clone(),
                        key: key.clone(),
                    });
                }
            }
        }

        // A code host a checkout of this machine reads as signed out.
        let checkouts = self
            .snapshot
            .navigator
            .workspaces
            .iter()
            .filter(|workspace| workspace.device_id == node)
            .flat_map(|workspace| &workspace.checkouts);
        for checkout in checkouts {
            let github = &checkout.github;
            if github.failure_category
                != Some(hide_node_link::gh::GithubFailureCategory::NotLoggedIn)
            {
                continue;
            }
            if let Some(host) = &github.host {
                push(FollowUp::CodeHostSignIn {
                    host: host.key.clone(),
                    command: host.access.sign_in.clone(),
                });
            }
        }
        follow_ups
    }
}

/// Whether this machine already has `item` as `from` has it, so copying it
/// would change nothing.
fn same(item: Item, from: &Settings, here: &Settings) -> bool {
    match item {
        Item::Appearance => from.appearance == here.appearance,
        Item::Mission => from.mission == here.mission,
        Item::Models => from.models == here.models,
        Item::HideAi => from.hide_ai == here.hide_ai,
        Item::SleepAfter => from.sleep_after == here.sleep_after,
        Item::IssueLink => from.issue_link == here.issue_link,
        Item::Labs => from.labs == here.labs,
        // Each item of the other machine's store is here as a copy would
        // leave it: the same content, switches and source.
        Item::Skills => from.skills.iter().flatten().all(|wanted| {
            here.skills.iter().flatten().any(|have| {
                have.kind == wanted.kind
                    && have.name == wanted.name
                    && have.digest == wanted.digest
                    && have.on == wanted.on
                    && have.off_for == wanted.off_for
                    && have.source == wanted.source.received()
            })
        }),
        // Each agent installed on both is on or off as there.
        Item::Agents => from.agents.iter().flatten().all(|wanted| {
            here.agents
                .iter()
                .flatten()
                .find(|have| have.agent == wanted.agent)
                .is_none_or(|have| have.on == wanted.on)
        }),
        // Each profile is here by its agent and name, with its program and
        // at least its variables' names; the values are this machine's, and
        // an edit keeps the account a profile has.
        Item::Profiles => from.profiles.iter().flatten().all(|wanted| {
            here.profiles.iter().flatten().any(|have| {
                have.agent == wanted.agent
                    && have.name == wanted.name
                    && have.program == wanted.program
                    && wanted
                        .variables
                        .iter()
                        .all(|name| have.variables.contains(name))
            })
        }),
    }
}

/// For `agents`: the agents `from` has on that this machine knows but has
/// not installed, which no switch here turns on.
fn not_installed(
    item: Item,
    from: &Settings,
    own: &[crate::model::KitAgentSnapshot],
) -> Vec<String> {
    if item != Item::Agents {
        return Vec::new();
    }
    from.agents
        .iter()
        .flatten()
        .filter(|wanted| wanted.on)
        .filter(|wanted| {
            own.iter().any(|agent| {
                agent.id == wanted.agent && agent.availability != hide_kit::Availability::Available
            })
        })
        .map(|wanted| wanted.agent.clone())
        .collect()
}

/// The `skills` row as its store copy ended: copied when every item
/// arrived, else failed with each item that did not, or with why it failed
/// whole.
fn settle_skills(row: &mut CopyRow, ended: Result<Vec<NotCopied>, RowFailure>) {
    let (outcome, not_copied, failure) = match ended {
        Ok(not_copied) if not_copied.is_empty() => (Outcome::Copied, not_copied, None),
        Ok(not_copied) => (Outcome::Failed, not_copied, None),
        Err(failure) => (Outcome::Failed, Vec::new(), Some(failure)),
    };
    row.outcome = Some(outcome);
    row.not_copied = not_copied;
    row.failure = failure;
}
