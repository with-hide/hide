//! The runtime's side of external tools (PRD hide-external-control): the
//! connection list behind the runtime lock, its file saved off it, the
//! calls hided makes for a tool (request, status, leave, a key's proof and
//! each command's check), the operator's events from a window, and the
//! `access` snapshot section.
//!
//! Every step is one diagnostic record with the connection id, this
//! machine and the reason, never a key or a key file's path (B33).

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::Runtime;
use super::desk::DeskPosts;
use crate::access::{Access, Call, Ended, Invite, Mode, Standing, Stored};
use crate::agent_state::tally::scope::ConnectionRequestLine;
use crate::latest_file::{LatestFile, read_capped};
use crate::model::{
    AccessConnectionSnapshot, AccessInviteSnapshot, AccessPendingSnapshot, AccessSnapshot,
};
use crate::product_analytics::BotWay;

#[derive(Default)]
pub(crate) struct AccessRuntime {
    state: Access,
    store: Option<LatestFile<Stored>>,
    /// Counts what moves the section: the list, the tools' starts.
    edit: u64,
    /// The inputs the section was made from: this edit and the mission
    /// book's, so a snapshot read whose inputs did not move makes nothing.
    composed: Option<(u64, u64)>,
}

/// The connection list's file, read before the runtime lock is taken. A
/// file that cannot be read starts with no tool connected and says why;
/// it is replaced at the next change, which an approve or a disconnect is.
pub(crate) fn restore(path: PathBuf) -> (LatestFile<Stored>, Stored) {
    let stored = match read_capped(&path, crate::access::READ_CAP)
        .and_then(|bytes| bytes.map(|bytes| crate::access::decode(&bytes)).transpose())
    {
        Ok(stored) => stored.unwrap_or_default(),
        Err(message) => {
            crate::diagnostic!(json!({
                "component": "access",
                "kind": "access_store.restore_failed",
                "message": message,
            }));
            Stored::default()
        }
    };
    let file = LatestFile::new(
        path,
        "hide-access-save",
        "access",
        "access_store",
        crate::access::encode,
    );
    (file, stored)
}

/// The operator's answer to a connection, from a window's Settings (D-31);
/// a pane's scoped connection and the CLI cannot send one (B8). A request
/// is approved for what it asked, so an approval names nothing else
/// (PRD external-connections D-13).
#[derive(Debug)]
pub(crate) enum AccessEvent {
    Approve {
        id: String,
    },
    Refuse {
        id: String,
    },
    Revoke {
        id: String,
    },
    /// A connection the operator made and takes back before a program
    /// joined it.
    Cancel {
        id: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ById {
    id: String,
}

impl AccessEvent {
    pub(super) const KINDS: [&'static str; 4] = [
        "access_approve",
        "access_refuse",
        "access_revoke",
        "access_invite_cancel",
    ];

    pub(super) fn decode(kind: &str, payload: Value) -> Option<Self> {
        Some(match kind {
            "access_approve" => Self::Approve {
                id: serde_json::from_value::<ById>(payload).ok()?.id,
            },
            "access_refuse" => Self::Refuse {
                id: serde_json::from_value::<ById>(payload).ok()?.id,
            },
            "access_revoke" => Self::Revoke {
                id: serde_json::from_value::<ById>(payload).ok()?.id,
            },
            "access_invite_cancel" => Self::Cancel {
                id: serde_json::from_value::<ById>(payload).ok()?.id,
            },
            _ => return None,
        })
    }
}

fn standing_answer(standing: &Standing) -> Result<Value, String> {
    match standing {
        Standing::Pending { id, name } => Ok(json!({"state": "pending", "id": id, "name": name})),
        Standing::Connected(connection) => Ok(json!({
            "state": "connected",
            "id": connection.id,
            "name": connection.name,
            "mode": connection.mode,
        })),
        Standing::Ended(ended) => Err(ended.reason().to_owned()),
        Standing::Unknown => Ok(json!({"state": "unknown"})),
    }
}

/// A made bot as its window reads it, code included: the answer to that
/// window's call alone, never a snapshot.
fn invite_answer(invite: &Invite) -> Value {
    json!({
        "id": invite.id,
        "name": invite.name,
        "mode": invite.mode,
        "code": crate::access::spaced_code(invite.code()),
        "expires_ms": invite.expires_ms,
    })
}

impl Runtime {
    /// The list as its file would keep it now.
    #[cfg(test)]
    pub(crate) fn test_access_stored(&self) -> Stored {
        self.access.state.stored()
    }

    pub(crate) fn install_access_store(&mut self, store: LatestFile<Stored>, stored: Stored) {
        self.access.store = Some(store);
        self.access.state = Access::restored(stored);
        self.access.edit += 1;
        self.refresh_access();
        // A bot deleted with no save of this list after it, Hide stopped
        // between the two, ends its connections now, as its delete would
        // have (PRD external-connections B29, review round 1 m9).
        let gone: std::collections::BTreeSet<String> = self
            .access
            .state
            .connections()
            .iter()
            .filter_map(|connection| connection.mode.bot())
            .filter(|bot| self.desk_bot_gone(bot))
            .map(str::to_owned)
            .collect();
        for bot in gone {
            self.access_bot_deleted(&bot);
        }
    }

    /// The ids the access list holds, which the delivery store's upkeep
    /// ends every other tool's records, watches and answer waits by
    /// (`coordination::end_gone_tools`, D-23); `None` until the list is
    /// restored at start, so a start ends nothing before it knows the list.
    pub(crate) fn delivery_tool_connections(&self) -> Option<Vec<String>> {
        self.access.store.as_ref()?;
        Some(
            self.access
                .state
                .connections()
                .iter()
                .map(|connection| connection.id.clone())
                .collect(),
        )
    }

    fn note_access(&self, kind: &str, id: Option<&str>, mode: Option<&Mode>, reason: Option<&str>) {
        crate::diagnostic!(json!({
            "component": "access",
            "kind": kind,
            "connection_id": id,
            "machine": self.node.as_str(),
            "mode": mode.map(Mode::as_str),
            "reason": reason,
        }));
    }

    /// The list changed: saved off the lock, and the section made again.
    /// Every step that ends a request or a connection saves, so the file
    /// keeps why it ended through a restart ([`Stored::ended`]), but a
    /// waiting request's own `Leave`: it removes the tool's key file, so no
    /// tool is left to read the record, and the record goes out with the
    /// next save.
    fn access_changed(&mut self, save: bool) {
        if save && let Some(store) = &self.access.store {
            store.save(self.access.state.stored());
        }
        self.access.edit += 1;
        self.refresh_access();
    }

    /// One call hided makes for a tool. Whether the section moved goes
    /// with the answer, so the caller tells the screens.
    pub(crate) fn access_call(&mut self, call: Call) -> (Result<Value, String>, bool) {
        let before = self.access.edit;
        let answer = self.access_answer(call);
        (answer, self.access.edit != before)
    }

    fn access_answer(&mut self, call: Call) -> Result<Value, String> {
        let now = super::unix_milliseconds();
        match call {
            Call::Request { id, .. } if !crate::access::valid_id(&id) => {
                Err("invalid_request".to_owned())
            }
            Call::Request {
                name,
                key_sha256,
                program,
                id,
                mode,
            } => {
                // What a new key asks for is judged against the bots now; a
                // known key is answered where it stands (engineering 11).
                let mode = match mode {
                    Some(mode) if self.access.state.standing(&key_sha256) == Standing::Unknown => {
                        match self.access_mode_asked(mode) {
                            Ok(mode) => Some(mode),
                            Err(reason) => {
                                self.note_access(
                                    "access.request_refused",
                                    None,
                                    None,
                                    Some(reason),
                                );
                                return Err(reason.to_owned());
                            }
                        }
                    }
                    mode => mode,
                };
                match self
                    .access
                    .state
                    .request(&name, &key_sha256, program, now, id, mode)
                {
                    Ok(requested) => {
                        if let Some(expired) = &requested.expired {
                            self.note_access(
                                "access.request_expired",
                                Some(expired),
                                None,
                                Some("pending_limit"),
                            );
                        }
                        match &requested.standing {
                            Standing::Pending { id, .. } if requested.put_up => {
                                self.note_access("access.requested", Some(id), None, None);
                                // Saved for the request it may have ended (B9),
                                // as every end is (d3).
                                self.access_changed(true);
                            }
                            Standing::Connected(connection) => {
                                self.note_access(
                                    "access.key_issued",
                                    Some(&connection.id),
                                    Some(&connection.mode),
                                    None,
                                );
                            }
                            _ => {}
                        }
                        standing_answer(&requested.standing)
                    }
                    Err(refusal) => {
                        self.note_access(
                            "access.request_refused",
                            None,
                            None,
                            Some(refusal.reason()),
                        );
                        Err(refusal.reason().to_owned())
                    }
                }
            }
            Call::Join {
                code,
                key_sha256,
                program,
            } => match self.access.state.join(&code, &key_sha256, program, now) {
                Ok(joined) => {
                    if let Standing::Connected(connection) = &joined.standing {
                        let kind = if joined.put_up {
                            "access.joined"
                        } else {
                            "access.key_issued"
                        };
                        self.note_access(kind, Some(&connection.id), Some(&connection.mode), None);
                    }
                    if joined.put_up {
                        self.access_changed(true);
                        if let Standing::Connected(connection) = &joined.standing {
                            self.bot_connected(BotWay::Made, &connection.mode);
                        }
                    }
                    standing_answer(&joined.standing)
                }
                Err(reason) => {
                    self.note_access("access.join_refused", None, None, Some(reason));
                    Err(reason.to_owned())
                }
            },
            Call::Invite {
                id,
                code,
                name,
                mode,
            } => {
                let made = self
                    .access_mode_asked(mode)
                    .and_then(|mode| self.access.state.invite(id, code, &name, mode, now));
                match made {
                    Ok(invite) => {
                        let answer = invite_answer(invite);
                        let (id, mode) = (invite.id.clone(), invite.mode.clone());
                        self.note_access("access.invited", Some(&id), Some(&mode), None);
                        self.access_changed(false);
                        Ok(answer)
                    }
                    Err(reason) => {
                        self.note_access("access.invite_refused", None, None, Some(reason));
                        Err(reason.to_owned())
                    }
                }
            }
            Call::Renew { id, code } => match self.access.state.renew(&id, code, now) {
                Ok(invite) => {
                    let answer = invite_answer(invite);
                    self.note_access("access.invite_renewed", Some(&id), None, None);
                    self.access_changed(false);
                    Ok(answer)
                }
                Err(reason) => {
                    self.note_access("access.invite_refused", Some(&id), None, Some(reason));
                    Err(reason.to_owned())
                }
            },
            Call::Code { id } => self
                .access
                .state
                .invite_code(&id, now)
                .map(invite_answer)
                .map_err(str::to_owned),
            Call::Status { key_sha256 } => {
                standing_answer(&self.access.state.standing(&key_sha256))
            }
            Call::Prove { key_sha256 } => match self.access.state.standing(&key_sha256) {
                Standing::Connected(connection) => Ok(json!({
                    "id": connection.id,
                    "name": connection.name,
                    "mode": connection.mode,
                })),
                standing => {
                    let reason = match standing {
                        Standing::Pending { .. } => "access_pending",
                        Standing::Ended(ended) => ended.reason(),
                        // A key this core never approved, or one it let go
                        // of: connections outlive a restart, so it is gone.
                        _ => Ended::Revoked.reason(),
                    };
                    self.note_access("access.key_refused", None, None, Some(reason));
                    Err(reason.to_owned())
                }
            },
            Call::Check { id } => {
                // A command already running on its credential is told why it
                // ended, as its key's next look is (B27, B29).
                let Some(connection) = self.access.state.connection(&id).cloned() else {
                    let ended = self.access.state.ended_of(&id).unwrap_or(Ended::Revoked);
                    return Err(ended.reason().to_owned());
                };
                // A bot connection runs nothing while Hide Bot is off, and
                // stands to run again once it is on (D-22, B30).
                if connection.mode.bot().is_some() && self.desk_posts() == DeskPosts::Off {
                    return Err(crate::access::BOT_OFF.to_owned());
                }
                // Its last use moves at most once a minute (B34), and a full
                // connection's use is counted on the same beat (D-23).
                if self.access.state.used(&id, now) {
                    self.access_changed(true);
                    if connection.mode == Mode::Full {
                        self.capture_connection_used(
                            crate::product_analytics::Event::FullConnectionUsed,
                        );
                    }
                }
                Ok(json!({"id": connection.id, "name": connection.name, "mode": connection.mode}))
            }
            Call::Leave { key_sha256 } => match self.access.state.standing(&key_sha256) {
                Standing::Connected(connection) => {
                    self.access
                        .state
                        .revoke(&connection.id)
                        .map_err(str::to_owned)?;
                    self.note_access("access.left", Some(&connection.id), None, None);
                    self.access_changed(true);
                    Ok(json!({"state": "left", "id": connection.id}))
                }
                Standing::Pending { id, .. } => {
                    self.access.state.refuse(&id).map_err(str::to_owned)?;
                    self.note_access("access.left", Some(&id), None, Some("pending"));
                    // No save: its tool removed the key file with this call.
                    self.access_changed(false);
                    Ok(json!({"state": "left", "id": id}))
                }
                Standing::Ended(_) | Standing::Unknown => Ok(json!({"state": "left"})),
            },
            Call::List => {
                self.refresh_access();
                serde_json::to_value(self.snapshot.access.as_deref())
                    .map_err(|_| "access_unavailable".to_owned())
            }
        }
    }

    /// The kind a request or a made connection asks for, as this machine
    /// holds it: a bot named by its id or its name, as Hide Bot's rooms list
    /// it, held by its id, which a rename leaves as it is (D-32), while Hide
    /// Bot is on (D-13); the full Hide as it is.
    fn access_mode_asked(&self, mode: Mode) -> Result<Mode, &'static str> {
        match mode {
            Mode::Full => Ok(Mode::Full),
            Mode::Bot { bot } => {
                if self.desk_posts() == DeskPosts::Off {
                    return Err(crate::access::BOT_OFF);
                }
                self.desk_bot_named(&bot)
                    .map(|bot| Mode::Bot { bot })
                    .ok_or(crate::access::BOT_UNKNOWN)
            }
        }
    }

    /// The connection requests that wait, each its own Needs You line on
    /// this machine's scope (PRD external-connections B21).
    pub(super) fn publish_connection_requests(&mut self) -> bool {
        let lines: Vec<ConnectionRequestLine> = self
            .access
            .state
            .pending()
            .iter()
            .map(|pending| ConnectionRequestLine {
                id: pending.id.clone(),
                line: pending.line.clone(),
                name: pending.name.clone(),
                // A bot's name, or its id while Hide Bot's rooms are unread.
                bot: pending
                    .mode
                    .bot()
                    .map(|id| self.desk_bot_name(id).unwrap_or_else(|| id.to_owned())),
                since_unix_ms: pending.requested_ms,
            })
            .collect();
        let mut by_device = std::collections::BTreeMap::new();
        if !lines.is_empty() {
            by_device.insert(self.node.as_str().to_owned(), lines);
        }
        self.agent_scope_cache.note_connection_requests(by_device) && self.refresh_agent_scopes()
    }

    pub(super) fn access_event(&mut self, event: AccessEvent) -> bool {
        let now = super::unix_milliseconds();
        let outcome = match &event {
            AccessEvent::Approve { id } => self
                .access
                .state
                .approve(id, now)
                .map(|connection| ("access.approved", id, Some(connection.mode.clone()), true)),
            AccessEvent::Refuse { id } => self
                .access
                .state
                .refuse(id)
                .map(|_| ("access.refused", id, None, true)),
            AccessEvent::Revoke { id } => self
                .access
                .state
                .revoke(id)
                .map(|_| ("access.revoked", id, None, true)),
            AccessEvent::Cancel { id } => self
                .access
                .state
                .cancel(id)
                .map(|_| ("access.invite_cancelled", id, None, false)),
        };
        match outcome {
            Ok((kind, id, mode, save)) => {
                self.note_access(kind, Some(id), mode.as_ref(), None);
                self.access_changed(save);
                if let (AccessEvent::Approve { .. }, Some(mode)) = (&event, &mode) {
                    self.bot_connected(BotWay::Asked, mode);
                }
                true
            }
            Err(reason) => {
                // Two windows may answer one request; the second finds it
                // gone, which nothing on the screen needs to say.
                let id = match &event {
                    AccessEvent::Approve { id }
                    | AccessEvent::Refuse { id }
                    | AccessEvent::Revoke { id }
                    | AccessEvent::Cancel { id } => id,
                };
                self.note_access("access.event_refused", Some(id), None, Some(reason));
                false
            }
        }
    }

    /// Bot `bot` was deleted (D-22, B29): its connections end, and so do the
    /// requests and made connections that name it; a tool's next command
    /// reads [`Ended::BotDeleted`], and a read that waits on its thread ends
    /// with it.
    pub(in crate::runtime) fn access_bot_deleted(&mut self, bot: &str) {
        let before = (
            self.access.state.connections().len(),
            self.access.state.pending().len(),
            self.access.state.invites().len(),
        );
        let ended = self.access.state.bot_deleted(bot);
        for connection in &ended {
            self.note_access(
                "access.bot_deleted",
                Some(&connection.id),
                Some(&connection.mode),
                Some(Ended::BotDeleted.reason()),
            );
        }
        let after = (
            self.access.state.connections().len(),
            self.access.state.pending().len(),
            self.access.state.invites().len(),
        );
        if before != after {
            self.access_changed(true);
        }
    }

    /// A connection was made: the usage statistics count it with how it came
    /// in and its kind, and nothing of its name, key, program or bot.
    fn bot_connected(&self, way: BotWay, mode: &Mode) {
        if let Some(sink) = &self.product_analytics {
            sink.capture(crate::product_analytics::Event::BotConnected {
                way,
                kind: crate::product_analytics::ConnectionKind::of(mode),
            });
        }
    }

    /// A connection used Hide (PRD external-connections D-23, B39): the
    /// usage statistics count it, and nothing of what it said or named.
    pub(super) fn capture_connection_used(&self, event: crate::product_analytics::Event) {
        if let Some(sink) = &self.product_analytics {
            sink.capture(event);
        }
    }

    /// The connection `id` names, while it stands: the kind a command of it
    /// runs in, and the identity it acts as.
    pub(crate) fn access_actor(&self, id: &str) -> Option<(Mode, crate::delivery::Actor)> {
        self.access.state.connection(id).map(|connection| {
            (
                connection.mode.clone(),
                crate::delivery::Actor::access(
                    &connection.id,
                    &connection.name,
                    self.node.as_str(),
                ),
            )
        })
    }

    /// Connection `id` while it stands: its name and the bot a bot
    /// connection talks with, as Hide Bot's threads hold it to them.
    pub(crate) fn access_talker(&self, id: &str) -> Option<(String, Option<String>)> {
        self.access.state.connection(id).map(|connection| {
            (
                connection.name.clone(),
                connection.mode.bot().map(str::to_owned),
            )
        })
    }

    /// Why connection `id` no longer stands.
    pub(crate) fn access_gone(&self, id: &str) -> &'static str {
        self.access
            .state
            .ended_of(id)
            .unwrap_or(Ended::Revoked)
            .reason()
    }

    /// Connection `id`'s bot took a post or a reply from it (B1): its row's
    /// count moves, and a bot connection's post is counted (D-23, B39).
    pub(crate) fn access_posted(&mut self, id: &str) {
        let bot = self
            .access
            .state
            .connection(id)
            .is_some_and(|connection| connection.mode.bot().is_some());
        if self.access.state.posted(id) {
            self.access_changed(true);
            if bot {
                self.capture_connection_used(crate::product_analytics::Event::BotConnectionPosted);
            }
        }
    }

    /// The tools' starts moved in the ledger: the section's counts follow.
    pub(super) fn access_starts_moved(&mut self) {
        self.access.edit += 1;
    }

    /// The external tool `work` is, as a row or a mission names it: the
    /// connection that started it, which keeps none of it, since every
    /// connection's work is the operator's (PRD external-connections D-12).
    pub(crate) fn tool_work_snapshot(
        &self,
        work: &crate::coordination::started::ToolWork,
    ) -> crate::model::ConnectionStarter {
        crate::model::ConnectionStarter {
            connection: work.connection.clone(),
            name: work.name.clone(),
        }
    }

    /// The external tool whose work `mission`'s Conductor is, by its
    /// registration (or, for a record that names none, by its pane and
    /// session) (PRD hide-external-control B30, D-36): the mission is the
    /// operator's and names the tool. Hide AI's and the operator's missions
    /// name none (B37).
    pub(crate) fn mission_tool(
        &self,
        mission: &crate::missions::Mission,
    ) -> Option<crate::model::ConnectionStarter> {
        self.conductor_tool(&mission.conductor)
            .map(|work| self.tool_work_snapshot(work))
    }

    /// The connection's work `conductor` is, by its registration or, for a
    /// record that names none, by its pane and session.
    fn conductor_tool(
        &self,
        conductor: &crate::missions::Conductor,
    ) -> Option<&crate::coordination::started::ToolWork> {
        self.hide_started
            .tool_work
            .iter()
            .find(|work| match conductor.agent_id.as_deref() {
                Some(id) => work.agent_id == id,
                None => {
                    work.pane_id == conductor.actor.pane_id
                        && work.session.is_some()
                        && work.session == conductor.actor.session
                }
            })
    }

    /// Makes the `access` section what the list, the tools' starts and the
    /// mission book say now, when one of them moved; sent again only when
    /// it differs.
    pub(super) fn refresh_access(&mut self) {
        let inputs = (self.access.edit, self.missions.book_edit);
        if self.access.composed == Some(inputs) {
            return;
        }
        self.access.composed = Some(inputs);
        let started = &self.hide_started.access;
        let missions = &self.missions.book.missions;
        let connections = self
            .access
            .state
            .connections()
            .iter()
            .map(|connection| {
                let agents: Vec<&crate::coordination::started::StartedAgent> = started
                    .iter()
                    .filter(|start| start.connection == connection.id)
                    .map(|start| &start.agent)
                    .collect();
                let conducted = missions
                    .iter()
                    .filter(|mission| {
                        mission.status.open()
                            && agents.iter().any(|agent| {
                                mission.conductor.actor.pane_id == agent.pane_id
                                    && mission.conductor.actor.session == agent.session
                            })
                    })
                    .count();
                AccessConnectionSnapshot {
                    id: connection.id.clone(),
                    name: connection.name.clone(),
                    mode: connection.mode.clone(),
                    program: connection.program.clone(),
                    created_ms: connection.created_ms,
                    last_used_ms: connection.last_used_ms,
                    post_count: connection.posts,
                    agent_count: agents.len(),
                    mission_count: conducted,
                }
            })
            .collect();
        let next = AccessSnapshot {
            machine: self.node.as_str().to_owned(),
            limit: crate::access::MAX_CONNECTIONS,
            pending: self
                .access
                .state
                .pending()
                .iter()
                .map(|pending| AccessPendingSnapshot {
                    id: pending.id.clone(),
                    name: pending.name.clone(),
                    mode: pending.mode.clone(),
                    program: pending.program.clone(),
                    requested_ms: pending.requested_ms,
                })
                .collect(),
            invites: self
                .access
                .state
                .invites()
                .iter()
                .map(|invite| AccessInviteSnapshot {
                    id: invite.id.clone(),
                    name: invite.name.clone(),
                    mode: invite.mode.clone(),
                    created_ms: invite.created_ms,
                    expires_ms: invite.expires_ms,
                })
                .collect(),
            connections,
        };
        if self.snapshot.access.as_deref() != Some(&next) {
            self.snapshot.access = Some(Arc::new(next));
        }
    }
}

impl Runtime {
    /// The identity a connection's command acts as: its connection's, on
    /// this machine, while the connection's kind allows `need` (B20-B23,
    /// `crate::access::admit`), with the kind the command's own reads hold
    /// it to (a bot connection's bot).
    pub(super) fn access_authority(
        &self,
        device: &str,
        connection: &str,
        need: crate::access::Need,
    ) -> Result<(crate::delivery::Actor, Mode), String> {
        let (mode, actor) = self
            .access_actor(connection)
            .filter(|_| device == self.node.as_str())
            .ok_or(Ended::Revoked.reason())?;
        crate::access::admit(&mode, need)?;
        Ok((actor, mode))
    }
}

impl Runtime {
    /// The identity a command acts as when its caller is no pane and works
    /// over the whole Hide: a connection's (`access_authority`), or a Hide
    /// Bot seat's thread while its process runs, which the one table judges
    /// as hided does (`crate::access::admit_seat`): what a full connection
    /// runs and the missions its thread conducts, so what is the operator's
    /// alone or means an agent in a pane is refused it. Any other caller is
    /// no such caller.
    pub(super) fn broad_authority(
        &self,
        device: &str,
        caller: crate::workspace_control::Caller<'_>,
        need: crate::access::Need,
    ) -> Result<(crate::delivery::Actor, Mode), String> {
        use crate::workspace_control::Caller;
        match caller {
            Caller::Access { connection, .. } => self.access_authority(device, connection, need),
            Caller::Desk { grant } => {
                let (_, actor) = self.desk_authority(device, grant)?;
                crate::access::admit_seat(need)?;
                Ok((actor, Mode::Full))
            }
            Caller::Pane(_) | Caller::Checkout { .. } => Err("broad_caller_required".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::AccessEvent;
    use crate::access::Mode;
    use crate::model::{
        AccessConnectionSnapshot, AccessInviteSnapshot, AccessPendingSnapshot, AccessSnapshot,
    };

    fn schema() -> Value {
        serde_json::from_str(include_str!("../../../contracts/hided-ws.schema.json")).unwrap()
    }

    fn keys(value: &Value) -> BTreeSet<String> {
        value.as_object().unwrap().keys().cloned().collect()
    }

    /// Whether `value` has every key `def` requires and none it does not
    /// name, as `additionalProperties: false` says.
    fn fits(def: &Value, value: &Value) -> bool {
        let named = keys(&def["properties"]);
        let required: BTreeSet<String> = def["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|key| key.as_str().unwrap().to_owned())
            .collect();
        let have = keys(value);
        required.is_subset(&have) && have.is_subset(&named)
    }

    fn mode_fits(defs: &Value, mode: &Value) -> bool {
        defs["accessMode"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|shape| {
                fits(shape, mode) && shape["properties"]["kind"]["const"] == mode["kind"]
            })
            .count()
            == 1
    }

    #[test]
    fn bot_screens_read_operator_attribution_and_an_empty_request_list() {
        use crate::model::DeskThreadOpener;

        let schema = schema();
        let defs = &schema["$defs"];
        let writer = DeskThreadOpener::Operator {
            from: Some("Muse".into()),
        };
        let writer = serde_json::to_value(writer).unwrap();
        let operator = &defs["deskThreadOpener"]["oneOf"][0];
        assert!(fits(operator, &writer));
        assert_eq!(writer, json!({"kind": "operator", "from": "Muse"}));
        assert!(fits(operator, &json!({"kind": "operator"})));
        assert_eq!(
            defs["accessSnapshot"]["properties"]["pending"]["maxItems"],
            0
        );
        assert!(mode_fits(defs, &json!({"kind": "bot", "bot": "b1"})));
    }

    #[test]
    fn the_access_section_and_its_events_are_the_shapes_the_wire_contract_names() {
        let schema = schema();
        let defs = &schema["$defs"];
        let section = serde_json::to_value(AccessSnapshot {
            machine: "this-mac".into(),
            limit: crate::access::MAX_CONNECTIONS,
            pending: vec![AccessPendingSnapshot {
                id: "00000000000000a1".into(),
                name: "orca".into(),
                mode: Mode::Bot {
                    bot: "bot-2".into(),
                },
                program: None,
                requested_ms: 1,
            }],
            invites: vec![AccessInviteSnapshot {
                id: "00000000000000c1".into(),
                name: "hermes".into(),
                mode: Mode::Full,
                created_ms: 1,
                expires_ms: 600_001,
            }],
            connections: [
                Mode::Full,
                Mode::Bot {
                    bot: "bot-2".into(),
                },
            ]
            .into_iter()
            .enumerate()
            .map(|(n, mode)| AccessConnectionSnapshot {
                id: format!("00000000000000b{n}"),
                name: format!("bot-{n}"),
                mode,
                program: Some("python3".into()),
                created_ms: 1,
                last_used_ms: 2,
                post_count: 3,
                agent_count: 0,
                mission_count: 0,
            })
            .collect(),
        })
        .unwrap();
        assert!(fits(&defs["accessSnapshot"], &section), "{section}");
        assert!(fits(&defs["accessPending"], &section["pending"][0]));
        assert!(mode_fits(defs, &section["pending"][0]["mode"]));
        assert!(fits(&defs["accessInvite"], &section["invites"][0]));
        assert!(mode_fits(defs, &section["invites"][0]["mode"]));
        for connection in section["connections"].as_array().unwrap() {
            assert!(fits(&defs["accessConnection"], connection), "{connection}");
            assert!(mode_fits(defs, &connection["mode"]), "{connection}");
        }

        // Each event the contract declares decodes from its payload, and a
        // level or a mode, earlier wires, decodes into nothing: an approval
        // gives the request what it asked for (D-13).
        let by_id = json!({"id": "00000000000000a1"});
        assert!(fits(&defs["accessIdPayload"], &by_id));
        assert!(matches!(
            AccessEvent::decode("access_approve", by_id.clone()),
            Some(AccessEvent::Approve { .. })
        ));
        assert!(AccessEvent::decode("access_refuse", by_id.clone()).is_some());
        assert!(AccessEvent::decode("access_revoke", by_id.clone()).is_some());
        assert!(matches!(
            AccessEvent::decode("access_invite_cancel", by_id),
            Some(AccessEvent::Cancel { .. })
        ));
        for refused in [
            ("access_approve", json!({"id": "a", "level": "act"})),
            (
                "access_approve",
                json!({"id": "a", "mode": {"kind": "all"}}),
            ),
            ("access_level", json!({"id": "a", "level": "act"})),
            ("access_mode", json!({"id": "a", "mode": {"kind": "all"}})),
        ] {
            assert!(
                AccessEvent::decode(refused.0, refused.1.clone()).is_none(),
                "{refused:?}"
            );
        }
        // The starter a row and a mission carry names the connection.
        let starter = serde_json::to_value(crate::model::ConnectionStarter {
            connection: "00000000000000b1".into(),
            name: "bot-1".into(),
        })
        .unwrap();
        assert!(fits(&defs["botStarter"], &starter), "{starter}");
        assert_eq!(
            AccessEvent::KINDS,
            [
                "access_approve",
                "access_refuse",
                "access_revoke",
                "access_invite_cancel"
            ]
        );
    }
}
