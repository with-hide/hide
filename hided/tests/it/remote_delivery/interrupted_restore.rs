//! A daemon killed outright while it lays its saved panes out again, and the
//! shells of its panes ended under their agents while no daemon runs, as a
//! machine going down ends them: the daemon, the pane holders and the shells
//! are real, and the start after has every pane once and every conversation
//! open in one of them (with-hide/hide#3901).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use hide_platform::process::OwnedChild;
use serde_json::{Value, json};

use super::fixture::{self, Daemon, Environment, pane_on_session, read, successful, wait_within};
use crate::support::run::{Run, finish};

/// More panes than start at once, so a kill finds starts under way, starts
/// that wait and resumes not yet typed.
const PANES: usize = 12;

/// How long one start may take to bring back what a stage waits for. A guard
/// against a hang on a loaded runner, never a measure.
const STAGE: Duration = Duration::from_secs(180);

/// How long a start may take to draw every agent's row, past the shells'
/// starts, which are done by then.
const ROWS: Duration = Duration::from_secs(40);

/// What a start has brought back when its daemon is killed.
#[derive(Clone, Copy, Debug)]
enum Reached {
    Shells(usize),
    Conversations(usize),
}

struct Machine {
    root: PathBuf,
    removed: bool,
    /// Short enough for the holders' sockets.
    ipc: tempfile::TempDir,
    environment: Environment,
    state: PathBuf,
    daemon: Option<OwnedChild>,
    /// The conversation of each pane, by pane.
    sessions: BTreeMap<String, String>,
}

impl Machine {
    fn new() -> Result<Self> {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let artifacts = repository.join("agents/runs");
        fs::create_dir_all(&artifacts)?;
        let root = tempfile::Builder::new()
            .prefix("rd-")
            .tempdir_in(artifacts)?
            .keep();
        let ipc = tempfile::Builder::new().prefix("rd-").tempdir_in("/tmp")?;
        let account = hide_platform::fs::identity::canonical(ipc.path())?;
        let state = account.join("s");
        hide_platform::fs::private::create_dir_all(&state)?;
        let mut environment = Environment::new(&account.join("l"), Some(&state))?;
        let marker = environment.home.join(hide_kit::layout::FIXTURE_HOME_MARKER);
        fs::write(marker, "")?;
        fixture::place_stand_in(&environment, &root, &environment.home)?;
        environment.set("HIDE_KEEP_ALIVE", "1");
        environment.set("HIDE_OPEN_COMMAND", "/usr/bin/true");
        let no_tailscale = environment.home.join("absent-tailscale");
        environment.set("HIDE_TAILSCALE_BIN", no_tailscale.into_os_string());
        for (name, value) in fixture::LOOPBACK_PEERS {
            environment.set(name, value);
        }
        // Named for this run, so a process that runs one is this run's.
        let run = root.file_name().unwrap().to_string_lossy().into_owned();
        let sessions = (1..=PANES)
            .map(|at| (format!("h1:p{at}"), format!("{run}-{at:02}")))
            .collect();
        let machine = Self {
            root,
            removed: false,
            ipc,
            environment,
            state,
            daemon: None,
            sessions,
        };
        machine.save()?;
        Ok(machine)
    }

    /// The session a daemon saved before the machine went down: a tab for
    /// each pane, each running Claude Code on its own conversation.
    fn save(&self) -> Result<()> {
        let cwd = self.environment.home.join("project");
        let tabs: Vec<Value> = self
            .sessions
            .iter()
            .map(|(pane, session)| {
                json!({
                    "id": pane.replace(":p", ":t"), "label": pane, "focused": pane,
                    "zoomed": false, "root": {"type": "pane", "id": pane},
                    "panes": [{
                        "id": pane, "cwd": cwd, "label": null, "tokens": {},
                        "agent": {"kind": "claude-code", "session": session},
                    }],
                })
            })
            .collect();
        let saved = json!({
            "format": 1, "workspace_numbers": 1, "focused_workspace": "h1",
            "workspaces": [{
                "id": "h1", "label": "project", "tokens": {}, "worktree": null,
                "active_tab": "h1:t1", "tab_numbers": PANES, "pane_numbers": PANES,
                "tabs": tabs,
            }],
        });
        let path = hide_kit::layout::engine_session(&self.state);
        hide_platform::fs::private::create_dir_all(path.parent().unwrap())?;
        hide_platform::fs::atomic::write_file(
            &path,
            &serde_json::to_vec(&saved)?,
            hide_platform::fs::Access::Private,
        )?;
        Ok(())
    }

    fn start(&mut self) -> Result<()> {
        let hided = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("target/debug/hided");
        ensure!(
            hided.with_file_name("hide-holder").is_file(),
            "build this worktree's CLI binaries first (scripts/verify-cargo.sh cli)"
        );
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.root.join("hided.log"))?;
        let mut command = self.environment.command(hided);
        command
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log);
        self.daemon = Some(OwnedChild::spawn(&mut command)?);
        Ok(())
    }

    /// Ends the daemon at once, as a crash does: nothing it holds is saved.
    fn kill(&mut self) -> Result<()> {
        if let Some(mut daemon) = self.daemon.take() {
            daemon.kill_tree()?;
            wait_within("the daemon's exit", STAGE, || {
                Ok(daemon.try_wait()?.map(|_| ()))
            })?;
        }
        Ok(())
    }

    /// Stops the daemon as `hide stop` does: it saves and closes first.
    fn stop_daemon(&mut self) -> Result<()> {
        if let Some(mut daemon) = self.daemon.take() {
            hide_platform::process::terminate(daemon.id())?;
            wait_within("the daemon's stop", STAGE, || {
                Ok(daemon.try_wait()?.map(|_| ()))
            })?;
        }
        Ok(())
    }

    /// The running daemon's screen connection.
    fn screen(&self) -> Result<Daemon> {
        let pid = self.daemon.as_ref().context("a running daemon")?.id();
        wait_within("the daemon's own record", STAGE, || {
            let path = self.state.join("hided.json");
            let record: Value = match fs::read(&path) {
                Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
                Err(_) => return Ok(None),
            };
            let port = record["port"]
                .as_u64()
                .and_then(|port| port.try_into().ok());
            Ok(match (port, record["token"].as_str()) {
                (Some(port), Some(token)) if record["pid"] == pid => Some(Daemon {
                    port,
                    token: token.to_owned(),
                }),
                _ => None,
            })
        })
    }

    /// The panes whose conversation the daemon draws no row for.
    fn without_a_row(&self, screen: &Daemon) -> Result<Vec<&String>> {
        let snapshot = screen.snapshot()?;
        Ok(self
            .sessions
            .iter()
            .filter(|(_, session)| pane_on_session(&snapshot, session).is_none())
            .map(|(pane, _)| pane)
            .collect())
    }

    /// Each pane's record, by the pane's id as its holder is named.
    fn records(&self) -> Result<Vec<Value>> {
        let folder = hide_kit::layout::pane_records(&self.state);
        if !folder.exists() {
            return Ok(Vec::new());
        }
        let mut records = Vec::new();
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                records.push(serde_json::from_slice(&read(&path)?)?);
            }
        }
        Ok(records)
    }

    /// The panes whose record says a program runs in them.
    fn running(&self) -> Result<Vec<Value>> {
        Ok(self
            .records()?
            .into_iter()
            .filter(|record| record["phase"] == "running")
            .collect())
    }

    /// How many processes run each conversation, as the system lists them.
    fn conversations(&self) -> Result<BTreeMap<String, usize>> {
        let mut ps = Command::new("ps");
        ps.args(["-Awwo", "args="]);
        let listing = String::from_utf8_lossy(&successful(ps)?).into_owned();
        let mut open = BTreeMap::new();
        for line in listing.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            if let [program, "--resume", session] = words[..]
                && program.ends_with("claude")
                && self.sessions.values().any(|known| known == session)
            {
                *open.entry(session.to_owned()).or_default() += 1;
            }
        }
        Ok(open)
    }

    fn until(&self, reached: Reached) -> Result<()> {
        wait_within(&format!("{reached:?}"), STAGE, || {
            let there = match reached {
                Reached::Shells(count) => self.running()?.len() >= count,
                Reached::Conversations(count) => self.conversations()?.len() >= count,
            };
            Ok(there.then_some(()))
        })
        .with_context(|| format!("open: {:?}", self.conversations()))
    }

    /// Starts the daemon and kills it once it has `reached` that far.
    fn cut(&mut self, reached: Reached) -> Result<()> {
        self.start()?;
        self.until(reached)?;
        self.kill()
    }

    /// Every pane is there once, with one shell and its one conversation.
    fn whole(&self) -> Result<()> {
        self.until(Reached::Conversations(PANES))?;
        let once: BTreeMap<String, usize> = self
            .sessions
            .values()
            .map(|session| (session.clone(), 1))
            .collect();
        let open = self.conversations()?;
        ensure!(open == once, "each conversation runs once: {open:?}");
        ensure!(
            self.running()?.len() == PANES,
            "each pane has one shell: {:?}",
            self.records()?
        );
        // The save follows the restore; the panes it lays out are the core's.
        let expected: BTreeSet<&String> = self.sessions.keys().collect();
        let path = hide_kit::layout::engine_session(&self.state);
        let laid_out = || -> Result<Vec<String>> {
            let saved: Value = serde_json::from_slice(&read(&path)?)?;
            Ok(saved["workspaces"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|workspace| workspace["tabs"].as_array().into_iter().flatten())
                .flat_map(|tab| tab["panes"].as_array().into_iter().flatten())
                .filter_map(|pane| Some(pane["id"].as_str()?.to_owned()))
                .collect())
        };
        let panes = laid_out()?;
        ensure!(
            panes.len() == PANES && panes.iter().collect::<BTreeSet<_>>() == expected,
            "each pane is laid out once: {panes:?}"
        );
        Ok(())
    }

    /// Ends every pane's shell and what it runs, with no daemon there, and
    /// waits until each holder has recorded its program's exit.
    fn end_shells(&self) -> Result<()> {
        for record in self.running()? {
            let shell = record["program"]["pid"].as_u64().context("a shell's pid")?;
            hide_platform::process::kill_tree(u32::try_from(shell)?)?;
        }
        wait_within("the holders to record their shells' end", STAGE, || {
            Ok(self.running()?.is_empty().then_some(()))
        })?;
        for record in self.records()? {
            ensure!(
                record["end"]["reason"] == "program_exited",
                "a shell's end is its program's: {record}"
            );
        }
        Ok(())
    }
}

impl Run for Machine {
    fn root(&self) -> &Path {
        &self.root
    }

    fn stop(&mut self) -> Result<()> {
        self.kill()?;
        fixture::end_holders(&self.state)?;
        let logs = self.state.join("Logs");
        if logs.is_dir() && self.root.is_dir() {
            let kept = self.root.join("logs-local");
            fs::create_dir_all(&kept)?;
            for entry in fs::read_dir(logs)? {
                let entry = entry?;
                if entry.file_type()?.is_file() {
                    fs::copy(entry.path(), kept.join(entry.file_name()))?;
                }
            }
        }
        Ok(())
    }

    fn removed(&mut self) {
        self.removed = true;
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        if !self.removed
            && let Err(error) = self.stop()
        {
            eprintln!("{} did not stop: {error:#}", self.ipc.path().display());
        }
    }
}

/// The saved panes come back over eight starts, each but the last of either
/// half killed further along: among the shells' starts, among the resumes,
/// and among the resumes of panes whose shells were ended under them.
#[test]
#[ignore = "external lane requires this worktree's CLI binaries (scripts/verify-cargo.sh cli)"]
fn a_daemon_killed_during_its_restores_brings_every_pane_and_conversation_back_once() -> Result<()>
{
    let mut machine = Machine::new()?;
    let journey = (|| {
        for reached in [
            Reached::Shells(1),
            Reached::Shells(9),
            Reached::Conversations(1),
            Reached::Conversations(5),
        ] {
            machine.cut(reached)?;
        }
        machine.start()?;
        machine.whole().context("after the killed restores")?;
        machine.kill()?;

        machine.end_shells()?;
        for reached in [Reached::Shells(3), Reached::Conversations(4)] {
            machine.cut(reached)?;
        }
        machine.start()?;
        machine.whole().context("after the shells ended")
    })();
    finish(&mut machine, journey)
}

/// The daemon goes while it puts its agents to sleep (with-hide/hide#3309):
/// some have ended and it has not heard so yet. Killed outright or stopped,
/// the next start draws every agent, asleep or awake; one that ended unheard
/// used to have no row, and its conversation nowhere to go on from.
#[test]
#[ignore = "external lane requires this worktree's CLI binaries (scripts/verify-cargo.sh cli)"]
fn an_agent_falling_asleep_as_its_daemon_goes_keeps_its_row() -> Result<()> {
    for killed in [true, false] {
        let mut machine = Machine::new()?;
        let journey = (|| {
            machine.start()?;
            machine.whole()?;
            let screen = machine.screen()?;
            wait_within("a row for every agent", STAGE, || {
                Ok(machine.without_a_row(&screen)?.is_empty().then_some(()))
            })?;
            for pane in machine.sessions.keys() {
                screen.event("agent_sleep", json!({"pane_id": pane}))?;
            }
            wait_within("an agent to end", STAGE, || {
                Ok((machine.conversations()?.len() < PANES).then_some(()))
            })?;
            if killed {
                machine.kill()?;
            } else {
                machine.stop_daemon()?;
            }
            machine.start()?;
            let screen = machine.screen()?;
            wait_within("every agent's row after the restart", ROWS, || {
                Ok(machine.without_a_row(&screen)?.is_empty().then_some(()))
            })
            .with_context(|| {
                let left = machine.without_a_row(&screen);
                format!("killed: {killed}, no row: {left:?}")
            })
        })();
        finish(&mut machine, journey)?;
    }
    Ok(())
}
