//! hide-session's integration tests, built as one binary. Each module here was
//! a `tests/*.rs` target of its own once, and every target linked the
//! crate and all its dependencies again; docs/BUILD.md, "One integration
//! test binary per crate", owns the rule.

mod adapters;
mod background_end;
mod compressed;
mod conversation_cursor;
mod cursor;
mod environment;
mod hermes;
mod links;
mod native_listing;
mod opencode;
mod pi_family;
mod session_account;
mod session_carry;
mod source;
mod thread;
mod usage;
mod user_turns;
