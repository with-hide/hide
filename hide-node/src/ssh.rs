//! Remote host, transport, and projection boundaries for the IDE.
//!
//! Every other machine Hide reaches over SSH is reached with the system
//! `ssh`, one owned process per connection (PRD system-ssh-device-link D-01,
//! D-02, B33): a device's link (`device.rs`), and the connection to a core
//! on another machine (`session.rs`, `upstream.rs`).
//! OpenSSH reads the account's configuration, keys, agent and known hosts
//! exactly as a terminal does; nothing here implements SSH.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::runtime::OwnedRuntime;
use serde_json::json;
use tokio::io::{AsyncWrite, AsyncWriteExt};

pub mod askpass;
mod destination;
mod device;
mod gate;
pub mod host;
pub mod hosts;
pub mod openssh;
pub mod session;
pub mod upstream;

pub use device::{Connector, DEVICE_HOME_VARIABLE, SshDevice, parse_device_home};
pub use host::{LinkStream, LinkWriter, OpenError, PaneEvents, PaneEventsSlot, RemoteHost};

use hide_node_link::device::{CapabilityReport, RemoteHostIdentity, RemoteStage};

/// The remembered socket is one owned `String`, so a panic while it was held
/// cannot have left it half-written; the value is taken as it is.
fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}
