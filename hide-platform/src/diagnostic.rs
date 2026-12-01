//! Where the diagnostic records of the code below the core go: one slot for
//! the whole process, so a record from the platform layer, the kit, the node
//! or a peer link lands in the log the process's role writes, and one
//! fallback that cannot panic until that log is installed.
//!
//! The role that owns the process's log installs it once ([`install`]) before
//! it starts work: the daemon's `hide_core::diagnostics::install` hands in the
//! core's log, a device's node the forward over its link, a guest node and a
//! pane holder their own. A process that installs none (the `hide` command, a
//! hook) writes to standard error, a write whose failure is ignored:
//! `eprintln!` panics on that failure, and a login item's stderr is
//! `Logs/core.log`, so a full disk panicked under a lock on 2026-11-27
//! (`clippy.toml`). A line written on a path that must never block (a drop,
//! the reaper, a job's notices) falls back instead to the write that never
//! blocks ([`emit_never_blocking`]), which drops what does not fit at once.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

/// A process's one sink and whether a refused install was said yet.
struct Slot {
    sink: OnceLock<fn(Value)>,
    refusal_said: AtomicBool,
}

static SLOT: Slot = Slot::new();

impl Slot {
    const fn new() -> Self {
        Self {
            sink: OnceLock::new(),
            refusal_said: AtomicBool::new(false),
        }
    }

    /// The first install holds. Any later one is refused, answers false and
    /// is said once through the sink that holds, so a role that installs a
    /// second log is never silent.
    fn install(&self, sink: fn(Value), fallback: fn(&Value)) -> bool {
        match self.sink.set(sink) {
            Ok(()) => true,
            Err(_) => {
                if !self.refusal_said.swap(true, Ordering::Relaxed) {
                    self.emit(
                        json!({"component": "platform", "kind": "diagnostic.install_refused"}),
                        fallback,
                    );
                }
                false
            }
        }
    }

    fn emit(&self, record: Value, fallback: fn(&Value)) {
        match self.sink.get() {
            Some(sink) => sink(record),
            None => fallback(&record),
        }
    }
}

/// Records one structured event, as `hide_core::diagnostic!` does:
/// `diagnostic!(json!({"component": ..., "kind": ...}))`.
#[macro_export]
macro_rules! diagnostic {
    ($value:expr) => {
        $crate::diagnostic::emit($value)
    };
}

/// Sends every later record to `sink`. The first install holds for the life
/// of the process; any later one is refused and answers false.
pub fn install(sink: fn(Value)) -> bool {
    SLOT.install(sink, to_stderr)
}

/// Sends `record` to the installed log, or writes it to standard error.
pub fn emit(record: Value) {
    SLOT.emit(record, to_stderr);
}

/// [`emit`] for a path that must never block: with no log installed, the
/// line goes to standard error only as far as a write that never blocks takes
/// it (`process::sys::diagnose`), and is dropped otherwise.
pub(crate) fn emit_never_blocking(record: Value) {
    SLOT.emit(record, |record| {
        crate::process::diagnose(&format!("{record}\n"))
    });
}

/// Writes `record` to standard error, for a sink that has nowhere else to
/// send it (it must not call [`emit`], which would come back to it).
#[allow(
    clippy::disallowed_methods,
    reason = "the one write to stderr below the core: its result is ignored, so a stderr that cannot be written loses the record and never unwinds the caller, which may hold a lock"
)]
pub fn to_stderr(record: &Value) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr().lock(), "{record}");
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    static HEARD: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn first(record: Value) {
        HEARD
            .lock()
            .unwrap()
            .push(format!("first {}", record["kind"]));
    }

    fn second(record: Value) {
        HEARD
            .lock()
            .unwrap()
            .push(format!("second {}", record["kind"]));
    }

    fn fall_back(record: &Value) {
        HEARD
            .lock()
            .unwrap()
            .push(format!("fallback {}", record["kind"]));
    }

    /// A record before an install goes to the fallback; the first install
    /// holds, and any later one is refused and said once through the sink
    /// that holds.
    #[test]
    fn a_process_has_one_sink_and_one_fallback_before_it() {
        let slot = Slot::new();
        slot.emit(json!({"kind": "early"}), fall_back);
        assert!(slot.install(first, fall_back));
        slot.emit(json!({"kind": "late"}), fall_back);
        assert!(!slot.install(second, fall_back));
        assert!(!slot.install(second, fall_back));
        let heard: Vec<String> = HEARD.lock().unwrap().drain(..).collect();
        assert_eq!(
            heard,
            [
                "fallback \"early\"",
                "first \"late\"",
                "first \"diagnostic.install_refused\"",
            ]
        );
    }
}
