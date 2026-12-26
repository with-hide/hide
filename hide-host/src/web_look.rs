//! Whether a web page answers at a listener of this machine, for the
//! Overview's list of the web servers that run (`Call::WebServers`).
//!
//! One plain `GET /` a listener, headers only, asked again over https when
//! what answered http did not. It follows no redirect, takes no proxy, and
//! accepts any certificate, because it reads only that a page is there and
//! sends nothing: the page itself is judged by the browser that opens it.
//! The core decides which listeners are asked and how often
//! (`hide-core/src/ports.rs`).

use std::time::Duration;

use hide_node_link::ports::{Listener, WEB_LOOK_LIMIT, WebLook};

/// How long one look waits. A dev server that is still building its first
/// page takes longer, and is asked again later.
const LOOK_WAIT: Duration = Duration::from_secs(3);
/// The looks under way at once.
const AT_ONCE: usize = 16;

/// What answers at each of `listeners`, in order.
pub fn look(listeners: &[Listener]) -> Vec<WebLook> {
    listeners[..listeners.len().min(WEB_LOOK_LIMIT)]
        .chunks(AT_ONCE)
        .flat_map(|chunk| {
            std::thread::scope(|scope| {
                let looks: Vec<_> = chunk
                    .iter()
                    .map(|listener| scope.spawn(move || look_at(listener)))
                    .collect();
                looks
                    .into_iter()
                    .map(|look| look.join().unwrap_or(WebLook::Unsure))
                    .collect::<Vec<_>>()
            })
        })
        .collect()
}

/// What one answer says, or that it did not say.
enum Said {
    Page,
    /// Answered in HTTP and it is no page.
    NoPage,
    /// Answered that the request was not one it reads, which is how some
    /// servers answer plain http on an https port.
    Misread,
    /// Cannot answer now.
    NotNow,
    /// Did not answer in time.
    Slow,
    /// Refused, closed, or answered in something other than HTTP.
    Nothing,
}

fn look_at(listener: &Listener) -> WebLook {
    let host = if listener.host.contains(':') {
        format!("[{}]", listener.host)
    } else {
        listener.host.clone()
    };
    let ask = |scheme: &str| said(&format!("{scheme}://{host}:{}/", listener.port));
    let plain = match ask("http") {
        Said::Page => return WebLook::Http,
        Said::NoPage => return WebLook::Other,
        Said::NotNow | Said::Slow => return WebLook::Unsure,
        plain @ (Said::Misread | Said::Nothing) => plain,
    };
    match ask("https") {
        Said::Page => WebLook::Https,
        Said::NoPage | Said::Misread => WebLook::Other,
        Said::NotNow | Said::Slow => WebLook::Unsure,
        // No TLS there: what misread plain HTTP is a server of its own, as a
        // debugger answers 400.
        Said::Nothing if matches!(plain, Said::Misread) => WebLook::Other,
        Said::Nothing => WebLook::Unsure,
    }
}

fn said(url: &str) -> Said {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(LOOK_WAIT))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .proxy(None)
        .user_agent("Hide")
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .disable_verification(true)
                .build(),
        )
        .build()
        .into();
    let answer = match agent
        .get(url)
        .header("Accept", "text/html,application/xhtml+xml,*/*;q=0.8")
        .call()
    {
        Ok(answer) => answer,
        Err(ureq::Error::Timeout(_)) => return Said::Slow,
        Err(_) => return Said::Nothing,
    };
    let html = answer
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let value = value.trim_start().to_ascii_lowercase();
            value.starts_with("text/html") || value.starts_with("application/xhtml")
        });
    match answer.status().as_u16() {
        400 => Said::Misread,
        // A socket for something else: a live-reload channel (426).
        405 | 426 => Said::NoPage,
        300..=399 => Said::Page,
        _ if html => Said::Page,
        500..=599 => Said::NotNow,
        _ => Said::NoPage,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A listener that answers every connection with `answer` until it is
    /// dropped with the test's threads, and where it listens.
    fn answering(answer: &'static [u8]) -> Listener {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut request = [0u8; 2048];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(answer);
            }
        });
        Listener {
            host: "127.0.0.1".into(),
            port,
        }
    }

    #[test]
    fn a_web_page_is_told_from_the_other_things_that_listen() {
        let cases: [(&str, &'static [u8], WebLook); 9] = [
            (
                "a page",
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: 0\r\n\r\n",
                WebLook::Http,
            ),
            (
                "a sign-in it sends to",
                b"HTTP/1.1 302 Found\r\nLocation: /login\r\nContent-Length: 0\r\n\r\n",
                WebLook::Http,
            ),
            (
                "a page that says its build failed",
                b"HTTP/1.1 500 Oops\r\nContent-Type: text/html\r\nContent-Length: 0\r\n\r\n",
                WebLook::Http,
            ),
            (
                "a server still starting",
                b"HTTP/1.1 503 Wait\r\nContent-Type: text/plain\r\nContent-Length: 0\r\n\r\n",
                WebLook::Unsure,
            ),
            (
                "an API",
                b"HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
                WebLook::Other,
            ),
            (
                "Node's debugger",
                b"HTTP/1.0 400 Bad Request\r\nContent-Type: text/html; charset=UTF-8\r\n\r\nWebSockets request was expected\r\n",
                WebLook::Other,
            ),
            (
                "a live-reload socket",
                b"HTTP/1.1 426 Upgrade Required\r\nContent-Type: text/html\r\nContent-Length: 0\r\n\r\n",
                WebLook::Other,
            ),
            ("a database", b"-ERR unknown command\r\n", WebLook::Unsure),
            ("one that hangs up", b"", WebLook::Unsure),
        ];
        let listeners: Vec<_> = cases
            .iter()
            .map(|(_, answer, _)| answering(answer))
            .collect();
        for ((what, _, expected), said) in cases.iter().zip(look(&listeners)) {
            assert_eq!(said, *expected, "{what}");
        }
    }

    #[test]
    fn a_port_nobody_listens_on_is_not_sure() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let gone = Listener {
            host: "127.0.0.1".into(),
            port,
        };
        assert_eq!(look(&[gone]), [WebLook::Unsure]);
    }
}
