//! Explicit, personless PostHog events. No SDK, automatic properties or content.
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use hide_core::product_analytics::{Event, Sink};
use hide_node::ssh::host::ReleaseIdentity;
use serde_json::json;

const ENDPOINT: &str = "https://us.i.posthog.com/i/v0/e/";
const QUEUE_LIMIT: usize = 128;
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// The system this build runs on; a build for any other target fails here.
#[cfg(target_os = "macos")]
const OS: &str = "macos";
#[cfg(target_os = "linux")]
const OS: &str = "linux";
#[cfg(target_os = "windows")]
const OS: &str = "windows";

struct Capture {
    event: Event,
    timestamp: String,
}

#[derive(Default)]
struct State {
    enabled: bool,
    closed: bool,
    queue: VecDeque<Capture>,
}

#[derive(Default)]
pub(crate) struct Client {
    state: Mutex<State>,
    wake: Condvar,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ProductAnalyticsClient")
    }
}

impl Sink for Client {
    fn set_enabled(&self, enabled: bool) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        state.enabled = enabled;
        // Disabled events are never retained or replayed after re-enabling.
        if !enabled {
            state.queue.clear();
        }
    }

    fn capture(&self, event: Event) {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if !state.enabled || state.closed {
            return;
        }
        if state.queue.len() >= QUEUE_LIMIT {
            drop(state);
            diagnostic("queue_full");
            return;
        }
        state.queue.push_back(Capture {
            event,
            timestamp: jiff::Timestamp::now().to_string(),
        });
        self.wake.notify_one();
    }
}

pub(crate) struct Worker {
    pub(crate) client: Arc<Client>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    /// A test build gets the token every package does, and each HOME it is
    /// tried under would count as a new installation, so it starts none.
    pub(crate) fn start(
        release: &ReleaseIdentity,
        home: Option<&Path>,
        state_dir: &Path,
        token: String,
    ) -> Result<Option<Self>, &'static str> {
        if release.is_test_build() {
            return Ok(None);
        }
        if let Some(home) = home {
            let disabled = hide_kit::layout::product_analytics_disabled(home)
                .try_exists()
                .map_err(|_| "disable_marker_unreadable")?;
            if disabled || crate::env::fixture_home(home) {
                return Ok(None);
            }
        }
        let id = installation_id(state_dir)?;
        Self::spawn(id, token, ENDPOINT.to_owned()).map(Some)
    }

    fn spawn(id: String, token: String, endpoint: String) -> Result<Self, &'static str> {
        let client = Arc::new(Client::default());
        let shared = Arc::clone(&client);
        let thread = std::thread::Builder::new()
            .name("product-analytics".into())
            .spawn(move || run(shared, id, token, endpoint))
            .map_err(|_| "worker_start_failed")?;
        Ok(Self {
            client,
            thread: Some(thread),
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        {
            let mut state = self
                .client
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            state.closed = true;
            state.queue.clear();
            self.client.wake.notify_one();
        }
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            diagnostic("worker_join_failed");
        }
    }
}

fn run(client: Arc<Client>, id: String, token: String, endpoint: String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(HTTP_TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    loop {
        let capture = {
            let mut state = client
                .state
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            while !state.closed && state.queue.is_empty() {
                state = client
                    .wake
                    .wait(state)
                    .unwrap_or_else(|error| error.into_inner());
            }
            if state.closed {
                return;
            }
            // Taking this item starts the single in-flight send. Opt-out drops
            // every waiting item; it cannot recall a request already started.
            state.queue.pop_front().expect("a nonempty queue")
        };
        let uuid = match random_id() {
            Ok(uuid) => uuid,
            Err(reason) => {
                diagnostic(reason);
                continue;
            }
        };
        let body = json!({
            "api_key": token,
            "event": capture.event.name(),
            "uuid": uuid,
            "timestamp": capture.timestamp,
            "properties": properties(&id, capture.event)
        })
        .to_string();
        // No retries or disk spool: delivery is best effort, and external
        // availability never holds up the IDE or a provider request.
        match agent
            .post(&endpoint)
            .header("Content-Type", "application/json")
            .send(body.as_bytes())
        {
            Ok(response) if response.status().is_success() => {}
            Ok(response) => hide_core::diagnostic!(json!({
                "component": "product_analytics", "kind": "http_refused",
                "status": response.status().as_u16()
            })),
            Err(_) => diagnostic("send_failed"),
        }
    }
}

/// Every value is the installation id, a build or platform constant, or the
/// event's own closed vocabulary.
fn properties(id: &str, event: Event) -> serde_json::Value {
    let mut properties = json!({
        "distinct_id": id,
        "$process_person_profile": false,
        "$geoip_disable": true,
        "$ip": null,
        "app_version": crate::VERSION,
        "os": OS
    });
    for (key, value) in event.properties() {
        properties[key] = value.into();
    }
    properties
}

fn random_id() -> Result<String, &'static str> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| "random_unavailable")?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn installation_id(state_dir: &Path) -> Result<String, &'static str> {
    let path = hide_kit::layout::product_analytics_id(state_dir);
    match std::fs::read_to_string(&path) {
        Ok(id) if valid_id(&id) => Ok(id),
        Ok(_) => Err("installation_id_invalid"),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let id = random_id()?;
            hide_platform::fs::private::create_dir_all(state_dir)
                .map_err(|_| "identity_directory_failed")?;
            hide_platform::fs::atomic::write_file(
                &path,
                id.as_bytes(),
                hide_platform::fs::Access::Private,
            )
            .map_err(|_| "identity_write_failed")?;
            Ok(id)
        }
        Err(_) => Err("identity_read_failed"),
    }
}

fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

fn diagnostic(kind: &str) {
    hide_core::diagnostic!(json!({ "component": "product_analytics", "kind": kind }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    #[test]
    fn a_fixture_marker_prevents_transport_even_with_a_configured_token() {
        let folder = tempfile::tempdir().unwrap();
        let home = folder.path().join("home");
        let state = home.join(".hide/state");
        std::fs::create_dir_all(home.join(".hide")).unwrap();
        // A general fixture, without the privileged /tmp device-home marker.
        assert!(!crate::env::fixture_home(&home));
        std::fs::write(hide_kit::layout::product_analytics_disabled(&home), "").unwrap();
        let worker = Worker::start(
            &built_as("1.5.0"),
            Some(&home),
            &state,
            "phc_fixture_public_token".into(),
        )
        .unwrap();
        assert!(worker.is_none(), "a fixture must start no network worker");
        assert!(!hide_kit::layout::product_analytics_id(&state).exists());
    }

    fn built_as(version: &'static str) -> ReleaseIdentity {
        ReleaseIdentity {
            version,
            commit: Some("0123456789abcdef0123456789abcdef01234567"),
            order: 1062,
        }
    }

    // The versions are what `pr.yml`, `nightly.yml` and a release tag pass
    // to the one package recipe, which gives each of them the token.
    #[test]
    fn only_a_test_build_starts_no_transport_with_a_configured_token() {
        for (version, sends) in [
            ("0.0.0-ci.14752", false),
            ("0.0.0-nightly.207", false),
            ("1.5.0-rc.1", true),
            ("1.5.0", true),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let state = folder.path().join(".hide/state");
            let worker = Worker::start(
                &built_as(version),
                Some(folder.path()),
                &state,
                "phc_fixture_public_token".into(),
            )
            .unwrap();
            assert_eq!(worker.is_some(), sends, "{version}");
            assert_eq!(
                hide_kit::layout::product_analytics_id(&state).exists(),
                sends,
                "{version}"
            );
        }
    }

    // The real transport talks to an HTTP peer held at the response boundary.
    // Opt-out must discard waiting/disabled calls while allowing the one
    // already sent to finish, without leaking provider input into its JSON.
    #[test]
    fn wire_is_personless_and_opt_out_drops_waiting_events() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/", server.local_addr().unwrap());
        let (received, bodies) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let peer = std::thread::spawn(move || {
            for _ in 0..10 {
                let (mut stream, _) = server.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let mut length = None;
                loop {
                    line.clear();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = Some(value.trim().parse::<usize>().unwrap());
                    }
                }
                let mut body = vec![0; length.unwrap()];
                reader.read_exact(&mut body).unwrap();
                received
                    .send(serde_json::from_slice::<serde_json::Value>(&body).unwrap())
                    .unwrap();
                gate.recv_timeout(Duration::from_secs(10)).unwrap();
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .unwrap();
            }
        });
        let folder = tempfile::tempdir().unwrap();
        let id = installation_id(folder.path()).unwrap();
        assert_eq!(installation_id(folder.path()).unwrap(), id);
        let worker =
            Worker::spawn(id.clone(), "phc_fixture_public_token".into(), endpoint).unwrap();
        worker.client.set_enabled(true);
        worker.client.capture(Event::MissionStarted {
            nodes: hide_core::product_analytics::MissionSize::TwoToThree,
            from: hide_core::product_analytics::MissionFrom::Other,
        });
        let first = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        use hide_core::product_analytics::{DeviceFailure, DeviceOutcome, DevicePlatform};
        let ready = Event::DeviceConnected {
            outcome: DeviceOutcome::Ready,
            platform: DevicePlatform::LinuxAarch64,
            path: None,
        };
        let failed = Event::DeviceConnected {
            outcome: DeviceOutcome::Failed(DeviceFailure::Download),
            platform: DevicePlatform::MacosAarch64,
            path: None,
        };
        worker.client.capture(ready);
        worker.client.set_enabled(false);
        worker.client.capture(failed);
        worker.client.set_enabled(true);
        worker.client.capture(Event::Connected);
        release.send(()).unwrap();
        let second = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(Event::AgentStarted {
            agent: hide_session::Agent::Antigravity,
            source: Some(hide_core::product_analytics::AgentSource::Mission),
        });
        release.send(()).unwrap();
        let third = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(ready);
        release.send(()).unwrap();
        let fourth = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(failed);
        release.send(()).unwrap();
        let fifth = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(Event::DeviceConnected {
            outcome: DeviceOutcome::Ready,
            platform: DevicePlatform::MacosX86_64,
            path: None,
        });
        release.send(()).unwrap();
        let sixth = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        use hide_core::product_analytics::{
            MissionOutcome, PhoneRoad, PracticeChapter, PracticeStage,
        };
        worker.client.capture(Event::MissionEnded {
            outcome: MissionOutcome::MergeWait,
        });
        release.send(()).unwrap();
        let ended = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(Event::Practice {
            chapter: PracticeChapter::Mission,
            stage: PracticeStage::Finished,
        });
        release.send(()).unwrap();
        let practice = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(Event::PhonePaired);
        release.send(()).unwrap();
        let phone = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        worker.client.capture(Event::Active {
            surface: hide_core::product_analytics::ActiveSurface::Phone,
            road: Some(PhoneRoad::Direct),
        });
        release.send(()).unwrap();
        let active = bodies.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(sixth["event"], "hide_device_connected");
        assert_eq!(fourth["event"], "hide_device_connected");
        assert_eq!(fifth["event"], "hide_device_connected");
        assert_eq!(first["event"], "hide_mission_started");
        assert_eq!(ended["event"], "hide_mission_ended");
        assert_eq!(practice["event"], "hide_practice");
        assert_eq!(phone["event"], "hide_phone_paired");
        assert_eq!(active["event"], "hide_active");
        assert_eq!(second["event"], "hide_connected");
        assert_eq!(third["event"], "hide_agent_started");
        assert_ne!(first["uuid"], second["uuid"]);
        assert_ne!(second["uuid"], third["uuid"]);
        let common = json!({
            "distinct_id": id, "$process_person_profile": false,
            "$geoip_disable": true, "$ip": null,
            "app_version": env!("HIDE_BUILD_VERSION"), "os": std::env::consts::OS
        });
        let mut mission = common.clone();
        mission["nodes"] = "2-3".into();
        mission["from"] = "other".into();
        assert_eq!(first["properties"], mission);
        assert_eq!(second["properties"], common);
        let mut started = common.clone();
        started["agent"] = "antigravity".into();
        started["source"] = "mission".into();
        assert_eq!(third["properties"], started);
        let mut waiting = common.clone();
        waiting["outcome"] = "merge_wait".into();
        assert_eq!(ended["properties"], waiting);
        let mut chapter = common.clone();
        chapter["chapter"] = "mission".into();
        chapter["stage"] = "finished".into();
        assert_eq!(practice["properties"], chapter);
        assert_eq!(phone["properties"], common);
        let mut used = common.clone();
        used["surface"] = "phone".into();
        used["road"] = "direct".into();
        assert_eq!(active["properties"], used);
        let mut device_ready = common.clone();
        device_ready["outcome"] = "ready".into();
        device_ready["platform"] = "linux-aarch64".into();
        assert_eq!(fourth["properties"], device_ready);
        let mut preserved = common.clone();
        preserved["outcome"] = "ready".into();
        preserved["platform"] = "macos-x86_64".into();
        assert_eq!(sixth["properties"], preserved);
        let mut device_failed = common;
        device_failed["outcome"] = "failed".into();
        device_failed["failed_step"] = "download".into();
        device_failed["failure"] = "download".into();
        device_failed["platform"] = "macos-aarch64".into();
        assert_eq!(fifth["properties"], device_failed);
        for body in [
            first, second, third, fourth, fifth, sixth, ended, practice, phone, active,
        ] {
            assert_eq!(body["api_key"], "phc_fixture_public_token");
            let mut keys: Vec<_> = body
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            assert_eq!(
                keys,
                ["api_key", "event", "properties", "timestamp", "uuid"]
            );
            assert!(valid_id(body["uuid"].as_str().unwrap()));
            body["timestamp"]
                .as_str()
                .unwrap()
                .parse::<jiff::Timestamp>()
                .unwrap();
        }
        release.send(()).unwrap();
        drop(worker);
        peer.join().unwrap();
    }
}
