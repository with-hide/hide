//! The browser gateway of the desktop window on a node that dialed its core
//! (PRD core-host-node-remote-core B4, B13, B15), as the node's daemon holds
//! its registration. The core asks it for a capability over the link's
//! calls; the bytes of a relay it hands out cross the link as a stream of
//! their own (`hide_node::streams`), never through this crate.

use std::net::SocketAddr;

use serde_json::Value;

use crate::error::{ErrorCode, HostError};

/// The gateway. The core decides the scope; the gateway's capability URLs
/// never leave this machine except as the core's answer to a caller on it.
pub trait BrowserGateway: Send + Sync {
    /// The gateway's capability for `scope` (`{"workspace", "area_id",
    /// "display_id"?}`), or with `relay` a one-shot `relay_url` on the
    /// daemon. A refusal is one of the browser control reasons.
    fn capability(&self, scope: &Value, relay: bool) -> Result<Value, String>;
    /// The loopback address of the daemon's browser relay.
    fn relay_address(&self) -> SocketAddr;
}

/// What a node with no gateway answers a core that asks for one.
pub fn unreached() -> HostError {
    HostError::new(ErrorCode::Unsupported, "This node has no browser relay")
}
