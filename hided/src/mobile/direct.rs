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
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::store::ServeRecord;
use super::tailscale::{self, CommandFailure, Ownership};
use super::{Mobile, Road, now_ms, relay, store};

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
    // The door answers only while the roads run (a phone paired, or the QR
    // window wanting a code), as the relay link does: no keys are made for
    // a caller when no phone could be served.
    if !mobile.phone_roads_wanted() {
        refused("not_wanted");
        refuse(&mut socket, Refusal::DeviceOffline).await;
        return;
    }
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
    let ended = super::phone::Ended::default();
    let session = tokio::spawn(relay::serve(
        Arc::clone(&mobile),
        keys,
        connection,
        receive,
        outbound,
        Road::Direct,
        ended.clone(),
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
                        ended.because("invalid_frame");
                        break;
                    }
                    if inbound.try_send(bytes.to_vec()).is_err() {
                        refused("receive_limit");
                        ended.because("receive_limit");
                        break;
                    }
                }
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => {
                    ended.because("phone_left");
                    break;
                }
            },
            sent = output.recv() => match sent {
                Some(relay::Output::Frame { bytes, .. }) => {
                    let delivered = tokio::time::timeout(
                        SEND_DEADLINE,
                        socket.send(Message::Binary(bytes.into())),
                    )
                    .await;
                    if !matches!(delivered, Ok(Ok(()))) {
                        ended.because("send_failed");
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
    let open = crate::wss::connect(address, Default::default());
    let opened = tokio::select! {
        opened = tokio::time::timeout(CHECK_DEADLINE, open) => opened,
        _ = stopping.wait_for(|stopping| *stopping) => return Err("stopping".to_owned()),
    };
    match opened {
        Ok(Ok(mut socket)) => {
            let _ = socket.close(None).await;
            Ok(())
        }
        Ok(Err(error)) => Err(error.to_string()),
        Err(_) => Err(format!("no answer within {}s", CHECK_DEADLINE.as_secs())),
    }
}

fn unavailable(reason: &str) -> Value {
    json!({ "component": "mobile_direct", "kind": "door.unavailable", "reason": reason })
}

fn transport_failure(failure: &CommandFailure, step: &str) -> Value {
    json!({
        "component": "mobile_transport",
        "kind": "serve.failed",
        "step": step,
        "command": failure.command,
        "exit_code": failure.exit_code,
        "stderr": failure.stderr.chars().take(2000).collect::<String>(),
    })
}

/// Whether `record` says something other than the last reason the door gave,
/// which it becomes.
fn said_anew(said: &mut Option<Value>, record: &Value) -> bool {
    if said.as_ref() == Some(record) {
        return false;
    }
    *said = Some(record.clone());
    true
}

/// How long the background clock waits before it asks Tailscale again, after
/// `failures` passes in a row that could not open the door: a minute, doubled
/// for each, up to sixteen. A change of what the roads need (the QR window
/// opening, a phone pairing) still runs a pass at once.
pub(super) fn door_interval(failures: u32) -> Duration {
    super::BACKGROUND_INTERVAL * 2u32.pow(failures.min(4))
}

/// How long a loopback port may take to answer whether anything listens
/// there; a closed port on Windows answers only after its retries.
const LISTEN_DEADLINE: Duration = Duration::from_secs(5);

/// Whether nothing listens on loopback `port`: the connection was refused.
/// A port that answers, or does not say within the deadline, counts as held.
async fn nothing_listens(port: u16) -> bool {
    matches!(
        tokio::time::timeout(
            LISTEN_DEADLINE,
            tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, port)),
        )
        .await,
        Ok(Err(_))
    )
}

/// What one pass of the door came to.
enum Outcome {
    /// The door stands and its own check answered: the phones are told.
    Open(String),
    /// Nothing is wanted, or Tailscale is not installed: no door, no fault.
    Closed,
    /// The door could not open, and the reason is recorded.
    Failed,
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
                inner.phone_roads_wanted(self.config.network),
                inner.settings.serve.clone(),
            )
        };
        let outcome = self.door_outcome(wanted, record).await;
        {
            let mut inner = self.lock();
            if matches!(outcome, Outcome::Failed) {
                inner.door_failures = inner.door_failures.saturating_add(1);
            } else {
                inner.door_failures = 0;
                inner.door_said = None;
            }
        }
        self.announce(match outcome {
            Outcome::Open(name) => Some(name),
            Outcome::Closed | Outcome::Failed => None,
        });
    }

    /// Records why the door is not open, once per reason: a pass that fails
    /// the same way each time (Tailscale with HTTPS certificates off is a
    /// common resting state) adds nothing until the reason changes or the
    /// door opens.
    fn say(&self, record: Value) {
        if said_anew(&mut self.lock().door_said, &record) {
            hide_core::diagnostic!(record);
        }
    }

    async fn door_outcome(&self, wanted: bool, record: Option<ServeRecord>) -> Outcome {
        let program = self.config.cli.resolve();
        let record = match record {
            Some(old) if !wanted || old.https_port != DIRECT_PORT => {
                match program.as_deref() {
                    Some(program) => {
                        if self.remove_recorded(program, &old).await.is_err() {
                            return Outcome::Failed;
                        }
                    }
                    None => {
                        // Nothing can ask whether it is still there, so the
                        // record stays, and with it the clock that asks
                        // again until a Tailscale that comes back removes it.
                        self.say(unavailable("cli_missing_with_entry"));
                        return Outcome::Failed;
                    }
                }
                None
            }
            record => record,
        };
        if !wanted {
            return Outcome::Closed;
        }
        let Some(program) = program else {
            return Outcome::Closed;
        };
        let status = match tailscale::status(&program).await {
            Ok(status) => status,
            Err(failure) => {
                self.say(transport_failure(&failure, "status"));
                return Outcome::Failed;
            }
        };
        let Some(name) = status.door_name().map(str::to_owned) else {
            self.say(unavailable(if !status.logged_in {
                "logged_out"
            } else if !status.magic_dns {
                "magic_dns_off"
            } else {
                "https_off"
            }));
            return Outcome::Failed;
        };
        if self
            .open_door(&program, &name, record.as_ref())
            .await
            .is_err()
        {
            return Outcome::Failed;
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
                self.say(json!({
                    "component": "mobile_direct", "kind": "door.check_failed", "message": message,
                }));
                return Outcome::Failed;
            }
            self.lock().door_checked = Some(checked);
        }
        Outcome::Open(name)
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

    /// Saves which entry hide owns, and holds it in memory only once it is on
    /// disk, so the two never differ: an entry is added only after its record
    /// is saved, and a record is let go only once its entry is confirmed
    /// removed or absent. A save that fails changes nothing and is logged
    /// (`store.write_failed`).
    pub(super) fn set_record(&self, record: Option<ServeRecord>) -> Result<(), ()> {
        let mut inner = self.lock();
        let mut settings = inner.settings.clone();
        settings.serve = record;
        if !store::write_logged(&store::settings_path(&self.config.state_dir), &settings) {
            return Err(());
        }
        inner.settings = settings;
        Ok(())
    }

    /// Removes hide's recorded entry when `ownership` still says it is
    /// hide's; one that is gone or someone else's now only loses its record.
    /// A `serve status` that could not be read keeps the record.
    pub(super) async fn remove_recorded(
        &self,
        program: &std::path::Path,
        record: &ServeRecord,
    ) -> Result<(), ()> {
        let serve = tailscale::serve_status(program).await.map_err(|failure| {
            self.say(transport_failure(&failure, "check"));
        })?;
        match tailscale::ownership(&serve, &record.dns_name, record.https_port, Some(record)) {
            Ok(Ownership::Ours { .. }) | Ok(Ownership::Foreign { ours_too: true, .. }) => {
                tailscale::serve_remove(program, record.https_port)
                    .await
                    .map_err(|failure| self.say(transport_failure(&failure, "remove")))?;
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.removed",
                    "https_port": record.https_port, "port": record.port,
                }));
                self.set_record(None)
            }
            Ok(_) => self.set_record(None),
            Err(message) => {
                self.say(json!({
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
            .map_err(|failure| self.say(transport_failure(&failure, "check")))?;
        let owned = tailscale::ownership(&serve, name, DIRECT_PORT, record).map_err(|message| {
            self.say(json!({
                "component": "mobile_transport", "kind": "serve.unreadable", "message": message,
            }));
        })?;
        match owned {
            Ownership::Ours { port: current } if current == port => return Ok(()),
            // Hide's own entry for this daemon that its record lost (another
            // Tailscale account was current for a while): taken back as is.
            Ownership::Unclaimed { port: current } if current == port => {
                self.set_record(Some(ServeRecord {
                    dns_name: name.to_owned(),
                    https_port: DIRECT_PORT,
                    port,
                    added_at: now_ms() / 1000,
                }))?;
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.adopted", "port": port,
                }));
                return Ok(());
            }
            // An entry left by a daemon that is gone (one killed with its
            // state folder, or one whose record was lost): nothing listens
            // where it points, so it serves no one and is replaced. One whose
            // target answers is someone's and stays.
            Ownership::Unclaimed { port: stray } if nothing_listens(stray).await => {
                tailscale::serve_remove(program, DIRECT_PORT)
                    .await
                    .map_err(|failure| self.say(transport_failure(&failure, "remove")))?;
                hide_core::diagnostic!(json!({
                    "component": "mobile_transport", "kind": "serve.replaced_stale", "port": stray,
                }));
            }
            Ownership::Unclaimed { port: stray } => {
                self.say(json!({
                    "component": "mobile_transport", "kind": "serve.foreign",
                    "target": tailscale::proxy_target(stray),
                }));
                return Err(());
            }
            Ownership::Foreign { target, ours_too } => {
                if ours_too {
                    match tailscale::serve_remove(program, DIRECT_PORT).await {
                        Ok(()) => {
                            let _ = self.set_record(None);
                        }
                        Err(failure) => self.say(transport_failure(&failure, "remove")),
                    }
                }
                self.say(json!({
                    "component": "mobile_transport", "kind": "serve.foreign", "target": target,
                }));
                return Err(());
            }
            Ownership::Ours { .. } => {
                tailscale::serve_remove(program, DIRECT_PORT)
                    .await
                    .map_err(|failure| self.say(transport_failure(&failure, "remove")))?;
                self.set_record(None)?;
            }
            Ownership::Free => {}
        }
        let record = ServeRecord {
            dns_name: name.to_owned(),
            https_port: DIRECT_PORT,
            port,
            added_at: now_ms() / 1000,
        };
        // Saved before the command runs: a `serve --bg` that applies the
        // entry and then times out or fails must still leave hide owning it,
        // or the next pass would read hide's own entry as someone else's;
        // and a record that could not be saved adds nothing, since an entry
        // no record names is one a later start may never remove.
        if self.set_record(Some(record.clone())).is_err() {
            self.say(unavailable("record_unsaved"));
            return Err(());
        }
        self.lock().door_checked = None;
        if let Err(failure) = tailscale::serve_add(program, DIRECT_PORT, port).await {
            self.say(transport_failure(&failure, "add"));
            // Let go only when a fresh read shows no entry of hide's there; a
            // record with no entry behind it reads as Free on the next pass.
            let absent = tailscale::serve_status(program).await.is_ok_and(|serve| {
                matches!(
                    tailscale::ownership(&serve, name, DIRECT_PORT, Some(&record)),
                    Ok(Ownership::Free | Ownership::Unclaimed { .. })
                        | Ok(Ownership::Foreign {
                            ours_too: false,
                            ..
                        })
                )
            });
            if absent {
                let _ = self.set_record(None);
            }
            return Err(());
        }
        hide_core::diagnostic!(json!({
            "component": "mobile_transport", "kind": "serve.added",
            "https_port": DIRECT_PORT, "port": port,
        }));
        let confirmed = tailscale::serve_status(program)
            .await
            .map_err(|failure| self.say(transport_failure(&failure, "check")))?;
        match tailscale::ownership(&confirmed, name, DIRECT_PORT, Some(&record)) {
            Ok(Ownership::Ours { port: current }) if current == port => Ok(()),
            other => {
                self.say(json!({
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

    /// A pass that fails the same way each minute records it once; another
    /// reason is recorded at once.
    #[test]
    fn a_reason_is_recorded_once_until_it_changes() {
        let mut said = None;
        assert!(said_anew(&mut said, &unavailable("https_off")));
        assert!(!said_anew(&mut said, &unavailable("https_off")));
        assert!(said_anew(&mut said, &unavailable("logged_out")));
        assert!(said_anew(&mut said, &unavailable("https_off")));
    }

    /// The background clock slows after each pass that could not open the
    /// door, a minute doubled up to sixteen, and is a minute again once a
    /// pass opens it.
    #[test]
    fn the_clock_slows_after_failed_passes_up_to_sixteen_minutes() {
        let minutes = |failures| door_interval(failures).as_secs() / 60;
        assert_eq!(
            (0..7).map(minutes).collect::<Vec<_>>(),
            [1, 2, 4, 8, 16, 16, 16]
        );
        assert_eq!(minutes(u32::MAX), 16);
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
