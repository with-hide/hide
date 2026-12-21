use crate::{
    event::{Cap, Event},
    limits::*,
};
use hide_relay_protocol::{
    admission::{DeviceHello, Refusal, ServerMessage},
    frame::Frame,
};
use std::{collections::HashMap, net::IpAddr, sync::Arc, time::Duration};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};
use tokio_tungstenite::tungstenite::Message;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Rejection {
    pub reason: Refusal,
    pub event: &'static str,
    pub cap: Option<Cap>,
}
impl Rejection {
    pub fn new(reason: Refusal, event: &'static str) -> Self {
        Self {
            reason,
            event,
            cap: None,
        }
    }
    pub fn cap(reason: Refusal, cap: Cap) -> Self {
        Self {
            reason,
            event: "cap_exceeded",
            cap: Some(cap),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum End {
    Refused(Rejection),
    PeerClosed,
    Restart,
}

#[derive(Clone)]
pub(crate) enum Role {
    Pending,
    Device(String),
    Phone(String, u32),
}
pub(crate) struct Outbound {
    pub message: Message,
    // Separate budgets reserve lifecycle capacity while one FIFO preserves
    // PeerJoined-before-data and data-before-PeerLeft ordering.
    pub capacity: OwnedSemaphorePermit,
    /// A data frame's share of the relay-wide queued bytes
    /// (`limits::MAX_QUEUED_BYTES`), held, like `capacity`, through its write.
    pub bytes: Option<OwnedSemaphorePermit>,
}
struct Peer {
    role: Role,
    output: mpsc::Sender<Outbound>,
    data_capacity: Arc<Semaphore>,
    control_capacity: Arc<Semaphore>,
    departure_capacity: Option<OwnedSemaphorePermit>,
    end: watch::Sender<Option<End>>,
    bytes: u64,
}
struct Room {
    device: u64,
    protocol: u32,
    next_connection: u32,
    phones: HashMap<u32, u64>,
}
impl Room {
    fn phone(&self, connection: u32) -> Result<Option<u64>, Rejection> {
        if connection == 0 || connection > self.next_connection {
            return Err(invalid());
        }
        Ok(self.phones.get(&connection).copied())
    }
}
/// A room's spending in its 24-hour window: forwarded bytes, push request
/// bytes included, and push requests. One record, so every daily count
/// starts and ends together and lives no longer than the room's record.
struct Usage {
    started: Duration,
    bytes: u64,
    pushes: PushWindow,
    pushes_minute: PushWindow,
}
impl Usage {
    fn new(now: Duration) -> Self {
        Self {
            started: now,
            bytes: 0,
            pushes: PushWindow {
                started: now,
                ..PushWindow::default()
            },
            pushes_minute: PushWindow {
                started: now,
                ..PushWindow::default()
            },
        }
    }
    fn roll(&mut self, now: Duration) {
        if now.saturating_sub(self.started) >= DAY {
            *self = Self::new(now);
        }
    }
}
struct Rate {
    started: Duration,
    count: usize,
}

/// A fixed push window: its start, the requests counted in it, and whether
/// its cap was already logged, so a sender past a cap costs one log line per
/// window rather than one per request.
#[derive(Default)]
struct PushWindow {
    started: Duration,
    count: usize,
    logged: bool,
}
impl PushWindow {
    fn roll(&mut self, now: Duration, length: Duration) {
        if now.saturating_sub(self.started) >= length {
            *self = Self {
                started: now,
                ..Self::default()
            };
        }
    }
    /// `Ok` counts one request; `Err` says whether this refusal is the
    /// window's first, the one that is logged.
    fn spend(&mut self, cap: usize) -> Result<(), bool> {
        if self.count >= cap {
            return Err(!std::mem::replace(&mut self.logged, true));
        }
        self.count += 1;
        Ok(())
    }
}

/// What the push caps answer for one request.
pub(crate) enum PushCap {
    Allowed,
    /// Over the named cap; `log` is true for the first refusal in its window.
    Over {
        cap: Cap,
        log: bool,
    },
}

pub(crate) struct State {
    stopping: bool,
    limits: Limits,
    push: PushLimits,
    /// Whether this relay has Apple's key, and so forwards push requests.
    push_enabled: bool,
    /// Whether this relay has an FCM project, and so forwards FCM requests.
    fcm_enabled: bool,
    next_socket: u64,
    /// The relay-wide queued data bytes, one permit per byte.
    queued_bytes: Arc<Semaphore>,
    /// Envelope bytes queued to a recipient since the last `forwarded_bytes`
    /// line, the whole relay together.
    forwarded: u64,
    peers: HashMap<u64, Peer>,
    rooms: HashMap<String, Room>,
    usage: HashMap<String, Usage>,
    rates: HashMap<IpAddr, Rate>,
    /// The relay's own per-second push count, and when its concurrency cap
    /// was last logged.
    push_second: PushWindow,
    concurrent_logged: Option<Duration>,
}
impl State {
    pub fn new(limits: Limits, push: PushLimits, push_enabled: bool) -> Self {
        Self {
            stopping: false,
            limits,
            push,
            push_enabled,
            fcm_enabled: false,
            next_socket: 0,
            queued_bytes: Arc::new(Semaphore::new(limits.queued_bytes)),
            forwarded: 0,
            peers: HashMap::new(),
            rooms: HashMap::new(),
            usage: HashMap::new(),
            rates: HashMap::new(),
            push_second: PushWindow::default(),
            concurrent_logged: None,
        }
    }

    pub fn reserve(
        &mut self,
        ip: IpAddr,
        now: Duration,
        output: mpsc::Sender<Outbound>,
        end: watch::Sender<Option<End>>,
    ) -> Result<u64, Rejection> {
        if self.stopping {
            return Err(Rejection::new(Refusal::Timeout, "server_stopping"));
        }
        // An IPv6 client controls addresses within its /64; rotating host bits
        // must not bypass the attempt budget or fill the address table.
        let ip = match ip.to_canonical() {
            IpAddr::V6(ip) => IpAddr::V6((u128::from(ip) & (u128::MAX << 64)).into()),
            ip => ip,
        };
        // Fixed windows, retained across reconnects. Expired records are removed
        // only at admission, never by a background sweep or on a data frame.
        self.rates
            .retain(|_, rate| now.saturating_sub(rate.started) < IP_WINDOW);
        if !self.rates.contains_key(&ip) && self.rates.len() >= self.limits.ip_records {
            return Err(Rejection::cap(Refusal::RateLimit, Cap::IpRecords));
        }
        let rate = self.rates.entry(ip).or_insert(Rate {
            started: now,
            count: 0,
        });
        if rate.count >= self.limits.connections_per_ip {
            return Err(Rejection::cap(Refusal::RateLimit, Cap::ConnectionsPerIp));
        }
        rate.count += 1;
        if self.peers.len() >= self.limits.connections {
            return Err(Rejection::cap(Refusal::ConnectionLimit, Cap::Connections));
        }
        self.next_socket = self
            .next_socket
            .checked_add(1)
            .ok_or(Rejection::cap(Refusal::ConnectionLimit, Cap::SocketIds))?;
        let id = self.next_socket;
        self.peers.insert(
            id,
            Peer {
                role: Role::Pending,
                output,
                data_capacity: Arc::new(Semaphore::new(MAX_QUEUED_FRAMES)),
                control_capacity: Arc::new(Semaphore::new(self.limits.queued_controls)),
                departure_capacity: None,
                end,
                bytes: 0,
            },
        );
        Ok(id)
    }

    /// `reads_fcm` is whether the device named `fcm` in its upgrade request
    /// (`REGISTERED_FIELDS_HEADER`): only then may `registered` carry the
    /// field, which a device released before it refuses.
    pub fn register(
        &mut self,
        id: u64,
        hello: DeviceHello,
        now: Duration,
        reads_fcm: bool,
    ) -> Result<(), Rejection> {
        if self.rooms.contains_key(&hello.room) {
            return Err(Rejection::new(Refusal::RoomOccupied, "room_occupied"));
        }
        self.usage.retain(|room, usage| {
            self.rooms.contains_key(room) || now.saturating_sub(usage.started) < DAY
        });
        if !self.usage.contains_key(&hello.room) && self.usage.len() >= self.limits.room_records {
            return Err(Rejection::cap(Refusal::ConnectionLimit, Cap::RoomRecords));
        }
        self.usage
            .entry(hello.room.clone())
            .or_insert_with(|| Usage::new(now));
        self.peer_mut(id)?.role = Role::Device(hello.room.clone());
        self.rooms.insert(
            hello.room,
            Room {
                device: id,
                protocol: hello.phone_protocol,
                next_connection: 0,
                phones: HashMap::new(),
            },
        );
        self.control(
            id,
            ServerMessage::Registered {
                push: self.push_enabled,
                fcm: self.fcm_enabled && reads_fcm,
            },
        )
    }

    pub fn join(&mut self, id: u64, room: String) -> Result<(), Rejection> {
        let entry = self
            .rooms
            .get_mut(&room)
            .ok_or(Rejection::new(Refusal::DeviceOffline, "device_offline"))?;
        if entry.phones.len() >= self.limits.phones_per_room {
            return Err(Rejection::cap(Refusal::RoomLimit, Cap::PhonesPerRoom));
        }
        let connection = entry
            .next_connection
            .checked_add(1)
            .ok_or(Rejection::cap(Refusal::RoomLimit, Cap::ConnectionIds))?;
        let device = entry.device;
        let protocol = entry.protocol;
        // A failed announcement refuses the joining socket without changing
        // membership or consuming a connection ID on the device.
        // Reserve the departure too: repeated joins/leaves cannot consume the
        // last slot needed to tell the device an existing phone went away.
        let departure = self
            .peers
            .get(&device)
            .ok_or(invalid())?
            .control_capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| Rejection::cap(Refusal::ConnectionLimit, Cap::ControlQueue))?;
        self.control(device, ServerMessage::PeerJoined { connection })?;
        let entry = self.rooms.get_mut(&room).ok_or(invalid())?;
        entry.next_connection = connection;
        entry.phones.insert(connection, id);
        let peer = self.peer_mut(id)?;
        peer.role = Role::Phone(room, connection);
        peer.departure_capacity = Some(departure);
        self.control(
            id,
            ServerMessage::Joined {
                connection,
                phone_protocol: protocol,
            },
        )
    }

    pub fn forward(
        &mut self,
        id: u64,
        bytes: Vec<u8>,
        now: Duration,
    ) -> Result<Vec<Event>, Rejection> {
        let frame = Frame::decode(&bytes).map_err(crate::protocol_error)?;
        let role = self.role(id)?;
        let sending_phone = matches!(role, Role::Phone(..));
        let (room, target) = match role {
            Role::Phone(room, connection) if connection == frame.connection => {
                let device = self.rooms.get(&room).ok_or(invalid())?.device;
                (room, Some(device))
            }
            Role::Device(room) => {
                let peer = self
                    .rooms
                    .get(&room)
                    .ok_or(invalid())?
                    .phone(frame.connection)?;
                (room, peer)
            }
            _ => return Err(invalid()),
        };
        let size = bytes.len() as u64;
        self.charge(id, &room, size, now)?;
        match target {
            Some(target) => match self.send(target, Message::Binary(bytes.into())) {
                Ok(()) => {
                    self.forwarded = self.forwarded.saturating_add(size);
                    Ok(Vec::new())
                }
                // A phone cannot evict the device by flooding its queue. Its
                // refusal releases membership and queues PeerLeft separately.
                Err(error) if sending_phone => Err(error),
                // A slow phone cannot evict the sending device either.
                Err(error) => Ok(self.remove(target, End::Refused(error))),
            },
            // A response may race the phone's departure. IDs are never reused,
            // so a retired peer is distinct from a foreign/future peer.
            None => self
                .control(
                    id,
                    ServerMessage::PeerLeft {
                        connection: frame.connection,
                    },
                )
                .map(|()| Vec::new()),
        }
    }

    /// Charges `size` bytes to the room's daily budget and the peer's count;
    /// past the budget the sender is refused, as for any forwarded frame.
    fn charge(&mut self, id: u64, room: &str, size: u64, now: Duration) -> Result<(), Rejection> {
        let usage = self.usage.get_mut(room).ok_or(invalid())?;
        usage.roll(now);
        if size
            > self
                .limits
                .bytes_per_room_per_day
                .saturating_sub(usage.bytes)
        {
            return Err(Rejection::cap(Refusal::DailyLimit, Cap::BytesPerRoomPerDay));
        }
        usage.bytes += size;
        self.peer_mut(id)?.bytes += size;
        Ok(())
    }

    /// Counts one push request of `size` bytes from device socket `id`: its
    /// bytes against the room's daily byte budget like any frame (`Err`, which
    /// closes the socket, past it), then the relay's per-second cap and the
    /// room's minute and day caps. Every request that gets here is counted, a
    /// malformed one included, so neither a room nor a flood of over-cap
    /// requests spends the relay without a ceiling.
    pub fn push_cap(&mut self, id: u64, size: u64, now: Duration) -> Result<PushCap, Rejection> {
        let room = match &self.peers.get(&id).ok_or(invalid())?.role {
            Role::Device(room) => room.clone(),
            _ => {
                return Err(Rejection::new(
                    Refusal::InvalidMessage,
                    "invalid_transition",
                ));
            }
        };
        self.charge(id, &room, size, now)?;
        let over = |cap, log| Ok(PushCap::Over { cap, log });
        self.push_second.roll(now, Duration::from_secs(1));
        // The relay's own cap is checked first and not spent by a refusal,
        // so one noisy room cannot hold the whole relay at its ceiling.
        if self.push_second.count >= self.push.per_second {
            return over(
                Cap::PushesPerSecond,
                self.push_second.spend(self.push.per_second).unwrap_err(),
            );
        }
        let usage = self.usage.get_mut(&room).ok_or(invalid())?;
        usage.pushes_minute.roll(now, PUSH_MINUTE);
        if usage.pushes_minute.count >= self.push.per_room_per_minute {
            let log = usage
                .pushes_minute
                .spend(self.push.per_room_per_minute)
                .unwrap_err();
            return over(Cap::PushesPerRoomPerMinute, log);
        }
        if let Err(log) = usage.pushes.spend(self.push.per_room_per_day) {
            return over(Cap::PushesPerRoomPerDay, log);
        }
        usage.pushes_minute.count += 1;
        self.push_second.count += 1;
        Ok(PushCap::Allowed)
    }

    /// Whether the concurrency cap's refusal at `now` is logged: once a
    /// second at most.
    pub fn log_concurrent_cap(&mut self, now: Duration) -> bool {
        if self
            .concurrent_logged
            .is_some_and(|at| now.saturating_sub(at) < Duration::from_secs(1))
        {
            return false;
        }
        self.concurrent_logged = Some(now);
        true
    }

    /// The count since the last call, which starts again at zero.
    pub fn take_forwarded(&mut self) -> u64 {
        std::mem::take(&mut self.forwarded)
    }

    pub fn set_push_limits(&mut self, push: PushLimits) {
        self.push = push;
    }

    pub fn set_fcm_enabled(&mut self) {
        self.fcm_enabled = true;
    }

    pub fn close_phone(&mut self, id: u64, connection: u32) -> Result<Vec<Event>, Rejection> {
        let target = match self.role(id)? {
            Role::Device(room) => self.rooms.get(&room).ok_or(invalid())?.phone(connection)?,
            Role::Phone(_, own) if own == connection => Some(id),
            _ => return Err(invalid()),
        };
        Ok(match target {
            Some(target) => self.remove(target, End::PeerClosed),
            None => Vec::new(), // Closing an already retired peer is complete.
        })
    }

    pub fn role(&self, id: u64) -> Result<Role, Rejection> {
        self.peers.get(&id).map(|p| p.role.clone()).ok_or(invalid())
    }
    fn peer_mut(&mut self, id: u64) -> Result<&mut Peer, Rejection> {
        self.peers.get_mut(&id).ok_or(invalid())
    }
    fn send(&self, id: u64, message: Message) -> Result<(), Rejection> {
        let peer = self.peers.get(&id).ok_or(invalid())?;
        let (capacity, cap) = if matches!(message, Message::Binary(_)) {
            (&peer.data_capacity, Cap::OutboundQueue)
        } else {
            (&peer.control_capacity, Cap::ControlQueue)
        };
        let capacity = capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| Rejection::cap(Refusal::ConnectionLimit, cap))?;
        let bytes = match &message {
            Message::Binary(data) => Some(
                u32::try_from(data.len())
                    .ok()
                    .and_then(|len| {
                        Arc::clone(&self.queued_bytes)
                            .try_acquire_many_owned(len)
                            .ok()
                    })
                    .ok_or(Rejection::cap(Refusal::ConnectionLimit, Cap::QueuedBytes))?,
            ),
            _ => None,
        };
        peer.output
            .try_send(Outbound {
                message,
                capacity,
                bytes,
            })
            .map_err(|_| Rejection::cap(Refusal::ConnectionLimit, cap))
    }
    pub fn control(&self, id: u64, message: ServerMessage) -> Result<(), Rejection> {
        self.send(
            id,
            Message::Text(message.encode().map_err(crate::protocol_error)?.into()),
        )
    }

    pub fn remove(&mut self, id: u64, end: End) -> Vec<Event> {
        let Some(mut peer) = self.peers.remove(&id) else {
            return Vec::new();
        };
        peer.end.send_replace(Some(end));
        let mut event = Event::new("peer_closed", None);
        event.size = Some(peer.bytes);
        let mut events = vec![event];
        if let End::Refused(error) = end {
            events.push(Event::new(error.event, error.cap));
        }
        match peer.role {
            Role::Pending => {}
            Role::Device(room) => {
                if let Some(entry) = self.rooms.remove(&room) {
                    for phone in entry.phones.values() {
                        events.extend(self.remove(
                            *phone,
                            End::Refused(Rejection::new(Refusal::DeviceOffline, "device_offline")),
                        ));
                    }
                }
            }
            Role::Phone(room, connection) => {
                if let Some(entry) = self.rooms.get_mut(&room) {
                    entry.phones.remove(&connection);
                    let device = entry.device;
                    let Some(capacity) = peer.departure_capacity.take() else {
                        events.push(Event::new("departure_capacity_missing", None));
                        events.extend(self.remove(
                            device,
                            End::Refused(Rejection::new(
                                Refusal::InvalidMessage,
                                "lifecycle_failed",
                            )),
                        ));
                        return events;
                    };
                    let result = ServerMessage::PeerLeft { connection }
                        .encode()
                        .map_err(crate::protocol_error)
                        .and_then(|text| {
                            self.peers
                                .get(&device)
                                .ok_or(invalid())?
                                .output
                                .try_send(Outbound {
                                    message: Message::Text(text.into()),
                                    capacity,
                                    bytes: None,
                                })
                                .map_err(|_| {
                                    Rejection::cap(Refusal::ConnectionLimit, Cap::ControlQueue)
                                })
                        });
                    if let Err(error) = result {
                        // A device that cannot receive lifecycle metadata must
                        // reconnect: keeping it alive would leave a ghost peer.
                        events.extend(self.remove(device, End::Refused(error)));
                    }
                }
            }
        }
        events
    }
    pub fn restart(&mut self) -> Vec<Event> {
        self.stopping = true;
        let peers = std::mem::take(&mut self.peers);
        self.rooms.clear();
        self.usage.clear();
        self.rates.clear();
        self.push_second = PushWindow::default();
        self.concurrent_logged = None;
        peers
            .into_values()
            .map(|peer| {
                peer.end.send_replace(Some(End::Restart));
                Event::new("peer_closed", None)
            })
            .collect()
    }
}
fn invalid() -> Rejection {
    Rejection::new(Refusal::InvalidMessage, "invalid_routing")
}
