//! The HTTPS client Hide downloads with: a device's kit
//! (`hide_node::ssh::kit`) and the speech model (`hide_voice::model`).

use std::time::Duration;
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{
    Buffers, ConnectionDetails, Connector, DefaultConnector, NextTimeout, Transport,
};

/// An HTTPS client for a download: no one wait for bytes, in or out, lasts
/// past `stall`, so a download that keeps arriving however slowly runs on
/// and one that stops fails; `whole`, when given, bounds the whole request.
/// At most five redirects, since a release asset or a model file redirects
/// to its storage.
pub fn agent(url: &str, whole: Option<Duration>, stall: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(whole)
        .timeout_connect(Some(stall))
        .https_only(url.starts_with("https://"))
        .max_redirects(5)
        .build();
    let connector = DefaultConnector::default().chain(Stall(stall));
    ureq::Agent::with_parts(config, connector, DefaultResolver::default())
}

/// Bounds each wait of a connection on the network, the outermost layer over
/// TLS and TCP. ureq has no such bound of its own: `timeout_recv_body` is one
/// budget for the whole body, not for each read.
#[derive(Debug)]
struct Stall(Duration);

impl Connector<Box<dyn Transport>> for Stall {
    type Out = Stalling;

    fn connect(
        &self,
        _: &ConnectionDetails,
        chained: Option<Box<dyn Transport>>,
    ) -> Result<Option<Stalling>, ureq::Error> {
        Ok(chained.map(|inner| Stalling {
            inner,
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
