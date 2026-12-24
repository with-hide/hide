//! The WebSockets Hide opens to the internet: the phone relay's, for this
//! daemon and for an outside `hide bot`, and this daemon's look at its own
//! door by its tailnet name. Each accepts the certificates `hide_tls` does,
//! which tokio-tungstenite's own `connect_async` cannot; that one is for a
//! loopback address, which speaks no TLS.

use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest, protocol::WebSocketConfig};
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
};

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

pub(crate) async fn connect(
    request: impl IntoClientRequest + Unpin,
    config: WebSocketConfig,
) -> Result<Socket, tungstenite::Error> {
    let trust = Connector::Rustls(hide_tls::client_config());
    let (socket, _) =
        connect_async_tls_with_config(request, Some(config), true, Some(trust)).await?;
    Ok(socket)
}
