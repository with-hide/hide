//! A node link's streams: what both ends of a link run on its carrier once
//! the node greeted its core.
//!
//! A link starts as lines on one byte stream, whatever carries it: the
//! pipes of an `ssh` or `wsl.exe` child, the attach role's local stream, or
//! the node link stream of a connection between two Hides. The core's first
//! request is its `Hello`, and it writes nothing more until that is
//! answered. A node that answers with this build's protocol
//! (`hide_node_link::protocol::PROTOCOL_VERSION`) speaks the streams of
//! `hide_peer::mux` from the byte after its answer, and so does its core
//! from the byte after it read that answer ([`crate::ssh::host`]): the first
//! stream the core opens carries the link's lines, and each page or browser
//! relay connection is a stream of its own, whose first byte names the end
//! on the node's machine it reaches (`hide_node_link::protocol::LinkEnd`).
//!
//! So what a link holds for a slow reader is the multiplexer's bound and
//! nothing of this crate's: a writer sends only what its reader gave credit
//! for (`hide_peer::mux::streams::WINDOW` frames of at most `MAX_CHUNK`
//! bytes, 2 MiB a direction of a stream), and waits for more, a state and
//! never a time. A reader that never comes back ends with its owner: the
//! display that reads a page closes, which drops the stream's reading half
//! and stops its writer; the page's route is let go, which does the same; or
//! the link ends, which ends every stream on it. Lines are written before
//! page bytes (the node link's priority against a page's), so a page being
//! read slowly holds no key and no terminal line behind it.
//!
//! Only the core opens streams. A stream the node opens is ended by the
//! core unread, and the node hands a stream only to an end it has; a first
//! byte that names no end ends the stream.
//!
//! This file is the node's end: [`serve`] wraps a link's carrier as the
//! input and output a node's request loop reads and writes
//! (`hide_host::serve`), and switches both at the node's answer.

use std::io::{self, Read, Write};
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, Once};
use std::task::{Context, Poll};
use std::time::Duration;

use hide_node_link::protocol::{Call, LinkEnd, Outcome, Request, Response};
use hide_peer::blocking::{BlockingReader, BlockingWriter, blocking};
use hide_peer::mux::{Carrier, Pipe, PipeRecv, PipeSend};
use hide_peer::protocol::{CloseCode, StreamKind};
use serde_json::json;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::runtime::Handle;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

/// How long a node that answered its core's `Hello` waits for the core to
/// open the stream of the link's lines. The core opens it as it reads the
/// answer, so this is only the bound on a core that never does.
const LINES_WITHIN: Duration = hide_node_link::liveness::HEARTBEAT_LIMIT;

/// The longest first line a node reads before it decides what its link
/// speaks: a `Hello` request is a few bytes, and a link whose first line is
/// longer stays lines.
const MAX_FIRST_LINE: usize = 4096;

/// The priority of the stream that carries a link's lines.
pub(crate) fn lines_priority() -> i32 {
    StreamKind::NodeLink.priority()
}

/// The priority of a page or browser relay stream: behind the link's lines.
pub(crate) fn bytes_priority() -> i32 {
    StreamKind::Page.priority()
}

/// The places one end of a link has for the streams to each end on the
/// node's machine, the one statement of both ends' numbers. The core counts
/// as it opens a stream, [`LinkEnd::cap`] of each, so its caller is refused
/// before a byte is sent. The node counts as it takes one, because a node
/// that serves another machine's core cannot leave its bound to its opener,
/// and holds twice the opener's number: a stream its opener let go keeps
/// its place here until this end has let it go too, and an opener at its
/// cap may open the next one before that. The multiplexer counts the other
/// end's streams the same way (`MAX_THEIRS`, twice `MAX_STREAMS`).
///
/// Twice is not exact: an opener that lets go and opens again faster than
/// the node lets go of two caps is sent past it. The node then drops that
/// stream unread and writes `link_stream.cap_reached` with the end and the
/// number it held, once a link; the opener's writes fail and its reads end, so a page's
/// connection closes with no answer, which its window shows as an empty
/// response to that one request, and a browser relay connection closes.
pub(crate) struct Places {
    pages: Arc<Semaphore>,
    relays: Arc<Semaphore>,
    /// How many of an opener's caps this end holds.
    caps: usize,
}

impl Places {
    /// The end that opens the streams.
    pub(crate) fn opening() -> Self {
        Self::of(1)
    }

    /// The end that is handed them.
    pub(crate) fn accepting() -> Self {
        Self::of(2)
    }

    fn of(caps: usize) -> Self {
        Self {
            pages: Arc::new(Semaphore::new(caps * LinkEnd::PageProxy.cap())),
            relays: Arc::new(Semaphore::new(caps * LinkEnd::BrowserRelay.cap())),
            caps,
        }
    }

    /// How many streams to `end` this end of the link holds at once.
    pub(crate) fn cap(&self, end: LinkEnd) -> usize {
        self.caps * end.cap()
    }

    /// A place among the streams to `end`, given back when it is dropped;
    /// none while this end of the link holds that end's cap.
    pub(crate) fn take(&self, end: LinkEnd) -> Option<OwnedSemaphorePermit> {
        let places = match end {
            LinkEnd::PageProxy => &self.pages,
            LinkEnd::BrowserRelay => &self.relays,
        };
        Arc::clone(places).try_acquire_owned().ok()
    }
}

/// One stream of a node's link, to the end it was opened for: the bytes of
/// one page or browser relay connection. Dropping it ends both directions,
/// and gives back its place among the streams its end may hold.
pub struct LinkStream {
    recv: PipeRecv,
    send: PipeSend,
    _place: Option<OwnedSemaphorePermit>,
}

impl LinkStream {
    pub(crate) fn new(send: PipeSend, recv: PipeRecv, place: Option<OwnedSemaphorePermit>) -> Self {
        Self {
            recv,
            send,
            _place: place,
        }
    }
}

impl AsyncRead for LinkStream {
    fn poll_read(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().recv).poll_read(context, buffer)
    }
}

impl AsyncWrite for LinkStream {
    fn poll_write(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.get_mut().send).poll_write(context, bytes)
    }

    fn poll_flush(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().send).poll_flush(context)
    }

    fn poll_shutdown(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().send).poll_shutdown(context)
    }
}

/// Where a node hands a stream its core opened: the end the stream's first
/// byte named, and the stream. Dropping the stream refuses it, which is
/// what a node does for an end it does not have.
pub type Ends = dyn Fn(LinkEnd, LinkStream) + Send + Sync;

/// What the two halves of a node's link share while the link decides what
/// it speaks.
enum Greeting {
    /// No request was read yet.
    Unasked,
    /// The core's first request was its `Hello`, numbered `id`: `read` is
    /// the carrier's reading side from the byte after that line, `rest`
    /// what was read past it.
    Asked {
        id: u64,
        read: Box<dyn Read + Send>,
        rest: Vec<u8>,
    },
    /// The node answered and the core opened the stream of the link's
    /// lines: the input reads them from here.
    Streams(BlockingReader<PipeRecv>),
    /// The link stays lines: its first request was not a `Hello`, or the
    /// node refused it. The carrier's reading side goes back to the input.
    Lines {
        read: Box<dyn Read + Send>,
        rest: Vec<u8>,
    },
    /// The streams could not start; the link ends.
    Failed(String),
    /// The input took what was left for it.
    Taken,
}

struct Shared {
    greeting: Mutex<Greeting>,
    changed: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Serves one link of a node on `carrier`: `serve` is handed the input and
/// output its request loop reads and writes, which are the carrier's lines
/// until the node answers its core's `Hello` and the link's first stream
/// from then on. Every other stream the core opens is handed to `ends` on
/// `runtime`, which also runs the streams' reads and writes for the
/// blocking request loop; the caller owns it, and it must outlive the link.
///
/// The streams are this call's: they end when `serve` returns, whatever
/// ended the link.
pub fn serve<T>(
    read: impl Read + Send + 'static,
    write: impl Write + Send + 'static,
    end: impl Fn() + Send + Sync + 'static,
    runtime: &Handle,
    ends: Arc<Ends>,
    serve: impl FnOnce(NodeInput, NodeOutput) -> io::Result<T>,
) -> io::Result<T> {
    let shared = Arc::new(Shared {
        greeting: Mutex::new(Greeting::Unasked),
        changed: Condvar::new(),
    });
    let started = Arc::new(Mutex::new(None));
    let input = NodeInput {
        shared: Arc::clone(&shared),
        from: Reading::Lines {
            read: Some(Box::new(read)),
            held: Vec::new(),
            cleared: 0,
            decided: false,
        },
    };
    let output = NodeOutput {
        shared,
        to: Writing::Lines(Box::new(write)),
        line: Vec::new(),
        end: Arc::new(end),
        runtime: runtime.clone(),
        ends,
        started: Arc::clone(&started),
    };
    let served = serve(input, output);
    // Whatever ended the link, its streams end with it.
    if let Some(pipe) = lock(&started).take() {
        let pipe: Pipe = pipe;
        pipe.close(CloseCode::Shutdown.number());
    }
    served
}

/// A node link's input: the carrier's lines, then the link's first stream.
pub struct NodeInput {
    shared: Arc<Shared>,
    from: Reading,
}

enum Reading {
    Lines {
        read: Option<Box<dyn Read + Send>>,
        /// Bytes read and not yet handed on; the first `cleared` of them
        /// may be.
        held: Vec<u8>,
        cleared: usize,
        /// The link stays lines: nothing more is looked at.
        decided: bool,
    },
    /// The core's `Hello`, handed on by itself: what the carrier brings
    /// after it belongs to whatever the node's answer makes the link.
    Greeting(Vec<u8>),
    /// The core's `Hello` was handed on; what follows waits for the node's
    /// answer.
    Waiting,
    Streams(BlockingReader<PipeRecv>),
}

impl Read for NodeInput {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            match &mut self.from {
                Reading::Streams(lines) => {
                    return match lines.read(buffer) {
                        // The carrier ended under the stream: the link's
                        // end, as the end of its input always was.
                        Err(error) if error.kind() == io::ErrorKind::ConnectionReset => Ok(0),
                        read => read,
                    };
                }
                Reading::Greeting(line) => {
                    let taken = buffer.len().min(line.len());
                    buffer[..taken].copy_from_slice(&line[..taken]);
                    line.drain(..taken);
                    if line.is_empty() {
                        self.from = Reading::Waiting;
                    }
                    return Ok(taken);
                }
                Reading::Waiting => {
                    let mut greeting = lock(&self.shared.greeting);
                    loop {
                        match std::mem::replace(&mut *greeting, Greeting::Taken) {
                            Greeting::Streams(lines) => {
                                self.from = Reading::Streams(lines);
                                break;
                            }
                            Greeting::Lines { read, rest } => {
                                self.from = Reading::Lines {
                                    read: Some(read),
                                    cleared: rest.len(),
                                    held: rest,
                                    decided: true,
                                };
                                break;
                            }
                            Greeting::Failed(reason) => {
                                *greeting = Greeting::Failed(reason.clone());
                                return Err(io::Error::other(reason));
                            }
                            asked => {
                                *greeting = asked;
                                greeting = self
                                    .shared
                                    .changed
                                    .wait(greeting)
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                            }
                        }
                    }
                }
                Reading::Lines {
                    read,
                    held,
                    cleared,
                    decided,
                } => {
                    if *cleared > 0 {
                        let taken = buffer.len().min(*cleared);
                        buffer[..taken].copy_from_slice(&held[..taken]);
                        held.drain(..taken);
                        *cleared -= taken;
                        return Ok(taken);
                    }
                    let reading = read.as_mut().expect("lines are read from the carrier");
                    if *decided {
                        return reading.read(buffer);
                    }
                    // The first request decides what the link speaks; a
                    // ping before it decides nothing.
                    let Some(end) = held.iter().position(|byte| *byte == b'\n') else {
                        if held.len() > MAX_FIRST_LINE {
                            *decided = true;
                            *cleared = held.len();
                            continue;
                        }
                        let mut more = [0_u8; 4096];
                        match reading.read(&mut more) {
                            Ok(0) => {
                                *decided = true;
                                *cleared = held.len();
                                if held.is_empty() {
                                    return Ok(0);
                                }
                            }
                            Ok(read) => held.extend_from_slice(&more[..read]),
                            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                            Err(error) => return Err(error),
                        }
                        continue;
                    };
                    let line = &held[..=end];
                    if line == hide_node_link::liveness::PING_LINE {
                        *cleared = end + 1;
                        continue;
                    }
                    let greets = serde_json::from_slice::<Request>(line)
                        .ok()
                        .filter(|request| request.call == Call::Hello)
                        .map(|request| request.id);
                    let Some(id) = greets else {
                        *decided = true;
                        *cleared = held.len();
                        continue;
                    };
                    let rest = held.split_off(end + 1);
                    let line = std::mem::take(held);
                    *lock(&self.shared.greeting) = Greeting::Asked {
                        id,
                        read: read.take().expect("lines are read from the carrier"),
                        rest,
                    };
                    self.from = Reading::Greeting(line);
                }
            }
        }
    }
}

/// A node link's output: the carrier's lines, then the link's first stream.
pub struct NodeOutput {
    shared: Arc<Shared>,
    to: Writing,
    /// The line being written, while the node's answer to its core's
    /// `Hello` is looked for.
    line: Vec<u8>,
    end: Arc<dyn Fn() + Send + Sync>,
    runtime: Handle,
    ends: Arc<Ends>,
    started: Arc<Mutex<Option<Pipe>>>,
}

enum Writing {
    Lines(Box<dyn Write + Send>),
    Streams(BlockingWriter<PipeSend>),
    /// The carrier's writing side went to streams that did not start: the
    /// output writes no more, as a pipe that closed.
    Ended,
}

fn ended() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "the link's output ended")
}

impl Write for NodeOutput {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.write_on(bytes);
        if written.is_err() {
            self.lost();
        }
        written
    }

    fn flush(&mut self) -> io::Result<()> {
        let flushed = match &mut self.to {
            Writing::Lines(lines) => lines.flush(),
            Writing::Streams(lines) => lines.flush(),
            Writing::Ended => Err(ended()),
        };
        if flushed.is_err() {
            self.lost();
        }
        flushed
    }
}

impl Drop for NodeOutput {
    fn drop(&mut self) {
        self.lost();
    }
}

impl NodeOutput {
    /// The output writes no more. While the core's `Hello` waits for its
    /// answer the input reads nothing from the carrier, it waits for what
    /// the answer makes the link, so it is told here that the link failed:
    /// a core that went away before its answer was written ends the link
    /// as an input that ended always did.
    fn lost(&self) {
        let mut greeting = lock(&self.shared.greeting);
        if matches!(*greeting, Greeting::Asked { .. }) {
            *greeting =
                Greeting::Failed("the link's output ended before its Hello was answered".into());
        }
        drop(greeting);
        self.shared.changed.notify_all();
    }

    fn write_on(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let lines = match &mut self.to {
            Writing::Streams(lines) => return lines.write_all(bytes).map(|()| bytes.len()),
            Writing::Lines(lines) => lines,
            Writing::Ended => return Err(ended()),
        };
        // Whole lines are looked at only while the core's `Hello` waits for
        // its answer: before it nothing decides, and after it nothing can.
        let asked = match &*lock(&self.shared.greeting) {
            Greeting::Asked { id, .. } => Some(*id),
            _ => None,
        };
        let Some(asked) = asked else {
            self.line.clear();
            return lines.write_all(bytes).map(|()| bytes.len());
        };
        let mut at = 0;
        while let Some(end) = bytes[at..].iter().position(|byte| *byte == b'\n') {
            let end = at + end + 1;
            self.line.extend_from_slice(&bytes[at..end]);
            lines.write_all(&bytes[at..end])?;
            at = end;
            let answer = serde_json::from_slice::<Response>(&self.line)
                .ok()
                .filter(|answer| answer.id == asked);
            self.line.clear();
            let Some(answer) = answer else { continue };
            lines.flush()?;
            // Any `Hello` the node answers makes its end streams, whatever
            // protocol its core speaks; the core's end makes them only for
            // an answer of its own protocol (`ssh::host`, `greeted`). The
            // two agree because a core refuses, and so ends, a link whose
            // node answers another protocol than its own: a core that ever
            // keeps a link to a node of another protocol that speaks
            // streams changes its own test in the same change.
            match answer.outcome {
                Outcome::Ok(_) => self.start_streams()?,
                Outcome::Error(_) => self.stay_lines(),
            }
            // What followed the answer in the same write goes the way the
            // link now speaks.
            return if at == bytes.len() {
                Ok(at)
            } else {
                self.write_on(&bytes[at..]).map(|rest| at + rest)
            };
        }
        self.line.extend_from_slice(&bytes[at..]);
        lines.write_all(&bytes[at..])?;
        Ok(bytes.len())
    }

    /// The node refused its core's `Hello`: the link stays lines, and the
    /// input reads on from the carrier.
    fn stay_lines(&mut self) {
        let mut greeting = lock(&self.shared.greeting);
        if let Greeting::Asked { read, rest, .. } =
            std::mem::replace(&mut *greeting, Greeting::Taken)
        {
            *greeting = Greeting::Lines { read, rest };
        }
        self.shared.changed.notify_all();
    }

    /// The node's answer to its core's `Hello` is written: the carrier is
    /// streams from here, and the first one the core opens is the link's
    /// lines.
    fn start_streams(&mut self) -> io::Result<()> {
        // The carrier's writing side is the streams' from here: the output
        // is ended until they start, and stays so when they do not.
        let Writing::Lines(write) = std::mem::replace(&mut self.to, Writing::Ended) else {
            return Err(ended());
        };
        let asked = std::mem::replace(&mut *lock(&self.shared.greeting), Greeting::Taken);
        let Greeting::Asked { read, rest, .. } = asked else {
            return Err(io::Error::other("the link's greeting was taken twice"));
        };
        let end = Arc::clone(&self.end);
        let carrier = Carrier::new(Read::chain(io::Cursor::new(rest), read), write, move || {
            end()
        });
        let started = Pipe::start(carrier, false).and_then(|(pipe, mut opened)| {
            *lock(&self.started) = Some(pipe.clone());
            let first = self
                .runtime
                .block_on(async { tokio::time::timeout(LINES_WITHIN, opened.recv()).await });
            match first {
                Ok(Some((send, recv))) => Ok((send, recv, opened)),
                Ok(None) => Err(io::Error::new(
                    io::ErrorKind::ConnectionReset,
                    "the link ended before its core opened the stream of its lines",
                )),
                Err(_) => {
                    pipe.close(CloseCode::Protocol.number());
                    Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the core opened no stream for the link's lines",
                    ))
                }
            }
        });
        match started {
            Ok((send, recv, opened)) => {
                let (lines_out, lines_in) = blocking(send, recv, self.runtime.clone());
                self.to = Writing::Streams(lines_out);
                *lock(&self.shared.greeting) = Greeting::Streams(lines_in);
                self.shared.changed.notify_all();
                self.runtime
                    .spawn(hand_streams(opened, Arc::clone(&self.ends)));
                Ok(())
            }
            Err(error) => {
                *lock(&self.shared.greeting) = Greeting::Failed(error.to_string());
                self.shared.changed.notify_all();
                Err(error)
            }
        }
    }
}

/// Hands each stream the core opens to the end its first byte names, until
/// the link ends. A stream waits for its first byte on a task of its own,
/// so one that never sends it holds no byte and no other's place; the
/// multiplexer bounds how many of those the core may hold open. A stream
/// past its end's cap ([`Places`]) is ended at once, unread, and the ones
/// the end holds go on.
async fn hand_streams(mut opened: mpsc::Receiver<(PipeSend, PipeRecv)>, ends: Arc<Ends>) {
    let places = Arc::new(Places::accepting());
    // What the core can cause with every stream it opens is written once a
    // link, so a core that keeps at it pushes nothing else out of the log.
    let told = Arc::new((Once::new(), Once::new(), Once::new()));
    while let Some((send, mut recv)) = opened.recv().await {
        let ends = Arc::clone(&ends);
        let places = Arc::clone(&places);
        let told = Arc::clone(&told);
        tokio::spawn(async move {
            let mut first = [0_u8; 1];
            if recv.read_exact(&mut first).await.is_err() {
                return;
            }
            match LinkEnd::from_byte(first[0]) {
                Some(end) => match places.take(end) {
                    Some(place) => ends(end, LinkStream::new(send, recv, Some(place))),
                    // Dropped unread, as below.
                    None => {
                        let once = match end {
                            LinkEnd::PageProxy => &told.0,
                            LinkEnd::BrowserRelay => &told.1,
                        };
                        once.call_once(|| {
                            crate::diagnostic!(json!({
                                "component": "node_streams",
                                "kind": "link_stream.cap_reached",
                                "end": end,
                                "cap": places.cap(end),
                            }));
                        });
                    }
                },
                // Dropped unread: the core's writes fail and its reads end.
                None => told.2.call_once(|| {
                    crate::diagnostic!(json!({
                        "component": "node_streams",
                        "kind": "link_stream.unknown_end",
                        "byte": first[0],
                    }));
                }),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hang guard, never a pause.
    const WITHIN: Duration = Duration::from_secs(20);

    /// A carrier's writing side whose other end goes away under a write: it
    /// says when the write began, and fails it once told the carrier ended.
    struct Gone {
        began: std::sync::mpsc::Sender<()>,
        ended: std::sync::mpsc::Receiver<()>,
    }

    impl Write for Gone {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            let _ = self.began.send(());
            let _ = self.ended.recv();
            Err(io::ErrorKind::BrokenPipe.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A core that goes away between its `Hello` and the node's answer ends
    /// the node's link: the input, which reads nothing from the carrier
    /// while it waits for what the answer makes the link, is told when the
    /// answer's write fails, and `serve` returns. Left waiting, a guest
    /// node took no later link and an attach never returned.
    #[test]
    fn a_core_that_goes_away_before_its_hello_is_answered_ends_the_nodes_link() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a runtime");
        let (mut core, node) = hide_platform::ipc::LocalStream::pair().expect("a pair");
        core.write_all(b"{\"id\":1,\"op\":\"hello\"}\n").unwrap();
        let (began, writing) = std::sync::mpsc::channel();
        let (end, ended) = std::sync::mpsc::channel();
        let (returned, served) = std::sync::mpsc::channel();
        let handle = runtime.handle().clone();
        let serving = std::thread::spawn(move || {
            let answer = serde_json::to_vec(&Response {
                id: 1,
                outcome: Outcome::Ok(json!({})),
            })
            .unwrap();
            let served = serve(
                node,
                Gone { began, ended },
                || {},
                &handle,
                Arc::new(|_: LinkEnd, _: LinkStream| {}),
                |mut input, mut output| {
                    let mut line = vec![0_u8; 64];
                    let hello = input.read(&mut line)?;
                    assert!(line[..hello].ends_with(b"\n"), "the Hello, by itself");
                    // The request loop's shape: one thread reads requests,
                    // and an answer is written from another. What follows
                    // the Hello waits for its answer.
                    let reading = std::thread::spawn(move || input.read(&mut line));
                    let mut answered = answer;
                    answered.push(b'\n');
                    let written = output.write_all(&answered);
                    assert!(written.is_err(), "the answer was written");
                    reading.join().expect("the reader")
                },
            );
            let _ = returned.send(served.map(|_| ()).map_err(|error| error.to_string()));
        });
        writing
            .recv_timeout(WITHIN)
            .expect("the node began to write its answer");
        // The core is gone: the carrier ends under the held write.
        drop(core);
        end.send(()).unwrap();
        let served = served
            .recv_timeout(WITHIN)
            .expect("the link never ended: its input still waits for the answer");
        assert!(served.is_err(), "{served:?}");
        serving.join().unwrap();
    }

    /// A core that goes away as the node's answer to its `Hello` is written
    /// ends the node's link: the carrier's writing side went to the streams,
    /// which never started, so the answer's write fails, and so does every
    /// write and flush after it, as on a pipe that closed. The request loop
    /// writes on after a failed answer (its pinger, another answer), and a
    /// node that panicked there never said that its guest left.
    #[test]
    fn a_link_that_ends_as_it_becomes_streams_fails_every_write_after() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("a runtime");
        let mut answer = serde_json::to_vec(&Response {
            id: 1,
            outcome: Outcome::Ok(json!({})),
        })
        .unwrap();
        answer.push(b'\n');
        let served = serve(
            // The core's `Hello`, then the carrier's end: no stream is ever
            // opened on it.
            io::Cursor::new(b"{\"id\":1,\"op\":\"hello\"}\n".to_vec()),
            // The carrier takes the answer, so the link goes on to streams.
            io::sink(),
            || {},
            runtime.handle(),
            Arc::new(|_: LinkEnd, _: LinkStream| {}),
            |mut input, mut output| {
                let mut line = vec![0_u8; 64];
                let hello = input.read(&mut line)?;
                assert!(line[..hello].ends_with(b"\n"), "the Hello, by itself");
                let answered = output.write_all(&answer).map_err(|error| error.kind());
                assert_eq!(
                    answered,
                    Err(io::ErrorKind::ConnectionReset),
                    "the streams never started"
                );
                let written = output
                    .write_all(hide_node_link::liveness::PING_LINE)
                    .map_err(|error| error.kind());
                assert_eq!(written, Err(io::ErrorKind::BrokenPipe), "a write after");
                let flushed = output.flush().map_err(|error| error.kind());
                assert_eq!(flushed, Err(io::ErrorKind::BrokenPipe), "a flush after");
                // The input, which waits for what the answer made the link,
                // is told that it failed.
                input.read(&mut line)
            },
        );
        assert!(served.is_err(), "{served:?}");
    }
}
