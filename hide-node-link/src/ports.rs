//! The TCP listeners of a node's machine.

use serde::{Deserialize, Serialize};

/// One listening address and the working directory of the process behind it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ListeningPort {
    pub host: String,
    pub port: u16,
    pub cwd: String,
}

/// Every listener the node could read, or why it could read none.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ListeningPorts {
    pub entries: Vec<ListeningPort>,
    pub unavailable_reason: Option<String>,
}

/// One listening address a node looks at to say whether a web page answers
/// there (`Call::WebServers`).
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Listener {
    pub host: String,
    pub port: u16,
}

/// What one plain look at a listener said.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WebLook {
    /// A page answers over http.
    Http,
    /// A page answers over https.
    Https,
    /// Something else answers: a database, a debugger, an API.
    Other,
    /// Nothing sure yet: it did not answer in time, refused, or said it
    /// cannot answer now, as a dev server that still compiles.
    Unsure,
}

/// The most listeners one `Call::WebServers` names.
pub const WEB_LOOK_LIMIT: usize = 64;
