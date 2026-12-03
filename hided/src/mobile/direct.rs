//! The direct road (mission-127): a phone on the same tailnet as this
//! machine reaches it without the relay, over the same end-to-end Noise
//! session.
//!
//! The door is one WebSocket path on the daemon, `/phone`, that speaks the
//! phone half of the relay (`phone {version, room}` answered with
//! `joined {connection, phone_protocol}`, then the same binary envelopes)
//! and hands each socket to the same `relay::serve` a relay `peer_joined`
//! reaches, so there is one session code path for both roads. TLS is only
//! the carrier: the Noise NK handshake against the key in the QR proves this
//! machine, and the credential inside the session proves the phone.
//!
//! `tailscale serve` puts the door on the tailnet at
//! `https://<name>.<tailnet>.ts.net:DIRECT_PORT` while a phone is paired or
//! the QR window wants a code, and the phone's `hello` names that address
//! once this daemon's own check through it answered (`Mobile::direct_host`).
//! Any trouble on the way is a diagnostic record and no announcement; the
//! relay carries on, and nothing reaches a screen.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::ws::{CloseFrame, Message, WebSocket};
use hide_relay_protocol::{
    admission::{ClientMessage, MAX_CONTROL, Refusal, ServerMessage},
    frame::{Frame, MAX_FRAME},
};
use serde_json::json;
use tokio::sync::mpsc;

use super::store::ServeRecord;
use super::tailscale::{self, CommandFailure, Ownership};
use super::{Mobile, Road, now_ms, relay};

/// The HTTPS port of this machine's tailnet name that the direct door
/// answers on. It is the phone build's too (`DIRECT_PORT` in
/// `web/src/mobile/phoneVersion.ts`, which a test holds equal), since the
/// phone's content policy names it and the `hello` does not carry it. Not
/// 443, so a person's own HTTPS serve entry is never in the way; not one of
/// 443, 8443 and 10000, the only ports Tailscale lets Funnel publish, so the
/// door is never public; and not on Chrome's list of blocked ports.
pub const DIRECT_PORT: u16 = 47443;

/// The door's path on the daemon, and the only one a request that came
/// through `tailscale serve` reaches (`server::tailnet_gate`).
pub const DOOR_PATH: &str = "/phone";

/// How long this daemon's own open of its door may take. The first request
/// on a name that never had a certificate waits while tailscaled fetches one
/// (more than 10 s measured on Windows), so the deadline is long.
const CHECK_DEADLINE: Duration = Duration::from_secs(30);
/// How long a door socket has to name its room.
const JOIN_DEADLINE: Duration = Duration::from_secs(10);
/// How long one envelope may take to leave on the door socket.
const SEND_DEADLINE: Duration = Duration::from_secs(10);

/// The door's own counters: the sockets it serves now, and the connection
/// numbers it gives them, which a session's Noise prologue binds.
#[derive(Default)]
pub(super) struct Door {
    open: AtomicUsize,
    numbers: AtomicU32,
}

/// A place among the door's sockets, given back on every way out.
struct Seat<'a>(&'a AtomicUsize);

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Door {
    fn seat(&self) -> Option<Seat<'_>> {
        let taken = self
            .open
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |open| {
                (open < relay::MAX_PEERS).then_some(open + 1)
            })
            .is_ok();
        taken.then(|| Seat(&self.open))
    }

    /// A nonzero number no other door socket of this daemon holds.
    fn number(&self) -> u32 {
        loop {
            let number = self.numbers.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
            if number != 0 {
                return number;
            }
        }
    }
}

fn refused(reason: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_direct", "kind": "door.refused", "reason": reason,
    }));
}

async fn refuse(socket: &mut WebSocket, reason: Refusal) {
    if let Ok(text) = (ServerMessage::Refused { reason }).encode() {
        let _ = tokio::time::timeout(SEND_DEADLINE, socket.send(Message::Text(text.into()))).await;
    }
    let _ = tokio::time::timeout(
        SEND_DEADLINE,
        socket.send(Message::Close(Some(CloseFrame {
            code: 1008,
            reason: "".into(),
        }))),
    )
    .await;
}

/// Serves one socket on the door: the room it names must be this machine's,
/// then its envelopes go to and from the phone's session until either side
/// ends. Nothing about the caller is logged, so a request's forwarded
/// address and tailnet login never reach a record.
pub async fn serve(mut socket: WebSocket, mobile: Arc<Mobile>) {
    let Some(_seat) = mobile.door.seat() else {
        refused("connection_limit");
        refuse(&mut socket, Refusal::ConnectionLimit).await;
        return;
    };
    let Ok(keys) = mobile.relay_keys() else {
        refused("key_unavailable");
        refuse(&mut socket, Refusal::DeviceOffline).await;
        return;
    };
    let join = match tokio::time::timeout(JOIN_DEADLINE, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => text,
        // A socket that closes before it says anything is this daemon's own
        // check of its door, or a phone that gave up: nothing to record.
        Ok(None | Some(Ok(Message::Close(_)) | Err(_))) => return,
        Ok(Some(Ok(_))) => {
            refused("not_a_join");
            refuse(&mut socket, Refusal::InvalidMessage).await;
            return;
        }
        Err(_) => {
            refused("join_timeout");
            refuse(&mut socket, Refusal::Timeout).await;
            return;
        }
    };
    let room_named = text_within(&join, MAX_CONTROL)
        && matches!(
            ClientMessage::decode(&join),
            Ok(ClientMessage::Phone { version: 1, room }) if room == keys.room()
        );
    if !room_named {
        refused("not_this_room");
        refuse(&mut socket, Refusal::InvalidMessage).await;
        return;
    }
    let connection = mobile.door.number();
    let Ok(joined) = (ServerMessage::Joined {
        connection,
        phone_protocol: relay::PHONE_PROTOCOL,
    })
    .encode() else {
        return;
    };
    if !matches!(
        tokio::time::timeout(SEND_DEADLINE, socket.send(Message::Text(joined.into()))).await,
        Ok(Ok(()))
    ) {
        return;
    }
    let (inbound, receive) = mpsc::channel(relay::INBOUND_QUEUE);
    let (outbound, mut output) = mpsc::channel(relay::OUTBOUND_QUEUE);
    let session = tokio::spawn(relay::serve(
        Arc::clone(&mobile),
        keys,
        connection,
        receive,
        outbound,
        Road::Direct,
    ));
    // The session ends with this socket on every way out.
    struct Abort(tokio::task::AbortHandle);
    impl Drop for Abort {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let _session = Abort(session.abort_handle());
    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Binary(bytes))) => {
                    let ours = bytes.len() <= MAX_FRAME
                        && Frame::decode(&bytes).is_ok_and(|frame| frame.connection == connection);
                    if !ours {
                        refused("invalid_frame");
                        break;
                    }
                    if inbound.try_send(bytes.to_vec()).is_err() {
                        refused("receive_limit");
                        break;
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => break,
            },
            sent = output.recv() => match sent {
                Some(relay::Output::Frame { bytes, .. }) => {
                    let delivered = tokio::time::timeout(
                        SEND_DEADLINE,
                        socket.send(Message::Binary(bytes.into())),
                    )
                    .await;
                    if !matches!(delivered, Ok(Ok(()))) {
                        break;
                    }
                }
                Some(relay::Output::Closed { .. }) | None => break,
            },
        }
    }
    let _ = tokio::time::timeout(SEND_DEADLINE, socket.send(Message::Close(None))).await;
}

fn text_within(text: &str, limit: usize) -> bool {
    text.len() <= limit
}

/// Opens this daemon's own door through its tailnet name and closes it: the
/// certificate, the serve entry, its proxy to this port and the door all
/// answered. Ends early when the daemon stops.
async fn check(
    address: &str,
    stopping: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<(), String> {
    let open = tokio_tungstenite::connect_async(address);
    let opened = tokio::select! {
        opened = tokio::time::timeout(CHECK_DEADLINE, open) => opened,
        _ = stopping.wait_for(|stopping| *stopping) => return Err("stopping".to_owned()),
    };
    match opened {
        Ok(Ok((mut socket, _))) => {
            let _ = socket.close(None).await;
            Ok(())
        }
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err(format!("no answer within {}s", CHECK_DEADLINE.as_secs())),
    }
}

fn unavailable(reason: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_direct", "kind": "door.unavailable", "reason": reason,
    }));
}

fn record_transport_failure(failure: &CommandFailure, step: &str) {
    hide_core::diagnostic!(json!({
        "component": "mobile_transport",
        "kind": "serve.failed",
        "step": step,
        "command": failure.command,
        "exit_code": failure.exit_code,
        "stderr": failure.stderr.chars().take(2000).collect::<String>(),
    }));
}

impl Mobile {
    /// Brings the door in line with what is wanted, one pass at a time: while
    /// a phone is paired or the QR window wants a code, hide's entry stands
    /// on `DIRECT_PORT` of this machine's tailnet name and, once this
    /// daemon's own check through it answered, the phones are told the name;
    /// otherwise, and for an entry an older build left on another port (the
    /// `/m/` page's on 443), hide's recorded entry is removed. `forced` runs
    /// it whatever is owed, for the clock that asks Tailscale again.
    pub(super) async fn pass(&self, forced: bool) {
        let _running = self.reconcile_lock.lock().await;
        // Once the daemon is stopping, shutdown owns the serve entry.
        if *self.stopping.borrow() || !self.config.network {
            return;
        }
        let (wanted, record) = {
            let mut inner = self.lock();
            if !inner.reconcile_owed.take(forced) {
                return;
            }
            (
                inner.wanted(self.config.network),
                inner.settings.serve.clone(),
            )
        };
        let program = self.config.cli.resolve();
        let record = match record {
            Some(old) if !wanted || old.https_port != DIRECT_PORT => {
                match program.as_deref() {
                    Some(program) => {
                        if self.remove_recorded(program, &old).await.is_err() {
                            self.announce(None);
                            return;
                        }
                    }
                    None => {
                        // Nothing can remove it now; a Tailscale that comes
                        // back with the entry finds it unrecorded, someone
                        // else's to keep or remove.
                        unavailable("cli_missing_with_entry");
                        self.set_record(None);
                    }
                }
                None
            }
            record => record,
        };
        if !wanted {
            self.announce(None);
            return;
        }
        let Some(program) = program else {
            self.announce(None);
            return;
        };
        let status = match tailscale::status(&program).await {
            Ok(status) => status,
            Err(failure) => {
                record_transport_failure(&failure, "status");
                self.announce(None);
                return;
            }
        };
        let Some(name) = status.door_name().map(str::to_owned) else {
            unavailable(if !status.logged_in {
                "logged_out"
            } else if !status.magic_dns {
                "magic_dns_off"
            } else {
                "https_off"
            });
            self.announce(None);
            return;
        };
        if self
            .open_door(&program, &name, record.as_ref())
            .await
            .is_err()
        {
            self.announce(None);
            return;
        }
        let checked = (name.clone(), self.config.port);
        if self.lock().door_checked.as_ref() != Some(&checked) {
            let mut stopping = self.stopping.subscribe();
            let address = if self.config.direct_check_loopback {
                format!("ws://127.0.0.1:{}{DOOR_PATH}", self.config.port)
            } else {
                format!("wss://{name}:{DIRECT_PORT}{DOOR_PATH}")
            };
            if let Err(message) = check(&address, &mut stopping).await {
                hide_core::diagnostic!(json!({
                    "component": "mobile_direct", "kind": "door.check_failed", "message": message,
                }));
                self.announce(None);
                return;
            }
            self.lock().door_checked = Some(checked);
        }
        self.announce(Some(name));
    }

    /// Sets the name the phones' `hello` carries; a change is recorded.
    fn announce(&self, name: Option<String>) {
        let mut inner = self.lock();
        if inner.direct == name {
            return;
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_direct",
            "kind": if name.is_some() { "door.announced" } else { "door.withdrawn" },
        }));
        if name.is_none() {
            inner.door_checked = None;
        }
        inner.direct = name;
    }

    pub(super) fn set_record(&self, record: Option<ServeRecord>) {
        let mut inner = self.lock();
        inner.settings.serve = record;
        self.save_settings(&inner);
    }

    /// Removes hide's recorded entry when `ownership` still says it is
    /// hide's; one that is gone or someone else's now only loses its record.
    pub(super) async fn remove_recorded(
        &self,
        program: &std::path::Path,
        record: &ServeRecord,
    ) -> Result<(), ()> {
        let serve = tailscale::serve_status(program).await.map_err(|failure| {
            record_transport_failure(&failure, "check");
        })?;
        match tailscale::ownership(&serve, &record.dns_name, record.https_port, Some(record)) {
            Ok(Ownership::Ours { .. }) | Ok(Ownership::Foreign { ours_too: true, .. }) => {
                tailscale::serve_remove(program, record.https_port)
                    .await
                    .map_err(|failure| record_transport_failure(&failure, "remove"))?;
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.removed",
                    "https_port": record.https_port, "port": record.port,
                }));
                self.set_record(None);
                Ok(())
            }
            Ok(_) => {
                self.set_record(None);
                Ok(())
            }
            Err(message) => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.unreadable", "message": message,
                }));
                Err(())
            }
        }
    }

    /// Adds, keeps or replaces hide's entry on `DIRECT_PORT`, then confirms
    /// it with a fresh `serve status` read. Someone else's entry there leaves
    /// the door closed.
    async fn open_door(
        &self,
        program: &std::path::Path,
        name: &str,
        record: Option<&ServeRecord>,
    ) -> Result<(), ()> {
        let port = self.config.port;
        let serve = tailscale::serve_status(program)
            .await
            .map_err(|failure| record_transport_failure(&failure, "check"))?;
        let owned = tailscale::ownership(&serve, name, DIRECT_PORT, record).map_err(|message| {
            hide_core::diagnostic!(json!({
                "component": "mobile_transport", "kind": "serve.unreadable", "message": message,
            }));
        })?;
        match owned {
            Ownership::Ours { port: current } if current == port => return Ok(()),
            Ownership::Foreign { target, ours_too } => {
                if ours_too {
                    match tailscale::serve_remove(program, DIRECT_PORT).await {
                        Ok(()) => self.set_record(None),
                        Err(failure) => record_transport_failure(&failure, "remove"),
                    }
                }
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.foreign", "target": target,
                }));
                return Err(());
            }
            Ownership::Ours { .. } => {
                tailscale::serve_remove(program, DIRECT_PORT)
                    .await
                    .map_err(|failure| record_transport_failure(&failure, "remove"))?;
                self.set_record(None);
            }
            Ownership::Free => {}
        }
        let record = ServeRecord {
            dns_name: name.to_owned(),
            https_port: DIRECT_PORT,
            port,
            added_at: now_ms() / 1000,
        };
        // Recorded before the command runs: a `serve --bg` that applies the
        // entry and then times out or fails must still leave hide owning it,
        // or the next pass would read hide's own entry as someone else's.
        self.set_record(Some(record.clone()));
        self.lock().door_checked = None;
        if let Err(failure) = tailscale::serve_add(program, DIRECT_PORT, port).await {
            record_transport_failure(&failure, "add");
            // Cleared only when a fresh read shows the entry absent; a record
            // with no entry behind it reads as Free on the next pass.
            let absent = tailscale::serve_status(program).await.is_ok_and(|serve| {
                !matches!(
                    tailscale::ownership(&serve, name, DIRECT_PORT, Some(&record)),
                    Ok(Ownership::Ours { port: current }) if current == port
                )
            });
            if absent {
                self.set_record(None);
            }
            return Err(());
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_transport", "kind": "serve.added",
            "https_port": DIRECT_PORT, "port": port,
        }));
        let confirmed = tailscale::serve_status(program)
            .await
            .map_err(|failure| record_transport_failure(&failure, "check"))?;
        match tailscale::ownership(&confirmed, name, DIRECT_PORT, Some(&record)) {
            Ok(Ownership::Ours { port: current }) if current == port => Ok(()),
            other => {
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.unconfirmed",
                    "found": format!("{other:?}"),
                }));
                Err(())
            }
        }
    }

    /// Removes hide's entry as the daemon stops (a graceful exit); a crash
    /// leaves it to the next start's pass.
    pub(super) async fn close_door(&self) {
        // After any pass in flight: an add it finishes is recorded, so the
        // record read here is the entry actually there.
        let _running = self.reconcile_lock.lock().await;
        if !self.config.network {
            return;
        }
        let record = self.lock().settings.serve.clone();
        let (Some(record), Some(program)) = (record, self.config.cli.resolve()) else {
            return;
        };
        let _ = self.remove_recorded(&program, &record).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The port is named once for the daemon and once for the phone build,
    /// whose content policy allows exactly it: the two must be the same
    /// number, or every direct try would be refused by the phone's policy.
    #[test]
    fn the_door_port_is_the_phone_builds_port() {
        let source = include_str!("../../../web/src/mobile/phoneVersion.ts");
        let named = source
            .lines()
            .find_map(|line| line.trim().strip_prefix("export const DIRECT_PORT = "))
            .and_then(|rest| rest.trim_end_matches(';').parse::<u16>().ok());
        assert_eq!(named, Some(DIRECT_PORT));
        // Never a port Tailscale lets Funnel publish.
        assert!(![443, 8443, 10000].contains(&DIRECT_PORT));
    }

    #[test]
    fn the_door_seats_are_capped_and_given_back() {
        let door = Door::default();
        let seats: Vec<_> = (0..relay::MAX_PEERS).filter_map(|_| door.seat()).collect();
        assert_eq!(seats.len(), relay::MAX_PEERS);
        assert!(door.seat().is_none());
        drop(seats);
        assert!(door.seat().is_some());
        assert_ne!(door.number(), 0);
    }
}
