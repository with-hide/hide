//! The `access` snapshot section (PRD hide-external-control B2, B11, B17,
//! PRD external-connections B1, B26): the requests waiting for the operator
//! and the approved connections, each with its kind, its last use, the
//! posts a bot connection wrote and the agents and missions a full one
//! started. The core decides every value; Settings and a bot's overview
//! word them and send the operator's approve, refuse and disconnect back as
//! events (`contracts/hided-ws.schema.json`, `accessSnapshot`).

use serde::Serialize;

use crate::access::Mode;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AccessSnapshot {
    /// The core's machine, where every tool runs (D-07).
    pub machine: String,
    /// How many tools may connect (`n / 16`).
    pub limit: usize,
    /// Requests waiting for the operator, oldest first.
    pub pending: Vec<AccessPendingSnapshot>,
    /// Connections the operator made that wait for a program to join with
    /// their code, oldest first; never the code itself.
    pub invites: Vec<AccessInviteSnapshot>,
    /// Approved tools, in the order they were approved.
    pub connections: Vec<AccessConnectionSnapshot>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AccessPendingSnapshot {
    pub id: String,
    pub name: String,
    /// What it asks for, which an approval gives it as it is (D-13).
    pub mode: Mode,
    /// The program that asked, as the kernel named it; absent when the
    /// system did not say.
    pub program: Option<String>,
    pub requested_ms: u64,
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
    /// A bot, by the id Hide Bot's rooms list it with, or the full Hide.
    pub mode: Mode,
    pub program: Option<String>,
    pub created_ms: u64,
    /// Moved at most once a minute (B34).
    pub last_used_ms: u64,
    /// The posts and replies its bot's threads took from it (B1).
    pub post_count: u64,
    /// How many live agents this tool started, and how many open missions
    /// those agents conduct (B11).
    pub agent_count: usize,
    pub mission_count: usize,
}
