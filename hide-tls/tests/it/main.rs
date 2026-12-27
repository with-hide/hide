//! hide-tls's integration tests, built as one binary (docs/BUILD.md, "One
//! integration test binary per crate").
//!
//! `fixtures/` holds a made-up company's root certificate, whose key was
//! thrown away, and a certificate for `localhost` it signed, with that
//! one's key. Both run out in 2126.

mod trust;
