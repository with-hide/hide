//! A peer connection's streams over one carrier (PRD device-connect-iroh
//! D-27, D-62, D-79): what [`crate::pipe`] hands the seam as a connection's
//! streams, where a QUIC connection has streams of its own.
//!
//! Either end opens a stream, each with a priority, and each direction of a
//! stream ends on its own: its writer finishes it ([`PipeSend`]'s shutdown
//! or drop), or its reader stops it ([`PipeRecv`]'s drop), which fails the
//! writer's next write. An end opens at most [`MAX_STREAMS`] at once, and a
//! stream's place is free once both its directions ended.
//!
//! Nothing a slow reader leaves unread holds another stream up, and nothing
//! is dropped for it: a writer sends only what its reader gave it credit
//! for, so a stream's bytes wait in its writer, never in the carrier. The
//! window is the reader's to say, never a number two builds must share: a
//! writer starts with [`FIRST`] frames, which the reader of every build
//! holds, a reader that holds more says so in a credit when it first reads
//! ([`WINDOW`] in all for this build), and more follows as the reader
//! takes them. A stream nobody accepted or read yet therefore holds
//! [`FIRST`] frames, against any writer. Frames of a
//! larger priority are written first, and each priority has its own
//! [`CLASS_ROOM`] places to wait for the one writer in, so keys typed into a
//! pane never wait behind a file. What an end keeps for a connection is
//! therefore bounded by counts: the streams it opened, the other end's up
//! to [`MAX_THEIRS`], and for each [`WINDOW`] frames of at most
//! [`MAX_CHUNK`] bytes for its reader: a data frame longer than a writer
//! sends ends the connection, as one past its credit does.
//!
//! The first frame each end writes says the version of these frames it
//! speaks; two ends that differ end the connection. A connection closed on
//! purpose says why in its last frame ([`Pipe::close`]), which the other
//! end reads as the connection's close code; a carrier that just ends reads
//! as lost.
//!
//! The carrier's two threads never wait on a stream: a frame for a stream
//! goes into that stream's queue or is a contract violation, which ends the
//! connection.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{Semaphore, mpsc, watch};

use super::{
    BYE, Carrier, HELLO, PEER_CREDIT, PEER_DATA, PEER_FIN, PEER_OPEN, PEER_STOP, Shared, Side,
    frame, lock, spawn_thread, start_with,
};

/// The version of the peer frames this build writes and reads.
pub const VERSION: u8 = 1;

/// The priority of the stream a connection's two ends prove their keys on,
/// ahead of anything else on the carrier.
pub const PROOF_PRIORITY: i32 = i32::MAX;

/// Whether a stream may be opened with `priority`: a stream kind's, or the
/// proof's. Each priority keeps its frames' place in the outbox for as long
/// as the connection lives and the other end names the number, so the
/// connection carries these few and no other.
fn carried(priority: i32) -> bool {
    priority == PROOF_PRIORITY
        || hide_peer_protocol::StreamKind::ALL
            .iter()
            .any(|kind| kind.priority() == priority)
}

/// Streams one end has open at once, counted until both directions of each
/// ended; its next open is refused.
pub const MAX_STREAMS: usize = crate::limits::MAX_STREAMS;

/// Streams the other end opened that this end holds a place for. An end
/// that keeps to [`MAX_STREAMS`] never reaches it: its open of a new stream
/// goes ahead of the last frames of one it just ended, so this end may
/// count both for a moment, and twice the cap covers that. One past it is
/// refused.
pub const MAX_THEIRS: usize = 2 * MAX_STREAMS;

/// Frames a stream's reader holds unread, and so the most credit it has
/// given its writer at once ([`FIRST`] at the start and the rest in its
/// first credit): 2 MiB of a writer's frames ([`MAX_CHUNK`]). That is the
/// channel window of the ssh that carries a pipe, so on that carrier the
/// multiplexer is never the tighter of the two; a smaller window bounds a
/// stream by its round trips (16 frames carried a 40 MiB answer in 11 s
/// over 50 ms where a bare pipe took 4 s).
pub const WINDOW: usize = 128;

/// Frames a reader takes before it gives their credit back in one answer:
/// what half a window of 16 frames was, so a stream costs no more credit
/// frames a byte than it did, and its writer hears of room after 128 KiB
/// read rather than after half a window, which over 150 ms left it idle a
/// third of the time.
pub(super) const CREDIT_EVERY: usize = 8;
/// The frames a writer may send before its reader gave it any credit: what
/// the reader of every build holds, the window of the first builds that
/// spoke these frames. A number of the wire, for good: no reader of any
/// build may hold fewer, a writer of any build starts with exactly this
/// many, and it changes only with a new [`VERSION`]. A reader that holds
/// more gives the rest as its stream's first credit when it first reads
/// ([`first_credit`]), which a build whose window is this one takes none
/// of: it adds of a credit only what it had used, so against a released
/// writer the most this build's reader holds unread is twice this many,
/// and from a released reader no first credit comes. Until a reader has
/// read, it holds its writer to this many, so a stream that waits to be
/// accepted costs this end 256 KiB whoever writes it.
///
/// It is held by tests that play a released end from raw frames, not by a
/// contract file (`contracts/peer-link.json` states none of these frames):
/// `a_writer_keeps_to_what_a_released_reader_holds` fails the moment a
/// writer of this build starts with more, and
/// `a_released_writer_floods_a_reader_of_this_build` and
/// `a_first_credit_for_a_stream_a_released_end_does_not_have_is_dropped`
/// hold the other direction and the credit such an end never asked for.
pub const FIRST: usize = 16;
const _: () = assert!(FIRST <= WINDOW);
/// What one direction of a stream holds unread at most, once its reader
/// read: the one statement of the window in bytes, for every bound another
/// owner derives from it (the relay's day budget, `hided::screen_net`).
pub const WINDOW_BYTES: usize = WINDOW * MAX_CHUNK;

/// Answers one stream this end holds can have waiting for the carrier at
/// once: three that go once (its open, its reader's first credit and its
/// reader's stop; a writer's finish waits behind its data, not here), and
/// one credit for each [`CREDIT_EVERY`] frames of the one window its
/// reader can take while nothing is written, since its writer hears of no
/// room until then.
const ANSWERS_A_STREAM: usize = 3 + WINDOW / CREDIT_EVERY;
/// Answers a connection's streams can have waiting at once: every stream
/// this end may hold, its own and the other end's. Readers that are quick
/// while this end's carrier is slow stay inside it, which is what makes one
/// past it a reason to end the connection ([`super::MAX_CONTROL`]). An
/// other end that lets a stream go needs no word from this end to open the
/// next, so one that opens and lets go while this end's carrier takes
/// nothing adds up to two answers for each stream beyond the ones held (a
/// first credit and a stop, or the stop and finish of a refusal): that is
/// an end asking faster than the connection carries, and what the cap is
/// for.
pub(super) const MAX_ANSWERS: usize = (MAX_STREAMS + MAX_THEIRS) * ANSWERS_A_STREAM;

/// The most bytes a writer puts in one frame, and the most a reader takes
/// in one (a longer data frame ends the connection), so a window is at
/// most 2 MiB whoever writes it and a frame of a larger priority waits
/// behind at most this many bytes.
pub const MAX_CHUNK: usize = 16 * 1024;

/// Frames of one priority that wait for the connection's one writer; a
/// stream that would add one past it waits.
pub(super) const CLASS_ROOM: usize = 16;

/// How long a close waits for its last frame to be written before the
/// carrier is ended without it, and how long an end whose write failed
/// waits to read the other end's.
pub(super) const BYE_WITHIN: Duration = crate::limits::BYE_WITHIN;

/// What a connection closed with when its carrier ended without a word:
/// `CloseCode::Lost`.
pub(super) fn lost() -> u32 {
    hide_peer_protocol::CloseCode::Lost.number()
}

/// A peer connection's part of the shared state.
pub(super) struct State {
    streams: Mutex<HashMap<u32, Entry>>,
    /// Where the streams the other end opened go; none once the connection
    /// ended.
    incoming: Mutex<Option<mpsc::Sender<(PipeSend, PipeRecv)>>>,
    /// The other end said which frames it speaks.
    greeted: AtomicBool,
    /// The last stream the other end opened found no room to wait in: said
    /// in the log once, and again only after one was handed over.
    unaccepted: AtomicBool,
    /// The code the connection closed with, once it has.
    closed: watch::Sender<Option<u32>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            streams: Mutex::new(HashMap::new()),
            incoming: Mutex::new(None),
            greeted: AtomicBool::new(false),
            unaccepted: AtomicBool::new(false),
            closed: watch::channel(None).0,
        }
    }
}

impl State {
    /// A peer connection's state, with where the other end's streams go.
    /// It is whole before the connection's threads start, so an open the
    /// carrier already holds is not refused for want of it.
    fn accepting(incoming: mpsc::Sender<(PipeSend, PipeRecv)>) -> Self {
        Self {
            incoming: Mutex::new(Some(incoming)),
            ..Self::default()
        }
    }
}

/// One stream, from its open until both its directions ended.
struct Entry {
    /// The other end's bytes for this end's reader; none once that
    /// direction ended.
    inbound: Option<mpsc::Sender<Vec<u8>>>,
    /// The other end finished its direction, so the reader's end is an end
    /// of stream and not a loss.
    finished: Arc<AtomicBool>,
    /// This end's reader read, and so gave its first credit: it holds
    /// [`WINDOW`] frames from then, [`FIRST`] before.
    reading: Arc<AtomicBool>,
    /// The frames this end's writer may still send.
    credit: Arc<Semaphore>,
    /// The other end stopped reading, or the connection ended: writes fail.
    stopped: Arc<AtomicBool>,
    /// This end's writer has not finished and was not stopped.
    sending: bool,
}

impl Entry {
    fn over(&self) -> bool {
        !self.sending && self.inbound.is_none()
    }
}

impl State {
    /// The connection ended: every writer fails, every reader that was not
    /// finished reads a loss, and nothing more is accepted. Its code was
    /// recorded before it ended ([`State::close_with`]).
    pub(super) fn end(&self) {
        lock(&self.incoming).take();
        for (_, entry) in lock(&self.streams).drain() {
            entry.stopped.store(true, Ordering::SeqCst);
            entry.credit.close();
        }
    }

    /// Records the code the connection closes with; the first one stands.
    pub(super) fn close_with(&self, code: u32) {
        self.closed.send_if_modified(|closed| {
            if closed.is_some() {
                return false;
            }
            *closed = Some(code);
            true
        });
    }
}

/// Whether `id` is one the end that `dialed` opens: the dialing end's
/// streams are odd and the other end's even, so two opens never collide.
fn opened_by(id: u32, dialed: bool) -> bool {
    id != 0 && (id % 2 == 1) == dialed
}

/// Tells the other end's writer of `id` what this end's reader holds past
/// [`FIRST`], once, when the reader first reads: after this end's open of
/// the stream, or the open it accepted. An end that has no such stream any
/// more, or never took it, drops a credit for it.
fn first_credit(shared: &Shared, id: u32) {
    let more = (WINDOW - FIRST) as u32;
    if more > 0 {
        shared.tell_with(PEER_CREDIT, id, &more.to_be_bytes());
    }
}

/// Makes `id`'s two halves and its entry.
fn halves(shared: &Arc<Shared>, id: u32, priority: i32) -> (Entry, PipeSend, PipeRecv) {
    let (inbound, queued) = mpsc::channel(WINDOW);
    let finished = Arc::new(AtomicBool::new(false));
    let reading = Arc::new(AtomicBool::new(false));
    let credit = Arc::new(Semaphore::new(FIRST));
    let stopped = Arc::new(AtomicBool::new(false));
    let entry = Entry {
        inbound: Some(inbound),
        finished: Arc::clone(&finished),
        reading: Arc::clone(&reading),
        credit: Arc::clone(&credit),
        stopped: Arc::clone(&stopped),
        sending: true,
    };
    let send = PipeSend {
        shared: Arc::clone(shared),
        id,
        priority,
        credit,
        room: shared.outbox.room(priority),
        stopped,
        waiting: None,
        finished: false,
    };
    let recv = PipeRecv {
        shared: Arc::clone(shared),
        id,
        queued,
        chunk: Vec::new(),
        at: 0,
        owed: 0,
        finished,
        reading,
        over: false,
    };
    (entry, send, recv)
}

/// One frame a peer connection read; an error is why the connection ends.
/// It never waits.
pub(super) fn frame_in(
    shared: &Arc<Shared>,
    kind: u8,
    stream: u32,
    payload: Vec<u8>,
) -> Result<(), String> {
    let Side::Peer { dialed } = shared.side else {
        return Err("a peer frame on a connection of another kind".to_owned());
    };
    let state = &shared.peer;
    if !state.greeted.load(Ordering::SeqCst) {
        // The first frame says which frames follow.
        return match (kind, payload.as_slice()) {
            (HELLO, [VERSION]) => {
                state.greeted.store(true, Ordering::SeqCst);
                Ok(())
            }
            (HELLO, [version]) => Err(format!("peer frames of version {version}")),
            _ => Err(format!("a frame of kind {kind} before the greeting")),
        };
    }
    match kind {
        PEER_OPEN => {
            let Ok(priority) = <[u8; 4]>::try_from(payload.as_slice()).map(i32::from_be_bytes)
            else {
                return Err("an open with no priority".to_owned());
            };
            if !opened_by(stream, !dialed) {
                return Err(format!(
                    "an open of stream {stream}, which is not its end's"
                ));
            }
            let mut streams = lock(&state.streams);
            if streams.contains_key(&stream) {
                return Err(format!("a second open of stream {stream}"));
            }
            let incoming = lock(&state.incoming).clone();
            let refused = |shared: &Shared| {
                // Both directions over: its writer fails and its reader ends.
                shared.tell(PEER_STOP, stream);
                shared.tell(PEER_FIN, stream);
            };
            let theirs = streams.keys().filter(|id| opened_by(**id, !dialed)).count();
            let Some(incoming) = incoming.filter(|_| theirs < MAX_THEIRS && carried(priority))
            else {
                drop(streams);
                refused(shared);
                return Ok(());
            };
            let (entry, send, recv) = halves(shared, stream, priority);
            streams.insert(stream, entry);
            drop(streams);
            // Nobody accepts: the halves are dropped, which ends both
            // directions for it. Full only behind an opener that opened and
            // let go that many streams unaccepted.
            match incoming.try_send((send, recv)) {
                Ok(()) => state.unaccepted.store(false, Ordering::SeqCst),
                Err(mpsc::error::TrySendError::Full(_)) => {
                    // The other end can make every open of its this one, so
                    // the log hears of the first.
                    if !state.unaccepted.swap(true, Ordering::SeqCst) {
                        hide_platform::diagnostic!(json!({
                            "component": "link_mux",
                            "kind": "stream.unaccepted",
                            "stream": stream,
                            "waiting": MAX_THEIRS,
                        }));
                    }
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {}
            }
        }
        PEER_DATA => {
            // A writer puts at most `MAX_CHUNK` in a frame, which is what
            // makes a window of frames a bound in bytes: a longer one is
            // not this contract's, whatever the carrier's frames may hold.
            if payload.len() > MAX_CHUNK {
                return Err(format!(
                    "a data frame of {} bytes on stream {stream}, past {MAX_CHUNK}",
                    payload.len()
                ));
            }
            let queue = lock(&state.streams).get(&stream).and_then(|entry| {
                let reading = entry.reading.load(Ordering::SeqCst);
                entry.inbound.clone().map(|queue| (queue, reading))
            });
            // A frame for a direction that already ended crossed its end.
            if let Some((queue, reading)) = queue {
                // What the reader gave credit for: a window once it read,
                // and what every writer starts with before.
                let holds = if reading { WINDOW } else { FIRST };
                let held = queue.max_capacity() - queue.capacity();
                if held >= holds
                    || queue
                        .try_send(payload)
                        .is_err_and(|error| matches!(error, mpsc::error::TrySendError::Full(_)))
                {
                    return Err(format!("stream {stream} sent past its credit"));
                }
            }
        }
        PEER_FIN => {
            let mut streams = lock(&state.streams);
            if let Some(entry) = streams.get_mut(&stream) {
                entry.finished.store(true, Ordering::SeqCst);
                entry.inbound = None;
                if entry.over() {
                    streams.remove(&stream);
                }
            }
        }
        PEER_STOP => {
            let mut streams = lock(&state.streams);
            if let Some(entry) = streams.get_mut(&stream) {
                entry.stopped.store(true, Ordering::SeqCst);
                entry.credit.close();
                entry.sending = false;
                if entry.over() {
                    streams.remove(&stream);
                }
            }
        }
        PEER_CREDIT => {
            let Ok(more) = <[u8; 4]>::try_from(payload.as_slice()).map(u32::from_be_bytes) else {
                return Err("a credit with no count".to_owned());
            };
            if let Some(entry) = lock(&state.streams).get(&stream) {
                // Never more than a window at once, whatever the other end
                // says it took.
                let room = WINDOW.saturating_sub(entry.credit.available_permits());
                entry.credit.add_permits(room.min(more as usize));
            }
        }
        BYE => {
            let code = <[u8; 4]>::try_from(payload.as_slice()).map_or(lost(), u32::from_be_bytes);
            state.close_with(code);
            return Err("closed_by_peer".to_owned());
        }
        _ => return Err(format!("an unexpected frame of kind {kind}")),
    }
    Ok(())
}

/// One machine's end of a peer connection's carrier. Every clone names the
/// same connection, which ends when [`Pipe::close`] is called or its
/// carrier ends, never because a clone was dropped.
#[derive(Clone)]
pub struct Pipe {
    shared: Arc<Shared>,
    dialed: bool,
    next: Arc<AtomicU32>,
}

impl Pipe {
    /// Starts on `carrier`, as the end that made it (`dialed`) or the one
    /// it arrived at; answers the streams the other end opens, in the order
    /// it opened them.
    pub fn start(
        carrier: Carrier,
        dialed: bool,
    ) -> io::Result<(Self, mpsc::Receiver<(PipeSend, PipeRecv)>)> {
        Self::start_on(carrier, dialed, &spawn_thread)
    }

    /// [`Pipe::start`], on threads `spawn` starts.
    fn start_on(
        carrier: Carrier,
        dialed: bool,
        spawn: super::Spawn<'_>,
    ) -> io::Result<(Self, mpsc::Receiver<(PipeSend, PipeRecv)>)> {
        // Room for every stream the other end may have open: a stream that
        // waits to be accepted holds a place among them, so an end that
        // accepts late is still handed each one its opener opened.
        let (incoming, accepted) = mpsc::channel(MAX_THEIRS);
        let shared = start_with(
            Side::Peer { dialed },
            carrier,
            None,
            Vec::new(),
            State::accepting(incoming),
            spawn,
        )?;
        shared.tell_with(HELLO, 0, &[VERSION]);
        Ok((
            Self {
                shared,
                dialed,
                next: Arc::new(AtomicU32::new(if dialed { 1 } else { 2 })),
            },
            accepted,
        ))
    }

    /// Opens a stream; frames of a larger `priority` are written first.
    /// Refused once [`MAX_STREAMS`] streams this end opened hold a place, or
    /// the connection ended, and for a priority no stream kind has, which
    /// the other end would refuse.
    pub fn open(&self, priority: i32) -> io::Result<(PipeSend, PipeRecv)> {
        let shared = &self.shared;
        // Closed is the one word for it: a connection has its code from
        // the moment either end closes it, before its last frame is written
        // or its carrier ended, and it opens nothing from then on.
        if shared.peer.closed.borrow().is_some() {
            return Err(super::ended_error());
        }
        if !carried(priority) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("no stream kind has priority {priority}"),
            ));
        }
        let id = self.next.fetch_add(2, Ordering::SeqCst);
        let (send, recv) = {
            let mut streams = lock(&shared.peer.streams);
            let ours = streams
                .keys()
                .filter(|id| opened_by(**id, self.dialed))
                .count();
            if ours >= MAX_STREAMS {
                return Err(io::Error::new(
                    io::ErrorKind::OutOfMemory,
                    "the connection carries as many streams as it may",
                ));
            }
            let (entry, send, recv) = halves(shared, id, priority);
            streams.insert(id, entry);
            (send, recv)
        };
        // The open goes ahead of every stream's data, so the other end
        // knows the stream before its first frame.
        shared.tell_with(PEER_OPEN, id, &priority.to_be_bytes());
        Ok((send, recv))
    }

    /// Closes the connection: the other end reads `code` as why, after the
    /// frames already waiting ahead of it, and this end reads it at once. A
    /// carrier that takes nothing is ended without the word.
    pub fn close(&self, code: u32) {
        let shared = &self.shared;
        shared.peer.close_with(code);
        if shared.ended.load(Ordering::SeqCst) {
            return;
        }
        if shared
            .outbox
            .control(frame(BYE, 0, &code.to_be_bytes()))
            .is_err()
        {
            shared.end("closed");
            return;
        }
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let shared = Arc::clone(shared);
                runtime.spawn(async move {
                    tokio::time::sleep(BYE_WITHIN).await;
                    shared.end("closed");
                });
            }
            // Nothing here can wait for the word to be written.
            Err(_) => shared.end("closed"),
        }
    }

    /// The code the connection closed with, once it has.
    pub fn ended(&self) -> Option<u32> {
        *self.shared.peer.closed.borrow()
    }

    /// Hears the connection's close.
    pub fn closed(&self) -> watch::Receiver<Option<u32>> {
        self.shared.peer.closed.subscribe()
    }

    /// How many streams hold a place now.
    pub fn streams(&self) -> usize {
        lock(&self.shared.peer.streams).len()
    }
}

type Waiting = Pin<Box<dyn Future<Output = Result<(), tokio::sync::AcquireError>> + Send>>;

/// A stream's writing half. Dropping it finishes the direction, as its
/// shutdown does: the other end reads what was written and then the end.
pub struct PipeSend {
    shared: Arc<Shared>,
    id: u32,
    priority: i32,
    credit: Arc<Semaphore>,
    room: Arc<Semaphore>,
    stopped: Arc<AtomicBool>,
    /// The wait for a frame's credit and its place, kept across polls.
    waiting: Option<Waiting>,
    finished: bool,
}

fn stream_over() -> io::Error {
    io::Error::new(
        io::ErrorKind::BrokenPipe,
        "the stream's other end stopped reading, or the connection ended",
    )
}

impl PipeSend {
    fn dead(&self) -> bool {
        self.stopped.load(Ordering::SeqCst) || self.shared.ended.load(Ordering::SeqCst)
    }

    fn finish(&mut self) {
        if std::mem::replace(&mut self.finished, true) {
            return;
        }
        self.waiting = None;
        if !self.dead() {
            // Behind the stream's own data, so it takes the same way; it
            // takes no place, since a stream sends one.
            let _ = self
                .shared
                .outbox
                .class(self.priority, frame(PEER_FIN, self.id, &[]), false);
        }
        let mut streams = lock(&self.shared.peer.streams);
        if let Some(entry) = streams.get_mut(&self.id) {
            entry.sending = false;
            if entry.over() {
                streams.remove(&self.id);
            }
        }
    }
}

impl AsyncWrite for PipeSend {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        if this.finished || this.dead() {
            return Poll::Ready(Err(stream_over()));
        }
        if buffer.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let waiting = this.waiting.get_or_insert_with(|| {
            let (credit, room) = (Arc::clone(&this.credit), Arc::clone(&this.room));
            Box::pin(async move {
                // The reader's credit first: a stream whose reader is slow
                // takes no place among its priority's frames meanwhile.
                credit.acquire_owned().await?.forget();
                room.acquire_owned().await?.forget();
                Ok(())
            })
        });
        match waiting.as_mut().poll(context) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(waited) => {
                this.waiting = None;
                if waited.is_err() {
                    return Poll::Ready(Err(stream_over()));
                }
                let taken = buffer.len().min(MAX_CHUNK);
                let sent = frame(PEER_DATA, this.id, &buffer[..taken]);
                Poll::Ready(
                    this.shared
                        .outbox
                        .class(this.priority, sent, true)
                        .map(|()| taken),
                )
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.finish();
        Poll::Ready(Ok(()))
    }
}

impl Drop for PipeSend {
    fn drop(&mut self) {
        self.finish();
    }
}

/// A stream's reading half. Dropping it before the other end finished stops
/// the direction: the other end's next write fails.
pub struct PipeRecv {
    shared: Arc<Shared>,
    id: u32,
    queued: mpsc::Receiver<Vec<u8>>,
    /// The frame being read, and how far.
    chunk: Vec<u8>,
    at: usize,
    /// Frames taken whose credit has not been given back yet.
    owed: u32,
    finished: Arc<AtomicBool>,
    /// The first read was made, and the first credit given with it.
    reading: Arc<AtomicBool>,
    /// The direction's end was read.
    over: bool,
}

impl PipeRecv {
    /// Gives the writer back the credit of the frames taken, [`CREDIT_EVERY`]
    /// at a time, so a stream of small frames costs one answer per eight.
    fn took_one(&mut self) {
        self.owed += 1;
        if self.owed as usize >= CREDIT_EVERY {
            self.shared
                .tell_with(PEER_CREDIT, self.id, &self.owed.to_be_bytes());
            self.owed = 0;
        }
    }
}

impl AsyncRead for PipeRecv {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        // Said before the frames it allows can arrive: the reader holds a
        // window from here.
        if !this.reading.swap(true, Ordering::SeqCst) {
            first_credit(&this.shared, this.id);
        }
        loop {
            if this.at < this.chunk.len() {
                let taken = buffer.remaining().min(this.chunk.len() - this.at);
                buffer.put_slice(&this.chunk[this.at..this.at + taken]);
                this.at += taken;
                if this.at == this.chunk.len() {
                    this.chunk.clear();
                    this.at = 0;
                    this.took_one();
                }
                return Poll::Ready(Ok(()));
            }
            if this.over {
                return Poll::Ready(Ok(()));
            }
            match this.queued.poll_recv(context) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Some(chunk)) if chunk.is_empty() => this.took_one(),
                Poll::Ready(Some(chunk)) => {
                    this.chunk = chunk;
                    this.at = 0;
                }
                Poll::Ready(None) => {
                    this.over = true;
                    return Poll::Ready(match this.finished.load(Ordering::SeqCst) {
                        true => Ok(()),
                        false => Err(io::Error::new(
                            io::ErrorKind::ConnectionReset,
                            "the connection ended before the stream did",
                        )),
                    });
                }
            }
        }
    }
}

impl Drop for PipeRecv {
    fn drop(&mut self) {
        let stop = {
            let mut streams = lock(&self.shared.peer.streams);
            let Some(entry) = streams.get_mut(&self.id) else {
                return;
            };
            // Still open at this end: the other end is told to stop.
            let stop = entry.inbound.take().is_some();
            if entry.over() {
                streams.remove(&self.id);
            }
            stop
        };
        if stop {
            self.shared.tell(PEER_STOP, self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hide_platform::ipc::LocalStream;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A hang guard, never a pause.
    const WITHIN: Duration = Duration::from_secs(20);

    async fn within<T>(what: &str, wait: impl Future<Output = T>) -> T {
        tokio::time::timeout(WITHIN, wait)
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
    }

    type Accepted = mpsc::Receiver<(PipeSend, PipeRecv)>;

    /// Two ends joined by a local pair, as a carrier joins two machines.
    fn joined() -> (Pipe, Accepted, Pipe, Accepted) {
        let (near, far) = LocalStream::pair().unwrap();
        let (dialer, dialer_accepts) = Pipe::start(near.into(), true).unwrap();
        let (acceptor, acceptor_accepts) = Pipe::start(far.into(), false).unwrap();
        (dialer, dialer_accepts, acceptor, acceptor_accepts)
    }

    async fn until(what: &str, done: impl Fn() -> bool) {
        within(what, async {
            while !done() {
                tokio::task::yield_now().await;
            }
        })
        .await;
    }

    /// Either end opens a stream, bytes cross both ways, and each direction
    /// ends on its own: a finished writer is an end of stream for its
    /// reader while the other direction goes on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn either_end_opens_a_stream_and_each_direction_ends_on_its_own() {
        let (dialer, mut dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        let (mut send, mut recv) = dialer.open(0).unwrap();
        send.write_all(b"ask").await.unwrap();
        send.shutdown().await.unwrap();
        let (mut their_send, mut their_recv) =
            within("the stream", acceptor_accepts.recv()).await.unwrap();
        let mut asked = Vec::new();
        within("the ask", their_recv.read_to_end(&mut asked))
            .await
            .unwrap();
        assert_eq!(asked, b"ask");
        // The other direction is still open after the first one ended.
        their_send.write_all(b"answer").await.unwrap();
        drop(their_send);
        let mut answered = Vec::new();
        within("the answer", recv.read_to_end(&mut answered))
            .await
            .unwrap();
        assert_eq!(answered, b"answer");
        drop((recv, their_recv));
        until("the stream's places", || {
            dialer.streams() == 0 && acceptor.streams() == 0
        })
        .await;

        // The accepting end opens one too, with an id of its own.
        let (mut send, _recv) = acceptor.open(0).unwrap();
        send.write_all(b"back").await.unwrap();
        let (_their_send, mut their_recv) =
            within("the stream", dialer_accepts.recv()).await.unwrap();
        let mut back = [0_u8; 4];
        within("the bytes", their_recv.read_exact(&mut back))
            .await
            .unwrap();
        assert_eq!(&back, b"back");
    }

    /// A reader that takes nothing holds its writer after a window, holds
    /// no other stream, and loses nothing: what was written arrives whole
    /// once it reads.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_slow_reader_holds_its_own_writer_and_no_other_stream() {
        let (dialer, _dialer_accepts, _acceptor, mut acceptor_accepts) = joined();
        let (mut slow, _slow_recv) = dialer.open(0).unwrap();
        let (_held_send, mut held_recv) = within("the slow stream", acceptor_accepts.recv())
            .await
            .unwrap();
        let chunk = vec![7_u8; MAX_CHUNK];
        let total = 4 * WINDOW * MAX_CHUNK;
        let writing = tokio::spawn(async move {
            for _ in 0..4 * WINDOW {
                slow.write_all(&chunk).await.unwrap();
            }
            slow.shutdown().await.unwrap();
        });
        // Another stream of the same priority crosses while the first one's
        // writer waits for its reader.
        let (mut other, _other_recv) = dialer.open(0).unwrap();
        other.write_all(b"through").await.unwrap();
        let (_other_send, mut other_recv) = within("the other stream", acceptor_accepts.recv())
            .await
            .unwrap();
        let mut through = [0_u8; 7];
        within(
            "the other stream's bytes",
            other_recv.read_exact(&mut through),
        )
        .await
        .unwrap();
        assert_eq!(&through, b"through");
        assert!(!writing.is_finished(), "the writer never waited for credit");
        let mut read = Vec::new();
        within("the held bytes", held_recv.read_to_end(&mut read))
            .await
            .unwrap();
        assert_eq!(read.len(), total);
        assert!(read.iter().all(|byte| *byte == 7));
        within("the writer", writing).await.unwrap();
    }

    /// A reader that goes away fails its writer's next write and frees the
    /// stream's place; the connection and its other streams go on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_reader_that_goes_away_fails_its_writer_and_frees_the_place() {
        let (dialer, _dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        let (mut send, recv) = dialer.open(0).unwrap();
        send.write_all(b"x").await.unwrap();
        let (their_send, their_recv) = within("the stream", acceptor_accepts.recv()).await.unwrap();
        drop(their_recv);
        within("the writer's failure", async {
            let chunk = vec![0_u8; MAX_CHUNK];
            while send.write_all(&chunk).await.is_ok() {}
        })
        .await;
        drop((send, recv, their_send));
        until("the stream's places", || {
            dialer.streams() == 0 && acceptor.streams() == 0
        })
        .await;
        assert!(dialer.ended().is_none());
        let (mut send, _recv) = dialer.open(0).unwrap();
        send.write_all(b"on").await.unwrap();
        let (_their_send, mut their_recv) = within("the next stream", acceptor_accepts.recv())
            .await
            .unwrap();
        let mut on = [0_u8; 2];
        within("its bytes", their_recv.read_exact(&mut on))
            .await
            .unwrap();
    }

    /// A close says why to the other end, and ends every stream there: a
    /// reader that was not finished reads a loss, never an end of stream.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_close_is_read_with_its_code_and_ends_every_stream() {
        let (dialer, _dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        let (mut send, _recv) = dialer.open(0).unwrap();
        send.write_all(b"x").await.unwrap();
        let (mut their_send, mut their_recv) =
            within("the stream", acceptor_accepts.recv()).await.unwrap();
        let mut closed = acceptor.closed();
        dialer.close(7);
        assert_eq!(dialer.ended(), Some(7));
        let code = within("the close", closed.wait_for(Option::is_some))
            .await
            .map(|code| *code)
            .unwrap();
        assert_eq!(code, Some(7));
        let mut rest = Vec::new();
        let read = within("the reader's end", their_recv.read_to_end(&mut rest)).await;
        assert_eq!(read.unwrap_err().kind(), io::ErrorKind::ConnectionReset);
        assert!(their_send.write_all(b"y").await.is_err());
        assert!(acceptor.open(0).is_err());
        assert!(
            within("no more streams", acceptor_accepts.recv())
                .await
                .is_none()
        );
    }

    /// A carrier that ends with no word reads as lost on the end that is
    /// left.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_carrier_that_just_ends_reads_as_lost() {
        let (near, far) = LocalStream::pair().unwrap();
        let (dialer, _accepts) = Pipe::start(near.into(), true).unwrap();
        let mut closed = dialer.closed();
        far.shutdown_handle().shutdown();
        let code = within("the end", closed.wait_for(Option::is_some))
            .await
            .map(|code| *code)
            .unwrap();
        assert_eq!(code, Some(lost()));
    }

    /// An end that speaks other frames, or none, is not a connection: the
    /// first frame decides.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_end_that_speaks_other_frames_is_refused_at_its_first() {
        use std::io::Write;
        for first in [
            frame(HELLO, 0, &[VERSION + 1]),
            frame(PEER_OPEN, 1, &[0; 4]),
        ] {
            let (near, mut far) = LocalStream::pair().unwrap();
            let (acceptor, _accepts) = Pipe::start(near.into(), false).unwrap();
            let mut closed = acceptor.closed();
            far.write_all(&first).unwrap();
            let code = within("the refusal", closed.wait_for(Option::is_some))
                .await
                .map(|code| *code)
                .unwrap();
            assert_eq!(code, Some(lost()));
        }
    }

    /// An end's own stream past the cap is refused, and a place freed is a
    /// place for the next, which the other end takes though the freed
    /// stream's last frame is still behind the open.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stream_past_the_cap_is_refused_until_a_place_is_free() {
        let (dialer, _dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        let mut held = Vec::new();
        let mut theirs = Vec::new();
        for _ in 0..MAX_STREAMS {
            held.push(dialer.open(0).unwrap());
            theirs.push(within("the stream", acceptor_accepts.recv()).await.unwrap());
        }
        assert_eq!(
            dialer.open(0).map(drop).unwrap_err().kind(),
            io::ErrorKind::OutOfMemory
        );
        // The other end's own streams are counted on their own.
        let (_send, _recv) = acceptor.open(0).unwrap();
        held.pop();
        let (mut send, _recv) = dialer.open(0).unwrap();
        send.write_all(b"x").await.unwrap();
        let (_their_send, mut their_recv) = within("the next stream", acceptor_accepts.recv())
            .await
            .unwrap();
        let mut taken = [0_u8; 1];
        within("its byte", their_recv.read_exact(&mut taken))
            .await
            .unwrap();
    }

    /// An end that accepts late is handed every stream its opener opened
    /// meanwhile, each with what was written on it: a stream that waits to
    /// be accepted is not ended for waiting.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn streams_opened_before_any_is_accepted_are_all_handed_over() {
        let (dialer, _dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        let mut opened = Vec::new();
        for number in 0..MAX_STREAMS as u8 {
            let (mut send, recv) = dialer.open(0).unwrap();
            send.write_all(&[number]).await.unwrap();
            opened.push((send, recv));
        }
        until("every open to arrive", || acceptor.streams() == MAX_STREAMS).await;
        let mut numbers = Vec::new();
        for _ in 0..MAX_STREAMS {
            let (_send, mut recv) = within("a stream", acceptor_accepts.recv()).await.unwrap();
            let mut number = [0_u8; 1];
            within("its byte", recv.read_exact(&mut number))
                .await
                .expect("a stream that waited to be accepted was ended");
            numbers.push(number[0]);
        }
        numbers.sort_unstable();
        assert_eq!(numbers, (0..MAX_STREAMS as u8).collect::<Vec<_>>());
    }

    /// A data frame is at most [`MAX_CHUNK`], which is what makes a window
    /// of frames a bound in bytes: one of exactly that length is taken, and
    /// one a byte longer ends the connection, as a frame past its credit
    /// does.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_data_frame_longer_than_a_writers_ends_the_connection() {
        use std::io::Write;
        let (near, mut far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        far.write_all(&frame(HELLO, 0, &[VERSION])).unwrap();
        far.write_all(&frame(PEER_OPEN, 1, &[0; 4])).unwrap();
        let (_send, mut recv) = within("the stream", accepts.recv()).await.unwrap();
        far.write_all(&frame(PEER_DATA, 1, &vec![7_u8; MAX_CHUNK]))
            .unwrap();
        let mut whole = vec![0_u8; MAX_CHUNK];
        within("a writer's longest frame", recv.read_exact(&mut whole))
            .await
            .unwrap();
        assert!(acceptor.ended().is_none());
        far.write_all(&frame(PEER_DATA, 1, &vec![7_u8; MAX_CHUNK + 1]))
            .unwrap();
        until("the connection to end", || acceptor.ended().is_some()).await;
        let mut more = [0_u8; 1];
        assert!(
            within("the stream's end", recv.read_exact(&mut more))
                .await
                .is_err(),
            "a byte of the longer frame was taken"
        );
    }

    /// The other end of a connection as the first released builds are
    /// (v1.2.12, v1.2.13), written from their rules rather than from this
    /// build's constants: its reader holds 16 frames and a 17th unread ends
    /// the connection, it gives 8 frames' credit back each 8 it takes, its
    /// writer starts with 16 credits and adds of a credit only what brings
    /// it back to 16, and a credit for a stream it does not have is
    /// dropped.
    struct Released {
        far: LocalStream,
        /// Frames of its reader's stream that arrived and were not taken.
        unread: usize,
        /// Frames taken whose credit was not given back yet.
        owed: u32,
        /// What its writer may still send.
        credit: usize,
        /// Bytes its reader took, in order.
        took: Vec<u8>,
        /// Whether the other end finished the stream its reader reads.
        finished: bool,
    }

    const RELEASED_WINDOW: usize = 16;

    impl Released {
        fn greeted(mut far: LocalStream) -> Self {
            use std::io::Write;
            far.write_all(&frame(HELLO, 0, &[1])).unwrap();
            let mut end = Self {
                far,
                unread: 0,
                owed: 0,
                credit: RELEASED_WINDOW,
                took: Vec::new(),
                finished: false,
            };
            assert_eq!(end.next(None), (HELLO, 0, vec![1]));
            end
        }

        fn say(&mut self, kind: u8, stream: u32, payload: &[u8]) {
            use std::io::Write;
            self.far.write_all(&frame(kind, stream, payload)).unwrap();
        }

        /// The next frame, applied as a released end applies it: `has` is
        /// the stream it has, and any other stream is one it does not
        /// have, whose frames it drops.
        fn next(&mut self, has: Option<u32>) -> (u8, u32, Vec<u8>) {
            use std::io::Read;
            let mut header = [0_u8; 9];
            self.far.read_exact(&mut header).unwrap();
            let stream = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
            let length = u32::from_be_bytes([header[5], header[6], header[7], header[8]]);
            let mut payload = vec![0_u8; length as usize];
            self.far.read_exact(&mut payload).unwrap();
            match header[0] {
                PEER_DATA if has == Some(stream) => {
                    self.unread += 1;
                    assert!(
                        self.unread <= RELEASED_WINDOW,
                        "a frame past what a released reader holds: it ends the connection here"
                    );
                    // Taken at once after it was counted: the reader is
                    // slow by how late it gives the credit back, below.
                    self.took.extend_from_slice(&payload);
                }
                PEER_FIN if has == Some(stream) => self.finished = true,
                PEER_CREDIT if has == Some(stream) => {
                    let more = u32::from_be_bytes(payload.clone().try_into().unwrap()) as usize;
                    let room = RELEASED_WINDOW - self.credit;
                    self.credit += room.min(more);
                }
                _ => {}
            }
            (header[0], stream, payload)
        }

        /// Takes what arrived: 8 frames' credit back each 8 taken.
        fn take(&mut self, stream: u32) {
            while self.unread > 0 {
                self.unread -= 1;
                self.owed += 1;
                if self.owed as usize >= RELEASED_WINDOW / 2 {
                    let owed = self.owed.to_be_bytes();
                    self.say(PEER_CREDIT, stream, &owed);
                    self.owed = 0;
                }
            }
        }
    }

    fn flood(frames: usize) -> Vec<u8> {
        (0..frames * MAX_CHUNK).map(|at| (at / 251) as u8).collect()
    }

    /// A writer of this build floods a reader of a released build, which
    /// holds 16 frames and ends the whole connection at a 17th: the writer
    /// keeps to 16 unread because that reader never says it holds more, the
    /// bytes arrive whole, and the connection goes on. The released end
    /// accepted the stream here; this build's first credit for it changes
    /// nothing at an end whose window is 16.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_writer_keeps_to_what_a_released_reader_holds() {
        let (near, far) = LocalStream::pair().unwrap();
        let (dialer, _accepts) = Pipe::start(near.into(), true).unwrap();
        let sent = flood(4 * WINDOW);
        let (mut send, _recv) = dialer.open(0).unwrap();
        let writing = {
            let sent = sent.clone();
            tokio::spawn(async move {
                send.write_all(&sent).await.unwrap();
                send.shutdown().await.unwrap();
            })
        };
        let total = sent.len();
        let took = tokio::task::spawn_blocking(move || {
            let mut released = Released::greeted(far);
            assert_eq!(released.next(None).0, PEER_OPEN);
            while !released.finished {
                // Everything it may be sent before it gives any credit back
                // has arrived, or the stream ended: a 17th frame would be
                // read here, before this end said anything more.
                while released.unread < RELEASED_WINDOW
                    && !released.finished
                    && released.took.len() < total
                {
                    released.next(Some(1));
                }
                if released.took.len() == total && !released.finished {
                    released.next(Some(1));
                }
                released.take(1);
            }
            released
        });
        within("the flood", writing).await.unwrap();
        // Held to the end: its carrier going would end the connection.
        let released = within("the released reader", took).await.unwrap();
        assert!(released.took == sent, "the bytes differ");
        assert!(dialer.ended().is_none(), "the connection ended");
    }

    /// The reverse: a writer of a released build floods a reader of this
    /// build. It starts with 16 credits and takes of this reader's first
    /// credit only what it had used, so it never holds more than 16; the
    /// bytes arrive whole and the connection goes on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_released_writer_floods_a_reader_of_this_build() {
        let (near, far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        let sent = flood(4 * WINDOW);
        let writing = {
            let sent = sent.clone();
            tokio::task::spawn_blocking(move || {
                let mut released = Released::greeted(far);
                released.say(PEER_OPEN, 1, &[0; 4]);
                for chunk in sent.chunks(MAX_CHUNK) {
                    while released.credit == 0 {
                        released.next(Some(1));
                    }
                    released.credit -= 1;
                    released.say(PEER_DATA, 1, chunk);
                }
                released.say(PEER_FIN, 1, &[]);
                released
            })
        };
        let (_send, mut recv) = within("the stream", accepts.recv()).await.unwrap();
        let mut took = Vec::new();
        within("the flood", recv.read_to_end(&mut took))
            .await
            .unwrap();
        let _released = within("the released writer", writing).await.unwrap();
        assert!(took == sent, "the bytes differ");
        assert!(acceptor.ended().is_none(), "the connection ended");
    }

    /// This build's first credit meets a released end that does not have
    /// the stream, in both orders, and the connection goes on: an acceptor
    /// that refused the open (it answers a stop and a finish and keeps no
    /// entry), and an opener that let its stream go before the credit
    /// arrived. A released end drops a credit for a stream it does not
    /// have; a stream after each still carries bytes.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_first_credit_for_a_stream_a_released_end_does_not_have_is_dropped() {
        // The released end refuses this build's open.
        let (near, far) = LocalStream::pair().unwrap();
        let (dialer, _accepts) = Pipe::start(near.into(), true).unwrap();
        let (mut refused, mut refused_recv) = dialer.open(0).unwrap();
        let (mut kept, _kept_recv) = dialer.open(0).unwrap();
        let released = tokio::task::spawn_blocking(move || {
            let mut released = Released::greeted(far);
            assert_eq!(released.next(None), (PEER_OPEN, 1, vec![0; 4]));
            released.say(PEER_STOP, 1, &[]);
            released.say(PEER_FIN, 1, &[]);
            // The credit for the stream it refused, and the second open
            // with its credit: none is a frame it ends the connection on.
            let mut heard = Vec::new();
            while released.took.is_empty() {
                let (kind, stream, _) = released.next(Some(3));
                heard.push((kind, stream));
            }
            (heard, released)
        });
        // This end's reader of the refused stream reads: its first credit
        // goes to an end that has no such stream.
        let mut nothing = Vec::new();
        within(
            "the refused stream's end",
            refused_recv.read_to_end(&mut nothing),
        )
        .await
        .unwrap();
        until("the refusal", || dialer.streams() == 1).await;
        assert!(refused.write_all(b"no").await.is_err() || refused.flush().await.is_err());
        kept.write_all(b"yes").await.unwrap();
        let (heard, released) = within("the released end", released).await.unwrap();
        assert!(heard.contains(&(PEER_CREDIT, 1)), "{heard:?}");
        assert_eq!(released.took, b"yes");
        assert!(dialer.ended().is_none(), "the connection ended");

        // The released end opened a stream and let it go at once.
        let (near, far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        let released = tokio::task::spawn_blocking(move || {
            let mut released = Released::greeted(far);
            released.say(PEER_OPEN, 1, &[0; 4]);
            released.say(PEER_FIN, 1, &[]);
            released.say(PEER_STOP, 1, &[]);
            // This build's credit for the stream that is gone.
            let mut heard = Vec::new();
            while !heard.contains(&(PEER_CREDIT, 1)) {
                let (kind, stream, _) = released.next(None);
                heard.push((kind, stream));
            }
            released.say(PEER_OPEN, 3, &[0; 4]);
            released.say(PEER_DATA, 3, b"yes");
            released
        });
        let (_gone_send, mut gone) = within("the stream let go", accepts.recv()).await.unwrap();
        let mut nothing = Vec::new();
        within("its end", gone.read_to_end(&mut nothing))
            .await
            .unwrap();
        assert!(nothing.is_empty());
        let (_send, mut recv) = within("the next stream", accepts.recv()).await.unwrap();
        let mut yes = [0_u8; 3];
        within("its bytes", recv.read_exact(&mut yes))
            .await
            .unwrap();
        assert_eq!(&yes, b"yes");
        let _released = within("the released end", released).await.unwrap();
        assert!(acceptor.ended().is_none(), "the connection ended");
    }

    /// Two ends of this build reach the whole window on a stream either of
    /// them opens, in both directions: each writer has [`FIRST`] frames
    /// while nobody read, and [`WINDOW`] once its reader reads, which a
    /// read that waits before any frame arrived already is. With the
    /// window a writer sends [`WINDOW`] frames to a reader that takes one
    /// byte, and has no credit left.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn two_ends_of_this_build_reach_the_whole_window_on_a_stream_either_opens() {
        let (dialer, mut dialer_accepts, acceptor, mut acceptor_accepts) = joined();
        for from_dialer in [true, false] {
            let (opener, accepts) = match from_dialer {
                true => (&dialer, &mut acceptor_accepts),
                false => (&acceptor, &mut dialer_accepts),
            };
            let (mut send, mut recv) = opener.open(0).unwrap();
            let (their_send, mut their_recv) = within("the stream", accepts.recv()).await.unwrap();
            assert_eq!(send.credit.available_permits(), FIRST);
            assert_eq!(their_send.credit.available_permits(), FIRST);
            // Each reader waits for a byte that has not been sent.
            let reading = tokio::spawn(async move {
                let mut byte = [0_u8; 1];
                recv.read_exact(&mut byte).await.map(|_| recv)
            });
            let their_reading = tokio::spawn(async move {
                let mut byte = [0_u8; 1];
                their_recv.read_exact(&mut byte).await.map(|_| their_recv)
            });
            until("each writer's whole window", || {
                send.credit.available_permits() == WINDOW
                    && their_send.credit.available_permits() == WINDOW
            })
            .await;
            let chunk = vec![7_u8; MAX_CHUNK];
            for _ in 0..WINDOW {
                within("a frame of the window", send.write_all(&chunk))
                    .await
                    .unwrap();
            }
            within("the window's last frame", send.flush())
                .await
                .unwrap();
            // The reader took one byte of the first frame and gave nothing
            // back for it: the next frame waits for its reader.
            let _their_recv = within("the first byte", their_reading)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(send.credit.available_permits(), 0);
            reading.abort();
        }
    }

    /// A stream nobody read holds [`FIRST`] frames against any writer: an
    /// end that fills every place this end has for its streams, each to
    /// that many, is carried, and one frame more on a stream nobody read
    /// ends the connection, as one past a window does on a stream that is
    /// read. So what waits to be accepted is bounded by a count, 144
    /// streams of 16 frames, before this end's reader said anything.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stream_nobody_read_holds_what_every_writer_starts_with() {
        use std::io::Write;
        let (near, mut far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        let last = 2 * MAX_THEIRS as u32 - 1;
        let filling = tokio::task::spawn_blocking(move || {
            far.write_all(&frame(HELLO, 0, &[VERSION])).unwrap();
            for opened in 0..MAX_THEIRS as u32 {
                let stream = 2 * opened + 1;
                far.write_all(&frame(PEER_OPEN, stream, &[0; 4])).unwrap();
                for _ in 0..FIRST {
                    far.write_all(&frame(PEER_DATA, stream, &[stream as u8]))
                        .unwrap();
                }
            }
            far
        });
        let mut far = within("the filling end", filling).await.unwrap();
        // The last stream opened is the last one handed over, with every
        // frame before it taken: all of them were held.
        let mut held = Vec::new();
        for _ in 0..MAX_THEIRS {
            held.push(within("a stream", accepts.recv()).await.unwrap());
        }
        assert_eq!(acceptor.streams(), MAX_THEIRS);
        let (_send, mut recv) = held.pop().unwrap();
        let mut bytes = [0_u8; FIRST];
        within("the last stream's frames", recv.read_exact(&mut bytes))
            .await
            .unwrap();
        assert_eq!(bytes, [last as u8; FIRST]);
        assert!(acceptor.ended().is_none(), "the connection ended");
        far.write_all(&frame(PEER_DATA, 1, &[1])).unwrap();
        until("the connection to end", || acceptor.ended().is_some()).await;
    }

    /// A carrier's writing side that writes nothing while it is held.
    struct Gated {
        to: LocalStream,
        held: Arc<(Mutex<bool>, std::sync::Condvar)>,
    }

    impl io::Write for Gated {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let (held, released) = &*self.held;
            let mut held = lock(held);
            while *held {
                held = released
                    .wait(held)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            drop(held);
            io::Write::write(&mut self.to, bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            io::Write::flush(&mut self.to)
        }
    }

    /// Readers that each take a whole window while this end's carrier
    /// writes nothing owe a credit for each [`CREDIT_EVERY`] frames, all
    /// waiting at once: more streams than the 16 whose credits filled the
    /// 256 answers an end was once held to. The connection stays, every
    /// writer has its window back once the carrier writes again, and a new
    /// stream is carried.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn readers_quicker_than_their_carrier_keep_the_connection() {
        const STREAMS: usize = 24;
        const _: () = assert!(STREAMS * (WINDOW / CREDIT_EVERY) > 256);
        let (near, far) = LocalStream::pair().unwrap();
        let (dialer, _dialer_accepts) = Pipe::start(near.into(), true).unwrap();
        let held = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
        let end = far.shutdown_handle();
        let carrier = Carrier::new(
            far.duplicate(),
            Gated {
                to: far,
                held: Arc::clone(&held),
            },
            move || end.shutdown(),
        );
        let (acceptor, mut accepts) = Pipe::start(carrier, false).unwrap();
        let chunk = vec![7_u8; MAX_CHUNK];
        let mut writers = Vec::new();
        let mut readers = Vec::new();
        for _ in 0..STREAMS {
            let (mut send, recv) = dialer.open(0).unwrap();
            let (their_send, mut their_recv) = within("the stream", accepts.recv()).await.unwrap();
            // The reader's first read gives the window; the rest of it is
            // then written with nothing more read.
            send.write_all(&chunk).await.unwrap();
            let mut byte = [0_u8; 1];
            within("the first byte", their_recv.read_exact(&mut byte))
                .await
                .unwrap();
            for _ in 1..WINDOW {
                within("a frame of the window", send.write_all(&chunk))
                    .await
                    .unwrap();
            }
            within("the window's last frame", send.flush())
                .await
                .unwrap();
            assert_eq!(send.credit.available_permits(), 0);
            writers.push((send, recv));
            readers.push((their_send, their_recv));
        }
        *lock(&held.0) = true;
        let mut rest = vec![0_u8; WINDOW * MAX_CHUNK - 1];
        for (_, their_recv) in &mut readers {
            within("a held window", their_recv.read_exact(&mut rest))
                .await
                .unwrap();
        }
        assert!(acceptor.ended().is_none(), "the connection ended");
        *lock(&held.0) = false;
        held.1.notify_all();
        until("every writer's window", || {
            writers
                .iter()
                .all(|(send, _)| send.credit.available_permits() == WINDOW)
        })
        .await;
        let (mut send, _recv) = dialer.open(0).unwrap();
        send.write_all(b"after").await.unwrap();
        let (_their_send, mut their_recv) =
            within("a stream after it", accepts.recv()).await.unwrap();
        let mut after = [0_u8; 5];
        within("its bytes", their_recv.read_exact(&mut after))
            .await
            .unwrap();
        assert_eq!(&after, b"after");
        assert!(dialer.ended().is_none() && acceptor.ended().is_none());
    }

    /// The room for streams that wait to be accepted is full only behind an
    /// end that opened and let go that many unaccepted: the next one it
    /// opens is refused, both its directions over, the connection goes on,
    /// the ones that waited are all handed over, and the log is told of the
    /// first refusal of an episode, not of each.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stream_past_the_room_to_wait_in_is_refused_and_said_once() {
        let (near, far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        let refused = [2 * MAX_THEIRS as u32 + 1, 2 * MAX_THEIRS as u32 + 3];
        let opening = tokio::task::spawn_blocking(move || {
            let mut released = Released::greeted(far);
            // Opened and let go, so none holds a place among the streams,
            // and each still waits to be accepted.
            for opened in 0..MAX_THEIRS as u32 {
                let stream = 2 * opened + 1;
                released.say(PEER_OPEN, stream, &[0; 4]);
                released.say(PEER_FIN, stream, &[]);
                released.say(PEER_STOP, stream, &[]);
            }
            let mut heard = Vec::new();
            for stream in refused {
                released.say(PEER_OPEN, stream, &[0; 4]);
                while !(heard.contains(&(PEER_STOP, stream)) && heard.contains(&(PEER_FIN, stream)))
                {
                    let (kind, stream, _) = released.next(None);
                    heard.push((kind, stream));
                }
            }
            released
        });
        let mut released = within("the opening end", opening).await.unwrap();
        assert!(acceptor.shared.peer.unaccepted.load(Ordering::SeqCst));
        assert!(acceptor.ended().is_none(), "the connection ended");
        for _ in 0..MAX_THEIRS {
            within("a stream that waited", accepts.recv())
                .await
                .unwrap();
        }
        // Room again: the next open is handed over, and a refusal after it
        // would be a new episode.
        let next = 2 * MAX_THEIRS as u32 + 5;
        released.say(PEER_OPEN, next, &[0; 4]);
        released.say(PEER_DATA, next, b"yes");
        let (_send, mut recv) = within("the next stream", accepts.recv()).await.unwrap();
        let mut yes = [0_u8; 3];
        within("its bytes", recv.read_exact(&mut yes))
            .await
            .unwrap();
        assert_eq!(&yes, b"yes");
        assert!(!acceptor.shared.peer.unaccepted.load(Ordering::SeqCst));
    }

    /// An end that opens past what this end holds a place for is refused
    /// stream by stream: both directions of the stream are over for it, and
    /// the connection goes on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_other_ends_stream_past_what_is_held_is_refused() {
        use std::io::{Read, Write};
        let (near, mut far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        far.write_all(&frame(HELLO, 0, &[VERSION])).unwrap();
        let mut held = Vec::new();
        for opened in 0..MAX_THEIRS as u32 {
            far.write_all(&frame(PEER_OPEN, 2 * opened + 1, &[0; 4]))
                .unwrap();
            held.push(within("the stream", accepts.recv()).await.unwrap());
        }
        let past = 2 * MAX_THEIRS as u32 + 1;
        far.write_all(&frame(PEER_OPEN, past, &[0; 4])).unwrap();
        far.set_read_timeout(Some(WITHIN)).unwrap();
        let reading = tokio::task::spawn_blocking(move || {
            let mut said = Vec::new();
            while said.len() < 2 {
                let mut header = [0_u8; 9];
                far.read_exact(&mut header).unwrap();
                let stream = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
                let length = u32::from_be_bytes([header[5], header[6], header[7], header[8]]);
                far.read_exact(&mut vec![0_u8; length as usize]).unwrap();
                if stream == past {
                    said.push(header[0]);
                }
            }
            (said, far)
        });
        let (said, _far) = within("the refusal", reading).await.unwrap();
        assert_eq!(said, [PEER_STOP, PEER_FIN]);
        assert_eq!(acceptor.streams(), MAX_THEIRS);
        assert!(acceptor.ended().is_none());
    }

    /// An open the carrier already holds when the connection starts is
    /// taken: where the other end's streams go is in place before the
    /// thread that reads the carrier runs. The start here returns only once
    /// that thread has read all the carrier held, the order in which a
    /// stream was once refused for arriving first.
    #[test]
    fn an_open_the_carrier_holds_at_the_start_is_accepted() {
        /// The other end's greeting and first open, then a word that its
        /// reader came back for more (both frames are behind it then), and
        /// nothing until the carrier is ended.
        struct Holding {
            said: io::Cursor<Vec<u8>>,
            read: Option<std::sync::mpsc::Sender<()>>,
            ended: std::sync::mpsc::Receiver<()>,
        }

        impl io::Read for Holding {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                let held = io::Read::read(&mut self.said, buffer)?;
                if held > 0 {
                    return Ok(held);
                }
                if let Some(read) = self.read.take() {
                    let _ = read.send(());
                }
                // Ends when the carrier's end drops the sender.
                let _ = self.ended.recv();
                Ok(0)
            }
        }

        let mut said = frame(HELLO, 0, &[VERSION]);
        said.extend(frame(PEER_OPEN, 1, &0_i32.to_be_bytes()));
        let (read, drained) = std::sync::mpsc::channel();
        let (end, ended) = std::sync::mpsc::channel();
        let end = Mutex::new(Some(end));
        let carrier = Carrier::new(
            Holding {
                said: io::Cursor::new(said),
                read: Some(read),
                ended,
            },
            io::sink(),
            move || drop(lock(&end).take()),
        );
        let spawn = |name: &str, work: Box<dyn FnOnce() + Send>| {
            let started = spawn_thread(name, work)?;
            if name == "link-mux-frames" {
                drained
                    .recv_timeout(WITHIN)
                    .expect("the reader read what the carrier held");
            }
            Ok(started)
        };
        let (acceptor, mut accepts) = Pipe::start_on(carrier, false, &spawn).unwrap();
        let (send, _recv) = accepts
            .try_recv()
            .expect("the stream the carrier held is accepted");
        assert_eq!(send.id, 1);
        assert_eq!(acceptor.streams(), 1);
        acceptor.close(lost());
    }

    /// The other end's close says why in its last frame, and this end's
    /// writer can fail on the carrier that end already ended before its
    /// reader reads the frame. The connection still closes with the code:
    /// a failed write gives up writing and leaves the end to the reader.
    /// The reader here gets the frames only once the writer is done with
    /// the carrier, the order that read a close as a lost connection.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_close_is_read_with_its_code_though_a_write_failed_first() {
        /// A carrier's writing direction after the other end ended it;
        /// dropping it lets the reader on.
        struct Broken {
            _done: std::sync::mpsc::Sender<()>,
        }

        impl io::Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        /// What the other end wrote before it ended the carrier, read once
        /// the writer is done.
        struct Held {
            done: Option<std::sync::mpsc::Receiver<()>>,
            said: io::Cursor<Vec<u8>>,
        }

        impl io::Read for Held {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                if let Some(done) = self.done.take() {
                    // Ends when the writer is dropped.
                    let _ = done.recv();
                }
                io::Read::read(&mut self.said, buffer)
            }
        }

        let code = hide_peer_protocol::CloseCode::Replaced.number();
        let mut said = frame(HELLO, 0, &[VERSION]);
        said.extend(frame(BYE, 0, &code.to_be_bytes()));
        let (done, writer_done) = std::sync::mpsc::channel();
        let carrier = Carrier::new(
            Held {
                done: Some(writer_done),
                said: io::Cursor::new(said),
            },
            Broken { _done: done },
            || {},
        );
        let (acceptor, _accepts) = Pipe::start(carrier, false).unwrap();
        let mut closed = acceptor.closed();
        let read = within("the close", closed.wait_for(Option::is_some))
            .await
            .map(|code| *code)
            .unwrap();
        assert_eq!(read, Some(code));
    }

    /// A connection that closed opens no stream from the moment it has its
    /// code, though its last frame still waits to be written and nothing
    /// ended yet: the writer here is held at its first frame, the state in
    /// which an open once went through on a closed connection.
    #[tokio::test]
    async fn a_closed_connection_opens_no_stream_before_it_ended() {
        /// A carrier's writing direction that takes nothing until released,
        /// and fails then.
        struct Stuck {
            released: std::sync::mpsc::Receiver<()>,
        }

        impl io::Write for Stuck {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                // Ends when the test drops the sender.
                let _ = self.released.recv();
                Err(io::ErrorKind::BrokenPipe.into())
            }

            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        /// Nothing to read until the carrier is ended.
        struct Silent {
            ended: std::sync::mpsc::Receiver<()>,
        }

        impl io::Read for Silent {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                let _ = self.ended.recv();
                Ok(0)
            }
        }

        let (release, released) = std::sync::mpsc::channel();
        let (end, ended) = std::sync::mpsc::channel();
        let end = Mutex::new(Some(end));
        let carrier = Carrier::new(Silent { ended }, Stuck { released }, move || {
            drop(lock(&end).take());
        });
        let (acceptor, _accepts) = Pipe::start(carrier, false).unwrap();
        let code = hide_peer_protocol::CloseCode::Replaced.number();
        acceptor.close(code);
        assert_eq!(acceptor.ended(), Some(code));
        assert!(
            !acceptor.shared.ended.load(Ordering::SeqCst),
            "nothing ended yet"
        );
        assert!(acceptor.open(0).is_err());
        assert_eq!(acceptor.streams(), 0);
        drop(release);
    }

    /// The other end names each stream's priority, and each priority keeps
    /// a place in the outbox while the connection lives: an open with a
    /// number no stream kind has is refused like one past the cap, and
    /// leaves nothing behind.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_other_ends_stream_of_a_priority_no_kind_has_is_refused() {
        use std::io::{Read, Write};
        let (near, mut far) = LocalStream::pair().unwrap();
        let (acceptor, mut accepts) = Pipe::start(near.into(), false).unwrap();
        far.write_all(&frame(HELLO, 0, &[VERSION])).unwrap();
        // More numbers than a connection has stream kinds.
        let strange: Vec<u32> = (0..64).map(|opened| 2 * opened + 1).collect();
        for (stream, priority) in strange.iter().zip(1_000_i32..) {
            far.write_all(&frame(PEER_OPEN, *stream, &priority.to_be_bytes()))
                .unwrap();
        }
        // One a kind has, opened after them, is the first to arrive.
        let kept = 2 * strange.len() as u32 + 1;
        far.write_all(&frame(PEER_OPEN, kept, &PROOF_PRIORITY.to_be_bytes()))
            .unwrap();
        let (send, _recv) = within("the stream", accepts.recv()).await.unwrap();
        assert_eq!(send.id, kept);
        far.set_read_timeout(Some(WITHIN)).unwrap();
        let wanted = strange.len();
        let reading = tokio::task::spawn_blocking(move || {
            let mut said = Vec::new();
            while said.len() < 2 * wanted {
                let mut header = [0_u8; 9];
                far.read_exact(&mut header).unwrap();
                let stream = u32::from_be_bytes([header[1], header[2], header[3], header[4]]);
                let length = u32::from_be_bytes([header[5], header[6], header[7], header[8]]);
                far.read_exact(&mut vec![0_u8; length as usize]).unwrap();
                if stream != 0 && stream != kept {
                    said.push((stream, header[0]));
                }
            }
            (said, far)
        });
        let (said, _far) = within("the refusals", reading).await.unwrap();
        let refused: Vec<(u32, u8)> = strange
            .iter()
            .flat_map(|stream| [(*stream, PEER_STOP), (*stream, PEER_FIN)])
            .collect();
        assert_eq!(said, refused);
        assert_eq!(acceptor.streams(), 1);
        let classes: Vec<i32> = lock(&acceptor.shared.outbox.state)
            .classes
            .keys()
            .copied()
            .collect();
        assert_eq!(classes, [PROOF_PRIORITY]);
        assert!(acceptor.ended().is_none());
        // This end's own open is refused before it is told.
        assert_eq!(
            acceptor.open(1_000).map(drop).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    /// A carrier's writing direction that hands each frame to the test, one
    /// at a time: the connection's writer waits in it until the test takes
    /// the frame, and `offered` counts the frames it has brought.
    struct Handed {
        frames: std::sync::mpsc::SyncSender<Vec<u8>>,
        offered: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl std::io::Write for Handed {
        fn write(&mut self, frame: &[u8]) -> io::Result<usize> {
            self.offered
                .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            self.frames
                .send(frame.to_vec())
                .map(|()| frame.len())
                .map_err(|_| io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Frames of a larger priority are written first: a key written after a
    /// flood that already waits is the next frame the writer takes, behind
    /// only the one it holds.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_larger_priority_is_written_first() {
        let (silent, _other_end) = LocalStream::pair().unwrap();
        let (frames, taken) = std::sync::mpsc::sync_channel(0);
        let offered = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let handed = Handed {
            frames,
            offered: Arc::clone(&offered),
        };
        let end = silent.shutdown_handle();
        let carrier = Carrier::new(silent, handed, move || end.shutdown());
        let (dialer, _accepts) = Pipe::start(carrier, true).unwrap();
        let next = move || {
            let frame: Vec<u8> = taken.recv_timeout(WITHIN).expect("the next frame");
            let stream = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]);
            (frame[0], stream)
        };
        assert_eq!(next(), (HELLO, 0));
        let (mut bulk, _bulk_recv) = dialer.open(-100).unwrap();
        let (mut keys, _keys_recv) = dialer.open(100).unwrap();
        assert_eq!(next(), (PEER_OPEN, 1));
        assert_eq!(next(), (PEER_OPEN, 3));
        // The flood spends its whole credit: one frame in the writer's
        // hands, its fourth after the hello and the two opens, and the rest
        // waiting behind it. The key is written only then: a writer that
        // had not yet taken a flood frame would take the key first.
        let flooding = tokio::spawn(async move {
            let chunk = vec![1_u8; MAX_CHUNK];
            while bulk.write_all(&chunk).await.is_ok() {}
        });
        let waiting = |priority: i32| {
            lock(&dialer.shared.outbox.state)
                .classes
                .get(&priority)
                .map_or(0, |class| class.waiting.len())
        };
        until("the writer to hold a flood frame", || {
            offered.load(std::sync::atomic::Ordering::Acquire) == 4
        })
        .await;
        // Its frames wait in the class's places, as many as it has credit
        // for beside the one the writer holds.
        until("the flood to wait", || {
            waiting(-100) == CLASS_ROOM.min(FIRST - 1)
        })
        .await;
        keys.write_all(b"k").await.unwrap();
        until("the key to wait", || waiting(100) == 1).await;
        assert_eq!(next(), (PEER_DATA, 1));
        assert_eq!(next(), (PEER_DATA, 3), "the key waited behind the flood");
        assert_eq!(next(), (PEER_DATA, 1));
        dialer.close(0);
        drop(next);
        let _ = within("the flood's end", flooding).await;
    }
}
