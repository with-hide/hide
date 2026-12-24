//! The WebSockets Hide opens to the internet: the phone relay's, for this
//! daemon and for an outside `hide bot`, and this daemon's look at its own
//! door by its tailnet name. Each accepts the certificates `hide_tls` does,
//! which tokio-tungstenite's own `connect_async` cannot; that one is for a
//! loopback address, which speaks no TLS.

use std::future::Future;
use std::time::Duration;

use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{
    self, client::IntoClientRequest, error::UrlError, http::uri::Scheme, protocol::WebSocketConfig,
};
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream, client_async_tls_with_config};

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// How long the address has to take a connection, which is when a network
/// that is down is told.
const REACHED_WITHIN: Duration = Duration::from_secs(10);
/// How long TLS and the WebSocket's opening have after that. Windows may
/// spend ten seconds of it asking whether a certificate was revoked when
/// that address does not answer.
const OPENED_WITHIN: Duration = Duration::from_secs(20);

pub(crate) async fn connect(
    request: impl IntoClientRequest,
    config: WebSocketConfig,
) -> Result<Socket, tungstenite::Error> {
    let request = request.into_client_request()?;
    let uri = request.uri();
    let host = uri.host().ok_or(UrlError::NoHostName)?;
    let port = match uri.port_u16() {
        Some(port) => port,
        None if uri.scheme().map(Scheme::as_str) == Some("wss") => 443,
        None => 80,
    };
    let stream = within(REACHED_WITHIN, TcpStream::connect(format!("{host}:{port}"))).await??;
    stream.set_nodelay(true)?;
    let trust = Connector::Rustls(hide_tls::client_config());
    let opening = client_async_tls_with_config(request, stream, Some(config), Some(trust));
    let (socket, _) = within(OPENED_WITHIN, opening).await??;
    Ok(socket)
}

async fn within<T>(limit: Duration, wait: impl Future<Output = T>) -> std::io::Result<T> {
    tokio::time::timeout(limit, wait).await.map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("no answer within {}s", limit.as_secs()),
        )
    })
}
