//! The HTTPS client of Hide's own requests: ureq over [`crate::client_config`].

use std::io::{Read, Write};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConnection, StreamOwned};
use ureq::Agent;
use ureq::config::Config;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{
    Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout,
    TcpConnector, Transport, TransportAdapter,
};

/// The client for a request to the internet, as `config` says. Every such
/// request takes its client here: ureq's own accepts the compiled-in roots
/// alone, and no setting of it can ask the operating system beside them.
pub fn agent(config: Config) -> Agent {
    Agent::with_parts(config, connector(), DefaultResolver::default())
}

/// The client for a download (a device's kit, the speech model): no one wait
/// for bytes, in or out, lasts past `stall`, so a download that keeps
/// arriving however slowly runs on and one that stops fails; `whole`, when
/// given, bounds the whole request. At most five redirects, since a release
/// asset or a model file redirects to its storage.
pub fn download_agent(url: &str, whole: Option<Duration>, stall: Duration) -> Agent {
    let config = Agent::config_builder()
        .timeout_global(whole)
        .timeout_connect(Some(stall))
        .https_only(url.starts_with("https://"))
        .max_redirects(5)
        .build();
    let connector = connector().chain(Stall(stall));
    Agent::with_parts(config, connector, DefaultResolver::default())
}

/// ureq's own chain (the proxy the environment names, then TCP, then TLS)
/// with [`Tls`] in the place of its TLS.
fn connector() -> impl Connector {
    ().chain(ConnectProxyConnector::default())
        .chain(TcpConnector::default())
        .chain(Tls)
}

/// ureq's `RustlsConnector` over [`crate::client_config`], which it has no
/// way to be handed.
#[derive(Debug)]
struct Tls;

impl<In: Transport> Connector<In> for Tls {
    type Out = Either<In, TlsTransport>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        let Some(transport) = chained else {
            return Ok(None);
        };
        if !details.needs_tls() || transport.is_tls() {
            return Ok(Some(Either::A(transport)));
        }
        let host = details.uri.host().unwrap_or_default();
        // An IPv6 address stands in brackets in an address and bare in a
        // certificate.
        let host = host
            .strip_prefix('[')
            .and_then(|host| host.strip_suffix(']'))
            .unwrap_or(host);
        let name = ServerName::try_from(host.to_owned())
            .map_err(|_| ureq::Error::BadUri(details.uri.to_string()))?;
        let mut conn = ClientConnection::new(crate::client_config(), name)?;
        let mut sock = TransportAdapter::new(transport.boxed());
        sock.set_timeout(details.timeout);
        conn.complete_io(&mut sock)?;
        Ok(Some(Either::B(TlsTransport {
            buffers: LazyBuffers::new(
                details.config.input_buffer_size(),
                details.config.output_buffer_size(),
            ),
            stream: StreamOwned::new(conn, sock),
        })))
    }
}

struct TlsTransport {
    buffers: LazyBuffers,
    stream: StreamOwned<ClientConnection, TransportAdapter>,
}

impl std::fmt::Debug for TlsTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsTransport").finish_non_exhaustive()
    }
}

impl Transport for TlsTransport {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        self.stream.write_all(&self.buffers.output()[..amount])?;
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.stream.get_mut().set_timeout(timeout);
        let read = self.stream.read(self.buffers.input_append_buf())?;
        self.buffers.input_appended(read);
        Ok(read > 0)
    }

    fn is_open(&mut self) -> bool {
        self.stream.get_mut().get_mut().is_open()
    }

    fn is_tls(&self) -> bool {
        true
    }
}

/// Bounds each wait of a connection on the network, the outermost layer over
/// TLS and TCP. ureq has no such bound of its own: `timeout_recv_body` is one
/// budget for the whole body, not for each read.
#[derive(Debug)]
struct Stall(Duration);

impl<In: Transport> Connector<In> for Stall {
    type Out = Stalling;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Stalling>, ureq::Error> {
        Ok(chained.map(|inner| Stalling {
            inner: inner.boxed(),
            stall: self.0,
        }))
    }
}

#[derive(Debug)]
struct Stalling {
    inner: Box<dyn Transport>,
    stall: Duration,
}

impl Stalling {
    /// Runs one wait under the sooner of ureq's own deadline and the stall
    /// bound; a wait the stall bound ended reads as nothing having arrived.
    fn wait<T>(
        &mut self,
        timeout: NextTimeout,
        step: impl FnOnce(&mut dyn Transport, NextTimeout) -> Result<T, ureq::Error>,
    ) -> Result<T, ureq::Error> {
        if *timeout.after <= self.stall {
            return step(&mut *self.inner, timeout);
        }
        let bounded = NextTimeout {
            after: self.stall.into(),
            reason: timeout.reason,
        };
        step(&mut *self.inner, bounded).map_err(|error| match error {
            ureq::Error::Timeout(_) => ureq::Error::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("Nothing arrived from the server for {:?}", self.stall),
            )),
            other => other,
        })
    }
}

impl Transport for Stalling {
    fn buffers(&mut self) -> &mut dyn Buffers {
        self.inner.buffers()
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), ureq::Error> {
        self.wait(timeout, |inner, timeout| {
            inner.transmit_output(amount, timeout)
        })
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, ureq::Error> {
        self.wait(timeout, |inner, timeout| inner.await_input(timeout))
    }

    fn is_open(&mut self) -> bool {
        self.inner.is_open()
    }

    fn is_tls(&self) -> bool {
        self.inner.is_tls()
    }
}
