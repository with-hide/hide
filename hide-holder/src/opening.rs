//! How a connection opens, which a pane's holder and a bot's room share: the
//! listener takes it, a thread of its own reads its first message within a
//! bound, so a slow or wrong one never holds up another or the one that is
//! served, and one that is not taken is closed with why.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use hide_holder_protocol::{
    CloseReason, Closed, FrameError, HELLO_LIMIT, HolderMessage, write_holder,
};
use hide_platform::ipc::{LocalListener, LocalStream};

use crate::log::Log;
use crate::spawn_named;

/// The most connections opening at once, from their accept until the run
/// thread takes them; one past it is closed with `opening_full`.
const MAX_OPENING: usize = 8;

/// How long the listener gives one refusal of a connection past
/// `MAX_OPENING`, so a burst of them never holds up the accept.
const REFUSE_LIMIT: Duration = Duration::from_millis(250);

/// The connections still opening: those reading their hello, which the end
/// waits to reach none, and the [`MAX_OPENING`] slots, which a connection
/// holds from its accept until the run thread takes it ([`OpeningSlot`]), so
/// a connection already welcomed holds none.
#[derive(Default)]
pub struct Opening {
    count: Mutex<usize>,
    idle: Condvar,
    slots: Mutex<usize>,
}

/// One of the [`MAX_OPENING`] slots, given back when dropped.
pub struct OpeningSlot(Arc<Opening>);

impl Drop for OpeningSlot {
    fn drop(&mut self) {
        *self.0.slots.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
    }
}

impl Opening {
    /// A slot and one more reading its hello, unless `MAX_OPENING` slots
    /// are held already.
    fn enter(opening: &Arc<Self>) -> Option<OpeningSlot> {
        let mut slots = opening.slots.lock().unwrap_or_else(PoisonError::into_inner);
        if *slots >= MAX_OPENING {
            return None;
        }
        *slots += 1;
        *opening.count.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        Some(OpeningSlot(opening.clone()))
    }

    /// One fewer reading its hello.
    fn leave(&self) {
        let mut count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        *count -= 1;
        if *count == 0 {
            self.idle.notify_all();
        }
    }

    /// Waits until none is reading its hello, or `deadline` passes.
    pub fn wait_idle(&self, deadline: Instant) -> bool {
        let mut count = self.count.lock().unwrap_or_else(PoisonError::into_inner);
        while *count > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            count = self
                .idle
                .wait_timeout(count, left)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        true
    }
}

/// Takes connections until the listener is closed, handing each to `open` on
/// a thread of its own with its slot. `version` is the protocol's, which a
/// refusal names.
pub fn serve(
    listener: &LocalListener,
    opening: &Arc<Opening>,
    version: u16,
    log: &Log,
    open: impl Fn(LocalStream, OpeningSlot) + Send + Sync + 'static,
) {
    let open = Arc::new(open);
    loop {
        let stream = match listener.accept() {
            Ok(stream) => stream,
            // The closer ends the accept; any other failure ends taking
            // connections too, and what is held runs on unreachable.
            Err(error) => {
                if error.kind() != std::io::ErrorKind::Interrupted {
                    log.event(
                        "holder.accept_ended",
                        &[("error", error.to_string().into())],
                    );
                }
                return;
            }
        };
        let Some(slot) = Opening::enter(opening) else {
            refuse(
                &stream,
                Closed {
                    version,
                    ..Closed::new(
                        CloseReason::OpeningFull,
                        format!("{MAX_OPENING} connections were opening already"),
                    )
                },
                Instant::now() + REFUSE_LIMIT,
                log,
            );
            continue;
        };
        let open = open.clone();
        let opening = opening.clone();
        spawn_named("connection-opening", move || {
            open(stream, slot);
            opening.leave();
        });
    }
}

/// A connection's first message as `read` reads it, from this account's own
/// process and within [`HELLO_LIMIT`]; a connection with none is closed with
/// why.
pub fn first_message<T>(
    stream: &LocalStream,
    version: u16,
    log: &Log,
    read: impl FnOnce(&mut LocalStream) -> Result<T, FrameError>,
) -> Option<T> {
    let mut bounded = stream.duplicate();
    bounded.set_deadline(Instant::now() + HELLO_LIMIT);
    let closed = if stream.peer_is_this_account().unwrap_or(false) {
        match read(&mut bounded) {
            Ok(first) => return Some(first),
            Err(error) => Closed::new(hello_reason(&error), error.to_string()),
        }
    } else {
        Closed::new(CloseReason::HelloInvalid, "the peer is not this account")
    };
    let closed = Closed { version, ..closed };
    refuse(stream, closed, Instant::now() + HELLO_LIMIT, log);
    None
}

/// Closes a connection that holds nothing here with why, by `deadline`:
/// a handle of its own, since the one that read the hello may be past its
/// deadline, and a handle past its deadline writes nothing.
pub fn refuse(stream: &LocalStream, closed: Closed, deadline: Instant, log: &Log) {
    log.event(
        "holder.connection_refused",
        &[
            ("reason", closed.reason.name().into()),
            ("detail", closed.detail.clone().into()),
        ],
    );
    let mut writer = stream.duplicate();
    writer.set_deadline(deadline);
    if let Err(error) = write_holder(&mut writer, &HolderMessage::Closed(closed)) {
        log.event(
            "holder.refusal_unsent",
            &[("error", error.to_string().into())],
        );
    }
}

fn hello_reason(error: &FrameError) -> CloseReason {
    match error {
        FrameError::Io(error) if error.kind() == std::io::ErrorKind::TimedOut => {
            CloseReason::HelloTimeout
        }
        FrameError::TooLarge(_) => CloseReason::FrameTooLarge,
        _ => CloseReason::HelloInvalid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A connection the run thread took gives its opening slot back at once,
    /// however late its opening thread ends, while the pane's end still
    /// waits for that thread; one still reading its hello keeps its slot.
    #[test]
    fn a_taken_connection_holds_no_opening_slot_while_its_thread_ends() {
        let opening = Arc::new(Opening::default());
        let mut slots: Vec<OpeningSlot> = (0..MAX_OPENING)
            .map(|_| Opening::enter(&opening).unwrap())
            .collect();
        assert!(Opening::enter(&opening).is_none());
        // The run thread takes one before its thread has ended.
        drop(slots.pop());
        let ninth = Opening::enter(&opening).expect("the taken connection's slot is free");
        assert!(
            !opening.wait_idle(Instant::now()),
            "nine threads still read"
        );
        // Threads that end free no slot that is still held.
        for _ in 0..MAX_OPENING + 1 {
            opening.leave();
        }
        assert!(opening.wait_idle(Instant::now()));
        assert!(Opening::enter(&opening).is_none());
        drop(ninth);
        assert!(Opening::enter(&opening).is_some());
    }
}
