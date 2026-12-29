//! Another machine's view of a Hide (PRD device-connect-iroh c1; D-53, D-67,
//! B17, B52, B63): the guest's desktop reaches its host's page and socket
//! through the guest's own daemon, over the screen streams of the one
//! connection the two paired with. The view draws the host, refuses on its
//! own socket what lets a machine in, and leaves nothing on the host once it
//! closes. It ends when the host pauses the guest's way in.

use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::header::AUTHORIZATION;

use super::{GUEST, Socket, StopOnDrop, Terminal, WITHIN, Window, host_env, pair_by_link};

/// The guest daemon's port and token, as its state file says.
pub(super) fn daemon_of(terminal: &Terminal) -> (u16, String) {
    let state = hided::state_file::read_state(&terminal.state)
        .unwrap()
        .expect("the guest daemon is running");
    (state.port, state.token)
}

/// A GET on the guest daemon, with its token or none.
async fn get(port: u16, path: &str, token: Option<&str>) -> (u16, String) {
    let (answer, body) = answer(port, path, token).await;
    (answer.status.as_u16(), body)
}

/// The daemon's whole answer to one GET.
async fn answer(
    port: u16,
    path: &str,
    token: Option<&str>,
) -> (hyper::http::response::Parts, String) {
    use http_body_util::{BodyExt, Empty};
    use hyper_util::client::legacy::Client;
    use hyper_util::rt::TokioExecutor;
    let client = Client::builder(TokioExecutor::new()).build_http::<Empty<hyper::body::Bytes>>();
    let mut request = hyper::Request::get(format!("http://127.0.0.1:{port}{path}"));
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = client
        .request(request.body(Empty::new()).unwrap())
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let body = body.collect().await.unwrap().to_bytes();
    (parts, String::from_utf8_lossy(&body).into_owned())
}

/// The key the guest lists its one paired machine under.
pub(super) fn host_key(guest: &Terminal) -> String {
    let peers = guest.peers();
    let [peer] = peers.as_slice() else {
        panic!("one paired machine: {peers:?}")
    };
    peer["connection_id"].as_str().unwrap().to_owned()
}

/// The desktop's view socket on the guest daemon, for the page opened under
/// `key`: the handshake, or the status the daemon refused it with.
async fn view_socket(port: u16, token: &str, host: &str, key: &str) -> Result<Socket, u16> {
    let mut request = format!("ws://127.0.0.1:{port}/peer-screen/{host}/ws?key={key}")
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert(AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => Ok(socket),
        Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
            Err(response.status().as_u16())
        }
        Err(error) => panic!("the view socket: {error}"),
    }
}

/// The desktop's view socket on the guest daemon, its handshake sent as a
/// page that holds no token of the host sends it.
pub(super) async fn open_view(port: u16, token: &str, host: &str, key: &str) -> Socket {
    open_view_saying(port, token, host, key, json!({})).await
}

/// `open_view` with `more` added to the handshake.
async fn open_view_saying(port: u16, token: &str, host: &str, key: &str, more: Value) -> Socket {
    let mut socket = view_socket(port, token, host, key)
        .await
        .unwrap_or_else(|status| panic!("the view socket was refused: {status}"));
    let mut handshake = json!({"token": "", "schema_version": 2, "client_kind": "desktop",
        "snapshot_format": "semantic-rest-v1"});
    for (name, value) in more.as_object().unwrap() {
        handshake[name] = value.clone();
    }
    socket
        .send(Message::Text(handshake.to_string().into()))
        .await
        .unwrap();
    socket
}

/// What the host's daemon counts as drawing its browser displays now (`/health`).
async fn page_renderers(running: &hided::RunningDaemon) -> u64 {
    counted(running, "page_renderers").await
}

/// One of the host daemon's counts in `/health`.
async fn counted(running: &hided::RunningDaemon, count: &str) -> u64 {
    let (_, body) = get(running.port, "/health", None).await;
    serde_json::from_str::<Value>(&body).unwrap()[count]
        .as_u64()
        .unwrap()
}

/// Waits until the host counts `wanted` page renderers.
async fn page_renderers_become(running: &hided::RunningDaemon, wanted: u64) {
    counted_becomes(running, "page_renderers", wanted).await;
}

/// Waits until the host's `count` in `/health` is `wanted`.
async fn counted_becomes(running: &hided::RunningDaemon, count: &str, wanted: u64) {
    let deadline = Instant::now() + WITHIN;
    loop {
        let now = counted(running, count).await;
        if now == wanted {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{count} stayed {now}, not {wanted}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: the host counts a screen once its handshake lands and uncounts it once its socket closes
    }
}

pub(super) async fn send(socket: &mut Socket, kind: &str, payload: Value) {
    socket
        .send(Message::Text(
            json!({"schema_version": hide_core::SCHEMA_VERSION, "kind": kind, "payload": payload})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
}

/// The frames the view is sent until `wanted` takes one.
pub(super) async fn until(
    socket: &mut Socket,
    what: &str,
    wanted: impl Fn(&Value) -> bool,
) -> Vec<Value> {
    let deadline = Instant::now() + WITHIN;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let frame = tokio::time::timeout(left, socket.next())
            .await
            .unwrap_or_else(|_| panic!("no {what} came: {seen:?}"))
            .unwrap_or_else(|| panic!("the view closed before {what}: {seen:?}"));
        let Ok(Message::Text(text)) = frame else {
            continue;
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        let done = wanted(&value);
        seen.push(value);
        if done {
            return seen;
        }
    }
}

/// The code the daemon closes `window` with; the frames before it are passed over.
async fn close_code(window: &mut Window) -> u16 {
    let deadline = Instant::now() + WITHIN;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(left, window.0.next()).await {
            Err(_) => panic!("the daemon did not close the screen"),
            Ok(Some(Ok(Message::Close(frame)))) => {
                return frame.map_or(1005, |frame| u16::from(frame.code));
            }
            Ok(Some(Ok(_))) => {}
            Ok(None | Some(Err(_))) => return 1006,
        }
    }
}

/// How many clients the host's daemon counts now (`/health`).
async fn host_clients(running: &hided::RunningDaemon) -> u64 {
    let (_, body) = get(running.port, "/health", None).await;
    serde_json::from_str::<Value>(&body).unwrap()["clients"]
        .as_u64()
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_guest_views_its_host_and_the_view_lets_nothing_in() {
    let root = crate::fixtures::fixture_root("hv");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let before = host_clients(&running).await;

    // The host's page comes through the guest's daemon, for its token only;
    // the host answers nothing but its page, its assets and its socket.
    let page_path = format!("/peer-screen/{host_id}/?key={key}");
    // The page keeps the policy the host's own build wrote for it.
    let (answered, page) = answer(port, &page_path, Some(&token)).await;
    assert_eq!(answered.status, 200, "{page}");
    assert_eq!(answered.headers["content-type"], "text/html; charset=utf-8");
    assert_eq!(answered.headers["x-content-type-options"], "nosniff");
    let policy = answered.headers["content-security-policy"]
        .to_str()
        .unwrap();
    assert!(policy.contains("frame-ancestors 'none'"), "{policy}");
    let (status, _) = get(port, &page_path, None).await;
    assert_eq!(status, 401);
    let (status, _) = get(
        port,
        &format!("/peer-screen/{host_id}/health"),
        Some(&token),
    )
    .await;
    assert_eq!(status, 404);
    let (status, body) = get(
        port,
        &format!("/peer-screen/no-such-machine/?key={key}"),
        Some(&token),
    )
    .await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["reason"],
        "not_paired"
    );

    // B17: the view is the host's screen: its daemon frame names the host,
    // and a snapshot follows. It is never sent the host's pairings.
    let mut view = open_view(port, &token, &host_id, &key).await;
    let opened = until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let daemon = opened
        .iter()
        .find(|frame| frame["type"] == "daemon")
        .expect("a daemon frame");
    assert_eq!(
        daemon["payload"]["state_dir"],
        root.path().join("host-state").display().to_string(),
        "{daemon}"
    );
    assert!(
        opened.iter().all(|frame| frame["type"] != "pairing"),
        "{opened:?}"
    );
    // It takes a seat of its own beside the host's windows.
    assert_eq!(host_clients(&running).await, before + 1);

    // D-53, B52: what lets a machine or a tool in, and a kind no one
    // classified, is refused on the view's socket alone.
    for kind in ["pairing_share", "access_revoke", "s3_unclassified_probe"] {
        send(&mut view, kind, json!({"request_id": "v1"})).await;
        let seen = until(&mut view, "the refusal", |frame| frame["type"] == "refused").await;
        let refused = seen.last().unwrap();
        assert_eq!(refused["payload"]["kind"], kind, "{refused}");
    }
    // ... and never lands in what every screen of the host shows.
    let mut own = Window::open(&running, "web").await;
    let snapshot = own
        .frame("the host's snapshot", |frame| frame["type"] == "snapshot")
        .await;
    assert!(
        snapshot["payload"]["rest"]["status"]["last_error"].is_null(),
        "{}",
        snapshot["payload"]["rest"]["status"]
    );
    drop(own);

    // D-67: the view takes none of this machine's eight places. With it
    // open, seven windows are this machine's own, a command from its
    // terminal is answered, an eighth window draws, and only a ninth is
    // refused `client_limit`, while the view still answers. A phone takes
    // none of them: it comes by the relay or the direct door (mission-127).
    let mut windows = Vec::new();
    for _ in 0..7 {
        let mut window = Window::open(&running, "web").await;
        window
            .frame("a window's snapshot", |frame| frame["type"] == "snapshot")
            .await;
        windows.push(window);
    }
    // A `hide <path>` from this machine's terminal is answered.
    let mut cli = Window::open(&running, "cli").await;
    cli.0
        .send(Message::Text(
            json!({"type": "project_add", "request_id": "c1",
                "path": root.path().join("no-such-folder").display().to_string()})
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    let answer = cli
        .frame("the command's answer", |frame| {
            frame["type"] == "workspace_result"
        })
        .await;
    assert_ne!(answer["reason"], "client_limit", "{answer}");
    drop(cli);
    let mut eighth = Window::open(&running, "web").await;
    eighth
        .frame("the eighth window's snapshot", |frame| {
            frame["type"] == "snapshot"
        })
        .await;
    windows.push(eighth);
    let mut ninth = Window::open(&running, "web").await;
    assert_eq!(close_code(&mut ninth).await, 4004, "client_limit");
    send(&mut view, "pairing_share", json!({"request_id": "v2"})).await;
    until(&mut view, "the view still answering", |frame| {
        frame["type"] == "refused"
    })
    .await;
    drop(windows);

    // B63: the view's end leaves nothing on the host.
    drop(view);
    let deadline = Instant::now() + WITHIN;
    while host_clients(&running).await != before {
        assert!(
            Instant::now() < deadline,
            "the view's seat stayed on the host"
        );
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the close crosses the connection; the count is the host daemon's own
    }

    // B21, B25: the host pauses the guest's way in; the guest's next view
    // says so instead of opening.
    let paused = host.run(&["device", "pause", GUEST, "--incoming", "--json"]);
    assert!(paused.ok, "{}", paused.text());
    guest
        .peer_becomes("the guest hears the pause", |peer| {
            peer["opens"] == "paused_there"
        })
        .await;
    let (status, body) = get(port, &page_path, Some(&token)).await;
    assert_eq!(status, 503, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["reason"],
        "paused_there"
    );
}

/// The host's phones from a paired machine's view (D-70, D-76): the view
/// turns phones on and shows the QR a person at the host sees too, counts as
/// a screen watching Settings › Devices, so the code outlives the host's own
/// page leaving, and ends with the last watcher: here the view, whose machine
/// goes without a word, so its connection drops while the page is still on
/// Settings.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paired_view_pairs_a_phone_and_its_dropped_connection_ends_the_code() {
    let root = crate::fixtures::fixture_root("hq");
    // Phones go through a relay on this loopback listener, as on every
    // system; the peer link keeps its direct address and never dials it.
    let relay = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = hided::start_daemon(hided::env::Env {
        relay_url: format!("ws://127.0.0.1:{}/ws", relay.local_addr().unwrap().port()),
        direct_check_loopback: false,
        ..host_env(root.path())
    })
    .await
    .unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let mut view = open_view(port, &token, &host_id, &host_key(&guest)).await;
    until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let mobile = |wanted: fn(&Value) -> bool| {
        move |frame: &Value| frame["type"] == "mobile" && wanted(&frame["payload"])
    };

    // The view asks for a code, as the host's own window does, which brings
    // the relay up for it; the host's window watching too sees the same QR.
    send(&mut view, "mobile_observe", json!({"observing": true})).await;
    send(&mut view, "mobile_show_code", json!({})).await;
    let _device = crate::mobile_relay::accept(&relay).await;
    let shown = until(
        &mut view,
        "the QR once the relay is up",
        mobile(|p| p["relay"]["state"] == "connected" && p["qr"].is_string()),
    )
    .await;
    let shown = &shown.last().unwrap()["payload"];
    assert!(shown["code_expires_at_ms"].is_u64(), "{shown}");
    let with_view = host_clients(&running).await;
    let mut own = Window::open(&running, "web").await;
    own.send("mobile_observe", json!({"observing": true})).await;
    let at_host = own
        .frame("the same QR", |frame| {
            frame["type"] == "mobile" && frame["payload"]["qr"].is_string()
        })
        .await;
    assert_eq!(at_host["payload"]["qr"], shown["qr"]);

    // The host's page leaving keeps the code: the view still watches. A
    // window opened once the host has let the page go is sent the code as
    // it is then.
    drop(own);
    let deadline = Instant::now() + WITHIN;
    while host_clients(&running).await != with_view {
        assert!(Instant::now() < deadline, "the host's page stayed");
        tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: the host lets a screen go once its socket closes, and counts it out last
    }
    let mut own = Window::open(&running, "web").await;
    let kept = own
        .frame("the code now", |frame| frame["type"] == "mobile")
        .await;
    assert_eq!(kept["payload"]["qr"], shown["qr"], "the view is a watcher");

    // The guest's daemon stops with its view still on Settings: the host's
    // side of the view drops, and with it the last watcher and the code.
    let stopped = guest.run(&["stop"]);
    assert!(stopped.ok, "{}", stopped.text());
    own.frame("the code ended", |frame| {
        frame["type"] == "mobile" && frame["payload"]["qr"].is_null()
    })
    .await;
    running.mobile.shutdown().await;
    running.stop();
}

/// Security pre-review S1: a page is the screen of the key its machine was
/// paired under. When another Hide takes the same device id under a new key
/// (the machine lost its key and was set up again), every request that
/// names the earlier key, its page, its assets and its socket, is refused,
/// so a page the earlier host loaded and the desktop still holds never
/// reaches the later host; the later key's page and socket open on the
/// later host. A request that names no key is no request.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_view_asked_under_a_device_s_earlier_key_is_refused_once_another_host_takes_it() {
    let root = crate::fixtures::fixture_root("hk");
    let earlier = hided::start_daemon(host_env(root.path())).await.unwrap();
    let earlier_host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, device, _) = pair_by_link(&earlier, &earlier_host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let first = host_key(&guest);
    let (status, page) = get(
        port,
        &format!("/peer-screen/{device}/?key={first}"),
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{page}");
    for query in ["", "?key=", "?key=xyz", "?other=1"] {
        let (status, _) = get(
            port,
            &format!("/peer-screen/{device}/{query}"),
            Some(&token),
        )
        .await;
        assert_eq!(status, 400, "{query}");
    }

    // The same machine id, a state folder of its own: another key. The
    // earlier host keeps running, so a refusal below is the key's, not a
    // lost connection's.
    let other = crate::fixtures::fixture_root("hl");
    let later = hided::start_daemon(host_env(other.path())).await.unwrap();
    let later_host = Terminal::new(
        other.path().join("host-home"),
        other.path().join("host-state"),
        None,
    );
    let (window, later_device, _) = pair_by_link(&later, &later_host, &guest).await;
    drop(window);
    assert_eq!(later_device, device, "one device id");
    let second = host_key(&guest);
    assert_ne!(second, first);

    for path in ["", "assets/app.js"] {
        let (status, body) = get(
            port,
            &format!("/peer-screen/{device}/{path}?key={first}"),
            Some(&token),
        )
        .await;
        assert_eq!(status, 503, "{path}: {body}");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["reason"],
            "not_paired",
            "{path}"
        );
    }
    assert_eq!(
        view_socket(port, &token, &device, &first).await.err(),
        Some(503),
        "the earlier key's socket"
    );

    let (status, page) = get(
        port,
        &format!("/peer-screen/{device}/?key={second}"),
        Some(&token),
    )
    .await;
    assert_eq!(status, 200, "{page}");
    let mut view = open_view(port, &token, &device, &second).await;
    let opened = until(&mut view, "the later host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let daemon = opened
        .iter()
        .find(|frame| frame["type"] == "daemon")
        .expect("a daemon frame");
    assert_eq!(
        daemon["payload"]["state_dir"],
        other.path().join("host-state").display().to_string(),
        "{daemon}"
    );
}

/// A POST on the guest daemon, with its token.
async fn post(port: u16, path: &str, token: &str) -> (u16, Value) {
    use http_body_util::{BodyExt, Empty};
    use hyper_util::client::legacy::Client;
    use hyper_util::rt::TokioExecutor;
    let client = Client::builder(TokioExecutor::new()).build_http::<Empty<hyper::body::Bytes>>();
    let request = hyper::Request::post(format!("http://127.0.0.1:{port}{path}"))
        .header("authorization", format!("Bearer {token}"))
        .body(Empty::new())
        .unwrap();
    let response = client.request(request).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// An origin on this machine's loopback that answers `ok` and keeps, for
/// each request, its path and the local port it came from.
async fn origin() -> (u16, std::sync::Arc<std::sync::Mutex<Vec<(String, u16)>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = std::sync::Arc::clone(&seen);
    tokio::spawn(async move {
        while let Ok((mut stream, from)) = listener.accept().await {
            let kept = std::sync::Arc::clone(&kept);
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buffer = [0_u8; 4096];
                loop {
                    let Ok(read) = stream.read(&mut buffer).await else {
                        return;
                    };
                    if read == 0 {
                        return;
                    }
                    head.extend_from_slice(&buffer[..read]);
                    while let Some(end) = head.windows(4).position(|window| window == b"\r\n\r\n") {
                        let text = String::from_utf8_lossy(&head[..end]).into_owned();
                        head.drain(..end + 4);
                        let path = text.split(' ').nth(1).unwrap_or_default().to_owned();
                        kept.lock().unwrap().push((path, from.port()));
                        if stream
                            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                }
            });
        }
    });
    (port, seen)
}

/// One request a page's browser sends through the guest's listener, and the
/// status line of its answer; `secret` is None for a request on a connection
/// that already carried it.
async fn through(
    stream: &mut tokio::net::TcpStream,
    origin: u16,
    path: &str,
    secret: Option<&str>,
) -> String {
    use base64::Engine as _;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let auth = secret.map_or_else(String::new, |secret| {
        format!(
            "Proxy-Authorization: Basic {}\r\n",
            base64::engine::general_purpose::STANDARD.encode(format!("hide:{secret}"))
        )
    });
    stream
        .write_all(format!("GET http://127.0.0.1:{origin}{path} HTTP/1.1\r\nHost: 127.0.0.1:{origin}\r\n{auth}\r\n").as_bytes())
        .await
        .unwrap();
    let mut answer = Vec::new();
    let mut byte = [0_u8; 1];
    let deadline = Instant::now() + WITHIN;
    while !answer.ends_with(b"\r\n\r\n") {
        let left = deadline.saturating_duration_since(Instant::now());
        let read = tokio::time::timeout(left, stream.read(&mut byte))
            .await
            .expect("an answer")
            .unwrap();
        assert_eq!(
            read,
            1,
            "the connection closed: {}",
            String::from_utf8_lossy(&answer)
        );
        answer.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&answer).into_owned();
    if text.to_ascii_lowercase().contains("content-length: 2") {
        let mut body = [0_u8; 2];
        stream.read_exact(&mut body).await.unwrap();
    }
    text.lines().next().unwrap_or_default().to_owned()
}

/// The local ports the host's proxy logged dialing from.
async fn dialed(state: &std::path::Path, wanted: usize) -> Vec<u16> {
    let deadline = Instant::now() + WITHIN;
    loop {
        let log = std::fs::read_to_string(state.join("Logs/core.jsonl")).unwrap_or_default();
        let ports: Vec<u16> = log
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|row| row["kind"] == "screen_net.dialed")
            .filter_map(|row| {
                row["local_port"]
                    .as_u64()
                    .and_then(|port| u16::try_from(port).ok())
            })
            .collect();
        if ports.len() >= wanted || Instant::now() > deadline {
            return ports;
        }
        tokio::time::sleep(Duration::from_millis(50)).await; // wait-ok: the host's log has a dialed row for each request
    }
}

// docs/BROWSER_DISPLAYS.md, A page in another computer's screen: a page the
// guest draws of its host's screen reaches the host's network through the
// host. Two daemons on one machine share a loopback, so the proof is the
// connection: every request the origin records came from a local port the
// host's proxy logged dialing, the second of a kept-alive connection too,
// whose credentials only its first request carried. A pause refuses the
// next request with no stream and nothing reaching the origin, and the same
// listener carries again once the host resumes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_screen_page_request_comes_from_a_port_the_host_dialed() {
    let root = crate::fixtures::fixture_root("hn");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let net = format!(
        "/peer-screen/{host_id}/net?key={key}&owner={}",
        std::process::id()
    );
    let (status, listener) = post(port, &net, &token).await;
    assert_eq!(status, 200, "{listener}");
    assert_eq!(listener["state"], "ready", "{listener}");
    let listen = u16::try_from(listener["port"].as_u64().unwrap()).unwrap();
    let secret = listener["secret"].as_str().unwrap().to_owned();
    let (status, _) = post(
        port,
        &format!("/peer-screen/{host_id}/net?key={key}&owner=0"),
        &token,
    )
    .await;
    assert_eq!(status, 400, "no owner is no listener");
    let (status, refused) = post(
        port,
        &format!(
            "/peer-screen/no-such-machine/net?key={key}&owner={}",
            std::process::id()
        ),
        &token,
    )
    .await;
    assert_eq!(
        (status, refused["reason"].as_str()),
        (503, Some("not_paired"))
    );

    let (origin_port, seen) = origin().await;
    let mut page = tokio::net::TcpStream::connect(("127.0.0.1", listen))
        .await
        .unwrap();
    assert_eq!(
        through(&mut page, origin_port, "/one", Some(&secret)).await,
        "HTTP/1.1 200 OK"
    );
    assert_eq!(
        through(&mut page, origin_port, "/two", None).await,
        "HTTP/1.1 200 OK"
    );
    let arrived = seen.lock().unwrap().clone();
    assert_eq!(
        arrived
            .iter()
            .map(|(path, _)| path.as_str())
            .collect::<Vec<_>>(),
        ["/one", "/two"]
    );
    // A `CONNECT` tunnel, as Chromium opens for `https` and WebSockets:
    // the host dials the origin and joins the two, and what the page then
    // sends inside it reaches the origin from that dialed port.
    {
        use base64::Engine as _;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tunnel = tokio::net::TcpStream::connect(("127.0.0.1", listen))
            .await
            .unwrap();
        tunnel
            .write_all(
                format!(
                    "CONNECT 127.0.0.1:{origin_port} HTTP/1.1\r\nHost: 127.0.0.1:{origin_port}\r\nProxy-Authorization: Basic {}\r\n\r\n",
                    base64::engine::general_purpose::STANDARD.encode(format!("hide:{secret}"))
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        let mut answer = Vec::new();
        let mut byte = [0_u8; 1];
        while !answer.ends_with(b"\r\n\r\n") {
            let read = tokio::time::timeout(WITHIN, tunnel.read(&mut byte))
                .await
                .expect("the tunnel's answer")
                .unwrap();
            assert_eq!(read, 1, "{}", String::from_utf8_lossy(&answer));
            answer.push(byte[0]);
        }
        assert!(
            String::from_utf8_lossy(&answer).starts_with("HTTP/1.1 200"),
            "{}",
            String::from_utf8_lossy(&answer)
        );
        tunnel
            .write_all(b"GET /tunneled HTTP/1.1\r\nHost: origin\r\n\r\n")
            .await
            .unwrap();
        let mut ok = [0_u8; 40];
        let read = tokio::time::timeout(WITHIN, tunnel.read(&mut ok))
            .await
            .expect("the origin's answer")
            .unwrap();
        assert!(ok[..read].starts_with(b"HTTP/1.1 200 OK"));
    }
    let arrived = seen.lock().unwrap().clone();
    assert_eq!(
        arrived.last().map(|(path, _)| path.as_str()),
        Some("/tunneled")
    );
    let ports = dialed(&root.path().join("host-state"), arrived.len()).await;
    for (path, from) in &arrived {
        assert!(
            ports.contains(from),
            "{path} came from port {from}, which the host's proxy never dialed: {ports:?}"
        );
    }

    let paused = host.run(&["device", "pause", GUEST, "--incoming"]);
    assert!(paused.ok, "{}", paused.text());
    // The pause is answered once the host keeps it; the guest's listener
    // reads it when the grant's change reaches it.
    let during = net_becomes(port, &net, &token, "paused_there").await;
    assert_eq!(
        during["port"], listener["port"],
        "a pause keeps the listener"
    );
    assert_eq!(
        during["pairing"], listener["pairing"],
        "a pause keeps the pairing its sign-ins are stored under"
    );
    assert_eq!(listener["pairing"].as_str().map(str::len), Some(32));
    let mut later = tokio::net::TcpStream::connect(("127.0.0.1", listen))
        .await
        .unwrap();
    assert_eq!(
        through(&mut later, origin_port, "/paused", Some(&secret)).await,
        "HTTP/1.1 503 Service Unavailable"
    );
    assert_eq!(
        seen.lock().unwrap().len(),
        3,
        "nothing reached the origin while paused"
    );

    let resumed = host.run(&["device", "resume", GUEST, "--incoming"]);
    assert!(resumed.ok, "{}", resumed.text());
    let now = net_becomes(port, &net, &token, "ready").await;
    assert_eq!(
        (now["port"].clone(), now["secret"].clone()),
        (listener["port"].clone(), listener["secret"].clone())
    );
    let mut again = tokio::net::TcpStream::connect(("127.0.0.1", listen))
        .await
        .unwrap();
    assert_eq!(
        through(&mut again, origin_port, "/resumed", Some(&secret)).await,
        "HTTP/1.1 200 OK"
    );
    drop(running);
}

/// The guest's listener once its state is `state`, asked until a change of
/// the host's grant has reached it.
async fn net_becomes(port: u16, net: &str, token: &str, state: &str) -> Value {
    let deadline = Instant::now() + WITHIN;
    loop {
        let (_, now) = post(port, net, token).await;
        if now["state"] == state {
            return now;
        }
        assert!(Instant::now() < deadline, "never read {state}: {now}");
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the guest's listener reads the state the host's grant was changed to
    }
}

/// A POST of `body` on the guest daemon, with its token.
async fn post_json(port: u16, path: &str, token: &str, body: &Value) -> (u16, Value) {
    send_json(hyper::Method::POST, port, path, token, body).await
}

/// A request of `method` with `body` on the guest daemon, with its token.
async fn send_json(
    method: hyper::Method,
    port: u16,
    path: &str,
    token: &str,
    body: &Value,
) -> (u16, Value) {
    use http_body_util::{BodyExt, Full};
    use hyper_util::client::legacy::Client;
    use hyper_util::rt::TokioExecutor;
    let client = Client::builder(TokioExecutor::new()).build_http::<Full<hyper::body::Bytes>>();
    let request = hyper::Request::builder()
        .method(method)
        .uri(format!("http://127.0.0.1:{port}{path}"))
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Full::new(hyper::body::Bytes::from(body.to_string())))
        .unwrap();
    let response = client.request(request).await.unwrap();
    let status = response.status().as_u16();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

// docs/BROWSER_DISPLAYS.md, A page in another computer's screen: the guest
// asks the host where a display of the host's screen loads from, over that
// screen's own stream, so the host's core is the one that decides. Nothing is
// asked while the guest shows no screen of the host; once it shows one, the
// host reads the question (one out of shape is refused, which it does only
// for a live view of this guest) and asks its core, which answers a display
// it does not have as gone; a page closed there lets its route go, through
// the guest and to the host's own handler. The core's answers for a display that is there,
// the host's own and a third machine's, are `remote_screen::tests`' (a
// display needs a pane, which this fixture's daemon has no holder for).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_screen_asks_its_host_where_a_display_loads_from() {
    let root = crate::fixtures::fixture_root("hr");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let route = format!("/peer-screen/{host_id}/page-route?key={key}");
    let ask = json!({"device": host_id, "checkout": "/web", "view": "d999", "load": 1});

    let (status, answer) = post_json(port, &route, &token, &ask).await;
    assert_eq!(
        (status, answer["reason"].as_str()),
        (503, Some("not_shown")),
        "{answer}"
    );
    // A page closed with no view open has no route there to let go.
    let (status, _) = send_json(hyper::Method::DELETE, port, &route, &token, &ask).await;
    assert_eq!(status, 204, "a release with no view");
    let mut view = open_view(port, &token, &host_id, &key).await;
    until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let (status, answer) = post_json(port, &route, &token, &json!({"device": ""})).await;
    assert_eq!(
        status, 400,
        "the host read the question of a live view: {answer}"
    );
    let (status, answer) = post_json(port, &route, &token, &ask).await;
    assert_eq!(
        (status, answer["reason"].as_str()),
        (410, Some("view_unavailable")),
        "{answer}"
    );
    // A page closed while the view is open: the release reaches the host's
    // own handler, which reads the question (one out of shape is refused
    // there) and answers it.
    let (status, _) = send_json(hyper::Method::DELETE, port, &route, &token, &ask).await;
    assert_eq!(status, 204, "a release the host answered");
    let (status, _) = send_json(
        hyper::Method::DELETE,
        port,
        &route,
        &token,
        &json!({"device": ""}),
    )
    .await;
    assert_eq!(status, 400, "the host read the release");
    drop(view);
    drop(running);
}

// docs/BROWSER_DISPLAYS.md, A machine with no window of its own: a view of
// the host whose app draws pages counts on the host beside its desktop
// windows, which is what lets an agent there open a page with no window of
// the host's own (`page_renderers`, the gate of `hide browser open`); a view
// that does not say so, and a window of the host that says so, count
// nothing; the count goes with the view.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_guest_view_that_draws_pages_counts_on_its_host_while_it_lives() {
    let root = crate::fixtures::fixture_root("hd");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    page_renderers_become(&running, 0).await;

    // A window of the host that says it draws pages is not one of its
    // desktop windows, and counts nothing.
    let mut own = Window::open_saying(
        running.port,
        &running.token,
        json!({"client_kind": "web", "draws_pages": true}),
    )
    .await;
    own.frame("the host's snapshot", |frame| frame["type"] == "snapshot")
        .await;
    assert_eq!(
        page_renderers(&running).await,
        0,
        "a window of the host saying it draws pages"
    );
    let mut older = open_view(port, &token, &host_id, &key).await;
    until(&mut older, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    assert_eq!(
        page_renderers(&running).await,
        0,
        "a view that does not say it draws pages"
    );
    drop(older);

    let mut drawing =
        open_view_saying(port, &token, &host_id, &key, json!({"draws_pages": true})).await;
    until(&mut drawing, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    page_renderers_become(&running, 1).await;
    drop(drawing);
    page_renderers_become(&running, 0).await;
    drop(own);
    drop(running);
}

/// The host core's log records of `kind`, in order.
fn logged(state: &std::path::Path, kind: &str) -> Vec<Value> {
    std::fs::read_to_string(state.join("Logs/core.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|record| record["kind"] == kind)
        .collect()
}

/// What the host's core was told of the machines showing their view of it,
/// in order (`look.remote_views`, each machine by the start of its key).
fn views_told(state: &std::path::Path) -> Vec<Vec<String>> {
    logged(state, "look.remote_views")
        .iter()
        .map(|record| {
            record["machines"]
                .as_array()
                .unwrap()
                .iter()
                .map(|key| key.as_str().unwrap().to_owned())
                .collect()
        })
        .collect()
}

/// The screens the host's core recorded the operator's look chosen on, in
/// order (`look.chosen_on`: `own`, or a viewing machine by the start of its
/// key).
fn chosen_on(state: &std::path::Path) -> Vec<String> {
    logged(state, "look.chosen_on")
        .iter()
        .map(|record| record["screen"].as_str().unwrap().to_owned())
        .collect()
}

/// Waits until `read` of the host's log ends with `wanted`, and answers all
/// of it.
async fn ends_with<T: PartialEq + std::fmt::Debug>(
    state: &std::path::Path,
    read: fn(&std::path::Path) -> Vec<T>,
    wanted: &T,
) -> Vec<T> {
    let deadline = Instant::now() + WITHIN;
    loop {
        let told = read(state);
        if told.last() == Some(wanted) {
            return told;
        }
        assert!(Instant::now() < deadline, "never {wanted:?}: {told:?}");
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the view's seat, its end and its events cross the connection; the record is the host core's own
    }
}

/// A look the operator chooses in the view counts only while the guest shows
/// it (operator report 2026-11-27, `docs/status-model.md`, Hide owns the read
/// axis): the host's core is told which machines show their view as each one
/// is seated and as it ends, so leaving the tile, which closes the view's
/// socket, ends the guest's look there, and showing the tile again starts
/// it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_host_s_core_hears_which_machines_show_their_view() {
    let root = crate::fixtures::fixture_root("hw");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host_state = root.path().join("host-state");
    let host = Terminal::new(root.path().join("host-home"), host_state.clone(), None);
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let guest_key = host_key(&host);
    let showing = vec![guest_key[..16].to_owned()];
    assert!(views_told(&host_state).is_empty(), "no view yet");

    let mut view = open_view(port, &token, &host_id, &key).await;
    until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    ends_with(&host_state, views_told, &showing).await;

    // A choice made in the view is the guest's: the daemon dispatches the
    // view's event as sent from its machine, so it is chosen there.
    send(&mut view, "focus_device", json!({"device_id": &host_id})).await;
    ends_with(&host_state, chosen_on, &showing[0]).await;
    // ... and one made on the host's own window is the host's.
    let mut own = Window::open(&running, "web").await;
    own.frame("the host's snapshot", |frame| frame["type"] == "snapshot")
        .await;
    own.send("focus_device", json!({"device_id": &host_id}))
        .await;
    let chosen = ends_with(&host_state, chosen_on, &"own".to_owned()).await;
    assert_eq!(chosen, vec![showing[0].clone(), "own".to_owned()]);
    drop(own);

    // The tile hidden: the desktop closes the socket.
    drop(view);
    let told = ends_with(&host_state, views_told, &Vec::new()).await;
    assert_eq!(told, vec![showing.clone(), Vec::new()]);

    // The tile shown again.
    let mut shown = open_view(port, &token, &host_id, &key).await;
    until(&mut shown, "the host's snapshot again", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    let told = ends_with(&host_state, views_told, &showing).await;
    assert_eq!(told, vec![showing.clone(), Vec::new(), showing.clone()]);
}

/// What this machine's core was told its windows show, in order
/// (`look.window_screen`: `own` or `computer`).
fn screens_told(state: &std::path::Path) -> Vec<String> {
    logged(state, "look.window_screen")
        .iter()
        .map(|record| record["screen"].as_str().unwrap().to_owned())
        .collect()
}

/// The mirror of the view's rule on this machine (`docs/status-model.md`,
/// Hide owns the read axis): a look chosen on this machine's window counts
/// only while a window of it shows its own screen, so the core hears another
/// computer's screen while every window that reports shows one, this
/// machine's own again the moment one window does, and a window that goes
/// lets go of its report with its socket; the last one going leaves the core
/// where it was, and the app opened again opens on this machine's own screen.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn this_machine_s_core_hears_whether_a_window_shows_its_own_screen() {
    let root = crate::fixtures::fixture_root("ws");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let state = root.path().join("host-state");
    let snapshot = |frame: &Value| frame["type"] == "snapshot";
    let before = host_clients(&running).await;

    let mut desktop = Window::open(&running, "desktop").await;
    desktop.frame("the desktop's snapshot", snapshot).await;
    desktop
        .send("window_screen", json!({"screen": "computer"}))
        .await;
    ends_with(&state, screens_told, &"computer".to_owned()).await;

    let mut tab = Window::open(&running, "web").await;
    tab.frame("the tab's snapshot", snapshot).await;
    tab.send("window_screen", json!({"screen": "own"})).await;
    ends_with(&state, screens_told, &"own".to_owned()).await;

    drop(tab);
    ends_with(&state, screens_told, &"computer".to_owned()).await;
    // The last window goes while it shows another computer's screen: its
    // report is let go once the daemon has counted it gone.
    drop(desktop);
    let deadline = Instant::now() + WITHIN;
    while host_clients(&running).await != before {
        assert!(
            Instant::now() < deadline,
            "the closed window stayed counted"
        );
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the closed socket's end crosses the connection; the count is the daemon's own, taken after it lets go of the window's reports (`client_gone`)
    }
    // The app opened again opens on this machine's own screen and says so.
    let mut reopened = Window::open(&running, "desktop").await;
    reopened.frame("the reopened snapshot", snapshot).await;
    reopened
        .send("window_screen", json!({"screen": "own"}))
        .await;
    let told = ends_with(&state, screens_told, &"own".to_owned()).await;
    assert_eq!(told, ["computer", "own", "computer", "own"]);
}

/// The thread a window shows reaches the core on the wire, and goes with the
/// window's connection, so a reply that lands after the window closed is news.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn this_machine_s_core_hears_the_thread_a_window_shows_until_it_goes() {
    let root = crate::fixtures::fixture_root("wt");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let state = root.path().join("host-state");
    let told = |state: &std::path::Path| -> Vec<Value> {
        logged(state, "look.window_thread")
            .iter()
            .map(|record| record["threads"].clone())
            .collect()
    };

    let mut desktop = Window::open(&running, "desktop").await;
    desktop
        .frame("the desktop's snapshot", |frame| {
            frame["type"] == "snapshot"
        })
        .await;
    desktop.send("window_thread", json!({"thread": 3})).await;
    ends_with(&state, told, &json!([3])).await;

    drop(desktop);
    let heard = ends_with(&state, told, &json!([])).await;
    assert_eq!(heard, [json!([3]), json!([])]);
}

/// What the host's core was told of each view's keyboard with the views, in
/// order (`look.remote_views` `keyboards`: each viewing machine by the
/// start of its key, with the screen it draws).
fn keyboards_told(state: &std::path::Path) -> Vec<Value> {
    logged(state, "look.remote_views")
        .iter()
        .map(|record| record["keyboards"].clone())
        .collect()
}

/// ADR 0063, the view's keyboard on the wire, on every system: the host's
/// core hears a view's keyboard with the views, as that view's and never as
/// a window of the host's; letting go of it, and the seat's end, take it
/// along, and a view opened again holds none until it says so. What that
/// keyboard sees is
/// `a_view_with_the_keyboard_sees_what_is_in_front_of_it_and_nothing_once_it_lets_go`,
/// whose commands bind to a checkout by their working directory, which
/// Windows does not let a process read.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_host_s_core_hears_a_view_s_keyboard_with_the_views_and_never_past_its_seat() {
    let root = crate::fixtures::fixture_root("kw");
    let running = hided::start_daemon(host_env(root.path())).await.unwrap();
    let host_state = root.path().join("host-state");
    let host = Terminal::new(root.path().join("host-home"), host_state.clone(), None);
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let guest_key = host_key(&host)[..16].to_owned();
    let holds = |screen: &str| json!({guest_key.clone(): screen});
    let snapshot = |frame: &Value| frame["type"] == "snapshot";

    let mut view = open_view(port, &token, &host_id, &key).await;
    until(&mut view, "the host's snapshot", snapshot).await;
    ends_with(&host_state, views_told, &vec![guest_key.clone()]).await;
    for (focus, told) in [
        (
            json!({"focused": true, "screen": "workspace"}),
            holds("workspace"),
        ),
        (json!({"focused": true, "screen": "desk"}), holds("desk")),
        (json!({"focused": false}), json!({})),
        (
            json!({"focused": true, "screen": "workspace"}),
            holds("workspace"),
        ),
    ] {
        send(&mut view, "window_focus", focus).await;
        ends_with(&host_state, keyboards_told, &told).await;
    }
    drop(view);
    ends_with(&host_state, views_told, &Vec::new()).await;

    let mut again = open_view(port, &token, &host_id, &key).await;
    until(&mut again, "the host's snapshot again", snapshot).await;
    ends_with(&host_state, views_told, &vec![guest_key.clone()]).await;
    assert_eq!(
        keyboards_told(&host_state),
        [
            json!({}),
            holds("workspace"),
            holds("desk"),
            json!({}),
            holds("workspace"),
            json!({}),
            json!({}),
        ],
        "the seat's end takes the keyboard, and a view opened again holds none"
    );
    assert!(
        logged(&host_state, "look.keyboard").is_empty(),
        "never the host's windows' keyboard"
    );
    drop(again);
    drop(running);
}

/// Whether `view` of the host's `project` is still to look at, as `hide
/// view list` says.
#[cfg(unix)]
fn to_look_at(host: &Terminal, project: &std::path::Path, view: &str) -> bool {
    let listed = in_checkout(host, project, &["view", "list"]);
    assert!(listed.ok, "{}", listed.text());
    let views = listed.json()["value"]["views"].clone();
    views
        .as_array()
        .unwrap()
        .iter()
        .find(|listed| listed["view_id"] == view)
        .unwrap_or_else(|| panic!("no view {view}: {views}"))["unseen"]
        .as_bool()
        .unwrap()
}

/// Waits until `view` of the host's `project` is seen.
#[cfg(unix)]
async fn becomes_seen(host: &Terminal, project: &std::path::Path, view: &str) {
    let deadline = Instant::now() + WITHIN;
    while to_look_at(host, project, view) {
        assert!(Instant::now() < deadline, "{view} was never seen");
        tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the view's keyboard crosses the connection to the host's core, which sees the View as it settles its next snapshot
    }
}

/// ADR 0063, the operator's report of 2026-11-29: the Mac mini, a machine
/// with no window of its own, has Views an agent opened there to look at. A
/// paired computer that shows its screen is the operator there: while that
/// view holds the keyboard, the View in front of it is seen; while it lets
/// go of the keyboard, and once it closes, what comes in front stays to
/// look at, and a view opened again holds no keyboard until it says so. The
/// host's core hears the view's keyboard with the views, as that view's and
/// never as a window of the host's, and the seat's end takes it along. Two
/// Views a restart keeps unseen stand for the agent's opens, which need an
/// agent running in a pane.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_view_with_the_keyboard_sees_what_is_in_front_of_it_and_nothing_once_it_lets_go() {
    let root = crate::fixtures::fixture_root("vk");
    let env = host_env(root.path());
    let project = hide_platform::fs::identity::canonical(&env.home)
        .unwrap()
        .join("projects")
        .join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("notes.md"), "# notes\n").unwrap();
    std::fs::write(project.join("plan.md"), "# plan\n").unwrap();
    std::fs::write(
        env.state_dir.join("core-state.json"),
        json!({
            "schema_version": 1,
            "expanded_paths": [],
            "selected_path": null,
            "selected_pane_id": null,
            "workspace_registrations": [{
                "id": "w-project",
                "label": "project",
                "path": hide_platform::path::to_wire(&project).unwrap(),
            }],
        })
        .to_string(),
    )
    .unwrap();
    let host_state = env.state_dir.clone();
    let host = Terminal::new(root.path().join("host-home"), host_state.clone(), None);
    let store = host_state.join("workspace-views.json");

    // The two Views, opened with a window of the host's own drawing them,
    // and kept by the host's store.
    let (notes, plan) = {
        let running = hided::start_daemon(host_env(root.path())).await.unwrap();
        let mut desktop = Window::open(&running, "desktop").await;
        desktop
            .frame("the host's snapshot", |frame| frame["type"] == "snapshot")
            .await;
        let mut opened = Vec::new();
        for file in ["notes.md", "plan.md"] {
            let open = in_checkout(&host, &project, &["file", "open", file]);
            assert!(open.ok, "{}", open.text());
            opened.push(open.json()["value"]["view_id"].as_str().unwrap().to_owned());
        }
        let deadline = Instant::now() + WITHIN;
        while !std::fs::read_to_string(&store)
            .unwrap_or_default()
            .contains(&opened[1])
        {
            assert!(Instant::now() < deadline, "the store never kept the Views");
            tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the core saves its View store off the lock, coalesced
        }
        drop(desktop);
        drop(running);
        (opened[0].clone(), opened[1].clone())
    };
    // An agent's open leaves its View unseen in the store, which a restart
    // reads back as it was (`Display::unseen`).
    let mut stored: Value =
        serde_json::from_str(&std::fs::read_to_string(&store).unwrap()).unwrap();
    fn mark(value: &mut Value, views: &[&str]) -> usize {
        match value {
            Value::Object(fields) => {
                let named = fields
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| views.contains(&id));
                let mut marked = usize::from(named);
                if named {
                    fields.insert("unseen".into(), json!({"opened_unix_ms": 1}));
                }
                for field in fields.values_mut() {
                    marked += mark(field, views);
                }
                marked
            }
            Value::Array(items) => items.iter_mut().map(|item| mark(item, views)).sum(),
            _ => 0,
        }
    }
    assert_eq!(mark(&mut stored, &[&notes, &plan]), 2, "{stored}");
    std::fs::write(&store, stored.to_string()).unwrap();

    // The host runs with no window of its own, as the Mac mini does: no
    // window holds its keyboard.
    let deadline = Instant::now() + WITHIN;
    let running = loop {
        match hided::start_daemon(host_env(root.path())).await {
            Ok(running) => break running,
            Err(error) => {
                assert!(
                    Instant::now() < deadline,
                    "the host did not start again: {error}"
                );
                tokio::time::sleep(Duration::from_millis(100)).await; // wait-ok: the stopped daemon lets go of its state folder's lock as its tasks end
            }
        }
    };
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);
    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let guest_key = host_key(&host)[..16].to_owned();
    // A snapshot, or a delta that moved the View areas, with `view` in
    // front.
    let shown = |frame: &Value, view: &str| {
        matches!(frame["type"].as_str(), Some("snapshot" | "delta"))
            && frame
                .to_string()
                .contains(&format!("\"active\":\"{view}\""))
    };

    // The guest's operator turns to the host's tile and brings `notes` in
    // front of `plan`, opened last, the keyboard still elsewhere: nothing
    // is seen.
    let mut view = open_view(port, &token, &host_id, &key).await;
    until(&mut view, "the host's snapshot", |frame| {
        frame["type"] == "snapshot"
    })
    .await;
    // A command that reads the screen answers only while a screen shows
    // the host, which the view now does.
    assert!(to_look_at(&host, &project, &plan) && to_look_at(&host, &project, &notes));
    let checkout = in_checkout(&host, &project, &["checkout", "show"]);
    assert!(checkout.ok, "{}", checkout.text());
    let context = checkout.json()["value"]["context"].clone();
    let forward = |view: &str| {
        json!({"workspace_id": context["workspace_id"], "checkout_id": context["checkout_id"],
            "display_id": view})
    };
    send(&mut view, "window_focus", json!({"focused": false})).await;
    send(&mut view, "focus_checkout", forward(&notes)).await;
    until(&mut view, "notes in front", |frame| shown(frame, &notes)).await;
    assert!(
        to_look_at(&host, &project, &notes),
        "no keyboard, nothing seen"
    );

    // The tile takes the keyboard: the View in front of it is seen, by the
    // view's own keyboard, which no window of the host's holds.
    send(
        &mut view,
        "window_focus",
        json!({"focused": true, "screen": "workspace"}),
    )
    .await;
    becomes_seen(&host, &project, &notes).await;
    assert_eq!(
        keyboards_told(&host_state).last(),
        Some(&json!({guest_key.clone(): "workspace"}))
    );
    assert!(
        logged(&host_state, "look.keyboard").is_empty(),
        "never the host's windows' keyboard"
    );

    // It lets go of the keyboard: `plan` brought in front stays to look at.
    send(&mut view, "window_focus", json!({"focused": false})).await;
    ends_with(&host_state, keyboards_told, &json!({})).await;
    send(&mut view, "focus_checkout", forward(&plan)).await;
    until(&mut view, "plan in front", |frame| shown(frame, &plan)).await;
    assert!(to_look_at(&host, &project, &plan), "let go, nothing seen");

    // It holds the keyboard on Desk's desk, which the core hears as this
    // view's (Desk's own desk needs Desk running, which the core's table
    // test drives), and the view closes: its keyboard goes with its seat.
    send(
        &mut view,
        "window_focus",
        json!({"focused": true, "screen": "desk"}),
    )
    .await;
    ends_with(
        &host_state,
        keyboards_told,
        &json!({guest_key.clone(): "desk"}),
    )
    .await;
    assert!(
        to_look_at(&host, &project, &plan),
        "Desk's desk draws no Workspace View"
    );
    drop(view);
    ends_with(&host_state, views_told, &Vec::new()).await;
    assert_eq!(keyboards_told(&host_state).last(), Some(&json!({})));

    // Opened again, the view holds no keyboard until it says so.
    let mut again = open_view(port, &token, &host_id, &key).await;
    until(&mut again, "plan in front again", |frame| {
        shown(frame, &plan)
    })
    .await;
    ends_with(&host_state, views_told, &vec![guest_key.clone()]).await;
    assert!(
        to_look_at(&host, &project, &plan),
        "nothing seen while closed, and a new view holds no keyboard yet"
    );
    send(
        &mut again,
        "window_focus",
        json!({"focused": true, "screen": "workspace"}),
    )
    .await;
    becomes_seen(&host, &project, &plan).await;
    assert!(logged(&host_state, "look.keyboard").is_empty());
    drop(again);
    drop(running);
}

/// A desktop window's browser gateway that answers `/connect` as the real
/// one does for a display whose page the window has not made yet (409, no
/// eligible target), counting those, and with the display's capability URLs
/// once `made` is set (`desktop/src/main/browserCdp.ts`).
#[cfg(unix)]
struct StandInGateway {
    endpoint: String,
    capability: String,
    made: std::sync::Arc<std::sync::atomic::AtomicBool>,
    refused: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(unix)]
impl StandInGateway {
    async fn start() -> Self {
        use axum::http::StatusCode;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let gateway = Self {
            capability: format!("{endpoint}/cdp/{}", "c".repeat(40)),
            endpoint,
            made: Default::default(),
            refused: Default::default(),
        };
        let (made, refused) = (gateway.made.clone(), gateway.refused.clone());
        let capability = gateway.capability.clone();
        let connect = move || {
            let (made, refused, capability) = (made.clone(), refused.clone(), capability.clone());
            async move {
                if made.load(std::sync::atomic::Ordering::SeqCst) {
                    let ws = capability.replacen("http", "ws", 1);
                    (
                        StatusCode::OK,
                        axum::Json(json!({"cdp_http_url": capability, "browser_ws_url": ws})),
                    )
                } else {
                    refused.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    (
                        StatusCode::CONFLICT,
                        axum::Json(json!({"error": "Display has no eligible browser target"})),
                    )
                }
            }
        };
        let app = axum::Router::new()
            .route("/connect", axum::routing::post(connect))
            .fallback(|| async { axum::Json(json!({})) });
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        gateway
    }
}

/// `hide args` run from `folder`, a registered checkout of the host: the
/// daemon binds the caller to that checkout by its working directory.
#[cfg(unix)]
pub(super) fn in_checkout(host: &Terminal, folder: &std::path::Path, args: &[&str]) -> super::Ran {
    super::Ran::of(host.command(args).current_dir(folder).output().unwrap())
}

/// The code a `hide` answer refuses with, none when it ran.
#[cfg(unix)]
fn refusal(ran: &super::Ran) -> Option<String> {
    let answer = ran.json();
    (answer["ok"] == false).then(|| {
        answer["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    })
}

/// A registered project of the machine of `env`, holding a page and a note
/// that is committed and then edited, so there is a change to show.
#[cfg(unix)]
pub(super) fn changed_project(env: &hided::env::Env) -> std::path::PathBuf {
    let project = hide_platform::fs::identity::canonical(&env.home)
        .unwrap()
        .join("projects")
        .join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("notes.md"), "# notes\n").unwrap();
    std::fs::write(project.join("page.html"), "<p>page</p>\n").unwrap();
    std::fs::write(
        env.state_dir.join("core-state.json"),
        json!({
            "schema_version": 1,
            "expanded_paths": [],
            "selected_path": null,
            "selected_pane_id": null,
            "workspace_registrations": [{
                "id": "w-project",
                "label": "project",
                "path": hide_platform::path::to_wire(&project).unwrap(),
            }],
        })
        .to_string(),
    )
    .unwrap();
    // A change to show: `notes.md` is committed, then edited.
    for args in [
        &["init", "-q"][..],
        &["add", "notes.md", "page.html"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "init",
        ],
    ] {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(&project)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }
    std::fs::write(project.join("notes.md"), "# notes\nchanged\n").unwrap();
    project
}

/// A phone that is still let in is someone to see what an agent opens,
/// connected or not (`docs/browser-displays/other-computer.md`, A machine with
/// no window of its own): with no window open a file, a page and a change of
/// the project open, and a file outside it by hided's own grant, one grant
/// for the same file. A window that registers is handed that grant with its
/// place, and one whose app does not know it closes no tab by naming its own
/// files. What needs a drawn page still asks for the window, and once the
/// phone is let go nobody can see the screen again.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paired_phone_is_someone_to_see_what_opens_with_no_window() {
    let root = crate::fixtures::fixture_root("sp");
    let env = host_env(root.path());
    let project = changed_project(&env);
    std::fs::write(
        env.state_dir.join("phones.json"),
        json!({"phones": [{"id": "phone", "name": "iPhone",
            "credential_sha256": hided::mobile::phones::credential_hash("credential"),
            "paired_at_ms": 0, "last_seen_ms": hided::mobile::now_ms(), "origin": "relay"}]})
        .to_string(),
    )
    .unwrap();
    let outside = root.path().join("mockup.html");
    std::fs::write(&outside, "<p>mockup</p>\n").unwrap();
    let running = hided::start_daemon(env).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );

    let info = in_checkout(&host, &project, &["checkout", "show"]);
    assert!(info.ok, "{}", info.text());
    let outside_path = outside.to_str().unwrap();
    let opened = |args: &[&str]| {
        let ran = in_checkout(&host, &project, args);
        assert!(ran.ok, "{args:?}: {}", ran.text());
        ran.json()["value"]["view_id"].as_str().unwrap().to_owned()
    };
    opened(&["file", "open", "notes.md"]);
    let page = opened(&["browser", "open", "page.html"]);
    opened(&["diff", "open", "notes.md"]);
    let mockup = opened(&["browser", "open", outside_path]);
    assert_eq!(opened(&["browser", "open", outside_path]), mockup);
    let missing = in_checkout(&host, &project, &["file", "open", "/no/such/file.txt"]);
    assert_eq!(refusal(&missing).as_deref(), Some("file_missing"));
    for drawn in [
        &["browser", "connect", "--display", &page][..],
        &["browser", "screenshot", &page, "page.png"],
        &["browser", "snapshot", &page],
    ] {
        let ran = in_checkout(&host, &project, drawn);
        assert_eq!(
            refusal(&ran).as_deref(),
            Some("browser_unsupported"),
            "{drawn:?}: {}",
            ran.text()
        );
    }

    // The desktop app registers, and is told of the file it did not grant.
    let registered = ureq::post(format!("http://127.0.0.1:{}/browser-control", running.port))
        .header("Authorization", format!("Bearer {}", running.token))
        .header("Content-Type", "application/json")
        .send(
            json!({"owner_pid": std::process::id(), "endpoint": "http://127.0.0.1:9322",
                "token": "0123456789abcdef0123456789abcdef"})
            .to_string()
            .as_bytes(),
        )
        .unwrap()
        .into_body()
        .read_to_string()
        .unwrap();
    let handed: Value = serde_json::from_str(&registered).unwrap();
    let files = handed["outside_files"].as_array().unwrap();
    assert_eq!(files.len(), 1, "{handed}");
    let real = hide_platform::fs::identity::canonical(&outside).unwrap();
    assert_eq!(
        (&files[0]["path"], &files[0]["kind"]),
        (&json!(real.to_str().unwrap()), &json!("html"))
    );
    assert_eq!(files[0]["id"].as_str().unwrap().len(), 32);

    // An app that takes nothing over names the files it holds: none.
    let mut window = Window::open(&running, "desktop").await;
    window.send("external_grants", json!({"live": []})).await;
    window.read_through().await;
    let listed = in_checkout(&host, &project, &["view", "list"]);
    assert!(
        listed.json()["value"]["views"]
            .as_array()
            .unwrap()
            .iter()
            .any(|view| view["view_id"] == mockup.as_str()),
        "{}",
        listed.text()
    );
    drop(window);
    counted_becomes(&running, "renderers", 0).await;

    running.mobile.revoke("phone", "operator");
    for args in [
        &["file", "open", "notes.md"][..],
        &["file", "open", outside_path],
    ] {
        let gone = in_checkout(&host, &project, args);
        assert_eq!(
            refusal(&gone).as_deref(),
            Some("renderer_unavailable"),
            "{args:?}: {}",
            gone.text()
        );
    }
    running.stop();
}

/// A machine with no window of its own, which a paired computer opens
/// (`docs/BROWSER_DISPLAYS.md`, A machine with no window of its own): its
/// screen can be seen while that computer is connected, though the computer
/// keeps its screen's socket closed until its operator turns to its tile, so
/// an agent there opens Views, which the screen shows once it opens; nobody
/// can see it before the computer connects and after it leaves, and the
/// Views are refused then as before. A file outside every checkout still
/// needs this machine's own desktop window, which grants it, and the
/// connection alone turns no screen-only read on.
// The checkout binds its caller by the working directory, which Windows
// does not let a process read (`docs/ARCHITECTURE.md`, `cwd_of`).
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_a_paired_computer_opens_takes_views_while_that_computer_is_connected() {
    let root = crate::fixtures::fixture_root("sg");
    let env = host_env(root.path());
    let project = changed_project(&env);
    let outside = root.path().join("outside.txt");
    std::fs::write(&outside, "outside\n").unwrap();
    let running = hided::start_daemon(env).await.unwrap();
    let host = Terminal::new(
        root.path().join("host-home"),
        root.path().join("host-state"),
        None,
    );
    let guest = Terminal::new(
        root.path().join("guest-home"),
        root.path().join("guest-state"),
        Some(GUEST),
    );
    let _stop = StopOnDrop(&guest);

    // Nobody can see this machine yet: no window, no paired computer.
    let alone = in_checkout(&host, &project, &["checkout", "show"]);
    assert_eq!(
        refusal(&alone).as_deref(),
        Some("renderer_unavailable"),
        "{}",
        alone.text()
    );

    let connected = guest.run(&["connect"]);
    assert!(connected.ok, "the guest daemon: {}", connected.text());
    let (window, host_id, _) = pair_by_link(&running, &host, &guest).await;
    drop(window);
    counted_becomes(&running, "renderers", 0).await;

    // The guest is connected and shows nothing of the host now: its agent's
    // Views are taken all the same.
    let info = in_checkout(&host, &project, &["checkout", "show"]);
    assert!(info.ok, "{}", info.text());
    let capabilities = info.json()["value"]["capabilities"].clone();
    assert!(
        capabilities
            .as_array()
            .unwrap()
            .contains(&json!("browser.open")),
        "{capabilities}"
    );
    let file = in_checkout(&host, &project, &["file", "open", "notes.md"]);
    assert!(file.ok, "{}", file.text());
    let page = in_checkout(&host, &project, &["browser", "open", "page.html"]);
    assert!(page.ok, "{}", page.text());
    // The page is open, and no desktop window here drives it: the agent
    // connects once one is.
    let display = page.json()["value"]["view_id"].as_str().unwrap().to_owned();
    assert_eq!(
        page.json()["value"]["browser_control"],
        json!({"state": "unavailable", "reason": "browser_unsupported",
            "next_action": format!("Run hide browser connect --display {display} after the desktop window reconnects")}),
        "{}",
        page.text()
    );
    let diff = in_checkout(&host, &project, &["diff", "open", "notes.md"]);
    assert!(diff.ok, "{}", diff.text());
    // A file outside every checkout is granted by this machine's own
    // desktop window, and a paired computer is none.
    let external = in_checkout(
        &host,
        &project,
        &["file", "open", outside.to_str().unwrap()],
    );
    assert_eq!(
        refusal(&external).as_deref(),
        Some("outside_file_no_window"),
        "{}",
        external.text()
    );
    // The connection alone attached no screen, so nothing screen-only
    // started (`renderers_drawn`), and nothing draws pages.
    assert_eq!(counted(&running, "renderers").await, 0);
    assert_eq!(page_renderers(&running).await, 0);

    // The guest's operator turns to the host's tile: the screen opens and
    // shows the Views the agent opened meanwhile.
    let (port, token) = daemon_of(&guest);
    let key = host_key(&guest);
    let mut view =
        open_view_saying(port, &token, &host_id, &key, json!({"draws_pages": true})).await;
    until(&mut view, "the opened Views", |frame| {
        let text = frame.to_string();
        frame["type"] == "snapshot" && text.contains("notes.md") && text.contains("page.html")
    })
    .await;
    counted_becomes(&running, "renderers", 1).await;
    drop(view);
    counted_becomes(&running, "renderers", 0).await;

    // A connected machine that may not open this one sees nothing of it:
    // with the guest's way in paused, the Views are refused while the
    // connection stays.
    let paused = host.run(&["device", "pause", GUEST, "--incoming", "--json"]);
    assert!(paused.ok, "{}", paused.text());
    host.peer_becomes("the guest's way in is paused, still connected", |peer| {
        peer["opened_by"] == "paused" && peer["connected"] == true
    })
    .await;
    let not_opened = in_checkout(&host, &project, &["checkout", "show"]);
    assert_eq!(
        refusal(&not_opened).as_deref(),
        Some("renderer_unavailable"),
        "{}",
        not_opened.text()
    );
    let resumed = host.run(&["device", "resume", GUEST, "--incoming", "--json"]);
    assert!(resumed.ok, "{}", resumed.text());
    host.peer_becomes("the guest's way in is back", |peer| {
        peer["opened_by"] == "active" && peer["connected"] == true
    })
    .await;

    // The guest leaves: nobody can see this machine again.
    let stopped = guest.run(&["stop"]);
    assert!(stopped.ok, "{}", stopped.text());
    host.peer_becomes("the guest is gone", |peer| peer["connected"] == false)
        .await;
    let gone = in_checkout(&host, &project, &["browser", "open", "page.html"]);
    assert_eq!(
        refusal(&gone).as_deref(),
        Some("renderer_unavailable"),
        "{}",
        gone.text()
    );

    // This machine's own desktop window opens. A shell outside every pane
    // does not drive a file page, and is told so with hided's own next step.
    let mut desktop = Window::open(&running, "desktop").await;
    page_renderers_become(&running, 1).await;
    let file_page = in_checkout(&host, &project, &["browser", "open", "page.html"]);
    assert!(file_page.ok, "{}", file_page.text());
    assert_eq!(
        file_page.json()["value"]["browser_control"],
        json!({"state": "unavailable", "reason": "file_page_pane_only",
            "next_action": "Only an agent or a shell in a Hide pane drives a file page; serve its folder over http and open that address to drive it from here"}),
        "{}",
        file_page.text()
    );
    // A page the window never makes, with no gateway to answer for it: the
    // open waits for the page, then tells the agent to connect once the
    // window answers, not to drive a page nobody serves.
    let unmade = in_checkout(
        &host,
        &project,
        &["browser", "open", "http://127.0.0.1:9/unmade"],
    );
    assert!(unmade.ok, "{}", unmade.text());
    let display = unmade.json()["value"]["view_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        unmade.json()["value"]["browser_control"],
        json!({"state": "unavailable", "reason": "browser_control_unavailable",
            "next_action": format!("Run hide browser connect --display {display} after the desktop window reconnects")}),
        "{}",
        unmade.text()
    );

    // The window's gateway refuses a page the window has not made yet, as
    // right after an open: the open waits until the window reports the
    // page, asks again, and hands the agent the page's capability URLs.
    let gateway = StandInGateway::start().await;
    let registered = ureq::post(format!("http://127.0.0.1:{}/browser-control", running.port))
        .header("Authorization", format!("Bearer {}", running.token))
        .header("Content-Type", "application/json")
        .send(
            json!({"owner_pid": std::process::id(), "endpoint": gateway.endpoint,
                "token": "0123456789abcdef0123456789abcdef"})
            .to_string()
            .as_bytes(),
        )
        .unwrap();
    assert_eq!(registered.status().as_u16(), 200);
    let url = "http://127.0.0.1:9/race";
    let opening = host
        .command(&["browser", "open", url])
        .current_dir(&project)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + WITHIN;
    while gateway.refused.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(
            Instant::now() < deadline,
            "the open never asked the gateway"
        );
        tokio::time::sleep(Duration::from_millis(20)).await; // wait-ok: the open's first ask crosses the daemon to the stand-in gateway, which counts it
    }
    let listed = in_checkout(&host, &project, &["view", "list"]);
    let listed = listed.json()["value"].clone();
    let view = listed["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|view| view["target"] == url)
        .unwrap_or_else(|| panic!("no view of {url}: {listed}"))
        .clone();
    assert_eq!(view["page"]["state"], "pending", "{view}");
    gateway
        .made
        .store(true, std::sync::atomic::Ordering::SeqCst);
    desktop
        .send(
            "browser_state",
            json!({"workspace": {"device_id": listed["context"]["device_id"],
                    "path": listed["context"]["checkout_path"]},
                "display_id": view["view_id"], "url": url, "title": "",
                "load": view["page"]["load"], "loading": false, "failure": null,
                "present": true}),
        )
        .await;
    let raced = super::Ran::of(opening.wait_with_output().unwrap());
    assert!(raced.ok, "{}", raced.text());
    assert_eq!(
        raced.json()["value"]["cdp_http_url"],
        gateway.capability,
        "{}",
        raced.text()
    );
    assert!(
        raced.json()["value"].get("browser_control").is_none(),
        "{}",
        raced.text()
    );
    drop(desktop);
    drop(running);
}
