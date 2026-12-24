use serde::Serialize;

/// Every limit a log line can name. The collector passes these names and no
/// other (`deploy/relay/fluent-bit.conf`), so a new limit is added in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    BytesPerRoomPerDay,
    ConcurrentPushes,
    ConnectionIds,
    Connections,
    ConnectionsPerIp,
    ControlQueue,
    ControlSize,
    FrameSize,
    IpRecords,
    OutboundQueue,
    PhonesPerRoom,
    PushesPerRoomPerDay,
    PushesPerRoomPerMinute,
    PushesPerSecond,
    QueuedBytes,
    RoomRecords,
    SocketIds,
}

/// The complete log allowlist. No wire object or exception is serializable
/// here, and nothing that names a computer or a phone: not a room hash, an
/// address, a key or a token (`docs/RELAY_PROTOCOL.md`, Logs).
#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub event: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cap: Option<Cap>,
}
impl Event {
    pub fn new(event: &'static str, cap: Option<Cap>) -> Self {
        Self {
            event,
            size: None,
            cap,
        }
    }
}
