//! A device of the core's own engine (PRD engine-bundle-3-core-owns D-22,
//! B35) over the system `ssh` and a real `sshd`: its node gets the pane
//! holder and no Herdr, starts a pane by the node link's pane requests, and
//! a pane whose node ended with its link runs on under its holder, so the
//! next link's node finds it with the same process. A caller in one of its
//! panes is proved by that pane's holder record, as a caller in a Herdr
//! pane was by its Herdr (D-9), so `hide` works there with no Herdr.
#![cfg(unix)]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use hide_node_link::NodeLink;
use hide_node_link::device::{
    DeviceConnector, DialedTransport, HOST_CONSENT_CONTRACT, HostConsent,
};
use hide_node_link::holders::{HolderProof, HolderStart, PaneHolders};
use hide_node_link::link_panes::LinkPanes;
use hide_node_link::panes::{NodeEvent, ProofAnswer};
use hide_node_link::protocol::Call;

use super::support::remote_delivery::{Environment, wait_for};
use super::support::shipped;
use super::support::sshd::Sshd;

const PANE: &str = "own-device-pane";
/// The pane whose program asks the node's pane socket for a credential.
const ASKER: &str = "own-device-asker";
/// The credential this test answers a proof with, as the core would.
const TOKEN: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

/// The link's pane events, answered as the core answers a proved caller.
#[derive(Default)]
struct Events {
    heard: std::sync::Mutex<Vec<NodeEvent>>,
}

impl hide_node::ssh::PaneEvents for Events {
    fn event(&self, _node: &str, link: &hide_node::ssh::RemoteHost, event: NodeEvent) {
        if let NodeEvent::PaneProof { request, .. } = &event {
            let (link, request) = (link.clone(), *request);
            // The link's reader delivers this; it must never wait on the link.
            std::thread::spawn(move || {
                let answer = ProofAnswer::Issued {
                    token: TOKEN.to_owned(),
                    issued_new: true,
                };
                if let Err(error) = link.call(
                    Call::PaneProofAnswer { request, answer },
                    Duration::from_secs(20),
                ) {
                    eprintln!("the proof answer did not reach the node: {error}");
                }
            });
        }
        self.heard.lock().unwrap().push(event);
    }

    fn closed(&self, _node: &str, _link: &hide_node::ssh::RemoteHost) {}
}

/// The screen side of the device's terminals, which this test does not draw.
struct Unseen;
impl hide_node::terminal::device::DeviceSink for Unseen {
    fn output(&self, _: &str, _: &str, _: &[u8], _: bool) {}
    fn clipboard(&self, _: &str, _: &str, _: &[u8]) {}
    fn report(&self, _: &str, _: hide_node_link::terminal::TerminalReport) {}
    fn keys_refused(&self, _: &str, _: hide_node::terminal::device::KeyRefusal) {}
}

/// One device account behind a loopback `sshd`, whose pane this test
/// started and ends on every path by its recorded program.
struct Device {
    /// Holds the account's folders until the fixture ends.
    _root: tempfile::TempDir,
    environment: Environment,
    ssh: Option<Sshd>,
    transport: Option<Arc<dyn DialedTransport>>,
    started: Vec<HolderProof>,
    state: PathBuf,
    events: Arc<Events>,
}

impl Drop for Device {
    fn drop(&mut self) {
        self.transport.take();
        // The holder outlives every node by design; the pane this test
        // started is ended by its program's session, recorded by pid and
        // start time, and its holder ends with it.
        for proof in self.started.drain(..) {
            match hide_platform::process::Session::left_by(proof.program, proof.started)
                .and_then(|mut session| session.end(Duration::from_secs(10)))
            {
                Ok(hide_platform::process::SessionEnd::Ended) => {}
                other => eprintln!("the device pane did not end: {other:?}"),
            }
        }
        if let Some(ssh) = self.ssh.as_mut()
            && let Err(error) = ssh.stop()
        {
            eprintln!("own device fixture cleanup failed: {error:#}");
        }
    }
}

impl Device {
    fn start() -> Result<Self> {
        let holder = PathBuf::from(
            std::env::var_os("HIDE_TEST_HOLDER_BIN")
                .context("set HIDE_TEST_HOLDER_BIN to the built hide-holder")?,
        );
        // A holder's socket path is limited to about a hundred bytes.
        let root = tempfile::Builder::new().prefix("hdo-").tempdir_in("/tmp")?;
        // The node binds its pane socket under its state folder, which must
        // stay short enough for a Unix socket path.
        let state = root.path().join("d");
        let environment = Environment::new(&root.path().join("r"), Some(&state))?;
        let packages = root.path().join("packages");
        std::fs::create_dir(&packages)?;
        shipped::place(
            std::path::Path::new(env!("CARGO_BIN_EXE_hided")),
            &packages.join("hided"),
            &environment,
        )?;
        shipped::place(&holder, &packages.join("hide-holder"), &environment)?;
        let local = root.path().join("local");
        std::fs::create_dir_all(local.join(".ssh"))?;
        let ssh = Sshd::start(&root.path().join("sshd"), &environment.values())?;
        std::fs::write(local.join(".ssh/config"), ssh.client_config("own-device"))?;
        let events = Arc::new(Events::default());
        let slot: hide_node::ssh::PaneEventsSlot = Arc::default();
        let _ = slot.set(Arc::clone(&events) as Arc<dyn hide_node::ssh::PaneEvents>);
        let transport = hide_node::ssh::Connector::new(Some(packages), hided::cli::RELEASE)
            .with_askpass_program(PathBuf::from(env!("CARGO_BIN_EXE_hide")))
            .with_terminals(Arc::new(Unseen))
            .with_pane_events(slot)
            .transport(&local, "own-device", "own-device")
            .map_err(|reason| anyhow::anyhow!("{reason}"))?;
        Ok(Self {
            _root: root,
            environment,
            ssh: Some(ssh),
            transport: Some(transport),
            started: Vec::new(),
            state,
            events,
        })
    }

    fn connect(&self) -> Result<hide_node_link::device::Established> {
        self.transport
            .as_ref()
            .context("the device's transport")?
            .establish(
                &HostConsent {
                    contract: HOST_CONSENT_CONTRACT,
                    helper_root: "~/.hide/host-helper".to_owned(),
                    cli_dir: Some("~/.local/bin".to_owned()),
                    granted_at_unix_ms: 1,
                    identity: None,
                },
                &[],
                hide_node_link::device::Attempt::unattended(
                    hide_node_link::device::Wake::Allowed,
                    Box::new(|_| {}),
                ),
            )
            .map_err(|error| anyhow::anyhow!("{error}"))
    }

    /// Every file the device's account holds whose name is Herdr's.
    fn herdr_files(&self) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        let mut folders = vec![self.environment.home.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder)? {
                let entry = entry?;
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    folders.push(entry.path());
                } else if entry.file_name().to_string_lossy().starts_with("herdr") {
                    found.push(entry.path());
                }
            }
        }
        Ok(found)
    }

    fn panes(link: &Arc<dyn NodeLink>) -> LinkPanes {
        LinkPanes::new(
            Arc::clone(link),
            Arc::new(|record| eprintln!("device pane record: {record}")),
        )
    }

    /// Starts `line` in `pane` as the core's own engine does: a number, the
    /// pane's reservation, its start, then the number retired.
    fn start_pane(&mut self, panes: &LinkPanes, pane: &str, line: String) -> Result<HolderProof> {
        let start = HolderStart {
            pane: pane.to_owned(),
            program: Some(vec!["/bin/sh".to_owned(), "-c".to_owned(), line]),
            cwd: hide_platform::path::to_wire(&self.environment.home.join("project"))?,
            env: Vec::new(),
            rows: 24,
            cols: 120,
            notice: None,
        };
        let request = panes
            .request()
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        panes
            .reserve(&start, None, request)
            .and_then(|reserved| panes.start_reserved(&start, reserved, request))
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        panes
            .retire(request)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        let proof = panes
            .proof(pane)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        self.started.push(proof);
        Ok(proof)
    }

    /// The socket the node takes its panes' requests on.
    fn pane_socket(&self) -> Result<PathBuf> {
        let mut bridges = std::fs::read_dir(self.state.join("workspace-bridges"))?
            .map(|entry| Ok(entry?.path().join("bootstrap.sock")))
            .filter(|socket: &Result<PathBuf>| socket.as_ref().is_ok_and(|socket| socket.exists()))
            .collect::<Result<Vec<_>>>()?;
        match bridges.pop() {
            Some(socket) if bridges.is_empty() => Ok(socket),
            found => anyhow::bail!("the node's pane sockets: {found:?} {bridges:?}"),
        }
    }

    fn screen(panes: &LinkPanes, pane: &str) -> Result<String> {
        Ok(panes
            .read(pane, 40)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?
            .0)
    }
}

#[test]
#[ignore = "real candidate node and pane holder over loopback SSH; set HIDE_TEST_HOLDER_BIN"]
fn a_device_of_the_own_engine_runs_no_herdr_and_its_pane_outlives_the_node() -> Result<()> {
    let mut device = Device::start()?;
    let first = device.connect()?;
    ensure!(
        first.node.terminals.is_ok(),
        "the device's terminals did not start on its holders: {:?}",
        first.node.terminals.as_ref().err()
    );
    let link = Arc::clone(&first.node.host);
    let panes = Device::panes(&link);
    let recovery = panes
        .recovered(Duration::from_secs(10))
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    ensure!(
        recovery.present.is_empty(),
        "a fresh device found panes: {recovery:?}"
    );
    let proof = device.start_pane(
        &panes,
        PANE,
        "printf 'own_%s\\n' device; exec sleep 600".to_owned(),
    )?;

    // A caller in a pane is proved by the pane's holder record: the node
    // checks the caller descends from the program the record names and
    // sends that identity up the link.
    let socket = device.pane_socket()?;
    // The asker asks once, and a pane's record says it runs only after its
    // program started: a program that asks at once is refused as a pane the
    // node does not know yet (hide-holder `Holder::start`). So the program
    // waits for the test, which releases it once the node answers that the
    // pane runs (`start` returns the node's proof of it).
    let gate = device.environment.home.join("asker-may-ask");
    let ask = format!(
        "while [ ! -e '{}' ]; do sleep 0.05; done; python3 -c 'import json,socket,sys; s=socket.socket(socket.AF_UNIX); s.connect(sys.argv[1]); s.sendall((json.dumps({{\"pane_id\": sys.argv[2], \"nonce\": \"a\"*32, \"one_shot\": False}})+chr(10)).encode()); print(\"answer\", json.loads(s.makefile().readline()).get(\"ok\"))' {} {ASKER}; exec sleep 600",
        gate.display(),
        socket.display()
    );
    let asker = device.start_pane(&panes, ASKER, ask)?;
    std::fs::write(&gate, "")?;
    wait_for("the asker's credential", || {
        Ok(Device::screen(&panes, ASKER)?
            .contains("answer True")
            .then_some(()))
    })
    .with_context(|| format!("the asker's screen: {:?}", Device::screen(&panes, ASKER)))?;
    let heard = device.events.heard.lock().unwrap().clone();
    ensure!(
        matches!(
            &heard[..],
            [NodeEvent::PaneProof { pane_id, identity, .. }]
                if pane_id == ASKER
                    && identity.terminal_id == ASKER
                    && u32::try_from(identity.shell_pid).ok() == Some(asker.program)
                    && identity.shell_started == asker.started
        ),
        "the proof did not name the asker's holder record {asker:?}: {heard:?}"
    );
    panes
        .terminate(ASKER)
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    device.started.retain(|proof| proof != &asker);
    wait_for("the pane's first output", || {
        Ok(Device::screen(&panes, PANE)?
            .contains("own_device")
            .then_some(()))
    })?;
    let herdr = device.herdr_files()?;
    ensure!(herdr.is_empty(), "the device got Herdr: {herdr:?}");

    // The node ends with its link, as when the device's network drops or
    // the core restarts; the holder keeps the pane's process.
    drop(panes);
    link.close("the node restarts");
    drop(link);
    drop(first);
    wait_for("the device's node exit", || {
        Ok((device.ssh.as_ref().unwrap().open() == 0).then_some(()))
    })?;
    ensure!(
        hide_platform::process::is_alive(proof.program),
        "the pane's program ended with its node"
    );

    let second = device.connect()?;
    let link = Arc::clone(&second.node.host);
    let panes = Device::panes(&link);
    let recovery = panes
        .recovered(Duration::from_secs(10))
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    ensure!(
        recovery.present == [PANE.to_owned()],
        "the new node did not find the pane: {recovery:?}"
    );
    let again = panes
        .proof(PANE)
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    ensure!(
        again == proof,
        "the pane's process changed: {proof:?} then {again:?}"
    );
    ensure!(Device::screen(&panes, PANE)?.contains("own_device"));

    panes
        .terminate(PANE)
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    wait_for("the pane's program end", || {
        Ok((!hide_platform::process::is_alive(proof.program)).then_some(()))
    })?;
    device.started.clear();
    let herdr = device.herdr_files()?;
    ensure!(herdr.is_empty(), "the device got Herdr: {herdr:?}");
    drop(panes);
    link.close("test ended");
    Ok(())
}

/// An agent whose conversations all run in one background process of its
/// account, played by Python: `client` stands in front of a pane, says which
/// conversation the pane shows and stays; `server` stands for that process,
/// in no pane, and asks what each line it is given names, a pane and a
/// conversation, from a program under it.
const AGENT: &str = r#"
import json, secrets, socket, subprocess, sys, time

def ask(pane, conversation):
    s = socket.socket(socket.AF_UNIX)
    s.connect(sys.argv[1])
    said = {"pane_id": pane, "session": conversation, "nonce": secrets.token_hex(16), "one_shot": True}
    s.sendall((json.dumps(said) + "\n").encode())
    return bool(json.loads(s.makefile().readline()).get("ok"))

def client():
    ask(sys.argv[2], sys.argv[3])
    time.sleep(600)

def server():
    for line in sys.stdin:
        words = line.rstrip("\n").split(" ")
        asked = subprocess.run([sys.executable, __file__, sys.argv[1], *words], stdout=subprocess.PIPE, check=True)
        print(asked.stdout.decode().strip(), flush=True)

if __name__ == "__main__" and len(sys.argv) == 4 and sys.argv[0] == __file__:
    print(ask(sys.argv[2], sys.argv[3]))
"#;

/// A caller from an agent's shared process on a device speaks for the
/// device's pane that shows its conversation, by the device's own word, and
/// for no other, whichever pane it names (ADR 0009).
#[test]
#[ignore = "real candidate node and pane holder over loopback SSH; set HIDE_TEST_HOLDER_BIN"]
fn a_caller_from_an_agents_shared_process_is_the_device_pane_that_shows_its_conversation()
-> Result<()> {
    use std::io::{BufRead, Write};
    let mut device = Device::start()?;
    let first = device.connect()?;
    let link = Arc::clone(&first.node.host);
    let panes = Device::panes(&link);
    // A link starts panes only once it knows which ones the device still has.
    panes
        .recovered(Duration::from_secs(10))
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    let shared = hide_agent_adapter::AgentId::Hermes
        .adapter()
        .definition
        .shared
        .context("the agent's shared process")?;
    let module = shared.module.context("the agent's module")?;
    let agent = device.environment.home.join("agent.py");
    std::fs::write(&agent, AGENT)?;
    // Code handed to `-c` that names the agent's module, as its own launcher
    // hands it, by which Hide knows both programs.
    let code = |role: &str| {
        let agent = agent.display();
        format!(
            "import runpy; runpy.run_path(\"{agent}\", {{\"__file__\": \"{agent}\"}})[\"{role}\"]() # {module}"
        )
    };
    let socket = device.pane_socket()?;
    // By its own path: a pane's shell may find another by that name.
    let python = std::process::Command::new("python3")
        .args(["-c", "import sys; print(sys.executable)"])
        .output()?;
    let python = String::from_utf8(python.stdout)?.trim().to_owned();
    let client = |pane: &str, conversation: &str| {
        let (code, socket) = (code("client"), socket.display());
        format!("set -m; '{python}' -c '{code}' '{socket}' {pane} {conversation}; :")
    };
    let shows = device.start_pane(&panes, PANE, client(PANE, "one"))?;
    device.start_pane(&panes, ASKER, client(ASKER, "three"))?;
    // What the node judged of each caller; that a credential ended is no word.
    let judged = || -> Vec<NodeEvent> {
        let heard = device.events.heard.lock().unwrap();
        let judged = heard.iter().filter(|event| {
            matches!(
                event,
                NodeEvent::PaneProof { .. } | NodeEvent::Refused { .. }
            )
        });
        judged.cloned().collect()
    };
    wait_for("each client's word", || {
        Ok((judged().len() == 2).then_some(()))
    })
    .with_context(|| {
        let screen = Device::screen(&panes, PANE);
        format!("{:?}, the client's screen: {screen:?}", judged())
    })?;

    let mut server = std::process::Command::new(&python)
        .args(["-c", &code("server")])
        .arg(&socket)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    let holder = hide_agent_adapter::AgentId::Hermes
        .adapter()
        .place_in(
            &device.environment.home,
            hide_agent_adapter::AccountPath::State,
        )
        .join(shared.process);
    std::fs::create_dir_all(holder.parent().context("a folder")?)?;
    std::fs::write(
        holder,
        serde_json::json!({ "pid": server.id() }).to_string(),
    )?;
    let mut asks = server.stdin.take().context("the shared process's input")?;
    let mut answers = std::io::BufReader::new(server.stdout.take().context("its output")?).lines();
    let mut ask = |line: &str| -> Result<bool> {
        writeln!(asks, "{line}")?;
        Ok(answers.next().context("no answer")?? == "True")
    };
    let own = ask(&format!("{ASKER} one"));
    let unshown = ask(&format!("{ASKER} two"));
    let unnamed = ask(&format!("{PANE} "));
    drop(asks);
    server.wait()?;
    ensure!(own?, "the pane that shows the conversation was refused");
    ensure!(!unshown?, "a conversation no pane shows was given one");
    ensure!(!unnamed?, "a caller in no pane was given the one it names");
    let heard = judged();
    ensure!(
        matches!(
            &heard[2..],
            [
                NodeEvent::PaneProof { pane_id, identity, .. },
                NodeEvent::Refused { reason: unshown, .. },
                NodeEvent::Refused { reason: unnamed, .. },
            ]
                if pane_id == PANE
                    && [unshown, unnamed].iter().all(|reason| *reason == "caller_not_in_pane")
                    && u32::try_from(identity.shell_pid).ok() == Some(shows.program)
        ),
        "the proof did not name the pane that shows the conversation: {heard:?}"
    );
    for pane in [PANE, ASKER] {
        panes
            .terminate(pane)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    }
    device.started.clear();
    drop(panes);
    link.close("test ended");
    Ok(())
}
