//! A node behind a child's pipes, the carrier of an SSH and a WSL device's
//! link (`hide_node::ssh::host::over_child`): the shipped `hided node
//! serve` is the child, with no `ssh` or `wsl.exe` between, so the core's
//! end reads and writes a child's standard streams as it does for a device.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use hide_node::ssh::RemoteHost;
use hide_node_link::call_as;
use hide_node_link::protocol::{Call, Hello, PROTOCOL_VERSION};
use hide_platform::process::OwnedChild;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const HELPER: &str = env!("CARGO_BIN_EXE_hided");
/// A hang guard, never a pause.
const WITHIN: Duration = Duration::from_secs(60);
const PAGE: usize = 50 * 1024 * 1024;

/// A greeted link to a `hided node serve` of `home`, and the child's pid.
fn node_child(home: &Path) -> (RemoteHost, u32) {
    let mut command = Command::new(HELPER);
    // Nothing of the pane or the daemon that runs the test reaches the node.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("HIDE_") || key.to_string_lossy().starts_with("HERDR_")
        {
            command.env_remove(key);
        }
    }
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("PATH", "")
        .args(["node", "serve"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = OwnedChild::spawn(&mut command).unwrap();
    let pid = child.id();
    let link = hide_node::ssh::host::over_child("child:test", child, None, Box::new(|_| {}))
        .expect("a link over the child");
    let hello: Hello = call_as(&link, Call::Hello, WITHIN).expect("the node answers its Hello");
    assert_eq!(hello.protocol, PROTOCOL_VERSION);
    (link, pid)
}

/// A loopback server on the node's machine that answers a request with
/// [`PAGE`] bytes, and counts the bytes its connections took.
struct Origin {
    address: std::net::SocketAddr,
    taken: Arc<AtomicU64>,
    ended: std::sync::mpsc::Receiver<()>,
}

impl Origin {
    fn start() -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let taken = Arc::new(AtomicU64::new(0));
        let (closed, ended) = std::sync::mpsc::channel();
        let counted = Arc::clone(&taken);
        std::thread::spawn(move || {
            for connection in listener.incoming() {
                let Ok(mut connection) = connection else {
                    break;
                };
                let taken = Arc::clone(&counted);
                let closed = closed.clone();
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut chunk = [0_u8; 1024];
                    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                        match connection.read(&mut chunk) {
                            Ok(0) | Err(_) => return,
                            Ok(read) => request.extend_from_slice(&chunk[..read]),
                        }
                    }
                    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {PAGE}\r\n\r\n");
                    let body = [0x5a_u8; 64 * 1024];
                    if connection.write_all(head.as_bytes()).is_ok() {
                        for _ in 0..PAGE / body.len() {
                            if connection.write_all(&body).is_err() {
                                break;
                            }
                            taken.fetch_add(body.len() as u64, Ordering::SeqCst);
                        }
                    }
                    // Its end, or the body cut short, is the other side's.
                    while matches!(connection.read(&mut chunk), Ok(read) if read > 0) {}
                    let _ = closed.send(());
                });
            }
        });
        Self {
            address,
            taken,
            ended,
        }
    }

    fn request(&self) -> Vec<u8> {
        format!(
            "GET http://{}/ HTTP/1.1\r\nHost: {}\r\n\r\n",
            self.address, self.address
        )
        .into_bytes()
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// Reads a page's answer up to the end of its head; what it read of the
/// body.
async fn head(page: &mut (impl tokio::io::AsyncRead + Unpin)) -> usize {
    let mut answer = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        if let Some(end) = answer.windows(4).position(|end| end == b"\r\n\r\n") {
            assert!(answer.starts_with(b"HTTP/1.1 200"), "the page's answer");
            assert!(answer[end + 4..].iter().all(|byte| *byte == 0x5a));
            return answer.len() - end - 4;
        }
        let read = page.read(&mut chunk).await.expect("the page's head");
        assert!(read > 0, "the page ended in its head");
        answer.extend_from_slice(&chunk[..read]);
    }
}

/// 50 MiB of a page on the node's machine to a reader that takes one
/// 64 KiB chunk each 10 ms, over a child's pipes: every byte arrives. The
/// node's writer waits for the reader, where the bridge this replaced cut
/// the page once the reader was 64 chunks behind.
#[test]
fn a_slow_reader_gets_all_of_a_large_page_from_a_node_child() {
    let home = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let (link, _pid) = node_child(home.path());
    runtime().block_on(async {
        tokio::time::timeout(WITHIN, async {
            let mut page = link.page_proxy_stream().await.expect("a page stream");
            page.write_all(&origin.request()).await.unwrap();
            let mut received = head(&mut page).await;
            let mut chunk = vec![0_u8; 64 * 1024];
            while received < PAGE {
                let read = page
                    .read(&mut chunk)
                    .await
                    .unwrap_or_else(|error| panic!("cut after {received} bytes: {error}"));
                assert!(read > 0, "ended after {received} bytes");
                assert!(chunk[..read].iter().all(|byte| *byte == 0x5a));
                received += read;
                tokio::time::sleep(Duration::from_millis(10)).await; // wait-ok: the workload, a reader limited to one chunk each 10 ms
            }
            assert_eq!(received, PAGE);
        })
        .await
        .expect("the page hung");
    });
    link.close("the test is done");
}

/// Nothing behind a child's link outlives it: with a page open whose reader
/// stopped after the head, so its writers wait all the way to the origin,
/// the link's close ends the origin's connection and the node child.
#[test]
fn a_node_child_and_its_pages_end_with_the_link() {
    /// Half a window of the multiplexer: the page is under way.
    const UNDER_WAY: u64 = 1024 * 1024;
    let home = tempfile::tempdir().unwrap();
    let origin = Origin::start();
    let (link, pid) = node_child(home.path());
    let runtime = runtime();
    let page = runtime.block_on(async {
        tokio::time::timeout(WITHIN, async {
            let mut page = link.page_proxy_stream().await.expect("a page stream");
            page.write_all(&origin.request()).await.unwrap();
            head(&mut page).await;
            page
        })
        .await
        .expect("the page hung")
    });
    let deadline = Instant::now() + WITHIN;
    while origin.taken.load(Ordering::SeqCst) < UNDER_WAY {
        assert!(Instant::now() < deadline, "the page never got under way");
        std::thread::yield_now();
    }
    link.close("closed");
    origin
        .ended
        .recv_timeout(WITHIN)
        .expect("the node kept a closed link's page connection");
    while hide_platform::process::is_alive(pid) {
        assert!(
            Instant::now() < deadline,
            "the node child outlived its link"
        );
        std::thread::yield_now();
    }
    assert!(
        origin.taken.load(Ordering::SeqCst) < PAGE as u64,
        "a stopped reader's page was taken whole"
    );
    drop(page);
}
