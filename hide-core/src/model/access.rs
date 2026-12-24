//! Bot connections and unclaimed codes for bot overviews.

use serde::Serialize;

use crate::access::Mode;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AccessSnapshot {
    /// The core's machine, where every tool runs (D-07).
    pub machine: String,
    /// How many tools may connect (`n / 16`).
    pub limit: usize,
    /// Kept empty for earlier screens.
    pub pending: [(); 0],
    /// Connections the operator made that wait for a program to join with
    /// their code, oldest first; never the code itself.
    pub invites: Vec<AccessInviteSnapshot>,
    /// Bot connections, in join order.
    pub connections: Vec<AccessConnectionSnapshot>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AccessInviteSnapshot {
    pub id: String,
    pub name: String,
    pub mode: Mode,
    /// When its code was drawn: made, or given a new code. The window's
    /// clock, which moves once a minute, never counts from earlier.
    pub created_ms: u64,
    /// When its code stops joining; the window counts down to it and, past
    /// it, offers a new code.
    pub expires_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AccessConnectionSnapshot {
    pub id: String,
    pub name: String,
    /// The bot by its stable id.
    pub mode: Mode,
    pub program: Option<String>,
    pub created_ms: u64,
    /// Moved at most once a minute (B34).
    pub last_used_ms: u64,
    /// The posts and replies its bot's threads took from it (B1).
    pub post_count: u64,
    /// Always zero for a bot connection. Older screens expect both fields.
    pub agent_count: usize,
    pub mission_count: usize,
}
