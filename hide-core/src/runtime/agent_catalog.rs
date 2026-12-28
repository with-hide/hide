//! `hide agent catalog [--device <device>]` (PRD software-factory-conductor
//! D-35, B10): the agents a machine has, the models each offers and the
//! efforts each takes, for any agent that chooses who to start. It reads
//! what the core already holds, the machine's install kit report and Hide
//! AI's model lists, which it reads on the core's own machine and on every
//! device this core runs, with each machine's own logins and settings.
//!
//! The core reads each model list once without being asked
//! ([`Runtime::model_lists_unread`]), and again while a screen that chooses a
//! model shows. A catalog asked before that first read landed asks for it and
//! says `models_read_pending`; the daemon asks again until the read landed or
//! its wait ran out, and then the answer carries `models_read_timeout`.
//!
//! `cli_default_model` is the listed model the agent runs with there when a
//! start names none, as its own CLI said in that read. It is null until the
//! list is read, and where the CLI does not say or runs a model it does not
//! list: never the model Hide AI asks its own requests of
//! (with-hide/hide#3846).
//!
//! `efforts` are the ones the agent takes at all, and `model_efforts` what its
//! CLI said of each listed model: the ones it takes (`takes`) and the one it
//! runs at when a start names none (`default`). A model it says nothing of
//! is absent there.
//!
//! `candidates` is the operator's agent list (Settings › Models by purpose): whom
//! they want work handed to and what each row is for. Every agent that
//! chooses who to start reads it here; nothing is refused for being outside
//! it.
//!
//! A row is one agent item (PRD agent-profiles-phase2 B11): the agent's
//! built-in default, `profile` `default`, then each of the machine's
//! profiles of it a start may take, `profile` its name, which is the
//! `--profile` value that starts it. A profile's models are the ones its
//! own account, variables and wrapper list, or its agent's default list
//! when that could not be read (`models_from_default`); its weekly figure
//! is its own account's last reading.
//!
//! `usage_limit_ignored` is the operator's 사용 한도 무시 for the agent
//! (Settings › Agents, `runtime::agent_usage_limit`), on every row of it:
//! `past_usage_limit` is then false, and the weekly figures stay as read. A
//! device's rows say false, since Hide reads no usage there.
//!
//! A paired machine runs a Hide of its own and keeps its own Settings, its
//! agents' switches among them, which only its own screen changes; this
//! core reads nothing of them as they change. So its catalog is its own
//! core's, asked over the connection ([`Catalog::Asked`]), and never what
//! this core last heard from that machine (with-hide/hide#3747).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Runtime;
use super::desk::AcpTest;
use crate::core_calls::{Catalog, CatalogAsk};
use crate::model::{BackgroundAiModelEfforts, BackgroundAiProviderSnapshot, ProfileSnapshot};

/// One agent item of a catalog: an agent, and its profile or none for the
/// built-in default.
struct Item<'a> {
    adapter: &'static hide_agent_adapter::AgentAdapter,
    profile: Option<&'a ProfileSnapshot>,
}

impl Item<'_> {
    /// The profile of a copy the operator's definition folder adds, which is
    /// an agent of its own: named by its own name, with one way to run.
    fn copy(&self) -> Option<&ProfileSnapshot> {
        self.profile.filter(|profile| profile.copy())
    }
}

/// A catalog asked of a paired machine that cannot take the ask: its Hide is
/// a build before `agent_catalog` (`hide_peer_protocol::hello`).
pub(crate) const CATALOG_UPDATE_NEEDED: &str = "update_needed";

impl Runtime {
    /// `hide agent catalog`: answered here, or, for a paired machine, which
    /// keeps its own agents, asked of its own core off the lock. A paired
    /// machine that is not connected is `machine_unavailable`, one this
    /// machine does not open `machine_not_permitted`, and one whose build
    /// cannot take the ask `update_needed`, each at once.
    pub(crate) fn agent_catalog_plan(
        &mut self,
        device: &str,
        machine: Option<&str>,
        timed_out: bool,
    ) -> Result<Catalog, String> {
        let named = machine.map(|name| self.machine_named(name)).transpose()?;
        let key = named
            .as_deref()
            .and_then(|id| self.device_registration(id))
            .and_then(|registration| registration.origin.peer_key())
            .map(str::to_owned);
        let (Some(device_id), Some(key)) = (named, key) else {
            return self
                .agent_catalog(device, machine, timed_out)
                .map(Catalog::Answer);
        };
        let peer = self.peer_keyed(&key)?;
        if crate::access::core_standing_there(peer) != Some(crate::access::CoreStanding::Opens) {
            return Err(crate::access::MACHINE_NOT_PERMITTED.into());
        }
        if !peer.connected {
            return Err("machine_unavailable".into());
        }
        if !peer.agent_catalog {
            return Err(CATALOG_UPDATE_NEEDED.into());
        }
        let link = self.core_link().ok_or("machine_unavailable")?;
        Ok(Catalog::Asked(CatalogAsk {
            link,
            key,
            device: device_id,
        }))
    }

    /// This machine's own catalog, for the paired machine `key` that opens
    /// it and asked for it (`hide agent catalog --device` there).
    pub(crate) fn core_catalog(&mut self, key: &str, timed_out: bool) -> Result<Value, String> {
        crate::access::catalog_admit(self.peer_keyed(key)?)?;
        let node = self.node.to_string();
        self.agent_catalog(&node, None, timed_out)
    }

    /// The catalog of `machine`, or of the caller's own machine `device`
    /// when it names none. A model list that was not read says why instead
    /// of answering an empty one; `timed_out` says the caller's wait for a
    /// read is over, so an unread list is answered as such.
    pub(crate) fn agent_catalog(
        &mut self,
        device: &str,
        machine: Option<&str>,
        timed_out: bool,
    ) -> Result<Value, String> {
        let machine = match machine {
            Some(name) => self.machine_named(name)?,
            None => device.to_owned(),
        };
        let machine = machine.as_str();
        let on_core = machine == self.node.as_str();
        if !self.device_answers(machine) {
            return Err(
                if self
                    .snapshot
                    .status
                    .remote
                    .iter()
                    .any(|remote| remote.target_id == machine)
                {
                    "machine_unavailable".into()
                } else {
                    "machine_unknown".into()
                },
            );
        }
        let profiles = self.machine_profiles(machine);
        let catalog_items: Vec<Item<'_>> = hide_agent_adapter::ADAPTERS
            .iter()
            .filter(|adapter| adapter.start.is_some())
            .flat_map(|adapter| {
                std::iter::once(Item {
                    adapter,
                    profile: None,
                })
                .chain(
                    profiles
                        .iter()
                        .flat_map(|profiles| &profiles.profiles)
                        .filter(|profile| profile.kind == adapter.id && profile.startable)
                        .map(|profile| Item {
                            adapter,
                            profile: Some(profile),
                        }),
                )
            })
            .chain(
                profiles
                    .iter()
                    .flat_map(|profiles| &profiles.profiles)
                    .filter(|profile| profile.copy() && profile.startable)
                    .filter_map(|profile| {
                        Some(Item {
                            adapter: hide_agent_adapter::start_adapter(&profile.kind)?,
                            profile: Some(profile),
                        })
                    }),
            )
            .collect();
        // The core is reading a list that is unread by itself
        // (`model_lists_unread`), every connected device's beside its own.
        let pending = !timed_out
            && catalog_items.iter().any(|item| {
                item.adapter
                    .start
                    .is_some_and(|start| !start.model.is_empty())
                    && self.item_unread(item, machine)
            });
        let copies: Vec<String> = catalog_items
            .iter()
            .filter_map(|item| Some(item.copy()?.kind.clone()))
            .collect();
        let mut items: Vec<Value> = catalog_items
            .iter()
            .map(|item| self.catalog_row(item, machine, on_core, timed_out))
            .collect();
        drop(catalog_items);
        // The caller waits for that read, so it is made now, also while the
        // core's own would wait for the kit (`Runtime::kit_holds_agent_files`).
        if pending {
            self.ask_ai_catalog_read();
        }
        // The core's own machine also lists every agent definition: where
        // each came from and which screen rules it reads (PRD
        // engine-bundle-3-core-owns B21). Before the first read of them
        // there is no state and the answer is the catalog's agents alone.
        //
        // Each one that names `[acp]` says how its test went (mission-164):
        // the first ask of an agent not tested yet starts its read, as the
        // first `/` on it does, and the answer says `acp_tests_pending`
        // while one is on its way, which the daemon waits for as it waits
        // for the model lists.
        let tests: Vec<(String, AdapterTest)> = self
            .agent_definitions
            .as_ref()
            .filter(|_| on_core)
            .map(|definitions| {
                definitions
                    .catalog
                    .definitions
                    .iter()
                    .filter_map(|definition| {
                        let run = definition.acp_run.clone()?;
                        let agent = hide_desk::AdapterId::named(&definition.id)
                            .filter(|agent| agent.added().is_some())?;
                        Some((definition.id.clone(), agent, run))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
            .into_iter()
            .map(|(id, agent, run)| {
                let mut test = self.acp_test(agent);
                // The read the first ask started is under way from here on.
                if test == AcpTest::Pending && !timed_out {
                    self.desk_read_asked(agent);
                    test = self.acp_test(agent);
                }
                (id, AdapterTest { run, test })
            })
            .collect();
        let tests_pending =
            !timed_out && tests.iter().any(|(_, test)| test.test == AcpTest::Pending);
        let kit = self.kit_states.get(machine);
        let definitions = self.agent_definitions.as_ref().filter(|_| on_core);
        let Some(definitions) = definitions else {
            return Ok(json!({
                "machine": machine,
                // A machine whose kit has not reported yet cannot say which
                // agents it has; `installed` is then null on every row.
                "installed_known": kit.is_some(),
                // A read of the model lists is on its way; the answer after it
                // lands names the models.
                "models_read_pending": pending,
                "items": items,
                "candidates": self.candidate_items(machine),
            }));
        };
        for item in &mut items {
            let id = item["id"].as_str().unwrap_or_default().to_owned();
            let definition = definitions
                .catalog
                .definitions
                .iter()
                .find(|definition| definition.id == id);
            if let (Some(row), Some(definition)) = (item.as_object_mut(), definition) {
                row.extend(definition_fields(definition, true, None));
            }
        }
        let started: Vec<&str> = hide_agent_adapter::ADAPTERS
            .iter()
            .filter(|adapter| adapter.start.is_some())
            .map(|adapter| adapter.id)
            .chain(copies.iter().map(String::as_str))
            .collect();
        for definition in &definitions.catalog.definitions {
            if started.contains(&definition.id.as_str()) {
                continue;
            }
            // Hide starts the catalog's agents in a pane, and a copy of one
            // that keeps a folder of its own: any other is listed, and one
            // that names `[acp]` is Hide Bot's.
            let mut row = json!({
                "agent": definition.id,
                "id": definition.id,
                "label": definition.name,
                "profile": "default",
                "installed": Value::Null,
                "enabled": Value::Null,
                "takes_model": false,
                "models": Value::Null,
                "model_labels": Value::Null,
                "models_unavailable_reason": Value::Null,
                "models_from_default": false,
                "cli_default_model": Value::Null,
                "efforts": [],
                "model_efforts": {},
                "signed_in": Value::Null,
                "weekly_used_percent": Value::Null,
                "weekly_resets_at_ms": Value::Null,
                "past_usage_limit": false,
                "usage_limit_ignored": false,
            });
            let test = tests
                .iter()
                .find(|(id, _)| *id == definition.id)
                .map(|(_, test)| test);
            if let Some(row) = row.as_object_mut() {
                row.extend(definition_fields(definition, false, test));
            }
            items.push(row);
        }
        Ok(json!({
            "machine": machine,
            "installed_known": kit.is_some(),
            "models_read_pending": pending,
            // A test of an agent a definition file adds is on its way; the
            // answer after it ends says how it went.
            "acp_tests_pending": tests_pending,
            "items": items,
            "candidates": self.candidate_items(machine),
            // Each of the operator's files left out, with why in one line.
            "definitions_rejected": definitions
                .catalog
                .rejected
                .iter()
                .map(|rejected| json!({ "file": rejected.file, "reason": rejected.reason }))
                .collect::<Vec<_>>(),
            "definitions_unreadable": definitions.unreadable(),
        }))
    }

    /// Whether the model list of `item` on `machine` is still to be read:
    /// its agent's row unread, or a profile the last read did not list at
    /// its version now. An agent Hide AI has no provider for has no list to
    /// wait for.
    fn item_unread(&self, item: &Item<'_>, machine: &str) -> bool {
        hide_ai::ProviderId::for_agent(item.adapter.id).is_some()
            && list_unread(
                self.provider_on(machine, item.adapter.id),
                item.profile
                    .map(|profile| (profile.id.as_str(), profile.version)),
            )
    }

    /// Whether a model list Hide can read was never read: an agent's own or a
    /// profile's at its version now, on the core's machine or a connected
    /// device. The core then reads the lists once by itself, so every screen
    /// that names a model or marks a default finds it read, whichever is
    /// drawn first, and none has to ask. A list that could not be read was
    /// asked, and is asked again by a screen that chooses a model.
    pub(super) fn model_lists_unread(&self) -> bool {
        let unread = |machine: &str| {
            let device = (machine != self.node.as_str()).then_some(machine);
            // What was read, not the drawn rows: a device's rows leave the
            // screen with its link and come back unasked.
            let row = |provider: hide_ai::ProviderId| {
                self.background_ai_providers
                    .iter()
                    .find(|row| row.id == provider.as_str() && row.device_id.as_deref() == device)
            };
            hide_ai::PROVIDERS
                .iter()
                .any(|provider| list_unread(row(*provider), None))
                || self.ai_items(machine).iter().any(|ask| {
                    list_unread(
                        row(ask.provider),
                        Some((ask.profile.0.as_str(), ask.version)),
                    )
                })
        };
        unread(self.node.as_str())
            || self
                .ai_connected_devices()
                .iter()
                .any(|device| unread(device))
    }

    /// The catalog's row of one item on `machine`.
    fn catalog_row(&self, item: &Item<'_>, machine: &str, on_core: bool, timed_out: bool) -> Value {
        let adapter = item.adapter;
        let start = adapter
            .start
            .expect("a catalog item is an agent Hide starts");
        // What the kit reports of the agent a copy copies says nothing of
        // the copy, whose program its own account's pieces wait on.
        let (agent, id, label) = match item.copy() {
            Some(copy) => (copy.kind.as_str(), copy.kind.as_str(), copy.name.as_str()),
            None => (adapter.engine_kind, adapter.id, adapter.label),
        };
        let reported = self
            .catalog_kit_agent(machine, adapter.id)
            .filter(|_| item.copy().is_none());
        let installed = match item.copy() {
            Some(copy) => copy.program_found(),
            None => reported.map(|agent| agent.availability == hide_kit::Availability::Available),
        };
        let enabled = match item.copy() {
            Some(_) => Some(true),
            None => reported.map(|agent| agent.enabled),
        };
        let provider = self.provider_on(machine, adapter.id);
        let takes_model = !start.model.is_empty();
        let models = if !takes_model {
            Models::none()
        } else if self.item_unread(item, machine) {
            Models::missing(if timed_out {
                "models_read_timeout"
            } else {
                "models_unread"
            })
        } else {
            match (provider, item.profile) {
                (None, _) => Models::missing("models_not_read_by_hide_ai"),
                (Some(provider), None) => Models::of_agent(provider),
                (Some(provider), Some(profile)) => Models::of_profile(provider, profile),
            }
        };
        let (signed_in, weekly) = match item.profile {
            None => (
                provider.map(|provider| provider.state != "needs_login"),
                provider.and_then(|provider| {
                    provider
                        .weekly
                        .map(|weekly| (weekly.used_percent, weekly.resets_at_ms))
                }),
            ),
            Some(profile) => (
                profile.login.and_then(|login| match login {
                    hide_node_link::profiles::ProfileLogin::SignedIn => Some(true),
                    hide_node_link::profiles::ProfileLogin::SignedOut => Some(false),
                    hide_node_link::profiles::ProfileLogin::Unknown => None,
                }),
                on_core
                    .then(|| self.profile_weekly(adapter, profile))
                    .flatten(),
            ),
        };
        // A copy is an agent of its own, with no switch in Settings › Agents.
        let usage_limit_ignored =
            on_core && item.copy().is_none() && self.usage_limit_ignored(adapter.id);
        let past_usage_limit = !usage_limit_ignored
            && match item.profile {
                None => provider.is_some_and(|provider| provider.past_limit),
                Some(_) => weekly.is_some_and(|(used, _)| {
                    self.ai_settings
                        .as_ref()
                        .and_then(|settings| settings.usage_limit.threshold())
                        .is_some_and(|limit| used >= f64::from(limit))
                }),
            };
        json!({
            "agent": agent,
            "id": id,
            "label": label,
            "profile": item
                .profile
                .filter(|_| item.copy().is_none())
                .map_or("default", |profile| profile.name.as_str()),
            "installed": installed,
            "enabled": enabled,
            "takes_model": takes_model,
            "models": models.models,
            "model_labels": models.labels,
            "models_unavailable_reason": models.reason,
            "models_from_default": models.from_default,
            "cli_default_model": models.default,
            "efforts": start.efforts,
            "model_efforts": models.efforts,
            "signed_in": signed_in,
            "weekly_used_percent": weekly.map(|(used, _)| used),
            "weekly_resets_at_ms": weekly.and_then(|(_, resets)| resets),
            "past_usage_limit": past_usage_limit,
            "usage_limit_ignored": usage_limit_ignored,
        })
    }

    /// The weekly figure of `profile`'s own account, as the usage read last
    /// answered it: a profile of an account of its own reads its row, one
    /// sharing another profile's account reads that one's, and one in the
    /// agent's default account (a wrapper or variables alone, which may run
    /// it elsewhere, as a gateway does) has none.
    pub(super) fn profile_weekly(
        &self,
        adapter: &hide_agent_adapter::AgentAdapter,
        profile: &ProfileSnapshot,
    ) -> Option<(f64, Option<u64>)> {
        let key = profile
            .account_key
            .as_ref()
            .filter(|key| !key.is_default())?;
        let now_s = super::unix_milliseconds() / 1000;
        self.machine_profiles(self.node.as_str())?
            .profiles
            .iter()
            .filter(|other| other.kind == profile.kind && other.account_key.as_ref() == Some(key))
            .find_map(|other| {
                self.snapshot
                    .usage
                    .profile_weekly_reading(adapter.engine_kind, &other.id, now_s)
            })
            .map(|(used, resets_s)| (used, Some(resets_s.saturating_mul(1000))))
    }

    /// The name the agent shows for `model` in the list of its item
    /// `profile` on `machine`, as the catalog offers that list: the
    /// profile's own at its version now, else its agent's when the profile's
    /// read failed. None while the list is unread, on another machine than
    /// the core's own, and for a model the list does not name otherwise,
    /// which is then shown as it is.
    pub(crate) fn model_label(
        &self,
        machine: &str,
        agent: &str,
        profile: &hide_agent_adapter::ProfileId,
        model: &str,
    ) -> Option<String> {
        if machine != self.node.as_str() {
            return None;
        }
        let adapter = hide_agent_adapter::start_adapter(agent)?;
        let provider = self.catalog_provider(adapter.id)?;
        let item = if profile.is_default() {
            None
        } else {
            let listed = self.machine_profiles(machine)?.listed(agent, &profile.0)?;
            Some((listed.id.as_str(), listed.version))
        };
        ModelLists::of(provider).label(item, model)
    }

    /// What `machine`'s kit last reported of the agent `id` (its switch and
    /// whether its program is there), which the catalog, Settings › Agents
    /// and Desk's bar read alike; `None` before the kit reported it.
    pub(super) fn catalog_kit_agent(
        &self,
        machine: &str,
        id: &str,
    ) -> Option<&crate::model::KitAgentSnapshot> {
        self.kit_states
            .get(machine)
            .and_then(|kit| kit.agents.iter().find(|agent| agent.id == id))
    }

    /// Hide AI's last read of the agent `id` on the core's own machine,
    /// which says whether the operator is signed in to it.
    pub(super) fn catalog_provider(
        &self,
        id: &str,
    ) -> Option<&crate::model::BackgroundAiProviderSnapshot> {
        self.provider_on(self.node.as_str(), id)
    }

    /// Hide AI's last read of the agent `id` on `machine`, the core's own or
    /// a connected device it runs; `None` before a read reached it there.
    fn provider_on(
        &self,
        machine: &str,
        id: &str,
    ) -> Option<&crate::model::BackgroundAiProviderSnapshot> {
        let device = (machine != self.node.as_str()).then_some(machine);
        self.snapshot
            .status
            .background_ai
            .providers
            .iter()
            .find(|provider| provider.agent == id && provider.device_id.as_deref() == device)
    }
}

/// Where a catalog row's definition came from, and the screen rules it reads
/// with their source and version (`built-in`, or the operator's file under
/// `~/.hide/agents`).
fn definition_fields(
    definition: &hide_agent_adapter::definition::Definition,
    spawn: bool,
    test: Option<&AdapterTest>,
) -> serde_json::Map<String, Value> {
    use hide_agent_adapter::definition::Source;
    let source = |source: &Source| match source {
        Source::Builtin => json!({ "kind": "built-in", "file": Value::Null }),
        Source::User(file) => json!({ "kind": "user", "file": format!("~/.hide/agents/{file}") }),
    };
    let mut fields = serde_json::Map::new();
    fields.insert("source".into(), source(&definition.source));
    fields.insert("based_on".into(), json!(definition.based_on));
    fields.insert(
        "hooks".into(),
        json!(format!("{:?}", definition.hooks).to_lowercase()),
    );
    fields.insert(
        "screen".into(),
        definition.screen.as_ref().map_or(Value::Null, |screen| {
            json!({ "source": source(&screen.source), "version": screen.rules.version().as_str() })
        }),
    );
    fields.insert("spawn".into(), json!(spawn));
    // How Hide Bot talks to it, for a file that names `[acp]`: the words
    // that start it and how its test went, `reason` saying why it did not
    // pass or was not run.
    fields.insert(
        "acp".into(),
        test.map_or(Value::Null, |test| {
            let (state, reason) = match &test.test {
                AcpTest::Passed => ("passed", None),
                AcpTest::Failed(why) => ("failed", Some(why.clone())),
                AcpTest::Pending => ("pending", None),
                AcpTest::Untested(why) => ("untested", Some(why.reason())),
            };
            json!({ "run": test.run, "test": state, "reason": reason })
        }),
    );
    fields
}

/// An agent a definition file adds to Hide Bot's, as a catalog row says it:
/// the words of its `[acp] run` and how its test went.
struct AdapterTest {
    run: Vec<String>,
    test: AcpTest,
}

/// An agent's model lists as Hide AI last read them on the core's machine:
/// its own and each profile's, by the profile's id and the version it was
/// read for. The one rule for the name a model shows, which the core's
/// `model_label` and the phone's mission frame both read
/// (`agent_state::tally::phone::missions`).
pub(crate) struct ModelLists<'a> {
    pub(crate) labels: &'a std::collections::BTreeMap<String, String>,
    /// A profile's own read: its id, its version, whether it listed any
    /// model, and the names it gave.
    pub(crate) profiles: Vec<(
        &'a str,
        u64,
        bool,
        &'a std::collections::BTreeMap<String, String>,
    )>,
}

impl<'a> ModelLists<'a> {
    pub(crate) fn of(provider: &'a BackgroundAiProviderSnapshot) -> Self {
        Self {
            labels: &provider.model_labels,
            profiles: provider
                .profile_models
                .iter()
                .map(|read| {
                    (
                        read.profile.as_str(),
                        read.version,
                        !read.models.is_empty(),
                        &read.model_labels,
                    )
                })
                .collect(),
        }
    }

    /// The name the agent shows for `model` in the list of `item`, a
    /// profile by its id and version now, or the built-in default for
    /// `None`: the profile's own list when its read at that version named
    /// models, else the agent's. None while the profile's list is unread and
    /// for a model the list names as it is, which is then shown as it is.
    pub(crate) fn label(&self, item: Option<(&str, u64)>, model: &str) -> Option<String> {
        let labels = match item {
            None => self.labels,
            Some((id, version)) => {
                match self
                    .profiles
                    .iter()
                    .find(|(profile, read, _, _)| *profile == id && *read == version)?
                {
                    (_, _, true, own) => own,
                    _ => self.labels,
                }
            }
        };
        labels.get(model).filter(|label| *label != model).cloned()
    }
}

/// The list the last read gave for `profile` at its version now, if it
/// reached it.
pub(super) fn read_for<'a>(
    provider: &'a BackgroundAiProviderSnapshot,
    profile: &str,
    version: u64,
) -> Option<&'a crate::model::BackgroundAiProfileModels> {
    provider
        .profile_models
        .iter()
        .find(|models| models.profile == profile && models.version == version)
}

/// The effort each model runs at when nothing names one, of what a CLI said
/// of its models; a model it says none for is left out.
pub(super) fn default_efforts(
    said: &BTreeMap<String, BackgroundAiModelEfforts>,
) -> BTreeMap<String, String> {
    said.iter()
        .filter_map(|(model, efforts)| Some((model.clone(), efforts.default.clone()?)))
        .collect()
}

/// Whether the list of an agent, or of its profile `(id, version)`, is still
/// to be read, `row` being the agent's on that machine.
fn list_unread(row: Option<&BackgroundAiProviderSnapshot>, profile: Option<(&str, u64)>) -> bool {
    let Some(row) = row.filter(|row| !row.lists_unread()) else {
        return true;
    };
    profile.is_some_and(|(id, version)| read_for(row, id, version).is_none())
}

/// A catalog row's models: the list by the names a start passes, the names
/// the agent shows for them and the one it runs with when none is named, or
/// why there is none.
struct Models {
    models: Value,
    labels: Value,
    default: Value,
    /// What the CLI says of the efforts of each model it says it of.
    efforts: Value,
    reason: Value,
    from_default: bool,
}

impl Models {
    fn none() -> Self {
        Self {
            models: Value::Null,
            labels: Value::Null,
            default: Value::Null,
            efforts: json!({}),
            reason: Value::Null,
            from_default: false,
        }
    }

    fn missing(reason: &str) -> Self {
        Self {
            reason: json!(reason),
            ..Self::none()
        }
    }

    /// The agent's built-in default list as its row holds it.
    fn of_agent(provider: &BackgroundAiProviderSnapshot) -> Self {
        if provider.models.is_empty() {
            return Self::missing(
                &provider
                    .models_unavailable_reason
                    .clone()
                    .unwrap_or_else(|| format!("models_{}", provider.state)),
            );
        }
        Self {
            models: json!(provider.models),
            labels: json!(provider.model_labels),
            default: json!(provider.cli_default_model),
            efforts: json!(provider.model_efforts),
            ..Self::none()
        }
    }

    /// The list `profile`'s own environment gave, or the agent's when it gave
    /// none (B9): the reason is in the log, and the row says it is the
    /// agent's list. A profile the last read did not reach at its version
    /// now is unread: a list of the profile before an edit is not its list.
    fn of_profile(provider: &BackgroundAiProviderSnapshot, profile: &ProfileSnapshot) -> Self {
        match read_for(provider, &profile.id, profile.version) {
            None => Self::missing("models_unread"),
            Some(models) if !models.models.is_empty() => Self {
                models: json!(models.models),
                labels: json!(models.model_labels),
                default: json!(models.cli_default_model),
                efforts: json!(models.model_efforts),
                ..Self::none()
            },
            // What the profile's own settings run is unknown with its list.
            Some(_) => Self {
                from_default: true,
                default: Value::Null,
                efforts: json!({}),
                ..Self::of_agent(provider)
            },
        }
    }
}
