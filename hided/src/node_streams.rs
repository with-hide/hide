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
    // Written once a link: the core can open such a stream as often as it
    // likes.
    let told = std::sync::Once::new();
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
            None => told.call_once(|| {
                hide_node::diagnostics::emit(json!({
                    "component": "node_streams",
                    "kind": "link_stream.no_relay",
                }));
            }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use hide_node_link::call_as;
    use hide_node_link::protocol::{Call, Hello};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A hang guard, never a measure.
    const WITHIN: Duration = Duration::from_secs(60);

    /// A core's greeted link to a node of this role whose daemon's relay
    /// is `relay`, and the node's thread, which ends with the link.
    fn linked(
        relay: Option<SocketAddr>,
    ) -> (hide_node::ssh::RemoteHost, std::thread::JoinHandle<()>) {
        let (near, far) = hide_platform::ipc::LocalStream::pair().unwrap();
        let node = std::thread::spawn(move || {
            let input = far.duplicate();
            let end = far.shutdown_handle();
            let carrier_end = far.shutdown_handle();
            serve(
                input,
                far,
                move || carrier_end.shutdown(),
                relay,
                |input, output| {
                    hide_host::serve::serve_with(
                        input,
                        output,
                        hide_host::serve::Services::none(hide_host::serve::LinkEnd::Shut(
                            Box::new(move || end.shutdown()),
                        )),
                    )
                },
            )
            .unwrap();
        });
        let link = hide_node::ssh::host::over_local_stream(
            "node-streams-test",
            near,
            None,
            Box::new(|_| {}),
        )
        .unwrap();
        let _: Hello = call_as(&link, Call::Hello, WITHIN).expect("the node greets");
        (link, node)
    }

    /// A browser relay stream reaches the relay of the node's own daemon
    /// and carries bytes both ways; a node with no gateway has no such end,
    /// so the stream ends unread and nothing is dialed for it.
    #[test]
    fn a_relay_stream_reaches_only_a_relay_the_node_has() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let relay = runtime
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let address = relay.local_addr().unwrap();
        runtime.spawn(async move {
            while let Ok((mut connection, _)) = relay.accept().await {
                tokio::spawn(async move {
                    let (mut read, mut write) = connection.split();
                    let _ = tokio::io::copy(&mut read, &mut write).await;
                });
            }
        });

        let (link, node) = linked(Some(address));
        runtime.block_on(async {
            tokio::time::timeout(WITHIN, async {
                let mut stream = link.browser_relay_stream().await.expect("a relay stream");
                stream.write_all(b"cdp").await.unwrap();
                let mut back = [0_u8; 3];
                stream.read_exact(&mut back).await.unwrap();
                assert_eq!(&back, b"cdp");
            })
            .await
            .expect("the relay never answered");
        });
        link.close("the test ended");
        node.join().unwrap();

        let (link, node) = linked(None);
        runtime.block_on(async {
            tokio::time::timeout(WITHIN, async {
                let mut stream = link.browser_relay_stream().await.expect("a stream");
                let mut unread = Vec::new();
                assert_eq!(stream.read_to_end(&mut unread).await.unwrap(), 0);
            })
            .await
            .expect("a stream to no relay never ended");
        });
        link.close("the test ended");
        node.join().unwrap();
    }
}
