# 0075. Whose certificates Hide's own connections accept

- Status: Accepted
- Date: 2026-12-24
- Code: `hide-tls/`, `hided/src/wss.rs`

## Context

Hide verified every connection it made against the root certificates compiled into it (Mozilla's list, `webpki-roots`) and nothing else.
A company that inspects TLS answers every address with a certificate its own root signed, and puts that root in the trust store of the computers it manages, so a browser on such a computer works and Hide did not: `hide phone pair` said the relay could not be reached and to check the network (reported on 1.5.2).
The desktop host was not affected: Electron's network stack already asks the operating system.

## Decision

A certificate is good for a connection Hide makes to the internet when the compiled-in roots vouch for it, or when the operating system does.
`hide-tls` is the one owner of that rule; no other crate names a root certificate.

The compiled-in roots are asked first, and the system only about a certificate they refuse.
A connection that worked before the system was asked works the same, with no wait on the system's store, and a machine whose store is missing or empty (a bare container, a small Linux device) still connects.
The system's judge is `rustls-platform-verifier`: Security.framework on macOS, CryptoAPI on Windows, and the distribution's CA files on Linux, where `SSL_CERT_FILE` and `SSL_CERT_DIR` name others.
It is read anew for each certificate the compiled-in roots refuse, so a root installed while Hide runs counts on the next attempt.
Asking blocks the thread that asks, and on Windows may take ten seconds when the address that lists revoked certificates does not answer.
`hide_tls` hands that thread's other tasks to another one meanwhile, and `hided/src/wss.rs` gives a handshake twenty seconds, apart from the ten an address has to take the connection.
A root the account removed from its own store but Mozilla still lists is accepted, as it was before.

| Connection | How it takes the rule |
| --- | --- |
| The phone relay of the daemon and of an outside `hide bot`, and the daemon's look at its own tailnet door | `hided/src/wss.rs` |
| The device relay: its connection, its address discovery, and the request that asks why it is not attached | `hide_tls::verifier` in iroh's `CaTlsConfig` (`hide-peer-iroh/src/lib.rs`) |
| Web Push, usage limits and prices, avatars, usage statistics | `hide_tls::https::agent` |
| A device's kit and the speech model | `hide_tls::https::download_agent` |

ureq takes the compiled-in roots, the system's judge or a list, never two of them, so `hide_tls::https` puts its own TLS step in ureq's connector chain.
A new client of an internet address takes one of these; ureq's plain `Agent` and tokio-tungstenite's `connect_async` are for loopback addresses, which speak no TLS.
A connection between two machines that each run Hide is proved by the machines' keys and never by a certificate ([0041](0041-peer-connection.md)), and what a phone and a computer say through the relay stays encrypted end to end under Noise, so a company that inspects the connection to the relay reads no more than the relay does.

A refused certificate is told apart from an unreachable network (`hide_tls::certificate_refused`), because checking the network does not help.
It is one code, `relay_certificate_untrusted`, wherever the relay's state is shown: the refusal of `hide phone pair` and `hide bot`, the `reason` of the phone relay's `retrying` state, and a paired machine's `reason`; a device kit's download says it in its sentence.
Retries go on as for any lost link.

A machine's node also looks once at each web server that starts in a project's folder, over HTTPS when the server speaks only that, to know whether it is a page (`hide-host/src/web_look.rs`).
It dials that machine's own loopback address, sends no more than `GET /`, reads the headers alone, and accepts any certificate there, because a development server signs its own and nothing is trusted on the strength of the answer; no other connection may do so.

There is no option to name a CA file: the system's store is where a company, or a person, says whom the computer trusts.

## Consequences

A company's proxy that also refuses long-lived WebSockets, or that lets only its own HTTP proxy out, still stops the relay; this decision covers certificates only.
The programs Hide starts (`gh`, `git`, the agents' CLIs) make their own decision.
The hosted relay (`hide-relay`) runs on a server of Hide's and keeps the compiled-in roots.
