//! Ordered delivery regressions: the real Mobile delivery boundary and a
//! loopback relay, decrypting the push as its phone would. No provider is used.
use super::*;
use futures_util::{SinkExt, StreamExt};
use hide_relay_protocol::admission::{
    ClientMessage, PendingAdmission, PushOutcome, PushResult, ServerMessage,
};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

#[path = "../../tests/fixtures/push_key.rs"]
mod push_key;
use push_key::AppKey;

const GUARD: Duration = Duration::from_secs(30);
const PHONE: &str = "phone";

fn key(pane: &str) -> AgentKey {
    AgentKey {
        device_id: "node".into(),
        pane_id: pane.into(),
    }
}

fn notice(pane: &str) -> push::Notice {
    push::Notice {
        key: key(pane),
        kind: push::LineKind::Agent,
        count: 1,
        title: pane.into(),
        state: push::NoticeState::NeedsYou,
        status_code: None,
        detail: None,
        subject: None,
        place: String::new(),
    }
}

/// What one notifier pass hands delivery: `notices` to ring, none of them
/// placed on the phones by the place rule, and the panes whose notices close.
fn deliver(mobile: &Arc<Mobile>, notices: Vec<push::Notice>, closed: &[&str]) {
    mobile.deliver(
        Judged {
            rings: rings(notices, &BTreeSet::new()),
            seen: closed.iter().map(|pane| key(pane)).collect(),
            lines: 0,
        },
        &Projection::default(),
    );
}

fn rings(notices: Vec<push::Notice>, placed: &BTreeSet<AgentKey>) -> Vec<PhoneRing> {
    notices
        .into_iter()
        .map(|notice| PhoneRing {
            placed: placed.contains(&notice.key),
            lead: notice.clone(),
            notice,
        })
        .collect()
}

/// The runtime has one blocking worker: this fence completes after every
/// delivery job queued before it. It orders work, without waiting a guessed time.
async fn fence() {
    tokio::task::spawn_blocking(|| ()).await.unwrap();
}

/// Release on panic too, so a failed assertion cannot strand the runtime's worker.
struct Gate(Option<std::sync::mpsc::Sender<()>>);
impl Drop for Gate {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            let _ = release.send(());
        }
    }
}

async fn block_jobs() -> Gate {
    let (release, wait) = std::sync::mpsc::channel();
    let (started, ready) = tokio::sync::oneshot::channel();
    tokio::task::spawn_blocking(move || {
        started.send(()).unwrap();
        wait.recv_timeout(GUARD)
            .expect("test releases queued delivery jobs");
    });
    ready.await.unwrap();
    Gate(Some(release))
}

#[derive(Clone, Copy, Debug)]
enum Discard {
    Job,
    Close,
    Replace,
    Cap,
    Expire,
    Withdraw,
    Preflight,
}

fn with_runtime(scenario: impl std::future::Future<Output = ()>) {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(1)
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            tokio::time::timeout(GUARD, scenario)
                .await
                .expect("clear reaches the loopback phone");
        });
}

fn run(discard: Discard) {
    with_runtime(scenario(discard));
}

async fn start(directory: &std::path::Path, relay_port: u16) -> crate::RunningDaemon {
    let state = directory.join("state");
    let mut env = crate::env::load_from(|name| match name {
        "HOME" | "USERPROFILE" => Some(directory.to_string_lossy().into_owned()),
        "HIDE_STATE_DIR" => Some(state.to_string_lossy().into_owned()),
        "HIDE_RELAY_URL" => Some(format!("ws://127.0.0.1:{}/ws", relay_port)),
        _ => None,
    })
    .unwrap();
    env.bind = "127.0.0.1:0".parse().unwrap();
    env.keep_alive = true;
    crate::start_daemon(env).await.unwrap()
}

async fn scenario(discard: Discard) {
    let directory = tempfile::tempdir().unwrap();
    let phone_key = AppKey::new();
    let registration = phone_key.registration(&"ab".repeat(32));
    let state = directory.path().join("state");
    assert!(store::write_logged(
        &store::settings_path(&state),
        &json!({
            "enabled": true, "method": "relay", "push_mode": "always",
        }),
    ));
    assert!(store::write_logged(
        &store::phones_path(&state),
        &json!({"phones": [{
            "id": PHONE, "name": "Phone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(),
            "notifications": "on", "origin": "relay",
            "apns": {"token": registration["token"], "environment": "sandbox",
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"]},
        }]}),
    ));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = start(directory.path(), listener.local_addr().unwrap().port()).await;
    let mobile = &running.mobile;
    // A was already shown on the phone; its close must outlive B, the
    // next notice that would have carried it, and arrive with a later notice.
    let gate = if matches!(discard, Discard::Job) {
        Some(block_jobs().await)
    } else {
        None
    };
    let mut b = notice("b");
    if matches!(discard, Discard::Preflight) {
        b.title = "x".repeat(push::MAX_APP_PLAINTEXT + 1);
    }
    deliver(mobile, vec![b], &["a"]);
    if gate.is_none() {
        fence().await;
        assert_eq!(
            mobile.lock().held[PHONE].len(),
            1,
            "B is held before its discard"
        );
    }
    let mut expected = 1;
    match discard {
        Discard::Job | Discard::Close => deliver(mobile, vec![], &["b"]),
        Discard::Replace => {
            let mut replacement = notice("b");
            replacement.title = "replacement".into();
            deliver(mobile, vec![replacement], &[]);
            fence().await;
            assert_eq!(mobile.lock().held[PHONE].len(), 1);
        }
        Discard::Cap => {
            for index in 0..HELD_PER_PHONE {
                deliver(mobile, vec![notice(&format!("new-{index}"))], &[]);
            }
            fence().await;
            let inner = mobile.lock();
            assert_eq!(inner.held[PHONE].len(), HELD_PER_PHONE);
            assert!(
                inner.held[PHONE]
                    .iter()
                    .all(|held| held.notice.payload["tag"] != "node|b")
            );
            expected = HELD_PER_PHONE;
        }
        Discard::Expire => {
            mobile.lock().held.get_mut(PHONE).unwrap()[0].at -=
                HELD_MAX_AGE + Duration::from_secs(1);
            assert_eq!(
                mobile.flush_held().unwrap().await.unwrap(),
                [Handoff::Expired]
            );
        }
        Discard::Withdraw => mobile.withdraw_waiting(),
        Discard::Preflight => {}
    }
    if !matches!(discard, Discard::Replace | Discard::Cap) {
        deliver(mobile, vec![notice("c")], &[]);
    }
    drop(gate);
    fence().await;
    // Accepting admission only now makes every earlier relay send a hold.
    let (stream, _) = listener.accept().await.unwrap();
    let mut relay = tokio_tungstenite::accept_async(stream).await.unwrap();
    let Message::Text(hello) = relay.next().await.unwrap().unwrap() else {
        panic!("device hello")
    };
    let ClientMessage::Device { hello } = ClientMessage::decode(&hello).unwrap() else {
        panic!("device hello")
    };
    let pending = PendingAdmission::new(hello, 0).unwrap();
    relay
        .send(Message::Text(
            ServerMessage::Challenge {
                challenge: pending.challenge().clone(),
            }
            .encode()
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let Message::Text(proof) = relay.next().await.unwrap().unwrap() else {
        panic!("device proof")
    };
    let ClientMessage::Proof { signature } = ClientMessage::decode(&proof).unwrap() else {
        panic!("device proof")
    };
    pending.verify(&signature, 1).unwrap();
    relay
        .send(Message::Text(
            ServerMessage::Registered {
                push: true,
                fcm: false,
            }
            .encode()
            .unwrap()
            .into(),
        ))
        .await
        .unwrap();
    let mut first = None;
    for _ in 0..expected {
        let request = loop {
            match relay.next().await.unwrap().unwrap() {
                Message::Text(text) => {
                    let ClientMessage::Push(request) = ClientMessage::decode(&text).unwrap() else {
                        panic!("push request")
                    };
                    break request;
                }
                Message::Ping(bytes) => relay.send(Message::Pong(bytes)).await.unwrap(),
                _ => {}
            }
        };
        if first.is_none() {
            first = Some(request.payload.clone());
        }
        relay
            .send(Message::Text(
                ServerMessage::PushResult(PushResult {
                    id: request.id,
                    result: PushOutcome::Delivered,
                })
                .encode()
                .unwrap()
                .into(),
            ))
            .await
            .unwrap();
    }
    let body = URL_SAFE_NO_PAD.decode(first.unwrap()).unwrap();
    let received: Value = serde_json::from_slice(&phone_key.decrypt(&body)).unwrap();
    running.stop();
    assert!(
        received["clear"]
            .as_array()
            .unwrap()
            .contains(&json!("node|a")),
        "{discard:?}: the next actual push must close A, received {received}"
    );
}

#[test]
fn a_clear_survives_a_withdrawn_job() {
    run(Discard::Job);
}
#[test]
fn a_clear_survives_a_closed_held_notice() {
    run(Discard::Close);
}
#[test]
fn a_clear_survives_a_replaced_held_notice() {
    run(Discard::Replace);
}
#[test]
fn a_clear_survives_the_held_notice_cap() {
    run(Discard::Cap);
}
#[test]
fn a_clear_survives_an_expired_held_notice() {
    run(Discard::Expire);
}
#[test]
fn a_clear_survives_follower_withdrawal() {
    run(Discard::Withdraw);
}
#[test]
fn a_clear_survives_app_preflight_failure() {
    run(Discard::Preflight);
}

/// Web preparation can fail before its HTTP request exists, too. Observe the
/// next request at a local push service, rather than only the pending set.
#[test]
fn a_clear_survives_web_preflight_failure() {
    with_runtime(web_preflight());
}

/// The relay's first pass is what used to make the keys its room names, and a
/// notice can be delivered before that pass: the daemon's follower starts on
/// the snapshot burst, not on the relay link. A delivery that found no keys was
/// dropped whole, and the next push that would have carried its closes went
/// with it (issues 2578, 2579, 2538: `push.failed` `relay_key_unavailable`
/// before the holder's queue read `no entry found for key`). `test_mobile`
/// starts no supervisor, so this is that ordering exactly: the delivery here
/// is the first thing to need the pair.
#[test]
fn a_notice_delivered_before_the_relays_first_pass_still_has_its_room() {
    with_runtime(before_the_relays_first_pass());
}

async fn before_the_relays_first_pass() {
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path().join("state");
    let registration = AppKey::new().registration(&"ab".repeat(32));
    assert!(store::write_logged(
        &store::settings_path(&state),
        &json!({"push_mode": "always"}),
    ));
    assert!(store::write_logged(
        &store::phones_path(&state),
        &json!({"phones": [{
            "id": PHONE, "name": "Phone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(),
            "notifications": "on", "origin": "relay",
            "apns": {"token": registration["token"], "environment": "sandbox",
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"]},
        }]}),
    ));
    let mobile = test_mobile(directory.path(), &Arc::default());
    assert!(
        mobile.lock().relay_keys.is_some(),
        "the keys are made where a paired phone needs the roads, not by the relay's first pass"
    );
    let payload = mobile
        .push_payload(&notice("a"), &BTreeSet::new())
        .expect("a notice carries its room without waiting for the relay");
    assert_eq!(payload["room"], json!(room(&mobile)));
    // A start whose key write failed leaves none: the delivery makes the pair
    // rather than dropping the notice and
    // the closes it carries.
    {
        let mut inner = mobile.lock();
        inner.relay_keys = None;
        inner.settings.relay_keys = None;
    }
    let payload = mobile
        .push_payload(&notice("b"), &BTreeSet::new())
        .expect("a delivery with no prepared pair makes it rather than dropping the notice");
    assert_eq!(payload["room"], json!(room(&mobile)));
}

/// PRD device-connect-iroh B71 through a hold: a notice the place rule gave
/// the phones is held whole while the relay link is down, so the flush sends
/// it once though a computer is still in use; a held wait of the ordinary
/// kind still rests there, and a placed one whose root stopped waiting is
/// withdrawn like any other.
#[test]
fn a_placed_notice_held_for_the_relay_goes_once_on_flush_though_a_computer_is_in_use() {
    with_runtime(placed_through_a_hold());
}

async fn placed_through_a_hold() {
    struct Taking;
    impl crate::desktop_notices::Computers for Taking {
        fn tell(&self, _: &str, _: hide_peer::protocol::core::CoreMessage) -> bool {
            true
        }

        fn reads_lines(&self, _: &str) -> bool {
            true
        }
    }
    let directory = tempfile::tempdir().unwrap();
    let state = directory.path().join("state");
    let registration = AppKey::new().registration(&"ab".repeat(32));
    // The phones rest while a computer is in use, and the app phone has no
    // relay link, so every send to it is a hold.
    assert!(store::write_logged(
        &store::settings_path(&state),
        &json!({"enabled": true, "method": "relay", "push_mode": "app_closed"}),
    ));
    assert!(store::write_logged(
        &store::phones_path(&state),
        &json!({"phones": [{
            "id": PHONE, "name": "Phone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(),
            "notifications": "on", "origin": "relay",
            "apns": {"token": registration["token"], "environment": "sandbox",
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"]},
        }]}),
    ));
    let mobile = test_mobile_with(
        directory.path(),
        &Arc::default(),
        Arc::new(crate::desktop_notices::DesktopNotices::new()),
    );
    let held = || -> Vec<String> {
        mobile
            .lock()
            .held
            .get(PHONE)
            .map_or_else(Vec::new, |queue| {
                queue
                    .iter()
                    .map(|held| held.notice.payload["tag"].as_str().unwrap().to_owned())
                    .collect()
            })
    };
    // What the follower's pass hands delivery: the notices, and which of
    // them the place rule gave the phones.
    let send = |panes: &[&str], placed: &[&str]| {
        mobile.deliver(
            Judged {
                rings: rings(
                    panes.iter().map(|pane| notice(pane)).collect(),
                    &placed.iter().map(|pane| key(pane)).collect(),
                ),
                seen: BTreeSet::new(),
                lines: 0,
            },
            &Projection::default(),
        );
    };
    let flush = || async { mobile.flush_held().unwrap().await.unwrap() };

    // Nobody is at a computer: an ordinary wait goes to the phone and is held.
    send(&["ordinary"], &[]);
    fence().await;
    assert_eq!(held(), ["node|ordinary"]);
    // Someone sits down at the other computer before the link is up: the
    // held ordinary wait rests, as it always did.
    let desktop = &mobile.config.desktop;
    desktop.set_computers(Arc::new(Taking));
    desktop.peer_seat(
        "macbook",
        hide_core::notice_place::Seat {
            input: Some(Duration::ZERO),
            shows: true,
            phone: None,
        },
    );
    assert!(mobile.rests_phone());
    assert_eq!(flush().await, Vec::<Handoff>::new());

    // While that computer is in use, the place rule gives the phones two
    // waits no computer takes; an ordinary one beside them rests at once.
    send(&["placed", "closing", "late"], &["placed", "closing"]);
    fence().await;
    assert_eq!(held(), ["node|placed", "node|closing"]);
    // One of them is seen before the link is up: withdrawn where it is held.
    deliver(&mobile, vec![], &["closing"]);
    assert_eq!(held(), ["node|placed"]);
    // The link comes up while the computer is still in use: the placed
    // notice reaches the send, once.
    assert!(mobile.rests_phone());
    assert_eq!(flush().await, [Handoff::Tried]);
    assert!(mobile.flush_held().is_none(), "nothing is held again");

    // A placed notice whose root stops waiting after the flush took it is
    // withdrawn, not sent.
    send(&["gone"], &["gone"]);
    fence().await;
    assert_eq!(held(), ["node|gone"]);
    mobile.lock().live.close("node|gone");
    assert_eq!(flush().await, [Handoff::Withdrawn]);
}

fn room(mobile: &Arc<Mobile>) -> String {
    mobile
        .lock()
        .relay_keys
        .clone()
        .expect("the pair is in memory")
        .room()
}

async fn web_preflight() {
    let directory = tempfile::tempdir().unwrap();
    let phone_key = AppKey::new();
    let registration = phone_key.registration(&"ab".repeat(32));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let state = directory.path().join("state");
    assert!(store::write_logged(
        &store::settings_path(&state),
        &json!({
            "enabled": true, "method": "relay", "push_mode": "always",
        })
    ));
    assert!(store::write_logged(
        &store::phones_path(&state),
        &json!({"phones": [{
            "id": PHONE, "name": "Phone", "credential_sha256": "0".repeat(64),
            "paired_at_ms": now_ms(), "last_seen_ms": now_ms(),
            "notifications": "on", "origin": "relay",
            "push": {"endpoint": format!("http://{}/push", listener.local_addr().unwrap()),
                "p256dh": registration["key"]["p256dh"], "auth": registration["key"]["auth"]},
        }]})
    ));
    let (sent, mut received) = tokio::sync::mpsc::channel(1);
    let app = axum::Router::new().route(
        "/push",
        axum::routing::post(move |body: axum::body::Bytes| {
            let sent = sent.clone();
            async move {
                sent.send(body).await.unwrap();
                axum::http::StatusCode::NO_CONTENT
            }
        }),
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let running = start(directory.path(), relay.local_addr().unwrap().port()).await;
    let mobile = &running.mobile;
    let mut oversized = notice("b");
    oversized.title = "x".repeat(4096);
    deliver(mobile, vec![oversized], &["a"]);
    fence().await;
    assert!(
        received.try_recv().is_err(),
        "preflight never posts the oversized notice"
    );
    // A close arrives while another sender owns the earlier subset.
    let failed: Result<(), &str> = mobile.prepare_with_clear(PHONE, &json!({}), |_| {
        deliver(mobile, vec![], &["d"]);
        Err("preparation failed")
    });
    assert_eq!(failed, Err("preparation failed"));
    deliver(mobile, vec![notice("c")], &[]);
    let body = received.recv().await.unwrap();
    fence().await;
    server.abort();
    let _ = server.await;
    let payload: Value = serde_json::from_slice(&phone_key.decrypt(&body)).unwrap();
    assert!(
        payload["clear"]
            .as_array()
            .unwrap()
            .contains(&json!("node|a")),
        "{payload}"
    );
    assert!(
        payload["clear"]
            .as_array()
            .unwrap()
            .contains(&json!("node|d")),
        "{payload}"
    );
    deliver(mobile, vec![], &["e"]);
    let failed: Result<(), &str> = mobile.prepare_with_clear(PHONE, &json!({}), |_| {
        mobile.revoke(PHONE, "test");
        Err("preparation failed")
    });
    assert_eq!(failed, Err("preparation failed"));
    assert!(
        !mobile.lock().pending_clear.contains_key(PHONE),
        "revocation ends ownership"
    );
    running.stop();
}

/// The follower's shared judge/settle pass and actual HTTP push boundary,
/// with a stand-in host. A bare core keeps the automatic follower parked;
/// the fixture supplies projections and a monotonic clock explicitly.
type SendHook = Arc<Mutex<Option<Box<dyn FnOnce() + Send>>>>;

struct RestFixture {
    mobile: Arc<Mobile>,
    received: tokio::sync::mpsc::UnboundedReceiver<(String, String, axum::body::Bytes)>,
    on_send: SendHook,
    server: tokio::task::JoinHandle<()>,
    phone_key: Option<AppKey>,
    _directory: tempfile::TempDir,
}

impl RestFixture {
    async fn new(phones: usize) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (sent, received) = tokio::sync::mpsc::unbounded_channel();
        let on_send: SendHook = Arc::default();
        let hook = Arc::clone(&on_send);
        let app = axum::Router::new().route(
            "/{phone}",
            axum::routing::post(
                move |axum::extract::Path(phone): axum::extract::Path<String>,
                      headers: axum::http::HeaderMap,
                      body: axum::body::Bytes| {
                    let sent = sent.clone();
                    let hook = Arc::clone(&hook);
                    async move {
                        sent.send((phone, headers["topic"].to_str().unwrap().to_owned(), body))
                            .unwrap();
                        if let Some(hook) = hook.lock().unwrap().take() {
                            hook();
                        }
                        axum::http::StatusCode::NO_CONTENT
                    }
                },
            ),
        );
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        let phone_key = AppKey::new();
        let registration = phone_key.registration(&"ab".repeat(32));
        let state = directory.path().join("state");
        assert!(store::write_logged(
            &store::settings_path(&state),
            &json!({
                "enabled": true, "method":"relay", "push_mode":"app_closed",
            })
        ));
        let phones: Vec<_> = (0..phones).map(|index| json!({
            "id":format!("phone-{index}"), "name":"Phone", "credential_sha256":"0".repeat(64),
            "paired_at_ms":now_ms(), "last_seen_ms":now_ms(), "notifications":"on", "origin":"relay",
            "push":{"endpoint":format!("http://{address}/phone-{index}"),
                "p256dh":registration["key"]["p256dh"], "auth":registration["key"]["auth"]},
        })).collect();
        assert!(store::write_logged(
            &store::phones_path(&state),
            &json!({"phones":phones})
        ));
        let mobile = test_mobile(directory.path(), &Arc::default());
        mobile.config.desktop.set(1, true);
        // Use the injected observation clock, with the initial computer input
        // outside the one-second tie window of a subsequent phone action.
        mobile.config.desktop.activity_at(
            1,
            true,
            std::time::Instant::now() - std::time::Duration::from_secs(2),
        );
        Self {
            mobile,
            received,
            on_send,
            server,
            phone_key: Some(phone_key),
            _directory: directory,
        }
    }

    fn queue_pass(&self, projection: &Projection, at: std::time::Instant) {
        Self::queue_with(&self.mobile, projection, &PhoneBots::default(), at);
    }

    /// A pass with `bots`, whose questions are lines of 내 차례 no agent's.
    async fn pass_with(&self, projection: &Projection, bots: &PhoneBots, at: std::time::Instant) {
        Self::queue_with(&self.mobile, projection, bots, at);
        fence().await;
    }

    /// One pass of the notifier over `projection` and `bots`, as the
    /// follower runs it, at `at`.
    fn queue_with(
        mobile: &Arc<Mobile>,
        projection: &Projection,
        bots: &PhoneBots,
        at: std::time::Instant,
    ) {
        let list =
            hide_core::agent_state::push::TurnList::of(projection, bots, &Default::default());
        let mut inner = mobile.lock();
        let mode = inner.settings.push_mode;
        let judged = notice_pass(
            &mut inner.notices,
            Some(mode),
            &mobile.config.desktop,
            &list,
            true,
            at,
            now_ms(),
        );
        drop(inner);
        if let Some(judged) = judged {
            mobile.deliver(judged, projection);
        }
    }

    async fn pass(&self, projection: &Projection, at: std::time::Instant) {
        self.queue_pass(projection, at);
        fence().await;
    }

    fn take(&mut self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        while let Ok((phone, topic, body)) = self.received.try_recv() {
            assert!(!body.is_empty(), "the phone receives an encrypted request");
            out.push((phone, topic));
        }
        out.sort();
        out
    }
}

impl Drop for RestFixture {
    fn drop(&mut self) {
        self.mobile.stopping.send_replace(true);
        self.server.abort();
    }
}

thread_local! {
    /// Each root's last change of state, as the core stamps it: a root that
    /// works and then waits again waits on a new ask.
    static CHANGED: std::cell::RefCell<std::collections::HashMap<usize, (u64, bool)>> =
        std::cell::RefCell::default();
}

/// When root `index` last changed state, given whether it works now.
fn changed_at(index: usize, works: bool) -> u64 {
    CHANGED.with(|changed| {
        let mut changed = changed.borrow_mut();
        let (at, worked) = changed.entry(index).or_insert((1, false));
        if *worked && !works {
            *at += 1;
        }
        *worked = works;
        *at
    })
}

/// A bot whose questions `asks` (id, thread) wait on the operator.
fn bot_asks(asks: &[(&str, u64)]) -> PhoneBots {
    use hide_core::agent_state::phone::{PhoneBot, PhoneBotAsk, PhoneBotAskKind};
    PhoneBots {
        bots: vec![PhoneBot {
            id: "b1".into(),
            name: "배포 점검".into(),
            default: false,
            look: None,
            agent: None,
            model: None,
            effort: None,
            unread: true,
            turn: true,
            counts: Default::default(),
            more: false,
        }],
        asks: asks
            .iter()
            .map(|(id, thread)| PhoneBotAsk {
                id: (*id).into(),
                thread: *thread,
                bot: "b1".into(),
                title: "1.3.1 서명 확인해 줘".into(),
                since_unix_ms: 1,
                ask: PhoneBotAskKind::Question {
                    line: "서명 키를 새로 만들까요?".into(),
                },
            })
            .collect(),
        ..PhoneBots::default()
    }
}

fn roots(count: usize, working: &[usize], turns: &[&str]) -> Projection {
    let agents: Vec<_> = (0..count).map(|index| {
        let works = working.contains(&index);
        let mut row = json!({"pane_id":format!("root-{index}"), "group":if works { "working" } else { "needs_you" },
            "mark":"going", "identity_label":format!("Task {index}"), "agent_kind":"claude", "demand":if works { "none" } else { "question" },
            "status_code":if works { "working" } else { "question" }, "unread":true,
            "changed_at_unix_ms": changed_at(index, works)});
        if !turns.is_empty() {
            row["raised"] = json!(turns.iter().map(|id| json!({"subject":{
                "cause":"human_turn", "id":id, "kind":"auth", "place":"login", "device":"mini",
            }})).collect::<Vec<_>>());
            row["human_turn"] = json!({"id":turns[0],"own":false});
        }
        row
    }).collect();
    projection::project(
        &json!({"navigator":{"agents":agents,"workspaces":[],"devices":[{"id":"node","label":null}]}}),
        "node",
    )
}

// Web Push's public collapse topic identifies each received root without
// needing a reusable private ECDH key in this fixture.
fn topic(index: usize) -> String {
    URL_SAFE_NO_PAD.encode(
        &ring::digest::digest(
            &ring::digest::SHA256,
            format!("node|root-{index}").as_bytes(),
        )
        .as_ref()[..24],
    )
}

/// PRD Hide Bot 2 B37: a line that is no agent's rings only a phone whose
/// app said it opens one; an older app, which would open it as an agent's,
/// keeps getting agents' notices. A registration without the word takes it
/// back, also from a notice already on its way.
#[test]
fn a_bot_question_rings_only_a_phone_whose_app_opens_it() {
    with_runtime(async {
        let mut fixture = RestFixture::new(2).await;
        let register = |mobile: &Arc<Mobile>, opens_own: bool, endpoint: Option<&str>| {
            let mut inner = mobile.lock();
            let mut push = inner
                .phones
                .current()
                .find(|phone| phone.id == "phone-1")
                .unwrap()
                .push
                .clone()
                .unwrap();
            if let Some(endpoint) = endpoint {
                push.endpoint = push.endpoint.replace("/phone-1", endpoint);
            }
            assert!(inner.phones.set_registration(
                "phone-1",
                phones::Way::Web(push),
                Opens {
                    own: opens_own,
                    list: opens_own,
                },
            ));
        };
        register(&fixture.mobile, true, None);
        // Away from the computer, so nothing rests.
        fixture.mobile.config.desktop.activity(1, false);
        let t = std::time::Instant::now();
        let none = PhoneBots::default();
        let asks = |id: &str| bot_asks(&[(id, 12)]);
        let tag = |id: &str| {
            URL_SAFE_NO_PAD.encode(
                &ring::digest::digest(&ring::digest::SHA256, format!("hide:bot|{id}").as_bytes())
                    .as_ref()[..24],
            )
        };
        fixture.pass_with(&roots(1, &[0], &[]), &none, t).await;
        fixture
            .pass_with(&roots(1, &[0], &[]), &asks("desk:12:40"), t)
            .await;
        fixture
            .pass_with(
                &roots(1, &[0], &[]),
                &asks("desk:12:40"),
                t + crate::notifier::SETTLE,
            )
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-1".into(), tag("desk:12:40"))],
            "only the phone that opens it"
        );
        // An agent's question still rings both.
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:40"),
                t + crate::notifier::SETTLE,
            )
            .await;
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:40"),
                t + crate::notifier::SETTLE * 2,
            )
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-0".into(), topic(0)), ("phone-1".into(), topic(0))],
            "an agent's rings every phone"
        );
        // A new question's notice is on its way when the phone gives a new subscription: the one the
        // notice carries is not the phone's any more, and it is not sent to it.
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:42"),
                t + crate::notifier::SETTLE * 2,
            )
            .await;
        let gate = block_jobs().await;
        RestFixture::queue_with(
            &fixture.mobile,
            &roots(1, &[], &[]),
            &asks("desk:12:42"),
            t + crate::notifier::SETTLE * 3,
        );
        register(&fixture.mobile, true, Some("/phone-1-new"));
        drop(gate);
        fence().await;
        assert!(
            fixture.take().is_empty(),
            "the subscription it carries is not the phone's any more"
        );
        // A new question's notice is on its way when the phone registers again from an older app: it is not sent.
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:44"),
                t + crate::notifier::SETTLE * 3,
            )
            .await;
        let gate = block_jobs().await;
        RestFixture::queue_with(
            &fixture.mobile,
            &roots(1, &[], &[]),
            &asks("desk:12:44"),
            t + crate::notifier::SETTLE * 4,
        );
        register(&fixture.mobile, false, None);
        drop(gate);
        fence().await;
        assert!(
            fixture.take().is_empty(),
            "the registration it goes by says the app does not open it"
        );
        // And the next one is not made for it at all.
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:48"),
                t + crate::notifier::SETTLE * 4,
            )
            .await;
        fixture
            .pass_with(
                &roots(1, &[], &[]),
                &asks("desk:12:48"),
                t + crate::notifier::SETTLE * 5,
            )
            .await;
        assert!(
            fixture.take().is_empty(),
            "an older app is rung for agents alone"
        );
    });
}

#[test]
fn lines_rung_on_the_computer_never_reach_the_phones_and_only_new_ones_do() {
    with_runtime(async {
        for leave_before_settle in [false, true] {
            let mut fixture = RestFixture::new(1).await;
            let t = std::time::Instant::now();
            fixture
                .pass(&roots(11, &(0..11).collect::<Vec<_>>(), &[]), t)
                .await;
            fixture.pass(&roots(11, &[10], &[]), t).await;
            let away = t + if leave_before_settle {
                crate::notifier::SETTLE / 2
            } else {
                crate::notifier::SETTLE
            };
            fixture.pass(&roots(11, &[0, 10], &[]), away).await;
            fixture.mobile.config.desktop.activity(1, false);
            fixture.pass(&Projection::default(), away).await;
            let current = roots(11, &[0, 10], &[]);
            fixture.pass(&current, t + crate::notifier::SETTLE).await;
            // Lines rung while someone was at the computer were its; lines
            // still in their window when they left ring as one notice where
            // the operator is when it rings.
            assert_eq!(
                fixture.take().len(),
                usize::from(leave_before_settle),
                "away sends no line the computer was rung for"
            );
            fixture
                .pass(&current, t + crate::notifier::SETTLE * 2)
                .await;
            assert!(
                fixture.take().is_empty(),
                "repeated away never replays an old wait"
            );
            let new_wait = roots(11, &[0], &[]);
            fixture
                .pass(&new_wait, t + crate::notifier::SETTLE * 2)
                .await;
            fixture
                .pass(
                    &new_wait,
                    t + crate::notifier::SETTLE * 3 - Duration::from_millis(1),
                )
                .await;
            assert!(
                fixture.take().is_empty(),
                "new away wait keeps its settle window"
            );
            fixture
                .pass(&new_wait, t + crate::notifier::SETTLE * 3)
                .await;
            assert_eq!(
                fixture.take(),
                [("phone-0".into(), topic(10))],
                "only the new away wait sends"
            );
            fixture
                .pass(&new_wait, t + crate::notifier::SETTLE * 4)
                .await;
            assert!(fixture.take().is_empty(), "new wait sends once");
        }
    });
}

#[test]
fn ending_rest_does_not_replay_and_always_still_sends_during_use() {
    with_runtime(async {
        for release in 0..3 {
            let mut fixture = RestFixture::new(1).await;
            let t = std::time::Instant::now();
            fixture.pass(&roots(1, &[0], &[]), t).await;
            fixture.pass(&roots(1, &[], &[]), t).await;
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
                .await;
            assert!(fixture.take().is_empty());
            match release {
                0 => {
                    fixture.mobile.config.desktop.set(1, false);
                }
                1 => fixture.mobile.lock().settings.push_mode = PushMode::Always,
                _ => fixture.mobile.config.desktop.release(1),
            }
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
                .await;
            assert!(
                fixture.take().is_empty(),
                "ending rest never sends the old wait"
            );
            fixture
                .pass(&roots(1, &[0], &[]), t + crate::notifier::SETTLE)
                .await;
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
                .await;
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE * 2)
                .await;
            assert_eq!(
                fixture.take(),
                [("phone-0".into(), topic(0))],
                "new wait sends, including Always with active input"
            );
        }
    });
}

#[test]
fn rested_declarations_never_replay_and_a_new_away_declaration_sends() {
    with_runtime(async {
        for cancel_newest in [false, true] {
            let mut fixture = RestFixture::new(1).await;
            let t = std::time::Instant::now();
            fixture.pass(&roots(1, &[0], &[]), t).await;
            fixture.pass(&roots(1, &[], &["A"]), t).await;
            fixture
                .pass(&roots(1, &[], &["A"]), t + crate::notifier::SETTLE)
                .await;
            fixture
                .pass(&roots(1, &[], &["A", "B"]), t + crate::notifier::SETTLE)
                .await;
            let turns = if cancel_newest {
                vec!["A"]
            } else {
                vec!["A", "B"]
            };
            fixture
                .pass(&roots(1, &[], &turns), t + crate::notifier::SETTLE * 2)
                .await;
            assert!(fixture.take().is_empty());
            fixture.mobile.config.desktop.activity(1, false);
            fixture
                .pass(&roots(1, &[], &turns), t + crate::notifier::SETTLE * 2)
                .await;
            assert!(
                fixture.take().is_empty(),
                "neither a current nor a cancelled rested declaration replays"
            );
            let mut new_turns = turns;
            new_turns.push("C");
            let current = roots(1, &[], &new_turns);
            fixture
                .pass(&current, t + crate::notifier::SETTLE * 2)
                .await;
            assert!(
                fixture.take().is_empty(),
                "new declaration waits for settle"
            );
            fixture
                .pass(&current, t + crate::notifier::SETTLE * 3)
                .await;
            let (phone, received_topic, body) = fixture.received.try_recv().unwrap();
            assert_eq!((phone, received_topic), ("phone-0".into(), topic(0)));
            let received: Value =
                serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body)).unwrap();
            assert_eq!(received["subject"]["id"], "C");
            fixture
                .pass(&current, t + crate::notifier::SETTLE * 4)
                .await;
            assert!(fixture.take().is_empty(), "new declaration sends once");
        }
    });
}

#[test]
fn input_resuming_during_transport_discards_the_remaining_phone_attempt() {
    with_runtime(async {
        let mut fixture = RestFixture::new(2).await;
        let t = std::time::Instant::now();
        fixture.mobile.config.desktop.activity(1, false);
        fixture.pass(&roots(1, &[0], &[]), t).await;
        fixture.pass(&roots(1, &[], &[]), t).await;
        let desktop = Arc::clone(&fixture.mobile.config.desktop);
        *fixture.on_send.lock().unwrap() = Some(Box::new(move || desktop.activity(1, true)));
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        assert_eq!(fixture.take(), [("phone-0".into(), topic(0))]);
        fixture.mobile.config.desktop.activity(1, false);
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        assert!(
            fixture.take().is_empty(),
            "the second phone never receives a rested attempt later"
        );
        fixture
            .pass(&roots(1, &[0], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE * 2)
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-0".into(), topic(0)), ("phone-1".into(), topic(0))]
        );
    });
}

/// A line shown only on the computer in use is closed there; the phones,
/// which never got it, are sent no close of it with their next notice
/// (mission-126: a withdrawal goes where the notice went).
#[test]
fn a_line_the_phones_never_got_sends_them_no_close() {
    with_runtime(async {
        let mut fixture = RestFixture::new(1).await;
        let t = std::time::Instant::now();
        fixture.pass(&roots(2, &[0, 1], &[]), t).await;
        fixture.pass(&roots(2, &[1], &[]), t).await;
        fixture
            .pass(&roots(2, &[1], &[]), t + crate::notifier::SETTLE)
            .await;
        assert!(fixture.take().is_empty());
        fixture.mobile.config.desktop.activity(1, false);
        fixture
            .pass(&roots(2, &[0, 1], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(2, &[0], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(2, &[0], &[]), t + crate::notifier::SETTLE * 2)
            .await;
        let (phone, received_topic, body) = fixture.received.try_recv().unwrap();
        assert_eq!((phone, received_topic), ("phone-0".into(), topic(1)));
        let received: Value =
            serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body)).unwrap();
        assert_eq!(received["clear"], json!([]));
        assert!(fixture.take().is_empty());
    });
}

/// The phone's app shows 내 차례's number on its icon: each notice carries
/// how many lines 내 차례 has when it leaves, the ones rung before included
/// (mission-126 phone-clear).
#[test]
fn a_notice_carries_how_many_lines_needs_you_has() {
    with_runtime(async {
        let mut fixture = RestFixture::new(1).await;
        let t = std::time::Instant::now();
        fixture.pass(&roots(3, &[0, 1, 2], &[]), t).await;
        fixture.mobile.config.desktop.activity(1, false);
        // One line already stands in 내 차례, rung on the computer.
        fixture.pass(&roots(3, &[0, 1], &[]), t).await;
        fixture.pass(&roots(3, &[0], &[]), t).await;
        fixture
            .pass(&roots(3, &[0], &[]), t + crate::notifier::SETTLE)
            .await;
        let (_, _, body) = fixture.received.try_recv().unwrap();
        let received: Value =
            serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body)).unwrap();
        assert_eq!(received["needs_you_lines"], json!(2));
    });
}

#[test]
fn a_relay_reconnect_rests_again_before_the_transport_handoff() {
    with_runtime(async {
        let mut fixture = RestFixture::new(1).await;
        let registration = AppKey::new().registration(&"ab".repeat(32));
        let web = fixture
            .mobile
            .lock()
            .phones
            .get("phone-0")
            .unwrap()
            .push
            .clone()
            .unwrap();
        fixture.mobile.lock().phones.set_way(
            "phone-0",
            super::phones::Way::Apns(
                serde_json::from_value(json!({
                    "token":registration["token"], "environment":"sandbox",
                    "p256dh":registration["key"]["p256dh"], "auth":registration["key"]["auth"],
                }))
                .unwrap(),
            ),
        );
        let t = std::time::Instant::now();
        fixture.mobile.config.desktop.activity(1, false);
        fixture.pass(&roots(1, &[0], &[]), t).await;
        fixture.pass(&roots(1, &[], &[]), t).await;
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        // The actual app route is held while its relay is away.
        fixture.mobile.config.desktop.activity(1, true);
        assert_eq!(
            fixture.mobile.flush_held().unwrap().await.unwrap(),
            [],
            "reconnect admits no transport handoff while the computer is in use"
        );
        // The same paired phone registers its Web Push route before the next away.
        fixture
            .mobile
            .lock()
            .phones
            .set_way("phone-0", super::phones::Way::Web(web));
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        assert!(fixture.take().is_empty());
        fixture.mobile.config.desktop.activity(1, false);
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        assert!(
            fixture.take().is_empty(),
            "reconnect's rested attempt never replays on away"
        );
        fixture
            .pass(&roots(1, &[0], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE * 2)
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-0".into(), topic(0))],
            "a new away wait still sends"
        );
        fixture
            .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
            .await;
        assert!(fixture.take().is_empty());
    });
}

#[test]
fn an_accepted_phone_action_sends_lines_to_all_phones_until_computer_input() {
    with_runtime(async {
        let mut fixture = RestFixture::new(2).await;
        let t = std::time::Instant::now();
        fixture
            .mobile
            .config
            .desktop
            .activity_at(1, true, t - std::time::Duration::from_secs(2));
        fixture.pass(&roots(3, &[0, 1, 2], &[]), t).await;
        fixture.pass(&roots(3, &[1, 2], &[]), t).await;
        assert!(matches!(
            fixture.mobile.reserve_input("phone-1", "accepted"),
            Reservation::Write
        ));
        fixture
            .mobile
            .settle_input("phone-1", "accepted", Some(InputState::Written));
        // A line is placed when it rings, after its window: the phone took
        // over within it, so the phones are where it goes.
        fixture
            .pass(&roots(3, &[1, 2], &[]), t + crate::notifier::SETTLE)
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-0".into(), topic(0)), ("phone-1".into(), topic(0))],
            "a line still in its window when the phone took over"
        );
        fixture
            .pass(&roots(3, &[2], &[]), t + crate::notifier::SETTLE)
            .await;
        fixture
            .pass(
                &roots(3, &[2], &[]),
                t + crate::notifier::SETTLE * 2 - std::time::Duration::from_millis(1),
            )
            .await;
        assert!(fixture.take().is_empty());
        fixture
            .pass(&roots(3, &[2], &[]), t + crate::notifier::SETTLE * 2)
            .await;
        assert_eq!(
            fixture.take(),
            [("phone-0".into(), topic(1)), ("phone-1".into(), topic(1))]
        );
        fixture.mobile.config.desktop.activity(1, true);
        fixture
            .pass(&roots(3, &[], &[]), t + crate::notifier::SETTLE * 2)
            .await;
        fixture
            .pass(&roots(3, &[], &[]), t + crate::notifier::SETTLE * 3)
            .await;
        assert!(
            fixture.take().is_empty(),
            "resumed computer input rests new waits again"
        );
    });
}

#[test]
fn an_eligible_root_survives_rest_and_uses_the_current_wait_at_settle() {
    with_runtime(async {
        let declared = |turns: &[&str]| {
            projection::project(
                &json!({"navigator":{"agents":[{
                "pane_id":"root-0", "identity_label":"Task", "agent_kind":"claude",
                "group":if turns.is_empty() {"working"} else {"needs_you"},
                "mark":"going", "demand":"none", "status_code":"human_turn", "unread":true,
                "human_turn":turns.first().map(|id| json!({"id":id,"own":false})),
                "raised":turns.iter().map(|id| json!({"subject":{
                    "cause":"human_turn","id":id,"kind":"auth","place":"login","device":"mini"
                }})).collect::<Vec<_>>()
            }],"workspaces":[],"devices":[{"id":"node","label":null}]}}),
                "node",
            )
        };
        for cancel_a in [false, true] {
            for (disappears, check_c) in
                [(false, false), (true, false), (false, true), (true, true)]
            {
                let mut fixture = RestFixture::new(1).await;
                let t = std::time::Instant::now();
                let desktop = Arc::clone(&fixture.mobile.config.desktop);
                desktop.phone_input(t);
                fixture.pass(&declared(&[]), t).await;
                fixture.pass(&declared(&["A"]), t).await;
                desktop.activity_at(1, true, t + Duration::from_millis(100));
                fixture
                    .pass(&declared(&["A", "B"]), t + Duration::from_millis(200))
                    .await;
                let turns = if cancel_a { vec!["B"] } else { vec!["A", "B"] };
                if disappears {
                    fixture
                        .pass(&roots(0, &[], &[]), t + Duration::from_millis(300))
                        .await;
                }
                desktop.phone_input(t + Duration::from_millis(1300));
                let settled_at = if disappears {
                    fixture
                        .pass(&roots(0, &[], &[]), t + crate::notifier::SETTLE)
                        .await;
                    assert!(
                        fixture.take().is_empty(),
                        "no payload while the root is absent"
                    );
                    t + crate::notifier::SETTLE + Duration::from_secs(1)
                } else {
                    t + crate::notifier::SETTLE
                };
                fixture.pass(&declared(&turns), settled_at).await;
                // A root absent when its moment came rang nothing (rule 2);
                // back, it waits out a window of its own.
                let settled_at = if disappears {
                    assert!(fixture.take().is_empty(), "a window of its own");
                    let rung_at = settled_at + crate::notifier::SETTLE;
                    fixture.pass(&declared(&turns), rung_at).await;
                    rung_at
                } else {
                    settled_at
                };
                let (_, _, body) = fixture
                    .received
                    .try_recv()
                    .expect("eligible root survives rest");
                if !check_c {
                    let payload: Value =
                        serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body))
                            .unwrap();
                    // The lead accepts B replacing resolved A inside this
                    // root's original three-second SETTLE window.
                    assert_eq!(payload["subject"]["id"], if cancel_a { "B" } else { "A" });
                }
                assert!(fixture.take().is_empty(), "one notice per pending root");
                let current = declared(&["B", "C"]);
                fixture.pass(&current, settled_at).await;
                fixture
                    .pass(&current, settled_at + crate::notifier::SETTLE)
                    .await;
                let (_, _, body) = fixture.received.try_recv().expect("new eligible C sends");
                if check_c {
                    let payload: Value =
                        serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body))
                            .unwrap();
                    assert_eq!(payload["subject"]["id"], "C");
                }
                assert!(fixture.take().is_empty(), "a new C sends once");
            }
        }
    });
}

#[test]
fn a_native_wait_still_notifies_when_a_rested_declaration_becomes_its_representative() {
    with_runtime(async {
        let native = |with_b: bool| {
            projection::project(
                &json!({"navigator":{"agents":[{
            "pane_id":"root-0", "identity_label":"Task", "agent_kind":"claude",
            "group":"needs_you", "mark":"going", "demand":"none", "status_code":"mission_decision", "unread":true,
            "ask_subject":{"cause":"mission_decision","line":"A","views":0},
            "human_turn":with_b.then(|| json!({"id":"B","own":false})),
            "raised":if with_b { json!([{"subject":{"cause":"human_turn","id":"B","kind":"auth","place":"login","device":"mini"}}]) } else { json!([]) }
        }],"workspaces":[],"devices":[{"id":"node","label":null}]}}),
                "node",
            )
        };
        let mut fixture = RestFixture::new(1).await;
        let t = std::time::Instant::now();
        let desktop = Arc::clone(&fixture.mobile.config.desktop);
        desktop.phone_input(t);
        fixture.pass(&roots(1, &[0], &[]), t).await;
        fixture.pass(&native(false), t).await;
        desktop.activity_at(1, true, t + Duration::from_millis(100));
        fixture
            .pass(&native(true), t + Duration::from_millis(200))
            .await;
        desktop.phone_input(t + Duration::from_millis(1300));
        fixture
            .pass(&native(true), t + crate::notifier::SETTLE)
            .await;
        let (_, _, body) = fixture
            .received
            .try_recv()
            .expect("native A keeps the root eligible");
        let payload: Value =
            serde_json::from_slice(&fixture.phone_key.take().unwrap().decrypt(&body)).unwrap();
        assert_eq!(
            payload["subject"]["id"], "B",
            "current representative is an accepted settle boundary"
        );
        assert!(fixture.take().is_empty(), "one notice for the root");
    });
}

#[test]
fn an_eligible_settle_uses_the_device_at_send_and_a_resting_candidate_never_replays() {
    with_runtime(async {
        for phone_at_send in [true, false] {
            let mut fixture = RestFixture::new(1).await;
            let t = std::time::Instant::now();
            let desktop = Arc::clone(&fixture.mobile.config.desktop);
            desktop.activity_at(1, true, t - std::time::Duration::from_secs(2));
            desktop.phone_input(t);
            fixture.pass(&roots(1, &[0], &[]), t).await;
            fixture.pass(&roots(1, &[], &[]), t).await;
            desktop.activity_at(1, true, t + std::time::Duration::from_millis(10));
            fixture
                .pass(
                    &roots(1, &[], &[]),
                    t + std::time::Duration::from_millis(10),
                )
                .await;
            if phone_at_send {
                desktop.phone_input(t + std::time::Duration::from_secs(2));
            }
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE)
                .await;
            assert_eq!(fixture.take().len(), usize::from(phone_at_send));
            desktop.phone_input(t + crate::notifier::SETTLE * 2);
            fixture
                .pass(&roots(1, &[], &[]), t + crate::notifier::SETTLE * 2)
                .await;
            assert!(
                fixture.take().is_empty(),
                "no second send or replay after a discarded settle"
            );
        }
    });
}
