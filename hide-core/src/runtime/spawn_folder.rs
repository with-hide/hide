//! A spawn checks an unlisted folder before reserving its start. Keep the
//! result with the start, never in the project list until a child works there.
use super::{CheckoutKind, Runtime};
use crate::node_access::{LinkError, NodeLink, call_as};
use hide_node_link::{ErrorCode, panes::OpenSlot, protocol::Call, register::Registrable};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub(crate) struct Opening {
    pub(crate) path: String,
    runtime: Arc<Mutex<Runtime>>,
    device: String,
    _slot: OpenSlot,
}

pub(crate) fn prepare(
    runtime: &Arc<Mutex<Runtime>>,
    device: &str,
    folder: &str,
    open: bool,
    within: Duration,
) -> Result<Option<Opening>, String> {
    let (node, slot) = {
        let mut core = runtime.lock().map_err(|_| "delivery_unavailable")?;
        if let Some(ask) = core.project_ask(device, folder)? {
            drop(core);
            ask.run(within)?;
            return Ok(None);
        }
        if core.checkout_kind(device, folder).is_some() || !open {
            return Ok(None);
        }
        core.folder_probe(device, folder)?
    };
    let path = judge(node.as_ref(), folder, within)?;
    let core = runtime.lock().map_err(|_| "delivery_unavailable")?;
    core.check_spawn_root(device, &path)?;
    Ok(Some(Opening {
        path,
        runtime: runtime.clone(),
        device: device.into(),
        _slot: slot,
    }))
}

impl Opening {
    pub(crate) fn finish(&self, _pane: &str, _within: Duration) -> Result<(), String> {
        self.runtime
            .lock()
            .map_err(|_| "delivery_unavailable")?
            .keep_spawn_folder(&self.device, &self.path)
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
            ErrorCode::NeedsConfirmation if refused.home => "spawn_home_confirmation",
            ErrorCode::NeedsConfirmation => "spawn_outside_home",
            ErrorCode::NotFound | ErrorCode::NotADirectory => "spawn_folder_missing",
            _ => "spawn_folder_unreadable",
        },
        _ => "machine_unavailable",
    })?;
    if answer.is_git {
        CheckoutKind::admit_spawn(Some(CheckoutKind::Git), folder)?;
    }
    Ok(answer.root)
}

impl Runtime {
    fn folder_probe(
        &mut self,
        device: &str,
        folder: &str,
    ) -> Result<(Arc<dyn NodeLink>, OpenSlot), String> {
        self.check_spawn_root(device, folder)?;
        let node = self.node_link(device).map_err(|_| "machine_unavailable")?;
        Ok((node, self.project_opens.spawn.claim(Instant::now())?))
    }

    fn check_spawn_root(&self, device: &str, folder: &str) -> Result<(), String> {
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
        let temporary = Some(crate::model::TemporaryProject { opener: None });
        if device == self.node.as_str() {
            let mut row = crate::workspace::registration(path, "", device)?;
            row.temporary = temporary;
            let line = format!("Registered temporary project {}", row.id);
            self.register_without_workspace(row, "workspace.registered", line);
        } else {
            if !self.device_hosts.contains_key(device) {
                return Err("machine_unavailable".into());
            }
            self.ingest_device_registration(
                device,
                path,
                String::new(),
                temporary,
                Ok(Registrable {
                    root: path.into(),
                    is_git: false,
                }),
            );
        }
        Ok(())
    }
}
