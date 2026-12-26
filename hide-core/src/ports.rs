//! Which TCP ports the machine is listening on, and where each listener was
//! started from.
//!
//! This reads the system, and nothing more: deciding which pane a listener
//! belongs to is [`attributed_ports`]'s job, and it is pure, so the rule can be
//! tested without a server to point it at.
//!
//! System reads happen on the reader's own worker thread, never on the
//! session-sync coordinator thread that applies the engine's events (PRD
//! instant-pane-topology D-13), never while the runtime mutex is held and
//! never on a per-event path. Unix uses `lsof`; Windows uses the platform's
//! bounded native listener observation. [`PortsReader::read_if_due`] starts a
//! read only once a refresh window has lapsed and hands its answer back on a
//! later wake.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use hide_node_link::ports::{Listener, WebLook};
use hide_node_link::protocol::Call;

use crate::model::{
    ListeningPortSnapshot, ListeningPortsSnapshot, ServerEndpointSnapshot, WebPage,
};
use crate::node_access::{NodeLink, call_as};

/// How stale the port list may be.
///
/// This is the window R12 measures a stopped listener's disappearance against.
/// Wide enough that two `lsof` calls every window are nowhere near a per-tick
/// fork, short enough that starting a dev server shows up while the operator
/// is still looking at the pane.
const REFRESH_INTERVAL: Duration = Duration::from_secs(5);

/// The node bounds each `lsof` at ten seconds, and there are two.
const READ_TIMEOUT: Duration = Duration::from_secs(30);

/// The readings of the ports a listener that gave no sure answer waits before
/// it is asked again: at once, then twice as long each time, so a dev server
/// that builds its first page for two minutes is still found and one that
/// never says is asked six times.
const LOOK_AGAIN: [u32; 5] = [1, 2, 4, 8, 16];

pub struct PortsReader {
    inner: crate::reader::BackgroundRead<(), ListeningPortsSnapshot>,
    looks: crate::reader::BackgroundRead<LookAsk, Vec<(Listener, WebLook)>>,
    /// The last ask, which stays the reader's request until the next one.
    asked: LookAsk,
    /// The last reading, which an answer of a look is laid over.
    last: Option<ListeningPortsSnapshot>,
    known: HashMap<ListeningPortSnapshot, Known>,
}

/// One round of looks: its turn, since the same listeners are asked again,
/// and whom it asks.
#[derive(Clone, Debug, Default, PartialEq)]
struct LookAsk {
    turn: u64,
    listeners: Vec<Listener>,
}

/// What Hide knows of one listener for as long as it listens. Its answer is
/// asked for once: a server is not asked every few seconds what it is.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    said: Option<WebLook>,
    asks: u32,
    /// The readings still to pass before it is asked again.
    wait: u32,
    /// A look at it is under way.
    asking: bool,
}

impl Known {
    fn due(&self) -> bool {
        self.said.is_none()
            && !self.asking
            && self.wait == 0
            && (self.asks as usize) <= LOOK_AGAIN.len()
    }

    fn heard(&mut self, look: WebLook) {
        self.asking = false;
        if look == WebLook::Unsure {
            self.wait = LOOK_AGAIN
                .get(self.asks as usize - 1)
                .copied()
                .unwrap_or_default();
        } else {
            self.said = Some(look);
        }
    }

    fn page(&self) -> Option<WebPage> {
        match self.said? {
            WebLook::Http => Some(WebPage::Http),
            WebLook::Https => Some(WebPage::Https),
            WebLook::Other | WebLook::Unsure => None,
        }
    }
}

fn listener_of(entry: &ListeningPortSnapshot) -> Listener {
    Listener {
        host: entry.host.clone(),
        port: entry.port,
    }
}

impl PortsReader {
    /// Reads the listeners of `node`'s machine.
    pub fn new(node: Arc<dyn NodeLink>) -> Self {
        let looks = Arc::clone(&node);
        // The refresh window starts when a sample is complete, so a slow
        // system read cannot make the next wake look due at once.
        Self {
            inner: crate::reader::BackgroundRead::new(
                REFRESH_INTERVAL,
                Duration::ZERO,
                move |_: &()| read_now(node.as_ref()),
            ),
            looks: crate::reader::BackgroundRead::on_change(
                Duration::ZERO,
                move |ask: &LookAsk| look_now(looks.as_ref(), &ask.listeners),
            ),
            asked: LookAsk::default(),
            last: None,
            known: HashMap::new(),
        }
    }

    /// The machine's listeners when a reading of them, or a look at whether
    /// one is a web page, came in. `folders` names the machine's project
    /// folders, asked for only with a new reading: a listener started in none
    /// of them is never looked at.
    pub fn read_if_due(
        &mut self,
        folders: impl FnOnce() -> Vec<String>,
    ) -> Option<ListeningPortsSnapshot> {
        let mut moved = false;
        if let Some(read) = self.inner.poll(()) {
            self.take_reading(read, &folders());
            moved = true;
        }
        // The first look is asked for by its first turn; until then nothing
        // is asked, and an idle machine costs no thread.
        if self.asked.turn > 0
            && let Some(heard) = self.looks.poll(self.asked.clone())
        {
            moved |= self.take_looks(&heard);
        }
        moved.then(|| self.answer()).flatten()
    }

    fn take_reading(&mut self, read: ListeningPortsSnapshot, folders: &[String]) {
        // A machine that could not be read said nothing of its listeners, so
        // what is known of them stays.
        if read.unavailable_reason.is_none() {
            self.known
                .retain(|listener, _| read.entries.contains(listener));
            for entry in read.entries.iter().filter(|entry| {
                folders
                    .iter()
                    .any(|folder| Path::new(&entry.cwd).starts_with(folder))
            }) {
                let known = self.known.entry(entry.clone()).or_default();
                known.wait = known.wait.saturating_sub(1);
            }
            self.ask_looks();
        }
        self.last = Some(read);
    }

    fn ask_looks(&mut self) {
        if self.looks.busy() {
            return;
        }
        let mut listeners = Vec::new();
        for (entry, known) in self.known.iter_mut().filter(|(_, known)| known.due()) {
            if listeners.len() == hide_node_link::ports::WEB_LOOK_LIMIT {
                break;
            }
            known.asks += 1;
            known.asking = true;
            listeners.push(listener_of(entry));
        }
        if !listeners.is_empty() {
            listeners.sort();
            listeners.dedup();
            self.asked = LookAsk {
                turn: self.asked.turn + 1,
                listeners,
            };
        }
    }

    /// Whether a listener turned out to be a web page.
    fn take_looks(&mut self, heard: &[(Listener, WebLook)]) -> bool {
        let mut found = false;
        for (entry, known) in &mut self.known {
            let listener = listener_of(entry);
            if known.asking
                && let Some((_, look)) = heard.iter().find(|(asked, _)| *asked == listener)
            {
                known.heard(*look);
                found |= known.page().is_some();
            }
        }
        found
    }

    fn answer(&self) -> Option<ListeningPortsSnapshot> {
        let mut read = self.last.clone()?;
        for entry in &mut read.entries {
            entry.web = self.known.get(entry).and_then(Known::page);
        }
        Some(read)
    }
}

/// What answers at each of `listeners`. A node that cannot be asked, or
/// that answers another number of them, said nothing sure of any.
fn look_now(node: &dyn NodeLink, listeners: &[Listener]) -> Vec<(Listener, WebLook)> {
    let call = Call::WebServers {
        listeners: listeners.to_vec(),
    };
    let looks = call_as::<Vec<WebLook>>(node, call, READ_TIMEOUT)
        .ok()
        .filter(|looks| looks.len() == listeners.len())
        .unwrap_or_else(|| vec![WebLook::Unsure; listeners.len()]);
    listeners.iter().cloned().zip(looks).collect()
}

/// The listeners of `node`'s machine right now, for a decision that cannot
/// use the last sample. Waits on the node, so only a worker thread may call
/// it. A node that cannot be asked is an unavailable read.
pub(crate) fn read_now(node: &dyn NodeLink) -> ListeningPortsSnapshot {
    match call_as::<hide_node_link::ports::ListeningPorts>(node, Call::ListeningPorts, READ_TIMEOUT)
    {
        Ok(read) => ListeningPortsSnapshot {
            entries: read
                .entries
                .into_iter()
                .map(|entry| ListeningPortSnapshot {
                    host: entry.host,
                    port: entry.port,
                    cwd: entry.cwd,
                    web: None,
                })
                .collect(),
            unavailable_reason: read.unavailable_reason,
        },
        Err(error) => ListeningPortsSnapshot {
            entries: Vec::new(),
            unavailable_reason: Some(error.to_string()),
        },
    }
}

/// The ports a pane is answerable for: those whose listener was started at or
/// below the pane's own working directory.
///
/// Comparing whole path components is what keeps `/srv/app` from claiming a
/// listener started in `/srv/app-staging`.
pub fn attributed_ports(pane_cwd: &str, listeners: &[ListeningPortSnapshot]) -> Vec<u16> {
    let pane_cwd = pane_cwd.trim();
    if pane_cwd.is_empty() {
        return Vec::new();
    }
    let pane_path = Path::new(pane_cwd);
    let mut ports: Vec<u16> = listeners
        .iter()
        .filter(|listener| Path::new(listener.cwd.as_str()).starts_with(pane_path))
        .map(|listener| listener.port)
        .collect();
    ports.sort_unstable();
    ports.dedup();
    ports
}

/// Reuses the same cwd attribution, retaining each observed address.
pub fn attributed_servers(
    pane_cwd: &str,
    listeners: &[ListeningPortSnapshot],
) -> Vec<ServerEndpointSnapshot> {
    if pane_cwd.trim().is_empty() {
        return Vec::new();
    }
    let mut servers: Vec<_> = listeners
        .iter()
        .filter(|listener| Path::new(&listener.cwd).starts_with(Path::new(pane_cwd)))
        .map(|listener| ServerEndpointSnapshot {
            host: listener.host.clone(),
            port: listener.port,
        })
        .collect();
    servers.sort();
    servers.dedup();
    servers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listener(port: u16, cwd: &str) -> ListeningPortSnapshot {
        ListeningPortSnapshot {
            host: "127.0.0.1".into(),
            port,
            cwd: cwd.to_owned(),
            web: None,
        }
    }

    #[test]
    fn a_pane_claims_listeners_started_at_or_below_its_own_directory() {
        let listeners = [
            listener(5173, "/srv/app"),
            listener(8080, "/srv/app/api"),
            listener(9000, "/srv/other"),
        ];
        assert_eq!(attributed_ports("/srv/app", &listeners), vec![5173, 8080]);
        assert_eq!(attributed_ports("/srv/app/api", &listeners), vec![8080]);
    }

    #[test]
    fn a_sibling_directory_with_a_shared_prefix_is_not_below_the_pane() {
        // `/srv/app-staging` starts with the text `/srv/app` and is not inside
        // it, which is the whole reason attribution compares path components.
        let listeners = [listener(5173, "/srv/app-staging")];
        assert!(attributed_ports("/srv/app", &listeners).is_empty());
    }

    #[test]
    fn a_pane_with_no_working_directory_claims_nothing() {
        assert!(attributed_ports("   ", &[listener(5173, "/srv/app")]).is_empty());
    }

    /// A real native listener checks the platform boundary, not invented field
    /// output that could agree with a wrong parser or foreign-memory layout.
    #[test]
    fn a_real_listener_is_found_and_attributed_to_the_directory_it_runs_in() {
        let listener =
            std::net::TcpListener::bind("127.0.0.1:0").expect("a loopback port is bindable");
        let port = listener
            .local_addr()
            .expect("the bound address is readable")
            .port();
        let cwd = std::env::current_dir().expect("the test process has a working directory");

        let read = settled(&mut PortsReader::new(Arc::new(
            hide_node::Local::of_process(),
        )));

        assert_eq!(
            read.unavailable_reason, None,
            "listener observation should be readable here"
        );
        let found = read
            .entries
            .iter()
            .find(|entry| entry.port == port)
            .expect("the listener this test just opened should be reported");
        assert_eq!(Path::new(found.cwd.as_str()), cwd.as_path());
        assert!(
            attributed_ports(&cwd.to_string_lossy(), &read.entries).contains(&port),
            "a listener in the pane's own directory is attributed to it"
        );

        drop(listener);
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_listener_child() {
        use std::io::{Read, Write};
        if std::env::var_os("HIDE_TEST_CLEANUP_LISTENER").is_none() {
            return;
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        println!(
            "READY {}\t{}",
            listener.local_addr().unwrap(),
            std::env::current_dir().unwrap().to_str().unwrap()
        );
        std::io::stdout().flush().unwrap();
        let _ = std::io::stdin().read_exact(&mut [0]);
        drop(listener);
    }

    #[cfg(windows)]
    struct CleanupListener {
        child: Option<hide_platform::process::OwnedChild>,
        output: Option<std::thread::JoinHandle<()>>,
    }

    #[cfg(windows)]
    impl Drop for CleanupListener {
        fn drop(&mut self) {
            drop(self.child.take());
            if let Some(output) = self.output.take() {
                let joined = output.join();
                if !std::thread::panicking() {
                    joined.unwrap();
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn cleanup_keeps_a_checkout_in_use_when_a_listener_starts_through_another_spelling() {
        use crate::worktree_cleanup::{CheckoutFacts, read_in_use};
        use hide_platform::fs::{identity, link};
        use std::io::{BufRead, BufReader};
        use std::path::PathBuf;
        use std::process::{Command, Stdio};

        let root = tempfile::tempdir().unwrap();
        let checkout = root.path().join("Checkout");
        let cwd = checkout.join("native listener 한글");
        std::fs::create_dir_all(&cwd).unwrap();
        let canonical_checkout = identity::canonical(&checkout).unwrap();
        let canonical_cwd = identity::canonical(&cwd).unwrap();
        let alias = root.path().join("ListenerAlias");
        link::create_link(&checkout, &alias).unwrap();
        let mut spellings = vec![
            alias.join("native listener 한글"),
            PathBuf::from(format!(r"\\?\{}", alias.display())).join("native listener 한글"),
        ];
        // Case sensitivity belongs to this folder, not to the OS. Junction
        // and verbatim cases always run; alternate case applies where it is
        // another spelling of the same existing directory.
        if !identity::case_sensitive(root.path()).unwrap() {
            spellings.push(root.path().join("listeneralias/native listener 한글"));
        }
        let facts = [CheckoutFacts {
            path: checkout.clone(),
            ..Default::default()
        }];
        for spelling in spellings {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "ports::tests::cleanup_listener_child",
                    "--nocapture",
                    "--test-threads=1",
                ])
                .env("HIDE_TEST_CLEANUP_LISTENER", "1")
                .current_dir(&spelling)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::inherit());
            let mut child = hide_platform::process::OwnedChild::spawn(&mut command).unwrap();
            let stdout = child.take_stdout().unwrap();
            let (ready, heard) = std::sync::mpsc::channel();
            let output = std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let line = line.unwrap();
                    if let Some((_, value)) = line.split_once("READY ") {
                        let (endpoint, cwd) = value.split_once('\t').unwrap();
                        let endpoint: std::net::SocketAddr = endpoint.parse().unwrap();
                        let _ = ready.send((endpoint, PathBuf::from(cwd)));
                    }
                }
            });
            let fixture = CleanupListener {
                child: Some(child),
                output: Some(output),
            };
            let (endpoint, observed_by_child) = heard
                .recv_timeout(Duration::from_secs(10))
                .expect("the owned listener announced its socket and actual cwd");
            assert!(identity::same_file(&observed_by_child, &canonical_cwd).unwrap());
            assert!(
                !observed_by_child.starts_with(&canonical_checkout),
                "the fixture must exercise the spelling that previously escaped cleanup"
            );
            drop(std::net::TcpStream::connect_timeout(&endpoint, Duration::from_secs(2)).unwrap());
            // Review and the fresh destructive-action recheck both consume
            // the real reader, not a handcrafted listening-port snapshot.
            for _ in 0..2 {
                let node = hide_node::Local::of_process();
                let sample = read_now(&node);
                assert_eq!(sample.unavailable_reason, None);
                let found = sample
                    .entries
                    .iter()
                    .find(|entry| entry.port == endpoint.port())
                    .unwrap();
                assert_eq!(Path::new(&found.cwd), canonical_cwd);
                let in_use = read_in_use(&node, &facts, Ok(sample.entries), |_| {
                    panic!("a checkout with no terminal panes has no process query")
                })
                .unwrap();
                let exclusion = in_use
                    .get(&checkout)
                    .expect("cleanup must exclude the live listener's checkout");
                assert_eq!(exclusion.code, crate::worktree_cleanup::InUseCode::Port);
                assert_eq!(exclusion.port, Some(endpoint.port()));
            }
            drop(fixture);
        }
        link::remove_link(&alias).unwrap();
    }

    /// The first answer: the first call starts the worker, which is joined
    /// before the answer is collected.
    fn settled(reader: &mut PortsReader) -> ListeningPortsSnapshot {
        assert!(
            reader.read_if_due(Vec::new).is_none(),
            "a read is never inline"
        );
        reader.inner.join_pending();
        reader
            .read_if_due(Vec::new)
            .expect("the finished read is handed back")
    }

    #[test]
    fn the_first_read_is_due_and_the_next_one_inside_the_window_is_not() {
        let mut reader = PortsReader::new(Arc::new(hide_node::Local::of_process()));
        settled(&mut reader);
        assert!(reader.read_if_due(Vec::new).is_none());
    }

    /// A machine whose listeners are `entries` and where `says` answers each
    /// look, counting the looks asked.
    struct Machine {
        entries: std::sync::Mutex<Vec<(u16, &'static str)>>,
        says: std::sync::Mutex<Vec<WebLook>>,
        looks: std::sync::Mutex<Vec<u16>>,
    }

    impl NodeLink for Machine {
        fn call(
            &self,
            call: Call,
            _timeout: Duration,
        ) -> Result<hide_node_link::LinkAnswer, hide_node_link::LinkError> {
            Ok(hide_node_link::LinkAnswer::Parsed(match call {
                Call::ListeningPorts => serde_json::json!({
                    "entries": self.entries.lock().unwrap().iter().map(|(port, cwd)| {
                        serde_json::json!({"host": "127.0.0.1", "port": port, "cwd": cwd})
                    }).collect::<Vec<_>>(),
                    "unavailable_reason": null,
                }),
                Call::WebServers { listeners } => {
                    let mut looks = self.looks.lock().unwrap();
                    looks.extend(listeners.iter().map(|listener| listener.port));
                    let look = self.says.lock().unwrap().remove(0);
                    serde_json::to_value(vec![look; listeners.len()]).unwrap()
                }
                other => panic!("not asked here: {other:?}"),
            }))
        }
    }

    /// One reading of the ports taken in, with whatever look it starts.
    fn read(reader: &mut PortsReader) -> Option<ListeningPortsSnapshot> {
        reader.inner.set_interval(Duration::ZERO);
        reader.read_if_due(|| vec!["/repo".into()]);
        reader.inner.join_pending();
        let mut answer = reader.read_if_due(|| vec!["/repo".into()]);
        reader.looks.join_pending();
        if let Some(heard) = reader.looks.poll(reader.asked.clone())
            && reader.take_looks(&heard)
        {
            answer = reader.answer();
        }
        answer
    }

    fn pages(read: Option<ListeningPortsSnapshot>) -> Vec<(u16, WebPage)> {
        read.into_iter()
            .flat_map(|read| read.entries)
            .filter_map(|entry| Some((entry.port, entry.web?)))
            .collect()
    }

    #[test]
    fn a_server_still_starting_is_asked_again_and_a_sure_answer_is_kept_while_it_listens() {
        let machine = Arc::new(Machine {
            entries: vec![(3000, "/repo/web"), (5432, "/elsewhere")].into(),
            says: vec![
                WebLook::Unsure,
                WebLook::Unsure,
                WebLook::Http,
                WebLook::Other,
            ]
            .into(),
            looks: Default::default(),
        });
        let mut reader = PortsReader::new(Arc::clone(&machine) as Arc<dyn NodeLink>);
        let mut found = Vec::new();
        for _ in 0..12 {
            found = pages(read(&mut reader));
        }
        assert_eq!(found, [(3000, WebPage::Http)]);
        assert_eq!(
            *machine.looks.lock().unwrap(),
            [3000; 3],
            "asked until it said, and nothing outside a project is asked"
        );
        // Another program takes the port after it stopped.
        // Each reading is handed over by the one after it.
        machine.entries.lock().unwrap().clear();
        read(&mut reader);
        assert!(pages(read(&mut reader)).is_empty());
        machine.entries.lock().unwrap().push((3000, "/repo/web"));
        read(&mut reader);
        assert!(pages(read(&mut reader)).is_empty());
        assert_eq!(machine.looks.lock().unwrap().len(), 4);
    }

    #[test]
    fn a_listener_that_never_says_is_asked_a_few_times_and_let_be() {
        let machine = Arc::new(Machine {
            entries: vec![(6379, "/repo")].into(),
            says: vec![WebLook::Unsure; 20].into(),
            looks: Default::default(),
        });
        let mut reader = PortsReader::new(Arc::clone(&machine) as Arc<dyn NodeLink>);
        for _ in 0..80 {
            assert!(pages(read(&mut reader)).is_empty());
        }
        assert_eq!(machine.looks.lock().unwrap().len(), LOOK_AGAIN.len() + 1);
    }
}
