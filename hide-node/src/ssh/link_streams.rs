//! What the core reaches on a node's machine through the node's link (PRD
//! core-host-node-remote-core D-18, D-19, B15; PRD wsl-device B9): every
//! connection is one stream of the link's carrier (`crate::streams`), which
//! the node hands to the end the stream's first byte names. The browser
//! relay of a node that dialed its core is one end, which carries a caller's
//! CDP to the node's desktop window ([`RemoteHost::browser_relay_stream`]);
//! a device's page proxy is the other, which a Browser View of the core's
//! machine uses ([`RemoteHost::page_proxy_stream`]).
//!
//! Nothing is queued here. A stream's writer waits for its reader's credit
//! (`crate::streams`), so a response of any size reaches a reader of any
//! speed, and what the link holds for it is one window. A link carries at
//! most [`LinkEnd::cap`] streams to each end at once, counted at both of
//! its ends (`crate::streams::Places`): here, where they open, the next
//! open is refused, and the node ends one it is sent past twice the cap.
//! The link
//! ending ends every stream on it, and a stream ends with whoever holds it.

use hide_node_link::protocol::LinkEnd;
use hide_peer::mux::Pipe;
use serde_json::json;
use tokio::io::AsyncWriteExt;

use super::RemoteHost;
use crate::streams::{LinkStream, Places, bytes_priority};

/// The streams of one link whose node greeted with this build's protocol.
pub(super) struct Streams {
    pipe: Pipe,
    places: Places,
}

impl Streams {
    pub(super) fn on(pipe: Pipe) -> Self {
        Self {
            pipe,
            places: Places::opening(),
        }
    }

    /// Ends every stream with the link.
    pub(super) fn end(&self) {
        self.pipe
            .close(hide_peer::protocol::CloseCode::Shutdown.number());
    }
}

/// Why a link stream did not open.
#[derive(Debug)]
pub enum OpenError {
    /// The link has ended.
    Ended(String),
    /// The link already carries its cap of streams to this end.
    Cap(usize),
    /// The link carries lines only: its node has not greeted with this
    /// build's protocol.
    Lines,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ended(reason) => write!(formatter, "the node's link has ended ({reason})"),
            Self::Cap(cap) => write!(
                formatter,
                "the node's link already carries {cap} streams to this end"
            ),
            Self::Lines => formatter.write_str("the node's link carries no streams"),
        }
    }
}

impl RemoteHost {
    /// The HTTP proxy on this node's network, over the admitted link.
    /// The caller owns the returned stream; dropping it ends it.
    pub async fn page_proxy_stream(&self) -> Result<LinkStream, OpenError> {
        self.open_stream(LinkEnd::PageProxy).await
    }

    /// A stream to the browser relay of the node's daemon at the other end
    /// of this link (B15): its first bytes ask for a relay ticket the node
    /// handed out over this link.
    pub async fn browser_relay_stream(&self) -> Result<LinkStream, OpenError> {
        self.open_stream(LinkEnd::BrowserRelay).await
    }

    async fn open_stream(&self, end: LinkEnd) -> Result<LinkStream, OpenError> {
        if let Some(reason) = self.closed_reason() {
            return Err(OpenError::Ended(reason));
        }
        let Some(streams) = self.inner.streams.get() else {
            return Err(OpenError::Lines);
        };
        let cap = end.cap();
        let Some(place) = streams.places.take(end) else {
            crate::diagnostic!(json!({
                "component": "remote_host",
                "kind": "link_stream.cap_reached",
                "target": self.target(),
                "end": end,
                "cap": cap,
            }));
            return Err(OpenError::Cap(cap));
        };
        let ended = |error: std::io::Error| {
            OpenError::Ended(
                self.closed_reason()
                    .unwrap_or_else(|| format!("the link's streams ended: {error}")),
            )
        };
        let (mut send, recv) = streams.pipe.open(bytes_priority()).map_err(ended)?;
        // The stream's first byte names its end to the node. A new stream
        // has its whole window, so this waits for no reader.
        send.write_all(&[end.byte()]).await.map_err(ended)?;
        // A browser relay stream carries a caller's CDP across the link: the
        // count a check of where CDP runs reads (B4). Page streams are too
        // many to log one by one.
        if end == LinkEnd::BrowserRelay {
            crate::diagnostic!(json!({
                "component": "remote_host",
                "kind": "link_stream.opened",
                "target": self.target(),
                "end": end,
            }));
        }
        Ok(LinkStream::new(send, recv, Some(place)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{self, Read, Write};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
    use std::time::Duration;

    use hide_node_link::call_as;
    use hide_node_link::panes::{MAX_BROWSER_STREAMS, MAX_PAGE_STREAMS};
    use hide_node_link::protocol::{Call, Hello, PROTOCOL_VERSION, Request};
    use hide_peer::mux::{Carrier, MAX_CHUNK, WINDOW};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    use crate::streams::Ends;

    /// A hang guard, never a measure: every wait below ends on its event.
    const WITHIN: Duration = Duration::from_secs(120);

    /// What one direction of one stream holds for a reader that takes
    /// nothing: the multiplexer's window.
    const WINDOW_BYTES: u64 = (WINDOW * MAX_CHUNK) as u64;

    /// What carries the link under test.
    #[derive(Clone, Copy, Debug)]
    enum Form {
        /// A local stream: the attach role's link, and a guest node's.
        Local,
        /// The node link stream of a connection between two Hides, itself
        /// a stream of a carrier: a paired computer's device.
        PeerStream,
    }

    /// Counts the halves of a carrier still held by a thread or a task.
    #[derive(Clone, Default)]
    struct Held(Arc<AtomicUsize>);

    struct Half<T>(T, Held);

    impl<T> Half<T> {
        fn of(inner: T, held: &Held) -> Self {
            held.0.fetch_add(1, Ordering::SeqCst);
            Self(inner, held.clone())
        }
    }

    impl<T> Drop for Half<T> {
        fn drop(&mut self) {
            self.1.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl<T: Read> Read for Half<T> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0.read(buffer)
        }
    }

    impl<T: Write> Write for Half<T> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.0.flush()
        }
    }

    /// A node and the core's link to it, greeted; both end with the value.
    struct Linked {
        /// Empty once the test let its last clone go.
        link: Option<RemoteHost>,
        runtime: Arc<tokio::runtime::Runtime>,
        node: Option<std::thread::JoinHandle<()>>,
        /// The carrier's four halves, two at each end.
        held: Held,
        /// The far end of the carrier that carries the link's carrier, for
        /// [`Form::PeerStream`]: ending it is that connection dropping.
        outer: Option<hide_platform::ipc::ShutdownHandle>,
    }

    impl Linked {
        fn link(&self) -> &RemoteHost {
            self.link.as_ref().expect("the link was let go")
        }

        /// Drops the link's last clone, which ends it.
        fn let_go(&mut self) {
            self.link = None;
        }

        fn on<T>(&self, work: impl Future<Output = T>) -> T {
            self.runtime.block_on(async {
                tokio::time::timeout(WITHIN, work)
                    .await
                    .expect("the link's streams hung")
            })
        }

        /// Waits until nothing holds a half of the carrier: every thread
        /// and task that read or wrote it has ended.
        fn nothing_left(&self) {
            self.on(async {
                while self.held.0.load(Ordering::SeqCst) != 0 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            });
        }
    }

    impl Drop for Linked {
        fn drop(&mut self) {
            if let Some(link) = &self.link {
                link.close("the test ended");
            }
            if let Some(outer) = &self.outer {
                outer.shutdown();
            }
            if let Some(node) = self.node.take() {
                let _ = node.join();
            }
        }
    }

    /// A page end that sends back what it reads.
    fn echo() -> Arc<Ends> {
        Arc::new(|_, stream| {
            tokio::spawn(async move {
                let (mut read, mut write) = tokio::io::split(stream);
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        })
    }

    fn serve_node(
        read: impl Read + Send + 'static,
        write: impl Write + Send + 'static,
        end: impl Fn() + Send + Sync + 'static,
        runtime: &tokio::runtime::Handle,
        ends: Arc<Ends>,
    ) {
        let ending = Arc::new(end);
        let carrier_end = Arc::clone(&ending);
        let _ = crate::streams::serve(
            read,
            write,
            move || carrier_end(),
            runtime,
            ends,
            |input, output| {
                hide_host::serve::serve_with(
                    input,
                    output,
                    hide_host::serve::Services::none(hide_host::serve::LinkEnd::Shut(Box::new(
                        move || ending(),
                    ))),
                )
            },
        );
    }

    /// A link over `form` to a node whose streams reach `ends`, with its
    /// `Hello` answered.
    fn linked(form: Form, ends: Arc<Ends>) -> Linked {
        let linked = unlinked(form, ends);
        let hello: Hello =
            call_as(linked.link(), Call::Hello, WITHIN).expect("the node answers its Hello");
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        linked
    }

    /// [`linked`], before the core's `Hello`.
    fn unlinked(form: Form, ends: Arc<Ends>) -> Linked {
        let runtime = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("a runtime"),
        );
        let held = Held::default();
        let (core_end, node_end) = hide_platform::ipc::LocalStream::pair().expect("a pair");
        match form {
            Form::Local => {
                let handle = runtime.handle().clone();
                let node_held = held.clone();
                let node = std::thread::spawn(move || {
                    let end = node_end.shutdown_handle();
                    serve_node(
                        Half::of(node_end.duplicate(), &node_held),
                        Half::of(node_end, &node_held),
                        move || end.shutdown(),
                        &handle,
                        ends,
                    );
                });
                let close = core_end.shutdown_handle();
                let link = super::super::over_stream(
                    "test:local",
                    Box::new(Half::of(core_end.duplicate(), &held)),
                    Box::new(Half::of(core_end, &held)),
                    Box::new(move || close.shutdown()),
                    None,
                    Box::new(|_| {}),
                )
                .expect("a link");
                Linked {
                    link: Some(link),
                    runtime,
                    node: Some(node),
                    held,
                    outer: None,
                }
            }
            Form::PeerStream => {
                let outer = node_end.shutdown_handle();
                let (ours, _) = Pipe::start(Carrier::from(core_end), true).expect("a connection");
                let (theirs, mut opened) =
                    Pipe::start(Carrier::from(node_end), false).expect("a connection");
                let (send, recv) = ours
                    .open(hide_peer::protocol::StreamKind::NodeLink.priority())
                    .expect("the node link stream");
                let handle = runtime.handle().clone();
                let node_held = held.clone();
                let node = std::thread::spawn(move || {
                    let Some((send, recv)) = handle.block_on(opened.recv()) else {
                        return;
                    };
                    let (write, read) = hide_peer::blocking::blocking(send, recv, handle.clone());
                    let closing = theirs.clone();
                    serve_node(
                        Half::of(read, &node_held),
                        Half::of(write, &node_held),
                        move || closing.close(0),
                        &handle,
                        ends,
                    );
                    theirs.close(0);
                });
                let (write, read) =
                    hide_peer::blocking::blocking(send, recv, runtime.handle().clone());
                let link = super::super::over_stream(
                    "test:peer",
                    Box::new(Half::of(read, &held)),
                    Box::new(Half::of(write, &held)),
                    Box::new(move || ours.close(0)),
                    None,
                    Box::new(|_| {}),
                )
                .expect("a link");
                Linked {
                    link: Some(link),
                    runtime,
                    node: Some(node),
                    held,
                    outer: Some(outer),
                }
            }
        }
    }

    /// The core reaches a page end on the node through the link: what is
    /// written on a stream comes back on it, and two streams do not share
    /// bytes (PRD wsl-device B9).
    #[test]
    fn a_page_on_the_node_answers_through_the_link() {
        for form in [Form::Local, Form::PeerStream] {
            let linked = linked(form, echo());
            linked.on(async {
                let mut first = linked.link().page_proxy_stream().await.expect("a stream");
                let mut second = linked.link().page_proxy_stream().await.expect("a stream");
                first.write_all(b"first\n").await.unwrap();
                second.write_all(b"second\n").await.unwrap();
                let mut answer = [0_u8; 6];
                first.read_exact(&mut answer).await.unwrap();
                assert_eq!(&answer, b"first\n", "{form:?}");
                let mut answer = [0_u8; 7];
                second.read_exact(&mut answer).await.unwrap();
                assert_eq!(&answer, b"second\n", "{form:?}");
            });
        }
    }

    /// 50 MiB through a page stream to a reader that takes one 32 KiB chunk
    /// each 10 ms. Its writer waits for the reader, so every byte arrives
    /// and the stream then ends cleanly; the bridge this replaced ended the
    /// stream once the reader was 64 chunks behind.
    fn a_slow_reader_gets_all_of_a_large_page(form: Form) {
        const BYTES: usize = 50 * 1024 * 1024;
        const CHUNK: usize = 32 * 1024;
        let linked = linked(form, echo());
        linked.on(async {
            let stream = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("a page stream");
            let (mut read, mut write) = tokio::io::split(stream);
            let sent = tokio::spawn(async move {
                let chunk = [0x5a_u8; CHUNK];
                for _ in 0..BYTES / CHUNK {
                    write.write_all(&chunk).await?;
                }
                write.shutdown().await
            });
            let mut received = 0;
            let mut chunk = vec![0_u8; CHUNK];
            while received < BYTES {
                read.read_exact(&mut chunk).await.unwrap_or_else(|error| {
                    panic!("{form:?}: cut after {received} bytes: {error}")
                });
                assert!(chunk.iter().all(|byte| *byte == 0x5a));
                received += CHUNK;
                // The reader's deliberately limited rate is the workload.
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(read.read(&mut chunk).await.unwrap(), 0, "a clean end");
            sent.await.unwrap().expect("every byte was taken");
        });
    }

    #[test]
    fn a_slow_reader_gets_all_of_a_large_page_over_a_local_stream() {
        a_slow_reader_gets_all_of_a_large_page(Form::Local);
    }

    #[test]
    fn a_slow_reader_gets_all_of_a_large_page_over_a_peer_stream() {
        a_slow_reader_gets_all_of_a_large_page(Form::PeerStream);
    }

    /// A page end that writes without end and counts what the link took,
    /// until its stream's reader goes.
    fn flood() -> (Arc<Ends>, Arc<AtomicU64>, Arc<AtomicBool>) {
        let (taken, stopped) = (
            Arc::new(AtomicU64::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let ends = {
            let (taken, stopped) = (Arc::clone(&taken), Arc::clone(&stopped));
            Arc::new(move |_, mut stream: LinkStream| {
                let (taken, stopped) = (Arc::clone(&taken), Arc::clone(&stopped));
                tokio::spawn(async move {
                    let chunk = [0x5a_u8; MAX_CHUNK];
                    while stream.write_all(&chunk).await.is_ok() {
                        taken.fetch_add(chunk.len() as u64, Ordering::SeqCst);
                    }
                    stopped.store(true, Ordering::SeqCst);
                });
            })
        };
        (ends, taken, stopped)
    }

    /// A reader that takes nothing holds its writer at one window: the
    /// link takes that much of the page and no more, the link's calls and
    /// its other streams go on beside it, and the reader going (its display
    /// closed, or its route let go) fails the writer and gives the stream's
    /// place back.
    #[test]
    fn a_reader_that_stops_holds_one_window_and_frees_it_when_it_goes() {
        let (ends, taken, stopped) = flood();
        let linked = linked(Form::Local, ends);
        linked.on(async {
            let stalled = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("a page stream");
            // The first byte named the end, so the window is whole again
            // only once the node read it: the writer stops within one.
            while taken.load(Ordering::SeqCst) < WINDOW_BYTES - MAX_CHUNK as u64 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // Every other place still opens, and each stream takes its own
            // window and no more, while the first stays where it stopped.
            let mut others = Vec::new();
            for _ in 1..MAX_PAGE_STREAMS {
                others.push(linked.link().page_proxy_stream().await.expect("a place"));
            }
            assert!(matches!(
                linked.link().page_proxy_stream().await,
                Err(OpenError::Cap(MAX_PAGE_STREAMS))
            ));
            let every = MAX_PAGE_STREAMS as u64 * (WINDOW_BYTES - MAX_CHUNK as u64);
            while taken.load(Ordering::SeqCst) < every {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            assert!(
                taken.load(Ordering::SeqCst) <= MAX_PAGE_STREAMS as u64 * WINDOW_BYTES,
                "a stream took more than its window"
            );
            assert!(!stopped.load(Ordering::SeqCst));
            drop(stalled);
            while !stopped.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // The place it held is free again.
            let _again = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("the freed place");
            drop(others);
        });
        // A call on the link answers while streams are held.
        let _: Hello = call_as(linked.link(), Call::Hello, WITHIN).expect("the link's lines");
    }

    /// A stream whose reader stopped holds no other stream and no line of
    /// the link: a second page goes both ways whole and a call answers,
    /// while the first stays at its window.
    #[test]
    fn two_streams_of_one_link_do_not_hold_each_other() {
        let (flooding, taken, _stopped) = flood();
        let echoing = echo();
        let first = AtomicBool::new(true);
        let ends: Arc<Ends> =
            Arc::new(
                move |end, stream| match first.swap(false, Ordering::SeqCst) {
                    true => flooding(end, stream),
                    false => echoing(end, stream),
                },
            );
        let linked = linked(Form::Local, ends);
        linked.on(async {
            let _stalled = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("a page stream");
            while taken.load(Ordering::SeqCst) < WINDOW_BYTES - MAX_CHUNK as u64 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            let page = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("a second stream");
            let (mut read, mut write) = tokio::io::split(page);
            const BYTES: usize = 4 * 1024 * 1024;
            let sent = tokio::spawn(async move {
                write.write_all(&vec![0x33_u8; BYTES]).await?;
                write.shutdown().await
            });
            let mut back = Vec::new();
            read.read_to_end(&mut back).await.expect("the second page");
            assert_eq!(back.len(), BYTES);
            sent.await.unwrap().unwrap();
            assert!(taken.load(Ordering::SeqCst) <= WINDOW_BYTES);
        });
        let _: Hello = call_as(linked.link(), Call::Hello, WITHIN).expect("the link's lines");
    }

    /// A link that drops in the middle of a page fails the page's reader:
    /// what it read so far is never a clean end.
    #[test]
    fn a_link_that_drops_mid_page_fails_its_reader() {
        for form in [Form::Local, Form::PeerStream] {
            let (ends, taken, _stopped) = flood();
            let linked = linked(form, ends);
            let failure = linked.on(async {
                let mut page = linked
                    .link()
                    .page_proxy_stream()
                    .await
                    .expect("a page stream");
                let mut chunk = vec![0_u8; MAX_CHUNK];
                page.read_exact(&mut chunk).await.expect("the page began");
                while taken.load(Ordering::SeqCst) < WINDOW_BYTES {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
                linked.link().close("the link dropped");
                loop {
                    match page.read(&mut chunk).await {
                        Ok(0) => panic!("{form:?}: a cut page ended cleanly"),
                        Ok(_) => {}
                        Err(error) => break error,
                    }
                }
            });
            assert_eq!(failure.kind(), io::ErrorKind::ConnectionReset, "{form:?}");
            assert!(matches!(
                linked.on(linked.link().page_proxy_stream()),
                Err(OpenError::Ended(_))
            ));
        }
    }

    /// The browser relay has its own count: past it the next open is
    /// refused while page streams still open, and one closing makes room
    /// (B15, D-20). This is the count at the end that opens them.
    #[test]
    fn browser_relay_streams_have_their_own_cap() {
        let linked = linked(Form::Local, echo());
        linked.on(async {
            let mut relays = Vec::new();
            for _ in 0..MAX_BROWSER_STREAMS {
                relays.push(linked.link().browser_relay_stream().await.expect("a relay"));
            }
            assert!(matches!(
                linked.link().browser_relay_stream().await,
                Err(OpenError::Cap(MAX_BROWSER_STREAMS))
            ));
            let _page = linked
                .link()
                .page_proxy_stream()
                .await
                .expect("a page stream");
            relays.pop();
            let mut relay = linked
                .link()
                .browser_relay_stream()
                .await
                .expect("the freed place");
            relay.write_all(b"cdp").await.unwrap();
            let mut answer = [0_u8; 3];
            relay.read_exact(&mut answer).await.unwrap();
            assert_eq!(&answer, b"cdp");
        });
    }

    /// One line of the link's carrier while it is lines.
    fn read_line(from: &mut impl Read) -> Vec<u8> {
        let mut line = Vec::new();
        let mut byte = [0_u8; 1];
        while from.read(&mut byte).unwrap_or(0) == 1 {
            line.push(byte[0]);
            if byte[0] == b'\n' {
                break;
            }
        }
        line
    }

    /// A node that answers the core's `Hello` with `protocol` and, like a
    /// node of that protocol, goes on in lines: the answer to each further
    /// request is `null`.
    fn node_in_lines(protocol: u32) -> (RemoteHost, std::thread::JoinHandle<()>) {
        let (core_end, mut node_end) = hide_platform::ipc::LocalStream::pair().expect("a pair");
        let node = std::thread::spawn(move || {
            let mut reading = node_end.duplicate();
            loop {
                let line = read_line(&mut reading);
                if line.is_empty() {
                    return;
                }
                if line == hide_node_link::liveness::PING_LINE {
                    continue;
                }
                let request: Request = serde_json::from_slice(&line).expect("a request line");
                let answer = match request.call {
                    Call::Hello => serde_json::json!({"id": request.id, "ok": {
                        "protocol": protocol, "version": "0", "os": "test", "arch": "test",
                        "home": null, "home_real": null,
                        "machine_identity": {"state": "unavailable", "reason": "a test"},
                    }}),
                    _ => serde_json::json!({"id": request.id, "ok": null}),
                };
                let mut answer = serde_json::to_vec(&answer).unwrap();
                answer.push(b'\n');
                if node_end.write_all(&answer).is_err() {
                    return;
                }
            }
        });
        let link = super::super::over_local_stream("test:lines", core_end, None, Box::new(|_| {}))
            .expect("a link");
        (link, node)
    }

    /// A node's answer that the link's reader has before the `Hello`'s
    /// write returned still decides the link: the reader waits for the
    /// write to hand over the link's writer, and the link speaks streams.
    /// Read first without that wait, the answer was taken for a line, and
    /// the greeting then kept the writer for good.
    #[test]
    fn an_answer_read_before_its_hellos_write_returned_still_greets() {
        use std::sync::mpsc::{Receiver, Sender, channel};

        /// Hands the carrier the link's first line at once, and returns
        /// from that write only when released.
        struct HeldWrite(hide_platform::ipc::LocalStream, Option<Receiver<()>>);
        impl Write for HeldWrite {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                self.0.write_all(bytes)?;
                if bytes != hide_node_link::liveness::PING_LINE
                    && let Some(released) = self.1.take()
                {
                    let _ = released.recv();
                }
                Ok(bytes.len())
            }

            fn flush(&mut self) -> io::Result<()> {
                self.0.flush()
            }
        }
        /// Says when the link's reader thread has handed the node's first
        /// bytes on: it asks for more only after that.
        struct ToldRead(hide_platform::ipc::LocalStream, bool, Option<Sender<()>>);
        impl Read for ToldRead {
            fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
                if self.1
                    && let Some(told) = self.2.take()
                {
                    let _ = told.send(());
                }
                let read = self.0.read(buffer)?;
                self.1 |= read > 0;
                Ok(read)
            }
        }

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a runtime");
        let (core_end, node_end) = hide_platform::ipc::LocalStream::pair().expect("a pair");
        let handle = runtime.handle().clone();
        let node = std::thread::spawn(move || {
            let end = node_end.shutdown_handle();
            serve_node(
                node_end.duplicate(),
                node_end,
                move || end.shutdown(),
                &handle,
                echo(),
            );
        });
        let (release, released) = channel();
        let (told, answered) = channel();
        let close = core_end.shutdown_handle();
        let link = super::super::over_stream(
            "test:held",
            Box::new(ToldRead(core_end.duplicate(), false, Some(told))),
            Box::new(HeldWrite(core_end, Some(released))),
            Box::new(move || close.shutdown()),
            None,
            Box::new(|_| {}),
        )
        .expect("a link");
        let greeting = link.clone();
        let hello = std::thread::spawn(move || call_as::<Hello>(&greeting, Call::Hello, WITHIN));
        answered
            .recv_timeout(WITHIN)
            .expect("the node's answer reached the link's reader");
        // One turn of the link's own worker behind that hand-over: its
        // reader has the answer by then, and the write is still held.
        let turn = link.inner.runtime.handle().spawn(async {});
        runtime.block_on(turn).expect("the link's runtime");
        release.send(()).expect("the held write");
        let hello = hello.join().unwrap().expect("the node answers its Hello");
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        runtime.block_on(async {
            let mut page = tokio::time::timeout(WITHIN, link.page_proxy_stream())
                .await
                .expect("the open hung")
                .expect("the link speaks streams");
            page.write_all(b"page").await.unwrap();
            let mut back = [0_u8; 4];
            tokio::time::timeout(WITHIN, page.read_exact(&mut back))
                .await
                .expect("the page hung")
                .unwrap();
            assert_eq!(&back, b"page");
        });
        link.close("the test ended");
        node.join().unwrap();
    }

    /// A node of another protocol keeps its link in lines, where the
    /// caller's refusal reads its answer and ends it with the words it
    /// always had; the audited protocol-24 helper goes on answering calls
    /// in lines, and neither is offered a stream.
    #[test]
    fn a_node_of_another_protocol_keeps_its_link_in_lines() {
        for protocol in [24, PROTOCOL_VERSION - 1] {
            let (link, node) = node_in_lines(protocol);
            let hello: Hello = call_as(&link, Call::Hello, WITHIN).expect("its Hello");
            assert_eq!(hello.protocol, protocol);
            assert_eq!(
                super::super::helper_protocol_refusal(&hello).is_some(),
                protocol != 24
            );
            // The next request reaches it as a line and is answered.
            link.call(Call::HoldersStart, WITHIN)
                .unwrap_or_else(|error| panic!("protocol {protocol}: a line after Hello: {error}"));
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            assert!(matches!(
                runtime.block_on(link.page_proxy_stream()),
                Err(OpenError::Lines)
            ));
            link.close("the test ended");
            node.join().unwrap();
        }
    }

    /// Only the core opens streams: one a node opens is ended by the core
    /// unread, so its writer fails and its reader reads the end.
    #[test]
    fn a_stream_the_node_opens_is_ended_by_the_core() {
        let (core_end, mut node_end) = hide_platform::ipc::LocalStream::pair().expect("a pair");
        let link = super::super::over_local_stream("test:opens", core_end, None, Box::new(|_| {}))
            .expect("a link");
        let node = std::thread::spawn(move || {
            let mut reading = node_end.duplicate();
            let request: Request =
                serde_json::from_slice(&read_line(&mut reading)).expect("the core's Hello");
            assert_eq!(request.call, Call::Hello);
            let mut answer = serde_json::to_vec(&serde_json::json!({"id": request.id, "ok": {
                "protocol": PROTOCOL_VERSION, "version": "0", "os": "test", "arch": "test",
                "home": null, "home_real": null,
                "machine_identity": {"state": "unavailable", "reason": "a test"},
            }}))
            .unwrap();
            answer.push(b'\n');
            node_end.write_all(&answer).unwrap();
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let end = node_end.shutdown_handle();
            let (pipe, mut opened) = Pipe::start(
                Carrier::new(reading, node_end, move || end.shutdown()),
                false,
            )
            .expect("the node's streams");
            runtime.block_on(async {
                let _lines = tokio::time::timeout(WITHIN, opened.recv())
                    .await
                    .expect("the core opens the link's lines")
                    .expect("the link's lines");
                let (mut send, mut recv) = pipe.open(bytes_priority()).expect("an open");
                let mut unread = Vec::new();
                let ended = tokio::time::timeout(WITHIN, recv.read_to_end(&mut unread)).await;
                assert_eq!(ended.expect("the core ended the stream").unwrap(), 0);
                // A whole window was the stream's credit; the core stopped
                // it, so no write is taken however much is offered.
                let chunk = vec![0_u8; MAX_CHUNK];
                let mut refused = false;
                for _ in 0..=WINDOW {
                    if send.write_all(&chunk).await.is_err() {
                        refused = true;
                        break;
                    }
                }
                assert!(refused, "the core took a stream its node opened");
            });
            pipe.close(0);
        });
        let hello: Hello = call_as(&link, Call::Hello, WITHIN).expect("the node's Hello");
        assert_eq!(hello.protocol, PROTOCOL_VERSION);
        node.join().unwrap();
        link.close("the test ended");
    }

    /// A core at an end's cap that lets its streams go and opens as many
    /// again at once has them all taken, though the node's end has let none
    /// of the first go: a place is given back at each end when that end
    /// lets the stream go, and the node holds twice the opener's number for
    /// the ones in between.
    #[test]
    fn streams_opened_as_others_are_let_go_are_all_taken() {
        // An end that answers and then keeps its stream for good.
        let keeping: Arc<Ends> = Arc::new(|_, stream| {
            tokio::spawn(async move {
                let (mut read, mut write) = tokio::io::split(stream);
                let _ = tokio::io::copy(&mut read, &mut write).await;
                std::future::pending::<()>().await;
            });
        });
        let linked = linked(Form::Local, keeping);
        linked.on(async {
            for _ in 0..2 {
                let mut relays = Vec::new();
                for _ in 0..MAX_BROWSER_STREAMS {
                    let mut relay = linked.link().browser_relay_stream().await.expect("a relay");
                    relay.write_all(b"cdp").await.unwrap();
                    let mut answer = [0_u8; 3];
                    relay
                        .read_exact(&mut answer)
                        .await
                        .expect("the node ended a stream within the opener's cap");
                    relays.push(relay);
                }
            }
        });
    }

    /// The node counts its ends too, twice the opener's numbers: a core
    /// that opens past that, as another machine's core could, has the
    /// stream ended at once and unread, the streams the end holds go on,
    /// and a place one of them frees is taken.
    #[test]
    fn the_node_ends_a_stream_past_an_ends_cap() {
        /// A stream to `end` opened on the link's carrier itself, past the
        /// count the core's own opens keep.
        async fn uncounted(
            pipe: &Pipe,
            end: LinkEnd,
        ) -> (hide_peer::mux::PipeSend, hide_peer::mux::PipeRecv) {
            let (mut send, recv) = pipe.open(bytes_priority()).expect("an open");
            send.write_all(&[end.byte()]).await.expect("the first byte");
            (send, recv)
        }
        /// Whether the node's end took the stream: it echoes, or it ended.
        async fn taken(
            (send, recv): &mut (hide_peer::mux::PipeSend, hide_peer::mux::PipeRecv),
        ) -> bool {
            if send.write_all(b"in").await.is_err() {
                return false;
            }
            let mut back = [0_u8; 2];
            recv.read_exact(&mut back).await.is_ok()
        }

        let linked = linked(Form::Local, echo());
        let streams = linked
            .link()
            .inner
            .streams
            .get()
            .expect("the link's streams");
        linked.on(async {
            for end in [LinkEnd::BrowserRelay, LinkEnd::PageProxy] {
                let mut held = Vec::new();
                for _ in 0..2 * end.cap() {
                    let mut stream = uncounted(&streams.pipe, end).await;
                    assert!(taken(&mut stream).await, "{end:?} within its cap");
                    held.push(stream);
                }
                let (_send, mut recv) = uncounted(&streams.pipe, end).await;
                let mut unread = Vec::new();
                assert_eq!(
                    recv.read_to_end(&mut unread).await.unwrap(),
                    0,
                    "the node took a stream past twice the cap of {end:?}"
                );
                for stream in &mut held {
                    assert!(taken(stream).await, "a held stream of {end:?} went on");
                }
                // The node gives the place back when its end lets the
                // stream go, which follows this end's close.
                held.pop();
                loop {
                    let mut stream = uncounted(&streams.pipe, end).await;
                    if taken(&mut stream).await {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            }
        });
    }

    /// A stream whose first byte names no end is ended by the node unread,
    /// and the node opens no stream of its own.
    #[test]
    fn a_stream_to_no_end_is_ended_by_the_node() {
        let reached = Arc::new(AtomicUsize::new(0));
        let ends: Arc<Ends> = {
            let reached = Arc::clone(&reached);
            Arc::new(move |_, _| {
                reached.fetch_add(1, Ordering::SeqCst);
            })
        };
        let linked = linked(Form::Local, ends);
        let streams = linked
            .link()
            .inner
            .streams
            .get()
            .expect("the link's streams");
        linked.on(async {
            let (mut send, mut recv) = streams.pipe.open(bytes_priority()).expect("an open");
            send.write_all(&[0xff, 1, 2, 3]).await.unwrap();
            let mut unread = Vec::new();
            assert_eq!(recv.read_to_end(&mut unread).await.unwrap(), 0);
            drop((send, recv));
            // One stream holds a place then, the link's lines: the node
            // opened none.
            while streams.pipe.streams() != 1 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        });
        assert_eq!(reached.load(Ordering::SeqCst), 0);
    }

    /// A link's threads and tasks are the link's: once it ends, by a close,
    /// by its last clone dropped, or by a node the caller refuses, nothing
    /// holds a half of its carrier at either end.
    #[test]
    fn nothing_of_a_link_outlives_it() {
        for form in [Form::Local, Form::PeerStream] {
            // Closed, with a stream open and its reader stopped.
            let (ends, taken, _stopped) = flood();
            let linked = linked(form, ends);
            let page = linked
                .on(linked.link().page_proxy_stream())
                .expect("a stream");
            linked.on(async {
                while taken.load(Ordering::SeqCst) < WINDOW_BYTES - MAX_CHUNK as u64 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            });
            linked.link().close("closed");
            linked.nothing_left();
            drop(page);

            // Dropped, with a stream open and its reader stopped.
            let (ends, taken, _stopped) = flood();
            let mut linked = self::linked(form, ends);
            let page = linked
                .on(linked.link().page_proxy_stream())
                .expect("a stream");
            linked.on(async {
                while taken.load(Ordering::SeqCst) < WINDOW_BYTES - MAX_CHUNK as u64 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            });
            linked.let_go();
            linked.nothing_left();
            drop(page);

            // Never greeted: the caller let it go before its Hello. A link
            // in lines keeps its carrier's writing half in its own value,
            // no thread's, so that goes with the last clone.
            let mut linked = unlinked(form, echo());
            linked.link().close("refused");
            linked.let_go();
            linked.nothing_left();
        }
        // Greeted by a node of another protocol, which the caller refuses.
        let (link, node) = node_in_lines(PROTOCOL_VERSION - 1);
        let _: Hello = call_as(&link, Call::Hello, WITHIN).expect("its Hello");
        drop(link);
        node.join().unwrap();
    }
}
