//! Lifecycle and publication only. Parsing, SQLite and projections stay on
//! the owned worker; UI hints replace two flags and never enqueue reads.
use std::sync::{Arc, Mutex};

use super::Runtime;
use crate::{
    handle::ChangeNotifier,
    usage::consumption::Publication,
    usage_ledger::worker::{Activity, Worker},
};

pub(crate) fn spawn_worker(
    runtime: &Arc<Mutex<Runtime>>,
    notifier: ChangeNotifier,
) -> Result<Worker, &'static str> {
    let (path, device, own, ai) = {
        let guard = runtime.lock().map_err(|_| "usage_runtime_unavailable")?;
        let directory = guard
            .state_path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .ok_or("usage_state_unavailable")?;
        (
            hide_kit::layout::usage_store(directory),
            guard.node.to_string(),
            guard.own_node(),
            Arc::clone(&guard.ai_usage),
        )
    };
    let weak = Arc::downgrade(runtime);
    let worker = Worker::spawn(path, device, own, ai, move |report| {
        let value = Publication::prepare(report, crate::links::now_ms());
        if let Some(runtime) = weak.upgrade()
            && let Ok(mut guard) = runtime.lock()
        {
            let changed = guard.ingest_ledger(value);
            drop(guard);
            if changed {
                notifier.notify();
            }
        }
    })?;
    let mut guard = runtime.lock().map_err(|_| "usage_runtime_unavailable")?;
    guard.usage_ledger_client = Some(worker.client());
    guard.feed_usage_ledger();
    guard.feed_usage_projects();
    guard.feed_usage_sources();
    Ok(worker)
}

impl Runtime {
    pub(crate) fn install_product_analytics(
        &mut self,
        sink: Arc<dyn crate::product_analytics::Sink>,
    ) {
        sink.set_enabled(self.snapshot.ui_state.product_analytics_enabled);
        self.product_analytics = Some(sink);
    }

    /// The operator acted from `surface`: its first action of a UTC day
    /// sends `hide_active` and saves the day, so a restart, a reload or a
    /// reconnect that day sends nothing. Called on operator input, so until
    /// the day turns it costs two flag reads and one day comparison; nothing
    /// is recorded while statistics are off, so turning them back on counts
    /// the day.
    pub(crate) fn note_operator_active(
        &mut self,
        surface: crate::product_analytics::ActiveSurface,
    ) {
        use crate::product_analytics::{Daily, Event};
        self.note_daily(
            Daily::Surface(surface),
            Event::Active {
                surface,
                road: None,
            },
        );
    }

    /// A phone's own action reached this core by `road`: the phone's first
    /// action of a UTC day sends `hide_active` with the road, as
    /// `note_operator_active` does for a surface (mission-127).
    pub(crate) fn note_phone_active(&mut self, road: crate::product_analytics::PhoneRoad) {
        use crate::product_analytics::{ActiveSurface, Daily, Event};
        self.note_daily(
            Daily::Surface(ActiveSurface::Phone),
            Event::Active {
                surface: ActiveSurface::Phone,
                road: Some(road),
            },
        );
    }

    /// The operator used a main feature: its first use of a UTC day sends
    /// `hide_feature_used` and saves the day, as `note_operator_active` does
    /// for a surface.
    pub(crate) fn note_feature_used(&mut self, feature: crate::product_analytics::Feature) {
        use crate::product_analytics::{Daily, Event};
        self.note_daily(Daily::Feature(feature), Event::FeatureUsed { feature });
    }

    fn note_daily(
        &mut self,
        what: crate::product_analytics::Daily,
        event: crate::product_analytics::Event,
    ) {
        let Some(sink) = &self.product_analytics else {
            return;
        };
        if !self.snapshot.ui_state.product_analytics_enabled
            || !self
                .snapshot
                .ui_state
                .product_active_days
                .first_of_day(what, super::unix_milliseconds())
        {
            return;
        }
        sink.capture(event);
        self.persist_ui_state();
    }

    /// The sink a router is built with, so what it spends is counted.
    pub(crate) fn ai_usage(&self) -> Arc<dyn hide_ai::AiUsageSink> {
        Arc::clone(&self.ai_usage) as Arc<dyn hide_ai::AiUsageSink>
    }

    pub(super) fn feed_usage_ledger(&self) {
        if let Some(client) = &self.usage_ledger_client {
            client.activity(Activity {
                visible: self.usage_window_visible,
                open: self.usage_popover_open,
            });
        }
    }

    /// Names this machine's projects and their checkouts to the ledger
    /// worker, which prices their last seven days (PRD lane-two-columns
    /// B31). Called where the catalog is replaced; an unchanged list costs
    /// one comparison on the worker's mailbox and wakes nothing.
    pub(super) fn feed_usage_projects(&self) {
        let Some(client) = &self.usage_ledger_client else {
            return;
        };
        let node = self.node.as_str();
        client.projects(
            self.snapshot
                .navigator
                .workspaces
                .iter()
                .filter(|project| project.remote_target_id.is_none() && project.device_id == node)
                .map(|project| crate::usage_ledger::project_cost::ProjectRoots {
                    workspace_id: project.id.clone(),
                    roots: project
                        .checkouts
                        .iter()
                        .map(|checkout| checkout.path.clone())
                        .collect(),
                })
                .collect(),
        );
    }

    /// Names the other machines the ledger counts: each device with no Hide
    /// of its own that is connected (SSH, WSL), read through its node, and
    /// each machine this one opens that runs its own Hide and counts usage,
    /// asked for its days. A device that is a paired machine's helper, or
    /// the WSL distribution a paired machine is, is that machine and is
    /// counted by its own Hide, never read too. Every other machine Hide
    /// still knows (a registered device, a machine this one opens) that is
    /// not reachable now is named away, shown as of its last update; a
    /// machine removed from Hide is not named, and its kept days only count.
    /// Called where a device's link or the paired machines change; an
    /// unchanged list wakes nothing.
    pub(super) fn feed_usage_sources(&self) {
        use crate::usage_ledger::worker::{Reach, Source};
        let Some(client) = &self.usage_ledger_client else {
            return;
        };
        let peers = &self.snapshot.navigator.peers;
        let mut sources: Vec<Source> = self
            .ready_device_channels()
            .into_iter()
            .filter(|(device, _)| match self.link_origin(device) {
                Some(crate::model::LinkOrigin::Dialed { .. }) => !peers
                    .iter()
                    .any(|peer| peer.helper_device.as_deref() == Some(device.as_str())),
                Some(crate::model::LinkOrigin::Wsl { distro }) => !peers
                    .iter()
                    .any(|peer| peer.wsl.as_deref() == Some(distro.as_str())),
                _ => false,
            })
            .map(|(device, link)| Source {
                device,
                reach: Reach::Read(link),
            })
            .collect();
        if let Some(link) = self.core_link() {
            sources.extend(
                peers
                    .iter()
                    .filter(|peer| {
                        peer.connected
                            && peer.usage_days
                            && peer.opens == Some(crate::peer_machines::PeerOpens::Active)
                            && peer.device_id != self.node.as_str()
                    })
                    .map(|peer| Source {
                        device: peer.device_id.clone(),
                        reach: Reach::Ask {
                            key: peer.key.clone(),
                            link: std::sync::Arc::clone(&link),
                        },
                    }),
            );
        }
        let known: std::collections::BTreeSet<&str> = self
            .snapshot
            .ui_state
            .device_registrations
            .iter()
            .map(|registration| registration.id.as_str())
            .chain(
                peers
                    .iter()
                    .filter(|peer| peer.opens == Some(crate::peer_machines::PeerOpens::Active))
                    .map(|peer| peer.device_id.as_str()),
            )
            .filter(|device| *device != self.node.as_str())
            .collect();
        let away: Vec<Source> = known
            .into_iter()
            .filter(|device| !sources.iter().any(|source| source.device == *device))
            .map(|device| Source {
                device: device.to_owned(),
                reach: Reach::Away,
            })
            .collect();
        sources.extend(away);
        client.sources(sources);
    }

    /// Machine `key` asks for this machine's usage days: answered only to a
    /// machine that holds an active grant to open this one, from the rows
    /// the ledger last read, built off this thread
    /// ([`crate::core_calls::UsageRead::run`]). The ask also keeps the
    /// ledger reading for a while, so a core with no window answers current
    /// days from the next ask on.
    pub(crate) fn core_usage(&self, key: &str) -> Result<crate::core_calls::UsageRead, String> {
        let machine = self.peer_keyed(key)?;
        crate::access::usage_admit(machine)?;
        let Some(client) = &self.usage_ledger_client else {
            return Err("usage_unavailable".to_owned());
        };
        client.asked();
        Ok(crate::core_calls::UsageRead {
            device: self.node.to_string(),
            own: self.ledger_own.clone(),
        })
    }

    pub(crate) fn ingest_ledger(&mut self, value: Publication) -> bool {
        self.ledger_spends = value.projects.built;
        self.ledger_sessions = value.projects.sessions;
        self.ledger_own = value.own;
        let mut changed = self.publish_project_tasks();
        changed |= self.publish_bot_weeks();
        changed |= self.price_automation_runs();
        let own = &mut self.snapshot.usage.nodes[0];
        changed |= own.history != value.history
            || own.projects_failed != value.projects.failed
            || own.hide_ai_week_micro_usd != value.projects.hide_ai_micro_usd;
        own.history = value.history;
        own.projects_failed = value.projects.failed;
        own.hide_ai_week_micro_usd = value.projects.hide_ai_micro_usd;
        for (name, consumption) in value.agents {
            if let Some(row) = own.agents.iter_mut().find(|row| row.agent == name) {
                changed |= row.consumption != consumption;
                row.consumption = consumption;
            }
        }
        if changed {
            self.usage_edit += 1;
        }
        changed
    }
}
