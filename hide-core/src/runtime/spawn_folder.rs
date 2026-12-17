//! A spawn checks an unlisted folder before reserving its start. Keep the
//! result with the start, never in the project list until a child works there.
use super::{CheckoutKind, Runtime};
use crate::coordination::FolderStart;
use crate::core_calls::{ProjectAsk, ProjectReply, ProjectThere};
use crate::node_access::{LinkError, NodeLink, call_as};
use hide_node_link::{ErrorCode, protocol::Call, register::Registrable};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) struct Opening {
    pub(crate) path: String,
    owner: Owner,
}

enum Owner {
    Here {
        runtime: Arc<Mutex<Runtime>>,
        device: String,
    },
    There(ProjectAsk),
}

pub(crate) fn prepare(
    runtime: &Arc<Mutex<Runtime>>,
    device: &str,
    folder: &str,
    start: FolderStart,
    within: Duration,
) -> Result<Option<Opening>, String> {
    let open = start == FolderStart::Open;
    let (node, _slot, local) = {
        let mut core = runtime.lock().map_err(|_| "delivery_unavailable")?;
        if let Some(mut ask) = core.project_ask(device, folder)? {
            drop(core);
            return Ok(ask.run(open, None, within)?.map(|path| {
                ask.folder = path.clone();
                Opening {
                    path,
                    owner: Owner::There(ask),
                }
            }));
        }
        if let Some(kind) = core.checkout_kind(device, folder) {
            // An automation checks presence immediately before starting.
            // A cached missing result cannot stop a run on its own (B23).
            if !(start == FolderStart::Automation && matches!(kind, CheckoutKind::Unreadable)) {
                CheckoutKind::admit_spawn(Some(kind), folder)?;
            }
            return Ok(None);
        }
        if !open {
            return Err(CheckoutKind::unheld(folder));
        }
        core.check_spawn_root(device, folder)?;
        let node = core.node_link(device).map_err(|_| "machine_unavailable")?;
        let slot = core.project_opens.spawn.claim(Instant::now())?;
        (node, slot, device == core.node.as_str())
    };
    let path = judge(node.as_ref(), folder, within).map_err(|code| {
        if local {
            code
        } else {
            crate::coordination::folder_refusal(code, "ssh")
        }
    })?;
    let core = runtime.lock().map_err(|_| "delivery_unavailable")?;
    core.check_spawn_root(device, &path)?;
    Ok(Some(Opening {
        path,
        owner: Owner::Here {
            runtime: runtime.clone(),
            device: device.into(),
        },
    }))
}

/// The admission and canonical path travel together on the placement
/// receipt. A late identity may arrive after the engine lists its pane.
pub(crate) fn resume(
    runtime: &Arc<Mutex<Runtime>>,
    device: &str,
    record: &crate::coordination::SpawnRecord,
) -> Result<Option<Opening>, String> {
    if !record.open_folder {
        return Ok(None);
    }
    let path = record.path.clone().ok_or("spawn_incomplete")?;
    let core = runtime.lock().map_err(|_| "delivery_unavailable")?;
    let owner = match core.host_project_ask(device, &path)? {
        Some(ask) => Owner::There(ask),
        None => Owner::Here {
            runtime: runtime.clone(),
            device: device.into(),
        },
    };
    Ok(Some(Opening { path, owner }))
}

impl Opening {
    pub(crate) fn finish(&self, pane: &str, within: Duration) -> Result<(), String> {
        match &self.owner {
            Owner::Here { runtime, device } => runtime
                .lock()
                .map_err(|_| "delivery_unavailable")?
                .keep_spawn_folder(device, &self.path),
            Owner::There(ask) => ask.run(true, Some(pane), within).map(drop),
        }
    }
}

fn judge(node: &dyn NodeLink, folder: &str, within: Duration) -> Result<String, String> {
    let answer = call_as::<Registrable>(
        node,
        Call::Registrable {
            path: folder.to_owned(),
            confirmed_outside_home: None,
        },
        within,
    )
    .map_err(|error| match error {
        LinkError::Refused(refused) => match refused.code {
            ErrorCode::NeedsConfirmation if refused.home => "spawn_home_confirmation".to_owned(),
            ErrorCode::NeedsConfirmation => "spawn_outside_home".to_owned(),
            ErrorCode::NotFound | ErrorCode::NotADirectory => "spawn_folder_missing".to_owned(),
            ErrorCode::OutsideRoot | ErrorCode::ProjectHoldsHome | ErrorCode::InvalidPath => {
                crate::coordination::refusal(
                    crate::coordination::FOLDER_GONE,
                    refused.code.as_str(),
                )
            }
            _ => crate::coordination::FOLDER_GONE.to_owned(),
        },
        _ => "machine_unavailable".to_owned(),
    })?;
    if answer.is_git {
        CheckoutKind::admit_spawn(Some(CheckoutKind::Git), folder)?;
    }
    Ok(answer.root)
}

impl Runtime {
    pub(super) fn check_spawn_root(&self, device: &str, folder: &str) -> Result<(), String> {
        if !crate::project_open::valid_path(folder) {
            return Err("spawn_folder_unreadable".into());
        }
        if device == self.node.as_str() {
            if self.desk_folder_holds(folder) {
                return Err("spawn_desk_folder".into());
            }
            if self.workspace_removal_in_flight_for(folder).is_some() {
                return Err("spawn_project_loading".into());
            }
        }
        Ok(())
    }

    fn keep_spawn_folder(&mut self, device: &str, path: &str) -> Result<(), String> {
        self.check_spawn_root(device, path)?;
        if self.project_holds(device, path) {
            return Ok(());
        }
        let temporary = Some(crate::model::TemporaryProject::default());
        if device == self.node.as_str() {
            let mut row = crate::workspace::registration(path, "", device)?;
            row.temporary = temporary;
            let line = format!("Registered temporary project {}", row.id);
            if self.register_without_workspace(row, "workspace.registered", line) {
                self.request_republish();
            }
        } else {
            if !self.device_hosts.contains_key(device) {
                return Err("machine_unavailable".into());
            }
            if self.ingest_device_registration(
                device,
                path,
                String::new(),
                temporary,
                Ok(Registrable {
                    root: path.into(),
                    is_git: false,
                }),
            ) {
                self.request_republish();
            }
        }
        Ok(())
    }
}

impl Runtime {
    /// A plain query from an older guest stays read-only. A new guest
    /// asks for a canonical folder, then reports the pane it started.
    pub(crate) fn core_project(
        runtime: &Arc<Mutex<Self>>,
        key: &str,
        command: &serde_json::Value,
    ) -> Result<ProjectReply, String> {
        let core = runtime.lock().map_err(|_| "delivery_unavailable")?;
        crate::access::project_admit(core.peer_keyed(key)?)?;
        let path = command["path"]
            .as_str()
            .ok_or("invalid_request")?
            .to_owned();
        let device = core.node.to_string();
        if command["open"] == true {
            core.check_spawn_root(&device, &path)?;
        }
        let kind = core.checkout_kind(&device, &path).or_else(|| {
            core.projects_loading(&device)
                .then_some(CheckoutKind::Unread)
        });
        let answer = move |root| {
            serde_json::to_value(ProjectThere { kind, root })
                .map_err(|_| "invalid_response".to_owned())
        };
        if kind.is_some() || command["open"] != true {
            return Ok(ProjectReply(Box::new(move |_| answer(None))));
        }
        let started = command["started"].as_str().map(str::to_owned);
        let node = core.own_node();
        let runtime = runtime.clone();
        let key = key.to_owned();
        Ok(ProjectReply(Box::new(move |within| {
            let _slot = {
                let mut core = runtime.lock().map_err(|_| "delivery_unavailable")?;
                if let Some(pane) = &started {
                    // The guest can bind a child before the node reports its
                    // folder. Wait off the owner, before taking a read slot.
                    let changed = core.project_opens.guest_changed.clone();
                    (core, _) = changed
                        .wait_timeout_while(core, within, |core| {
                            core.guest_started(&key, pane, &path).is_err()
                        })
                        .map_err(|_| "delivery_unavailable")?;
                }
                crate::access::project_admit(core.peer_keyed(&key)?)?;
                core.check_spawn_root(&device, &path)?;
                if let Some(pane) = &started {
                    core.guest_started(&key, pane, &path)?;
                    core.project_opens.recheck.claim(Instant::now())?
                } else {
                    core.project_opens.guest.claim(Instant::now())?
                }
            };
            let root = judge(
                node.as_ref(),
                &path,
                super::device_catalog::REGISTRABLE_TIMEOUT,
            )?;
            let mut core = runtime.lock().map_err(|_| "delivery_unavailable")?;
            crate::access::project_admit(core.peer_keyed(&key)?)?;
            core.check_spawn_root(&device, &root)?;
            if let Some(pane) = started {
                core.guest_started(&key, &pane, &root)?;
                core.keep_spawn_folder(&device, &root)?;
            }
            answer(Some(root))
        })))
    }

    fn guest_started(&self, key: &str, pane: &str, path: &str) -> Result<(), String> {
        self.snapshot
            .navigator
            .guest_panes
            .iter()
            .filter(|guest| guest.key == key)
            .flat_map(|guest| &guest.panes)
            .any(|row| {
                row.pane == pane
                    && row
                        .folder
                        .as_deref()
                        .is_some_and(|folder| hide_platform::path::same_device_folder(folder, path))
            })
            .then_some(())
            .ok_or_else(|| "spawn_project_loading".into())
    }
}
