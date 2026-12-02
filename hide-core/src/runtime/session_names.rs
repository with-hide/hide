//! The runtime half of a session's name (`crate::session_names`): the
//! rename a person makes from a row, a pane, a tab or `hide session rename`,
//! applied to the runtime's copy at once and handed to the link worker to
//! save, and the names laid on each row's payload after its label overlay.

use serde::Deserialize;
use serde_json::json;

use super::Runtime;
use crate::links::ledger::{LedgerAnswer, LedgerCall, LedgerUpdate, SessionIdentity};
use crate::model::SessionRenameSnapshot;
use crate::session_names::{HideName, Load, typed};
use crate::sidebar::SessionSnapshotPayload;

/// `session_rename`: a person named a row's session, or cleared its name
/// with an empty one.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SessionRenamePayload {
    pub request_id: String,
    pub session: SessionIdentity,
    pub name: String,
}

impl Runtime {
    /// Reads the saved names once the link worker is there.
    pub(super) fn restore_session_names(&mut self) {
        if self.session_names.load != Load::Idle {
            return;
        }
        let Some(client) = self.links_work.client.clone() else {
            return;
        };
        self.session_names.load = Load::Loading;
        let spawned = self.spawn_issue_worker(
            "session-names-restore",
            move || client.call(LedgerCall::SessionNames),
            |runtime, answer| runtime.ingest_session_names(answer),
        );
        if let Err(code) = spawned {
            self.session_names.load = Load::Idle;
            crate::diagnostic!(
                json!({"component":"session_names","kind":"names.restore_failed","code":code})
            );
        }
    }

    pub(super) fn ingest_session_names(&mut self, answer: Result<LedgerAnswer, String>) -> bool {
        match answer {
            Ok(LedgerAnswer::SessionNames(saved)) => {
                if saved.len() >= crate::session_names::NAME_LIMIT {
                    // The read took the newest sessions' names; the older
                    // ones stay in the ledger and its own reads.
                    crate::diagnostic!(json!({
                        "component": "session_names", "kind": "names.restore_capped",
                        "limit": crate::session_names::NAME_LIMIT,
                    }));
                }
                self.session_names.restore(saved);
                // The rows were drawn without them.
                self.read_every_machine_again();
                false
            }
            Ok(_) | Err(_) => {
                self.session_names.load = Load::Idle;
                crate::diagnostic!(json!({
                    "component": "session_names",
                    "kind": "names.restore_failed",
                    "code": answer.err(),
                }));
                false
            }
        }
    }

    /// The session's key as the ledger names it: the agent by its canonical
    /// kind, this machine by its node.
    fn session_key(&self, session: &SessionIdentity) -> SessionIdentity {
        SessionIdentity {
            device_id: if session.device_id.is_empty() {
                self.node.to_string()
            } else {
                session.device_id.clone()
            },
            agent: super::links::session_agent(&session.agent)
                .unwrap_or(&session.agent)
                .to_owned(),
            session_id: session.session_id.clone(),
        }
    }

    /// The agent's own manual title a row of `session` shows: its read's,
    /// else its record's. `None` when no row shows the session; `Some(None)`
    /// when one does and the agent gave it no manual title.
    fn shown_agent_manual(&self, session: &SessionIdentity) -> Option<Option<String>> {
        self.agent_rows()
            .find(|row| {
                row.session_id.as_deref() == Some(session.session_id.as_str())
                    && self.session_key(&SessionIdentity {
                        device_id: row.device_id.0.clone(),
                        agent: row.agent_kind.clone(),
                        session_id: session.session_id.clone(),
                    }) == *session
            })
            .map(|row| {
                crate::session_names::agent_manual(
                    row.row_facts.as_ref(),
                    row.record_metadata.as_ref(),
                )
                .map(str::to_owned)
            })
    }

    /// Names `session`, or clears its name when `name` is empty: the link
    /// worker is handed the name to save, then the runtime's copy changes and
    /// the session's machine draws it again; a name the worker cannot take is
    /// refused. `stored_manual` is the agent's manual title as the ledger
    /// holds it, for a session no row shows (`hide session rename`); a
    /// session neither a row nor the ledger knows is refused.
    pub(crate) fn rename_session(
        &mut self,
        session: &SessionIdentity,
        name: &str,
        stored_manual: Option<Option<String>>,
    ) -> Result<Option<HideName>, &'static str> {
        let name = typed(name)?;
        let session = self.session_key(session);
        let over = self
            .shown_agent_manual(&session)
            .or(stored_manual)
            .ok_or("session_unknown")?;
        let name = name.map(|name| HideName { name, over });
        let client = self
            .links_work
            .client
            .clone()
            .ok_or("links_unavailable")?;
        // Saved first, so a name the link worker cannot take is refused
        // rather than shown until the next start; a retry of the same name
        // saves it again and converges.
        client
            .ledger(LedgerUpdate::Name {
                session: session.clone(),
                name: name.clone(),
            })
            .map_err(|code| {
                crate::diagnostic!(json!({
                    "component": "session_names",
                    "kind": "name.save_failed",
                    "device_id": session.device_id,
                    "session_id": session.session_id,
                    "code": code,
                }));
                "name_not_saved"
            })?;
        let node = self.node.to_string();
        let rows: std::collections::HashSet<(String, String)> = self
            .agent_rows()
            .filter_map(|row| {
                let device = if row.device_id.0.is_empty() {
                    node.clone()
                } else {
                    row.device_id.0.clone()
                };
                Some((device, row.session_id.clone()?))
            })
            .collect();
        let moved = self.session_names.set(session.clone(), name.clone(), |held| {
            rows.contains(&(held.device_id.clone(), held.session_id.clone()))
        });
        crate::diagnostic!(json!({
            "component": "session_names",
            "kind": if name.is_some() { "name.given" } else { "name.cleared" },
            "device_id": session.device_id,
            "session_id": session.session_id,
        }));
        if moved {
            self.read_machine_again(&session.device_id);
        }
        Ok(name)
    }

    /// The shell's rename, answered on `status.session_rename`.
    pub(super) fn rename_session_event(&mut self, payload: SessionRenamePayload) -> bool {
        let phase = match self.rename_session(&payload.session, &payload.name, None) {
            Ok(_) => "succeeded",
            Err(code) => {
                self.push_diagnostic(
                    "session.rename.failed",
                    format!("Session {}: {code}", payload.session.session_id),
                );
                "failed"
            }
        };
        self.snapshot.status.session_rename = Some(SessionRenameSnapshot {
            request_id: payload.request_id,
            phase: phase.to_owned(),
        });
        true
    }

    /// Lays each row's Hide name on `payload`, the rows of `device`, after
    /// its label overlay proved their sessions.
    pub(super) fn lay_session_names(&self, device: &str, payload: &mut SessionSnapshotPayload) {
        for agent in &mut payload.agents {
            agent.hide_name = crate::sidebar::row_session_id(agent).and_then(|session_id| {
                let kind = agent.agent.as_deref().unwrap_or_default();
                self.session_names
                    .get(&SessionIdentity {
                        device_id: device.to_owned(),
                        agent: super::links::session_agent(kind).unwrap_or(kind).to_owned(),
                        session_id,
                    })
                    .cloned()
            });
        }
    }

    /// Forgets the names of sessions retention removed.
    pub(super) fn drop_pruned_names(&mut self, sessions: &[SessionIdentity]) {
        self.session_names.drop_pruned(sessions);
    }

    /// Asks this machine's coordinator and every connected device's to
    /// publish again.
    fn read_every_machine_again(&mut self) {
        let devices: Vec<String> = self.remote_connections.keys().cloned().collect();
        self.read_machine_again(&self.node.to_string());
        for device in devices {
            self.read_machine_again(&device);
        }
    }
}
