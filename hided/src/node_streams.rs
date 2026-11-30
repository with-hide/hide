//! A node role's end of its link's streams (`hide_node::streams`): what the
//! streams its core opens reach on this machine.
//!
//! A page stream reaches the same HTTP forward proxy a paired host serves
//! (`crate::screen_net::serve_proxy`), so every name and connection stays
//! on this node's network. A browser relay stream reaches the relay of this
//! node's daemon, and only on a node that has a gateway: every other node
//! ends the stream unread. Nothing here listens, and the core's first byte
//! names an end, never an address.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use hide_node::streams::{LinkStream, NodeInput, NodeOutput};
use hide_node_link::protocol::LinkEnd;
use serde_json::json;

/// How long the node's daemon has to take a browser relay connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Serves one link of this node on its carrier (`read`, `write`, and `end`,
/// which ends both under a thread blocked in either): `serve` runs the
/// node's request loop on the input and output it is handed. `relay` is the
/// loopback address of this daemon's browser relay, where the node has a
/// gateway.
///
/// The link owns the runtime its streams run on, as it did its proxy's:
/// letting the link go ends every stream, proxy connection and relay copy
/// on it.
pub(crate) fn serve<T>(
    read: impl Read + Send + 'static,
    write: impl Write + Send + 'static,
    end: impl Fn() + Send + Sync + 'static,
    relay: Option<SocketAddr>,
    serve: impl FnOnce(NodeInput, NodeOutput) -> io::Result<T>,
) -> io::Result<T> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let tunnels = AtomicU64::new(0);
    let ends = Arc::new(move |end: LinkEnd, stream: LinkStream| match end {
        LinkEnd::PageProxy => {
            let tunnel = tunnels.fetch_add(1, Ordering::Relaxed);
            tokio::spawn(crate::screen_net::serve_proxy(
                stream,
                tunnel,
                Arc::new(HashMap::new()),
            ));
        }
        LinkEnd::BrowserRelay => match relay {
            Some(address) => {
                tokio::spawn(carry_relay(stream, address));
            }
            // Dropped unread: the core's stream ends.
            None => hide_node::diagnostics::emit(json!({
                "component": "node_streams",
                "kind": "link_stream.no_relay",
            })),
        },
    });
    hide_node::streams::serve(read, write, end, runtime.handle(), ends, serve)
}

/// One browser relay stream's bytes, both ways, until either side ends.
async fn carry_relay(mut stream: LinkStream, address: SocketAddr) {
    let connecting = tokio::net::TcpStream::connect(address);
    let mut relay = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(Ok(relay)) => relay,
        refused => {
            hide_node::diagnostics::emit(json!({
                "component": "node_streams",
                "kind": "link_stream.relay_unreached",
                "reason": match refused {
                    Ok(Err(error)) => format!("{:?}", error.kind()),
                    _ => "timeout".to_owned(),
                },
            }));
            return;
        }
    };
    let _ = tokio::io::copy_bidirectional(&mut stream, &mut relay).await;
}
