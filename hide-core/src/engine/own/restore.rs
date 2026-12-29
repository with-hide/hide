//! A daemon's engine opening its saved session again (PRD
//! engine-bundle-3-core-owns D-7): the saved session says where every pane
//! goes, and the node's pane records say which panes still run. The engine
//! starts with the saved layout, so a screen draws its tabs at once, and a
//! thread of its own then waits for the node to say which holders it found
//! ([`PaneHolders::recovered`]): a pane whose holder runs is taken as it is,
//! the same pane and the same process; a saved pane whose program exited or
//! that a node ended closes, as a pane whose program exits closes, except one
//! whose program exited under an agent the save still names, which nobody
//! could have left with no daemon to type through; that pane, and a saved
//! pane whose program or holder ended under it (a reboot) or never ran, gets a new shell
//! under its own id in its saved folder, or in the home folder with a line
//! saying why when that folder is gone; a holder the saved session does not place (the daemon died before
//! it saved, or the save could not be read) is gathered into a new tab of
//! the workspace its id names, so no running shell is lost or ended. Every
//! id counter is then taken past every id the records hold, so a new pane
//! never meets an old record under its own id.
//!
//! A restarted pane that ran an agent opens its shell and then resumes the
//! agent's conversation in it (D-7, B13): by its `[resume] session` when the
//! save knows the session, else by its `[resume] last`, assembled through the
//! same `agents::start_argv` every other start uses so a Codex CLI (and any
//! `based_on = "codex"` copy) passes `--no-daemon` when the machine's kit
//! reports the shared daemon setting. The resumes are typed one pane at a time
//! once the restore's gate has let other calls through, each once its shell is
//! ready as any start into a shell waits for it
//! ([`crate::agent_start::wait_for_shell`]), and no conversation is resumed in
//! two panes: a second pane with the same session (or, for `last`, the same
//! agent in the same folder) or one an adopted pane still runs stays a shell.
//! While the machine's install kit has not yet answered for its Codex CLI
//! (`Engine::set_codex_daemon`), non-Codex resumes go ahead at once and Codex
//! resumes wait on the pane's saved `Restored::Resume` state (logged once as
//! `agent.resume_waiting_codex_capability`) rather than ending their
//! registration; once the kit answers, an engine thread either resumes the
//! waiting panes (re-checking that each pane is still at its shell prompt and
//! its conversation did not open elsewhere) or, if the kit answered that Codex
//! CLI could not be read, names them `NotResumed` with an operator-readable
//! reason. A pane that cannot be resumed opens with one line saying why, and a
//! resume whose agent ends with a failure says so in the pane, which is a shell
//! again. The saved agent stays the pane's saved agent until its resume is
//! typed (`Restored::Resume`), so a daemon that ends first, with the resumes
//! of a dozen panes still waiting their turn or waiting for the kit's answer,
//! leaves each to the next restore; a resume that could not be typed is tried
//! once more after the others ([`RESUME_ATTEMPTS`]). An agent that is not
//! resumed for good, in a pane that was restarted or adopted at its prompt, is
//! named by its pane's projection (`NoAgent::NotResumed`), and the core ends
//! its registration, so its row reads ended rather than running with nothing
//! behind it. That is the agent whose resume could not be typed, a Codex pane
//! whose machine's kit answered that Codex CLI could not be read, and the one
//! whose typed resume ended without the agent running: its start's deadline
//! passed with no program shown, or its program left the foreground before the
//! start settled ([`PaneAgent::resume_missed`]), the same deadline every start
//! has. An adopted pane whose saved agent is not running, its shell the
//! terminal's foreground, is resumed the same way: the daemon that typed its
//! resume ended before the line reached the shell, or the agent ended while no
//! daemon ran.
//!
//! This is the one heal (PRD letters-missions-simplify D-06, D-18, B16): an
//! engine switch, a reboot, a holder lost under a running daemon (whose
//! daemon restarts, `hided/src/holder_restart.rs`) and a device's reboot or
//! its link's return all reach it, since each opens an engine whose saved
//! panes have no holder. Every cut agent is resumed, the operator's own
//! included, the one at rest as much as the one at work; each resume typed
//! is marked healed until its hook names its session (`Shared::healed`),
//! and the core, which knows whether the agent was at work and what it is
//! to its parent or mission, decides whether it is owed its line.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hide_agent_adapter::definition::Catalog;
use hide_node_link::holders::{HolderError, HolderRecovery};
use hide_node_link::protocol::Call;

use super::agents::{self, PaneAgent};
use super::shell_line;
use super::starts::STARTS_AT_ONCE;
use super::store;
use super::topology::{Pane, Restored, Topology, refused};
use super::{EngineError, Env, OwnEngine, holder_error};
use crate::agent_start::{ShellStart, StartError};
use crate::engine::Answer;
use crate::model::PaneLaunch;
use crate::node_access::{NodeLink, call_as};
use crate::runtime::agent_choice::{choice_arguments, launch_describes};
use crate::session_sync::{NotCarried, NotResumed};
use crate::start_prompt::ByName;

/// How long the restore waits for the node to finish judging its records.
/// A node judges each record in a few rounds of a bounded budget, so this
/// only runs out when the node is stuck; the saved panes are then marked
/// as not restored rather than started over holders that may still run.
const RECOVERY_WAIT: Duration = Duration::from_secs(120);

/// How long a call that makes a pane waits for the restore: the node's
/// recovery and the restarts after it, [`STARTS_AT_ONCE`] at a time.
pub(super) const BOUND: Duration = Duration::from_secs(180);

/// How long the restore waits for the node to say whether a saved pane's
/// folder is still there.
const FOLDER_WAIT: Duration = Duration::from_secs(10);

/// How many times a resume that could not be typed is tried: once in its turn
/// and once more after every other resume has had its turn. A machine that
/// restarted dozens of panes at once holds shells past their start wait
/// (2026-11-06, 42 resumes at load 324), and by the second pass the load
/// the others made has settled. Two tries are the cap, since each can wait a
/// start's full shell wait; a resume that fails both is left as an agent that
/// was not resumed, whether its shell would not take it or the load had not
/// settled yet.
const RESUME_ATTEMPTS: usize = 2;

/// Operator-readable reason recorded on `NotResumed` when the machine's kit
/// answered that Codex CLI could not be checked (absent or unreadable).
const CODEX_UNREAD_WHY: &str =
    "Codex CLI could not be checked on this machine; recheck Settings and restart the agent";

/// Operator-readable reason when a conversation opened in another pane while a
/// restored Codex pane was waiting for the machine's kit answer.
const CONVERSATION_OPEN_ELSEWHERE_WHY: &str = "its conversation is already open in another pane";

/// Shared state for restored Codex resumes waiting for the machine's kit
/// worker to report [`crate::codex_launch::CodexDaemon`] via
/// [`crate::engine::Engine::set_codex_daemon`]. Held under one mutex so
/// checking `state` and parking into `waiting` is atomic with answering and
/// draining `waiting`. Bounded by the saved panes in the restore.
#[derive(Default)]
pub(super) struct CodexResumeGate {
    state: Option<crate::codex_launch::CodexDaemon>,
    waiting: Vec<Resume>,
}

/// How many times a transient holder start failure during restore is tried
/// (one initial attempt plus two retries with jittered backoff), so a busy
/// restart or brief lock stall recovers by itself without looping forever.
const RESTORE_START_ATTEMPTS: usize = 3;

/// Base backoff before retry attempt `attempt` (1-indexed: 1 => first retry,
/// 2 => second retry) plus deterministic per-pane jitter so concurrent panes
/// do not collide on retry.
fn restore_retry_delay(pane: &str, attempt: usize) -> Duration {
    let base_ms: u64 = match attempt {
        1 => 150,
        _ => 350,
    };
    let hash = pane.bytes().fold(attempt as u64, |acc, byte| {
        acc.wrapping_mul(31).wrapping_add(u64::from(byte))
    });
    let jitter_ms = hash % 150;
    Duration::from_millis(base_ms + jitter_ms)
}

/// Whether `error` is a transient restore start failure worth retrying:
/// lock contention, temporary start-queue pressure, or a busy remote pane
/// lane. An unanswered call (`reply_unknown`), permanent refusal, or
/// unconfirmed holder liveness is never retried automatically.
fn is_transient_restore_error(error: &EngineError) -> bool {
    matches!(
        error,
        EngineError::Refused { code, .. }
            if matches!(
                code.as_str(),
                "holder_start_failed"
                    | "holder_start_queue_full"
                    | "holder_start_timeout"
                    | "node_busy"
            )
    )
}

#[allow(clippy::disallowed_methods)] // bounded jittered backoff between transient restore start retries
fn sleep_restore_retry(delay: Duration) {
    std::thread::sleep(delay);
}

/// The name of the tab running holders the saved session does not place
/// are gathered in.
const GATHERED_LABEL: &str = "restored";

/// The session saved at `path`, or an empty one when there is none or what
/// it holds cannot be used; such a file is moved into `backups` and the
/// reason logged, never deleted (D-6). Refused while the file stays in its
/// place ([`store::read`]).
pub(super) fn read(path: &Path, backups: &Path) -> Result<Topology, String> {
    let Some(saved) = store::read(path, backups)? else {
        return Ok(Topology::default());
    };
    Topology::from_saved(saved)
        .or_else(|why| store::set_aside_unusable(path, backups, &why).map(|()| Topology::default()))
}

/// Starts the restore of the panes `saved` names on a thread of its own.
pub(super) fn start(engine: OwnEngine<'static>, saved: BTreeSet<String>) -> Result<(), String> {
    std::thread::Builder::new()
        .name("hide-own-engine-restore".into())
        .spawn(move || {
            let gate = engine.restore_gate();
            let resumes = engine.restore(&saved);
            // Release the restore's ownership before opening the gate, so
            // an engine its caller drops is dropped whole.
            // Resumes hold it only while each one runs; the next stops when
            // its owner has let the engine go (a device's, with its link).
            let shared = std::sync::Arc::downgrade(&engine.shared);
            drop(engine);
            match resumes {
                Ok(resumes) => {
                    gate.finish(Ok(()));
                    OwnEngine::resume_agents(&shared, &resumes);
                }
                Err(error) => gate.finish(Err(error)),
            }
        })
        .map(|_| ())
        .map_err(|error| format!("the session restore thread could not start: {error}"))
}

/// One saved pane to start again: its id, the folder it was saved in, and
/// the agent it ran.
#[derive(Clone)]
struct Restart {
    pane: String,
    cwd: String,
    agent: Option<PaneAgent>,
    previous: Option<u64>,
}

/// What starting every pane of a restore left: the panes that could not
/// start, with their error, the agents to resume, in `restarts` order, and
/// the panes whose agent opened a shell that is not resumed, with the line
/// that says why.
struct Restarted {
    failures: Vec<(String, EngineError)>,
    resumes: Vec<Resume>,
    left: Vec<(String, String)>,
}

/// What a restarted pane's agent gets: its resume, typed once its shell is
/// ready, or the line its shell opens with saying why not.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    Resume(Box<Resume>),
    Shell(String),
}

/// One agent to resume in a restarted pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Resume {
    pane: String,
    /// The definition's id.
    kind: String,
    /// Its name for the operator, in the line a failed resume prints.
    shown: String,
    /// The name it was started under.
    name: Option<String>,
    session: Option<String>,
    /// The resume and launch-choice arguments handed to [`agents::start_argv`]
    /// when the resume runs, so `[start]` and Codex `--no-daemon` rules apply
    /// through the same path as every other start.
    args: Vec<String>,
    /// Set when its own pane runs another command: it resumes in a new tab
    /// opened for it (PRD engine-bundle-4-herdr-removal D-8, B15).
    new_tab: Option<NewTab>,
    /// The profile its pane's launch record keeps, which the resume runs it
    /// with (PRD agent-profiles D-27); `None` for the built-in default.
    profile: Option<crate::launch::LaunchProfile>,
}

#[cfg(test)]
impl Resume {
    /// A restore's resume of the `kind` agent of `pane` into `session`, with
    /// a profile.
    pub(super) fn of_profile(pane: &str, kind: &str, session: &str) -> Self {
        Self {
            pane: pane.to_owned(),
            kind: kind.to_owned(),
            shown: kind.to_owned(),
            name: None,
            session: Some(session.to_owned()),
            args: Vec::new(),
            new_tab: None,
            profile: Some(crate::launch::LaunchProfile {
                id: hide_agent_adapter::ProfileId("p1".to_owned()),
                name: "gw".to_owned(),
                account: hide_agent_adapter::AccountKey::Default,
            }),
        }
    }
}

/// Where a conversation an import gave back resumes when its pane runs
/// another command, or its system does not say what runs there (Windows): a
/// new tab of the pane's workspace, in the conversation's folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NewTab {
    workspace: String,
    cwd: String,
}

/// What each restarted pane's saved agent gets, in `restarts` order: a
/// conversation is resumed in one pane only, and never in a restarted pane
/// while an adopted pane runs it (`running`, by [`conversation`]). A resume
/// carries the model and effort Hide started the agent with when the pane's
/// launch record in `launches` describes the saved agent (PRD
/// engine-bundle-4-herdr-removal D-24), and the profile it ran with (PRD
/// agent-profiles D-27); an agent with no such record resumes on its CLI's
/// defaults and the built-in default profile.
fn plans(
    catalog: &Catalog,
    launches: &BTreeMap<String, PaneLaunch>,
    restarts: &[Restart],
    mut running: BTreeSet<(String, String)>,
    waiting: &BTreeSet<String>,
) -> BTreeMap<String, Plan> {
    let mut plans = BTreeMap::new();
    for restart in restarts {
        let Some(agent) = &restart.agent else {
            // An imported pane whose conversation the Herdr it came from
            // still has open (PRD engine-bundle-4-herdr-removal D-8, B15).
            if waiting.contains(&restart.pane) {
                plans.insert(
                    restart.pane.clone(),
                    Plan::Shell(
                        "hide: this pane's conversation is open in Herdr, so it was not resumed here; this pane is a shell now.".to_owned(),
                    ),
                );
            }
            continue;
        };
        let plan = match agents::definition(catalog, &agent.kind) {
            None => Plan::Shell(format!(
                "hide: no agent definition names {} any more, so its conversation was not resumed; this pane is a shell now.",
                agent.kind
            )),
            Some(definition) => {
                let shown = definition.name.clone();
                match agents::resume_args(definition, agent.session.as_deref())
                    .map(|args| with_launch_choice(args, launches, restart, definition, agent))
                {
                    None => Plan::Shell(format!(
                        "hide: {shown} says no way to resume a conversation, so this pane is a shell now."
                    )),
                    Some(Err(why)) => Plan::Shell(format!(
                        "hide: {shown} was not resumed because {why}; this pane is a shell now."
                    )),
                    Some(Ok(args)) => {
                        let candidate = agents::start_argv(
                            definition,
                            None,
                            crate::codex_launch::CodexDaemon::Unsupported,
                            args.clone(),
                        );
                        match candidate.and_then(|argv| shell_line::check_resume(&argv)) {
                            Err(why) => Plan::Shell(format!(
                                "hide: {shown} was not resumed because {why}; this pane is a shell now."
                            )),
                            Ok(()) if !running.insert(conversation(agent, &restart.cwd)) => {
                                Plan::Shell(format!(
                                    "hide: {shown}'s conversation is open in another pane, so this pane is a shell now."
                                ))
                            }
                            Ok(()) => Plan::Resume(Box::new(Resume {
                                pane: restart.pane.clone(),
                                kind: definition.id.clone(),
                                shown,
                                name: agent.name.clone(),
                                session: agent.session.clone(),
                                args,
                                new_tab: None,
                                profile: described(launches, restart, agent)
                                    .and_then(|launch| launch.profile.clone()),
                            })),
                        }
                    }
                }
            }
        };
        plans.insert(restart.pane.clone(), plan);
    }
    plans
}

/// `args`, a resume of `agent` in `restart`'s pane, followed by the model
/// and effort its pane's launch record keeps when the record describes it
/// (`launch_describes`, the rule a pane's row reads the record by). A saved
/// choice the agent does not take is refused with why, rather than resumed
/// on another model.
fn with_launch_choice(
    mut args: Vec<String>,
    launches: &BTreeMap<String, PaneLaunch>,
    restart: &Restart,
    definition: &hide_agent_adapter::definition::Definition,
    agent: &PaneAgent,
) -> Result<Vec<String>, String> {
    let Some(launch) = described(launches, restart, agent) else {
        return Ok(args);
    };
    args.extend(
        choice_arguments(definition.runtime_id(), &launch.choice)
            .map_err(|why| format!("its saved model and effort do not fit it ({why})"))?,
    );
    Ok(args)
}

/// The launch record of `restart`'s pane when it describes `agent`
/// (`launch_describes`, the rule a pane's row reads the record by).
fn described<'a>(
    launches: &'a BTreeMap<String, PaneLaunch>,
    restart: &Restart,
    agent: &PaneAgent,
) -> Option<&'a PaneLaunch> {
    launches.get(&restart.pane).filter(|launch| {
        launch_describes(
            launch,
            &agent.kind,
            agent.name.as_deref(),
            agent.session.as_deref(),
        )
    })
}

/// Which conversation an agent holds, as far as a resume can tell: its
/// session when known, else its agent's last one in its folder.
fn conversation(agent: &PaneAgent, cwd: &str) -> (String, String) {
    match &agent.session {
        Some(session) => (agent.kind.clone(), format!("session {session}")),
        None => (agent.kind.clone(), format!("last in {cwd}")),
    }
}

impl OwnEngine<'_> {
    fn restore(&self, saved: &BTreeSet<String>) -> Result<Vec<Resume>, EngineError> {
        let recovery = match self.shared.holders.recovered(RECOVERY_WAIT) {
            Ok(recovery) => recovery,
            Err(error) => {
                let discarded_rules = self.shared.rules.end();
                crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "engine.restore_unfinished",
                    "message": error.to_string(),
                    "discarded_rules": discarded_rules,
                }));
                self.topology().restore_placed();
                self.mark_unrestored(
                    saved,
                    &format!("the node did not say which panes still run: {error}"),
                );
                return Err(holder_error(error));
            }
        };
        // LocalPanes may publish facts while PaneSlot is still acquiring.
        // Only this successful answer acknowledges its Ready owner; let
        // queued rules through before adopt can start or inspect panes.
        self.shared.rules.ready();
        Ok(self.adopt(saved, &recovery))
    }

    /// Lays the panes `saved` names out around what `recovery` found: the
    /// agents to resume in the panes that started again.
    fn adopt(&self, saved: &BTreeSet<String>, recovery: &HolderRecovery) -> Vec<Resume> {
        let present: BTreeSet<&str> = recovery.present.iter().map(String::as_str).collect();
        let home = self.home().ok();
        let (finished, cut, restarts, orphans, adopted_agents, uncarried) = {
            let mut topology = self.topology();
            topology.count_past(
                recovery
                    .present
                    .iter()
                    .chain(&recovery.ended)
                    .chain(&recovery.closed)
                    .map(String::as_str),
            );
            // A saved pane whose program exited, or that a node ended, while
            // no daemon ran is finished: it closes, its tab and workspace
            // with it when it was their last, and no new shell takes it. One
            // that exited under its saved agent is not: whatever ended its
            // shell cut the conversation (with-hide/hide#3901), so it starts
            // again and resumes it as after a reboot.
            let cut: BTreeSet<&str> = recovery
                .exited
                .iter()
                .map(|record| record.pane.as_str())
                .filter(|id| topology.pane(id).is_ok_and(|pane| pane.agent.is_some()))
                .collect();
            let finished: Vec<String> = recovery
                .closed
                .iter()
                .filter(|id| !cut.contains(id.as_str()))
                .filter(|id| saved.contains(*id) && topology.remove_pane(id).is_ok())
                .cloned()
                .collect();
            // The open after a device's switch: a saved pane this link
            // holds no holder for closes too, and is named with its saved
            // agent, so the core keeps its conversation for 이어가기 where a
            // new shell under its id would start a second copy of it
            // (D-49, B36).
            let uncarried: Vec<String> = if self
                .shared
                .place
                .as_ref()
                .is_some_and(|place| place.switched)
            {
                let gone: Vec<NotCarried> = topology
                    .panes()
                    .filter(|(id, _)| saved.contains(*id) && !present.contains(id))
                    .map(|(id, pane)| NotCarried {
                        pane_id: id.to_owned(),
                        cwd: pane.cwd.clone(),
                        agent: pane.agent.as_ref().map(|agent| agent.kind.clone()),
                        name: pane.agent.as_ref().and_then(|agent| agent.name.clone()),
                        session: pane.agent.as_ref().and_then(|agent| agent.session.clone()),
                    })
                    .collect();
                let gone: Vec<NotCarried> = gone
                    .into_iter()
                    .filter(|left| topology.remove_pane(&left.pane_id).is_ok())
                    .collect();
                let ids = gone.iter().map(|left| left.pane_id.clone()).collect();
                topology.left_uncarried(gone);
                ids
            } else {
                Vec::new()
            };
            // Existence is durable before the coalesced layout save. Gather
            // those recorded IDs before selecting the one bounded restart set.
            let missing = recovery
                .recoverable
                .iter()
                .filter_map(|record| {
                    if topology.pane(&record.pane).is_ok() || uncarried.contains(&record.pane) {
                        return None;
                    }
                    record
                        .cwd
                        .as_ref()
                        .map(|cwd| (record.pane.clone(), Pane::new(cwd, None)))
                })
                .collect();
            topology.gather(missing, GATHERED_LABEL);
            let placed: BTreeSet<String> = topology.panes().map(|(id, _)| id.to_owned()).collect();
            let mut restarted: Vec<String> = topology
                .panes()
                .filter(|(id, _)| {
                    (saved.contains(*id)
                        || recovery.recoverable.iter().any(|record| record.pane == *id))
                        && !present.contains(id)
                })
                .map(|(id, _)| id.to_owned())
                .collect();
            // The shells of the tab the screen opens on start first, so its
            // panes draw before the rest have their turn.
            topology.front_first(&mut restarted);
            // A restarted pane's agent ended with its holder: the pane is a
            // shell until its resume is typed, and the agent is its saved
            // agent until then.
            let restarts: Vec<Restart> = restarted
                .into_iter()
                .filter_map(|id| {
                    let pane = topology.pane_mut(&id).ok()?;
                    let agent = pane.agent.take();
                    pane.restored = agent.clone().map(Restored::Resume);
                    Some(Restart {
                        cwd: pane.cwd.clone(),
                        agent,
                        previous: recovery
                            .recoverable
                            .iter()
                            .chain(&recovery.exited)
                            .find(|record| record.pane == id)
                            .map(|record| record.incarnation),
                        pane: id,
                    })
                })
                .collect();
            let adopted_agents: Vec<String> = topology
                .panes()
                .filter(|(id, pane)| present.contains(id) && pane.agent.is_some())
                .map(|(id, _)| id.to_owned())
                .collect();
            let orphans: Vec<String> = recovery
                .present
                .iter()
                .filter(|id| !placed.contains(*id))
                .cloned()
                .collect();
            (finished, cut, restarts, orphans, adopted_agents, uncarried)
        };
        // Their records end with them, so no later restore starts them.
        let _ = self.end_panes(&uncarried);
        // Asked of each holder off the topology lock.
        let (idle, busy): (Vec<String>, Vec<String>) = adopted_agents
            .into_iter()
            .partition(|pane| self.at_its_prompt(pane));
        let given_back = self.settle_given_back(&busy);
        let (idle, running) = {
            let mut topology = self.topology();
            let idle: Vec<Restart> = idle
                .into_iter()
                .filter_map(|id| {
                    let pane = topology.pane_mut(&id).ok()?;
                    let agent = pane.agent.take();
                    pane.restored = agent.clone().map(Restored::Resume);
                    // Its holder runs, so no start replaces a record.
                    Some(Restart {
                        cwd: pane.cwd.clone(),
                        agent,
                        previous: None,
                        pane: id,
                    })
                })
                .collect();
            topology.restore_placed();
            // The conversations the adopted panes' agents still hold.
            let running: BTreeSet<(String, String)> = topology
                .panes()
                .filter(|(id, _)| present.contains(id))
                .filter_map(|(_, pane)| Some(conversation(pane.agent.as_ref()?, &pane.cwd)))
                .collect();
            (idle, running)
        };
        // Facts that waited for the restore are laid now, not after its starts.
        self.changed();
        let both: Vec<Restart> = restarts.iter().chain(&idle).cloned().collect();
        let plans = self.plan_restarts(&both, running);
        let Restarted {
            failures,
            mut resumes,
            mut left,
        } = self.start_restarts(&restarts, &plans, home.as_deref());
        resumes.extend(given_back);
        for restart in &idle {
            match plans.get(&restart.pane) {
                Some(Plan::Resume(resume)) => resumes.push((**resume).clone()),
                Some(Plan::Shell(why)) => {
                    crate::diagnostic!(serde_json::json!({
                        "component": "own_engine",
                        "kind": "engine.restore_not_resumed",
                        "pane_id": restart.pane,
                        "message": why,
                    }));
                    if restart.agent.is_some() {
                        left.push((restart.pane.clone(), why.clone()));
                    }
                }
                None => {}
            }
        }
        // A pane whose shell could not start never ran its agent again.
        let said: BTreeSet<String> = left.iter().map(|(pane, _)| pane.clone()).collect();
        left.extend(
            failures
                .iter()
                .filter(|(pane, _)| {
                    !said.contains(pane)
                        && both.iter().any(|r| r.pane == *pane && r.agent.is_some())
                })
                .map(|(pane, error)| {
                    (
                        pane.clone(),
                        format!("its new shell could not start ({error})"),
                    )
                }),
        );
        let closed: Vec<String> = {
            let mut topology = self.topology();
            let failed: BTreeSet<&str> = failures.iter().map(|(pane, _)| pane.as_str()).collect();
            // A pane closed while its shell started has nowhere to be.
            let closed = restarts
                .iter()
                .filter(|restart| {
                    !failed.contains(restart.pane.as_str()) && topology.pane(&restart.pane).is_err()
                })
                .map(|restart| restart.pane.clone())
                .collect();
            // The agents no resume will be typed for: the session names each
            // until an agent shows in its pane, and the core ends its
            // registration. Said before a failed pane takes its agent back,
            // which a pane that runs one cannot be said of.
            record_not_resumed(&mut topology, &both, &left);
            for (pane, error) in &failures {
                if let Ok(found) = topology.pane_mut(pane) {
                    found.failed = Some(error.to_string());
                    // The agent never ran again, so it is still the pane's:
                    // the next restore or an explicit Retry resumes it as this one would have.
                    found.agent = restarts
                        .iter()
                        .find(|restart| restart.pane == *pane)
                        .and_then(|restart| restart.agent.clone());
                }
            }
            if !orphans.is_empty() {
                let cwd = home.clone().unwrap_or_default();
                let gathered = orphans
                    .iter()
                    .map(|id| (id.clone(), Pane::new(&cwd, None)))
                    .collect();
                let tabs = topology.gather(gathered, GATHERED_LABEL);
                crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "engine.restore_gathered",
                    "panes": orphans,
                    "tabs": tabs,
                }));
            }
            closed
        };
        let _ = self.end_panes(&closed);
        crate::diagnostic!(serde_json::json!({
            "component": "own_engine",
            "kind": "engine.restored",
            "adopted": present.len().saturating_sub(orphans.len()),
            "closed": finished,
            "cut": cut,
            "uncarried": uncarried,
            "started": restarts.len(),
            "idle": idle.len(),
            "gathered": orphans.len(),
            "resumes": resumes.len(),
            "not_resumed": left.len(),
        }));
        self.changed();
        resumes
    }

    /// Whether the pane's shell is its terminal's foreground, so no program
    /// it started runs there. A terminal whose foreground cannot be read or
    /// a holder that does not answer is not read as one, so nothing is typed
    /// over a program that may run.
    fn at_its_prompt(&self, pane: &str) -> bool {
        match self
            .shared
            .holders
            .processes(pane, hide_node_link::link_panes::ASK_WAIT)
        {
            Ok(processes) => processes
                .foreground
                .is_some_and(|foreground| foreground.group == processes.shell),
            Err(error) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "engine.restore_processes_unread",
                    "pane_id": pane,
                    "message": error.to_string(),
                }));
                false
            }
        }
    }

    /// A conversation an import gave back to its pane once the Herdr it
    /// came from stopped (PRD engine-bundle-4-herdr-removal D-8, B15) is
    /// resumed there at the pane's prompt, as any adopted pane's agent is;
    /// one whose pane runs another command (`busy`: adopted panes off their
    /// prompt, every adopted pane where the system does not say) resumes in
    /// a new tab of the same workspace, opened once the restore has
    /// finished. Either way the record's give-back is settled.
    fn settle_given_back(&self, busy: &[String]) -> Vec<Resume> {
        let Some(place) = self.shared.place.as_ref() else {
            return Vec::new();
        };
        let given = crate::herdr_import::given_back(&place.engine_dir);
        if given.is_empty() {
            return Vec::new();
        }
        let moved: Vec<(Restart, String)> = {
            let mut topology = self.topology();
            busy.iter()
                .filter(|pane| given.contains(*pane))
                .filter_map(|pane| {
                    let (workspace, _) = topology.pane_place(pane).ok()?;
                    let found = topology.pane_mut(pane).ok()?;
                    let agent = found.agent.take()?;
                    Some((
                        Restart {
                            pane: pane.clone(),
                            cwd: found.cwd.clone(),
                            agent: Some(agent),
                            previous: None,
                        },
                        workspace,
                    ))
                })
                .collect()
        };
        let restarts: Vec<Restart> = moved.iter().map(|(restart, _)| restart.clone()).collect();
        let plans = plans(
            &self.shared.definitions.get(),
            &place.launches,
            &restarts,
            BTreeSet::new(),
            &BTreeSet::new(),
        );
        let mut resumes = Vec::new();
        for (restart, workspace) in moved {
            match plans.get(&restart.pane) {
                Some(Plan::Resume(resume)) => resumes.push(Resume {
                    new_tab: Some(NewTab {
                        workspace,
                        cwd: restart.cwd,
                    }),
                    ..(**resume).clone()
                }),
                Some(Plan::Shell(why)) => crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "engine.restore_not_resumed",
                    "pane_id": restart.pane,
                    "message": why,
                })),
                None => {}
            }
        }
        if let Err(reason) = crate::herdr_import::wait_again(&place.engine_dir, std::iter::empty())
        {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.restore_given_back_unsaved",
                "message": reason,
            }));
        }
        resumes
    }

    /// Plans how each pane in `restarts` resumes its saved agent (or stays a
    /// shell with a reason), consulting the engine's launch catalog and any
    /// waiting import records once.
    fn plan_restarts(
        &self,
        restarts: &[Restart],
        running: BTreeSet<(String, String)>,
    ) -> BTreeMap<String, Plan> {
        let no_launches = BTreeMap::new();
        let launches = self
            .shared
            .place
            .as_ref()
            .map_or(&no_launches, |place| &*place.launches);
        let waiting = self
            .shared
            .place
            .as_ref()
            .map(|place| crate::herdr_import::waiting(&place.engine_dir))
            .unwrap_or_default();
        plans(
            &self.shared.definitions.get(),
            launches,
            restarts,
            running,
            &waiting,
        )
    }

    /// Starts every pane of `restarts`, [`STARTS_AT_ONCE`] at a time, each
    /// in its folder or in `home` when the folder is gone, opening with the
    /// line its plan says when its agent is not resumed.
    fn start_restarts(
        &self,
        restarts: &[Restart],
        plans: &BTreeMap<String, Plan>,
        home: Option<&str>,
    ) -> Restarted {
        let next = Mutex::new(restarts.iter());
        let failures = Mutex::new(Vec::new());
        let left = Mutex::new(Vec::new());
        let started = Mutex::new(BTreeSet::new());
        std::thread::scope(|scope| {
            for _ in 0..STARTS_AT_ONCE.min(restarts.len()) {
                scope.spawn(|| {
                    loop {
                        let Some(restart) = next
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .next()
                        else {
                            break;
                        };
                        let (cwd, moved) = self.start_folder(&restart.cwd, home);
                        let plan = plans.get(&restart.pane);
                        // An agent is resumed only in its own folder: its
                        // conversation belongs to it.
                        let notice = match (moved, plan) {
                            (Some(moved), Some(Plan::Resume(resume))) => {
                                Some(format!("{moved} {} was not resumed there.", resume.shown))
                            }
                            (Some(moved), Some(Plan::Shell(why))) => Some(format!("{moved} {why}")),
                            (moved @ Some(_), None) => moved,
                            (None, Some(Plan::Shell(why))) => Some(why.clone()),
                            (None, _) => None,
                        };
                        let resumable = notice.is_none() && matches!(plan, Some(Plan::Resume(_)));
                        if let (false, true, Some(notice)) =
                            (resumable, restart.agent.is_some(), &notice)
                        {
                            left.lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .push((restart.pane.clone(), notice.clone()));
                        }
                        let mut previous = restart.previous;
                        let mut attempt = 1usize;
                        let result = loop {
                            let outcome = self.start_pane_replacing(
                                &restart.pane,
                                None,
                                &cwd,
                                Env::new(),
                                notice.as_deref(),
                                previous,
                            );
                            match outcome {
                                Ok(()) => break Ok(()),
                                Err(error)
                                    if attempt < RESTORE_START_ATTEMPTS
                                        && is_transient_restore_error(&error)
                                        && self.running().is_ok()
                                        && self.topology().pane(&restart.pane).is_ok() =>
                                {
                                    let delay = restore_retry_delay(&restart.pane, attempt);
                                    crate::diagnostic!(serde_json::json!({
                                        "component": "own_engine",
                                        "kind": "engine.restore_start_retrying",
                                        "pane_id": restart.pane,
                                        "attempt": attempt,
                                        "max_attempts": RESTORE_START_ATTEMPTS,
                                        "delay_ms": delay.as_millis() as u64,
                                        "message": error.to_string(),
                                    }));
                                    sleep_restore_retry(delay);
                                    if self.running().is_err()
                                        || self.topology().pane(&restart.pane).is_err()
                                    {
                                        break Err(error);
                                    }
                                    // Settle any record the failed attempt may have
                                    // reserved so the next attempt replaces its exact
                                    // incarnation; refuse to proceed past an unknown
                                    // incarnation or unconfirmed close.
                                    match self.shared.holders.terminate(&restart.pane) {
                                        Ok(Some(incarnation)) => previous = Some(incarnation),
                                        Err(HolderError::NoPane { .. }) => {}
                                        Ok(None) | Err(_) => break Err(error),
                                    }
                                    attempt += 1;
                                }
                                Err(error) => break Err(error),
                            }
                        };
                        match result {
                            Ok(()) if resumable => {
                                started
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .insert(restart.pane.clone());
                            }
                            Ok(()) => {}
                            Err(error) => {
                                crate::diagnostic!(serde_json::json!({
                                    "component": "own_engine",
                                    "kind": "engine.restore_start_failed",
                                    "pane_id": restart.pane,
                                    "attempts": attempt,
                                    "message": error.to_string(),
                                }));
                                failures
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                                    .push((restart.pane.clone(), error));
                            }
                        }
                    }
                });
            }
        });
        let started = started
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let resumes = restarts
            .iter()
            .filter(|restart| started.contains(&restart.pane))
            .filter_map(|restart| match plans.get(&restart.pane) {
                Some(Plan::Resume(resume)) => Some((**resume).clone()),
                _ => None,
            })
            .collect();
        // In `restarts` order, whichever thread said it first.
        let mut left = left
            .into_inner()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        left.sort_by_key(|(pane, _)| restarts.iter().position(|restart| restart.pane == *pane));
        Restarted {
            failures: failures
                .into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            resumes,
            left,
        }
    }

    /// Types each of `resumes` into its pane, one pane after another, each
    /// once its shell is ready; one that cannot be typed is tried again once
    /// the others have had their turn ([`RESUME_ATTEMPTS`]), and one that
    /// still cannot leaves its pane a shell, logs why and is named by the
    /// session as an agent that was not resumed. Each is marked healed from
    /// before its line is typed, so the agent's first hook report never comes
    /// first.
    ///
    /// A Codex (or `based_on = "codex"`) resume runs only once the machine's
    /// kit worker has answered via [`OwnEngine::set_codex_daemon_now`]: while
    /// no answer has arrived yet (`CodexResumeGate::state == None`), it stays
    /// parked in `waiting` without delaying non-Codex panes or ending its
    /// registration.
    /// An engine its owner lets go ends the pass: each resume it had yet to
    /// type is still its pane's saved agent, which the next restore resumes.
    pub(super) fn resume_agents(engine: &std::sync::Weak<super::Shared>, resumes: &[Resume]) {
        let mut shell = None;
        let mut turn: Vec<Resume> = resumes.to_vec();
        for attempt in 1..=RESUME_ATTEMPTS {
            let mut again = Vec::new();
            for resume in &turn {
                let Some(shared) = engine.upgrade() else {
                    return;
                };
                let engine = OwnEngine {
                    shared,
                    gates: Vec::new(),
                    saver: None,
                };
                if engine.check().is_err() {
                    return;
                }
                // Its shell ended meanwhile: the pane keeps its agent for a
                // Retry or the next restore, and nothing takes the line.
                if resume.new_tab.is_none()
                    && engine
                        .topology()
                        .pane(&resume.pane)
                        .is_ok_and(|pane| pane.failed.is_some())
                {
                    continue;
                }
                let needs_codex = {
                    let catalog = engine.shared.definitions.get();
                    agents::definition(&catalog, &resume.kind).is_some_and(|definition| {
                        crate::codex_launch::needs_kit_answer(definition.runtime_id())
                    })
                };
                let codex_daemon = if needs_codex {
                    let mut gate = engine
                        .shared
                        .codex_resumes
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    match gate.state {
                        None => {
                            if !gate.waiting.iter().any(|queued| queued.pane == resume.pane) {
                                gate.waiting.push(resume.clone());
                                drop(gate);
                                crate::diagnostic!(serde_json::json!({
                                    "component": "own_engine",
                                    "kind": "agent.resume_waiting_codex_capability",
                                    "pane_id": resume.pane,
                                    "agent": resume.kind,
                                }));
                            }
                            continue;
                        }
                        Some(crate::codex_launch::CodexDaemon::Unknown) => {
                            drop(gate);
                            engine.leave_not_resumed_why(resume, CODEX_UNREAD_WHY);
                            continue;
                        }
                        Some(daemon) => daemon,
                    }
                } else {
                    crate::codex_launch::CodexDaemon::Unknown
                };
                // A restarted pane runs the shell a pane with no program runs:
                // it marks its first prompt when that is the integration's, and
                // the resume waits for the mark as a start into a tab the core
                // just opened with it does.
                let shell = shell
                    .get_or_insert_with(|| {
                        ShellStart::of_tab(true, engine.shared.holders.shell_launch().as_ref())
                    })
                    .clone();
                let healed = || {
                    engine
                        .shared
                        .healed
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                };
                let saved = resume.pane.clone();
                let opened;
                let resume = match &resume.new_tab {
                    None => resume,
                    Some(tab) => match engine.open_tab(
                        &tab.workspace,
                        None,
                        &resume.shown,
                        None,
                        false,
                        &tab.cwd,
                        Env::new(),
                        None,
                    ) {
                        Ok((_, pane)) => {
                            opened = Resume {
                                pane,
                                new_tab: None,
                                ..resume.clone()
                            };
                            &opened
                        }
                        Err(error) => {
                            engine.wait_again(resume, &error.to_string());
                            continue;
                        }
                    },
                };
                healed().insert(resume.pane.clone(), resume.kind.clone());
                // Said before it is typed, so the core takes it before any
                // report of the resumed agent: a resume that then fails is
                // said not resumed (`leave_not_resumed`).
                engine.say_resumed(&resume.pane, &saved);
                match engine.resume_agent(resume, shell, codex_daemon) {
                    Ok(by_name) => crate::diagnostic!(serde_json::json!({
                        "component": "own_engine",
                        "kind": "agent.resumed",
                        "pane_id": resume.pane,
                        "agent": resume.kind,
                        "by_session": resume.session.is_some(),
                        "by_file": by_name.is_none(),
                        "by_name_cause": by_name.map(ByName::as_str),
                        "attempt": attempt,
                    })),
                    Err(why) => {
                        // An agent that never resumed is told nothing.
                        healed().remove(&resume.pane);
                        let last = attempt == RESUME_ATTEMPTS;
                        crate::diagnostic!(serde_json::json!({
                            "component": "own_engine",
                            "kind": "agent.resume_not_typed",
                            "pane_id": resume.pane,
                            "agent": resume.kind,
                            "message": why,
                            "attempt": attempt,
                            "final": last,
                        }));
                        if last {
                            engine.leave_not_resumed(resume, &why);
                        } else {
                            // Into the tab the first try opened, if it did.
                            again.push(resume.clone());
                        }
                    }
                }
            }
            if again.is_empty() {
                return;
            }
            turn = again;
        }
    }

    /// Records the machine's kit answer for Codex CLI and hands any restored
    /// Codex panes waiting on it to an engine restore thread so the kit worker
    /// (`KitPump` or `DeviceKitWorker`) never blocks on shell waits or typing.
    pub(super) fn set_codex_daemon_now(&self, daemon: crate::codex_launch::CodexDaemon) {
        let waiting = {
            let mut gate = self
                .shared
                .codex_resumes
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            gate.state = Some(daemon);
            std::mem::take(&mut gate.waiting)
        };
        if waiting.is_empty() || self.check().is_err() {
            return;
        }
        let shared = Arc::downgrade(&self.shared);
        if let Err(error) = std::thread::Builder::new()
            .name("hide-own-engine-codex-resume".into())
            .spawn(move || {
                OwnEngine::finish_waiting_codex_resumes(&shared, daemon, waiting);
            })
        {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "agent.resume_not_typed",
                "message": format!("the codex resume thread could not start: {error}"),
                "final": true,
            }));
        }
    }

    /// Settles restored Codex panes that waited for the kit's first answer:
    /// `Unknown` ends them cleanly as `NotResumed` with an operator-readable
    /// reason; `Present` and `Unsupported` re-check each pane against current
    /// topology (still waiting in `Restored::Resume`, conversation not already
    /// open elsewhere) before resuming through [`Self::resume_agents`].
    fn finish_waiting_codex_resumes(
        engine: &std::sync::Weak<super::Shared>,
        daemon: crate::codex_launch::CodexDaemon,
        waiting: Vec<Resume>,
    ) {
        let Some(shared) = engine.upgrade() else {
            return;
        };
        let own = OwnEngine {
            shared,
            gates: Vec::new(),
            saver: None,
        };
        if own.check().is_err() {
            return;
        }
        if daemon == crate::codex_launch::CodexDaemon::Unknown {
            for resume in &waiting {
                let still_waiting = resume.new_tab.is_some()
                    || own
                        .topology()
                        .pane(&resume.pane)
                        .is_ok_and(|pane| matches!(pane.restored, Some(Restored::Resume(_))));
                if still_waiting {
                    own.leave_not_resumed_why(resume, CODEX_UNREAD_WHY);
                }
            }
            return;
        }
        let (ready, open_elsewhere) = {
            let topology = own.topology();
            let mut running: BTreeSet<(String, String)> = topology
                .panes()
                .filter(|(_, pane)| pane.failed.is_none() && pane.restored.is_none())
                .filter_map(|(_, pane)| Some(conversation(pane.agent.as_ref()?, &pane.cwd)))
                .collect();
            let mut ready = Vec::new();
            let mut open_elsewhere = Vec::new();
            for resume in waiting {
                if let Some(tab) = resume.new_tab.as_ref() {
                    let saved = PaneAgent::resumed(
                        &resume.kind,
                        resume.name.as_deref(),
                        resume.session.clone(),
                    );
                    if !running.insert(conversation(&saved, &tab.cwd)) {
                        open_elsewhere.push(resume);
                        continue;
                    }
                    ready.push(resume);
                    continue;
                }
                let Ok(pane) = topology.pane(&resume.pane) else {
                    continue;
                };
                let Some(Restored::Resume(saved_agent)) = pane.restored.as_ref() else {
                    continue;
                };
                if !running.insert(conversation(saved_agent, &pane.cwd)) {
                    open_elsewhere.push(resume);
                    continue;
                }
                ready.push(resume);
            }
            (ready, open_elsewhere)
        };
        for resume in &open_elsewhere {
            own.leave_not_resumed_why(resume, CONVERSATION_OPEN_ELSEWHERE_WHY);
        }
        drop(own);
        if !ready.is_empty() {
            OwnEngine::resume_agents(engine, &ready);
        }
    }

    /// Names the agent of `resume`, which could not be typed into its pane,
    /// as one that was not resumed: the pane's shell stays as it is and the
    /// core ends the agent's registration. Only when the pane runs nothing
    /// of the agent: a resume whose typing is unconfirmed has left its start
    /// pending there, and that start is what settles it.
    fn leave_not_resumed(&self, resume: &Resume, why: &str) {
        self.leave_not_resumed_why(resume, &format!("its resume could not be typed ({why})"));
    }

    fn leave_not_resumed_why(&self, resume: &Resume, why: &str) {
        let left = NotResumed {
            pane_id: resume.pane.clone(),
            agent: resume.kind.clone(),
            session: resume.session.clone(),
            why: why.to_owned(),
        };
        if self.topology().not_resumed(&resume.pane, left.clone()) {
            self.say_not_resumed(&left);
            self.changed();
        }
    }

    /// A given-back conversation whose tab could not open (`why`) waits
    /// for the next import again, so it is offered rather than lost.
    fn wait_again(&self, resume: &Resume, why: &str) {
        crate::diagnostic!(serde_json::json!({
            "component": "own_engine",
            "kind": "agent.resume_tab_unopened",
            "pane_id": resume.pane,
            "agent": resume.kind,
            "message": why,
        }));
        let Some(place) = self.shared.place.as_ref() else {
            return;
        };
        if let Err(reason) = crate::herdr_import::wait_again(
            &place.engine_dir,
            [(
                resume.pane.clone(),
                resume.kind.clone(),
                resume.name.clone(),
                resume.session.clone(),
            )],
        ) {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.restore_given_back_unsaved",
                "message": reason,
            }));
        }
    }

    /// Waits for `resume`'s pane's shell as every start into a shell waits
    /// for it, as `shell` says it has finished starting, then records the
    /// agent as started and types its resume, its program named by the file
    /// the pane's node starts it from, as a wake's is
    /// (`start_prompt::start_program_file`, asked about the definition's
    /// first executable, the resume's first word); why it went by its name
    /// instead is what it answers, `None` when the file named it.
    fn resume_agent(
        &self,
        resume: &Resume,
        shell: ShellStart,
        codex_daemon: crate::codex_launch::CodexDaemon,
    ) -> Result<Option<ByName>, String> {
        let catalog = self.shared.definitions.get();
        let definition = agents::definition(&catalog, &resume.kind)
            .ok_or_else(|| format!("no agent definition names {}", resume.kind))?;
        let program = definition
            .executables
            .first()
            .ok_or_else(|| format!("the {} definition names no program", definition.id))?;
        let node = self.node().ok().map(|node| &**node as &dyn NodeLink);
        let file = match node {
            Some(node) => crate::start_prompt::start_program_file(node, program),
            None => Err(ByName::NodeUnanswered),
        };
        // A profile its machine no longer has, or refuses now, resumes
        // nothing: the pane stays a shell and says why (D-27, B20).
        let launch = crate::launch::resolve(
            node,
            &crate::launch::Request::recorded(&resume.kind, resume.profile.as_ref()),
        )
        .map_err(|refusal| refusal.detail)?;
        let argv = agents::start_argv(
            definition,
            launch.agent_file(file.as_ref().ok()),
            codex_daemon,
            resume.args.clone(),
        )?;
        let argv = agents::with_carried(definition, argv, &self.shared.carried());
        let by_name = (argv.first().map(String::as_str) == Some(program.as_str()))
            .then(|| file.as_ref().err().copied().unwrap_or(ByName::AsNamed));
        let line = launch.line(argv)?;
        let argv = line.words;
        // The longest of the shells' lines, as a start is bounded.
        let longest =
            shell_line::longest(|shell| shell_line::resume_command(&argv, &resume.shown, shell))
                .ok_or_else(|| "the resume names no program".to_owned())?;
        crate::agent_start::wait_for_shell(
            self,
            node,
            &format!("restore:{}", resume.pane),
            &resume.pane,
            shell,
            longest,
        )
        .map_err(|error| match error {
            StartError::NotStarted { detail, .. } => detail,
            StartError::ShellStarting { waited, screen } => {
                crate::agent_start::shell_starting_message(waited, screen.as_deref())
            }
            StartError::Engine(error) => error.to_string(),
        })?;
        let group = self
            .processes(&resume.pane)
            .map_err(|error| error.to_string())?;
        if !group.shell_holds_terminal() {
            return Err(
                "the pane runs another program; the shell does not hold its terminal".to_owned(),
            );
        }
        let shell = shell_line::shell_of(group.shell_name(), self.shared.windows)
            .ok_or_else(|| "the pane's shell is cmd.exe, which takes no resume line".to_owned())?;
        let typed = shell_line::resume_command(&argv, &resume.shown, shell)
            .ok_or_else(|| "the resume names no program".to_owned())?;
        // A profile's resume ends with what came of its attempt, read on a
        // thread of its own so the restore goes on to the next pane; until
        // that thread has it, whatever ends this call ends the attempt.
        let finish = line
            .attempt
            .as_ref()
            .map(|attempt| super::attempt::Finish::new(self, &resume.pane, &attempt.id));
        self.type_agent_start(
            &resume.pane,
            PaneAgent::resumed(&resume.kind, resume.name.as_deref(), resume.session.clone()),
            &typed,
            false,
            line.attempt.clone(),
        )
        .map_err(|error| error.to_string())?;
        if let Some(finish) = finish {
            self.observe_resume(resume, finish);
        }
        Ok(by_name)
    }

    /// Reads what came of the attempt of `resume`'s profile start until the
    /// start's deadline, on a thread of its own, and leaves a failure as the
    /// restore's result for the pane: a program its executor could not start
    /// is named as not resumed, with the executor's sentence. A result that
    /// stays unknown starts nothing again; the pane's facts decide, as for
    /// any typed start.
    pub(super) fn observe_resume(&self, resume: &Resume, finish: super::attempt::Finish<'_, '_>) {
        let (pane, id) = finish.hand_off();
        let shared = Arc::clone(&self.shared);
        let watched = resume.clone();
        let (thread_pane, thread_id) = (pane.clone(), id.clone());
        let spawned = std::thread::Builder::new()
            .name("hide-resume-attempt".to_owned())
            .spawn(move || {
                let engine = OwnEngine {
                    shared,
                    gates: Vec::new(),
                    saver: None,
                };
                let finish = super::attempt::Finish::new(&engine, &thread_pane, &thread_id);
                let outcome = engine.await_attempt(finish, Instant::now() + agents::START_DEADLINE);
                engine.resumed(&watched, outcome);
            });
        if let Err(error) = spawned {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "agent.resume_unobserved",
                "pane_id": pane,
                "message": error.to_string(),
            }));
            let outcome = self.finish_attempt(&pane, &id);
            self.resumed(resume, outcome);
        }
    }

    /// What a profile's resume came to, for the restore.
    fn resumed(&self, resume: &Resume, outcome: super::attempt::Outcome) {
        match outcome {
            super::attempt::Outcome::Started => {}
            super::attempt::Outcome::Failed { failure, .. } => {
                let left = NotResumed {
                    pane_id: resume.pane.clone(),
                    agent: resume.kind.clone(),
                    session: resume.session.clone(),
                    why: format!("its profile's program did not start ({failure})"),
                };
                if self.topology().not_resumed(&resume.pane, left.clone()) {
                    self.say_not_resumed(&left);
                    self.changed();
                }
            }
            super::attempt::Outcome::NotStarted { why } => {
                let left = NotResumed {
                    pane_id: resume.pane.clone(),
                    agent: resume.kind.clone(),
                    session: resume.session.clone(),
                    why: format!("its executor was not admitted ({why}); retry the resume"),
                };
                if self.topology().not_resumed(&resume.pane, left.clone()) {
                    self.say_not_resumed(&left);
                    self.changed();
                }
            }
            super::attempt::Outcome::Unconfirmed { why } => crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "agent.resume_unconfirmed",
                "pane_id": resume.pane,
                "agent": resume.kind,
                "why": why,
            })),
        }
    }

    /// Where a saved pane whose folder was `cwd` starts again: there, or in
    /// `home` with a line saying why when the node says no folder is there.
    /// A node that cannot answer is not read as a folder that is gone: the
    /// shell starts in its folder, and a start that fails there marks the
    /// pane with why.
    fn start_folder(&self, cwd: &str, home: Option<&str>) -> (String, Option<String>) {
        let found = self
            .node()
            .map_err(|error| error.to_string())
            .and_then(|node| {
                call_as::<Option<String>>(
                    node.as_ref(),
                    Call::Directory {
                        path: cwd.to_owned(),
                    },
                    FOLDER_WAIT,
                )
                .map_err(|error| error.to_string())
            });
        match (found, home.map(str::to_owned)) {
            (Ok(None), Some(home_cwd)) => (
                home_cwd,
                Some(format!(
                    "hide: the folder {cwd} is gone, so this shell opened in your home folder."
                )),
            ),
            (Err(why), _) => {
                crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "engine.restore_folder_unread",
                    "cwd": cwd,
                    "message": why,
                }));
                (cwd.to_owned(), None)
            }
            _ => (cwd.to_owned(), None),
        }
    }

    /// Operator-initiated Retry for a pane whose restore or initial start
    /// failed: settles any stale holder record (learning its exact incarnation
    /// from the node) and pending intent, starts a fresh holder through the
    /// same restore path, clears the failure, and resumes its saved agent
    /// conversation if one is planned.
    pub(super) fn retry_failed_pane_now(&self, pane: &str) -> Answer<()> {
        self.restored()?;
        let (cwd, agent, running) = {
            let topology = self.topology();
            let held = topology.pane(pane)?;
            if held.failed.is_none() {
                return Ok(());
            }
            if held.closing {
                return Err(refused("pane_closing", format!("pane {pane} is closing")));
            }
            let running: BTreeSet<(String, String)> = topology
                .panes()
                .filter(|(id, p)| *id != pane && p.failed.is_none())
                .filter_map(|(_, p)| Some(conversation(p.agent.as_ref()?, &p.cwd)))
                .collect();
            (held.cwd.clone(), held.agent.clone(), running)
        };
        // Settle any leftover Reserved/Preparing/Ended record and clear Known::Failed
        // before reserving a fresh incarnation; take the settled incarnation from
        // the node rather than a topology cache so every failed pane (restore,
        // new tab/split, renewal loss, or unanswered reserve) replaces its real
        // record. An older node that answers null leaves the incarnation unknown
        // and is refused clearly rather than colliding on reserve(None).
        let previous = match self.shared.holders.terminate(pane) {
            Ok(Some(incarnation)) => Some(incarnation),
            Err(HolderError::NoPane { .. }) => None,
            Ok(None) => {
                return Err(refused(
                    "device_update_required",
                    "this device's Hide is older; update it to retry failed panes".to_owned(),
                ));
            }
            Err(error) => return Err(holder_error(error)),
        };
        self.release_closed(&[pane.to_owned()])?;

        let restarts = vec![Restart {
            pane: pane.to_owned(),
            cwd,
            agent: agent.clone(),
            previous,
        }];
        let plans = self.plan_restarts(&restarts, running);
        let home = self.home().ok();
        let Restarted {
            mut failures,
            resumes,
            left,
        } = self.start_restarts(&restarts, &plans, home.as_deref());
        if let Some((_, error)) = failures.pop() {
            {
                let mut topology = self.topology();
                if let Ok(found) = topology.pane_mut(pane) {
                    found.failed = Some(error.to_string());
                }
            }
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "engine.pane_retry_failed",
                "pane_id": pane,
                "message": error.to_string(),
            }));
            self.changed();
            return Err(error);
        }

        let resumable = !resumes.is_empty();
        let closed = {
            let mut topology = self.topology();
            match topology.pane_mut(pane) {
                Ok(found) => {
                    found.failed = None;
                    if resumable {
                        let saved_agent = found.agent.take().or(agent.clone());
                        found.restored = saved_agent.map(Restored::Resume);
                    } else {
                        if !left.is_empty() {
                            found.agent = None;
                        }
                        found.restored = None;
                    }
                    record_not_resumed(&mut topology, &restarts, &left);
                    false
                }
                Err(_) => true,
            }
        };
        if closed {
            let _ = self.end_panes(&[pane.to_owned()]);
            return Err(refused(
                "pane_not_found",
                format!("pane {pane} does not exist"),
            ));
        }

        crate::diagnostic!(serde_json::json!({
            "component": "own_engine",
            "kind": "engine.pane_retried",
            "pane_id": pane,
            "resuming": resumable,
        }));
        self.changed();

        if resumable {
            let shared = Arc::downgrade(&self.shared);
            if let Err(error) = std::thread::Builder::new()
                .name("hide-own-engine-pane-retry-resume".into())
                .spawn(move || {
                    OwnEngine::resume_agents(&shared, &resumes);
                })
            {
                crate::diagnostic!(serde_json::json!({
                    "component": "own_engine",
                    "kind": "agent.resume_not_typed",
                    "pane_id": pane,
                    "message": format!("the pane retry resume thread could not start: {error}"),
                    "final": true,
                }));
            }
        }
        Ok(())
    }

    /// Every saved pane, when the node never said which run: none is
    /// started over a holder that may still run.
    fn mark_unrestored(&self, saved: &BTreeSet<String>, why: &str) {
        {
            let mut topology = self.topology();
            for pane in saved {
                if let Ok(found) = topology.pane_mut(pane) {
                    found.failed = Some(why.to_owned());
                }
            }
        }
        self.changed();
    }
}

/// Records every agent whose resume will not be typed so the session names it
/// and the core ends its registration.
fn record_not_resumed(topology: &mut Topology, restarts: &[Restart], left: &[(String, String)]) {
    for (pane, why) in left {
        let Some(agent) = restarts
            .iter()
            .find(|restart| restart.pane == *pane)
            .and_then(|restart| restart.agent.as_ref())
        else {
            continue;
        };
        if topology.not_resumed(
            pane,
            NotResumed {
                pane_id: pane.clone(),
                agent: agent.kind.clone(),
                session: agent.session.clone(),
                why: why.clone(),
            },
        ) {
            crate::diagnostic!(serde_json::json!({
                "component": "own_engine",
                "kind": "agent.not_resumed",
                "pane_id": pane,
                "agent": agent.kind,
                "by_session": agent.session.is_some(),
                "message": why,
            }));
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Condvar, Mutex};

    use hide_node_link::holders::{
        HolderError, HolderForeground, HolderIntent, HolderProcess, HolderProcesses, HolderProof,
        HolderRecovery, HolderRequest, HolderReservation, HolderScroll, HolderStart, PaneEnded,
        PaneFactsSink, PaneHolders, PaneInput, PaneRead, PaneText, RecoverablePane, ScreenRules,
        StyledRead,
    };

    use super::super::Place;
    use super::*;
    use crate::engine::{Engine, Wait};

    struct StubNode;
    impl NodeLink for StubNode {
        fn call(
            &self,
            call: Call,
            _timeout: Duration,
        ) -> Result<hide_node_link::link::LinkAnswer, hide_node_link::link::LinkError> {
            match call {
                Call::Directory { path } => Ok(serde_json::json!(path).into()),
                Call::AgentInstalled { .. } => Ok(serde_json::json!(null).into()),
                _ => Err(hide_node_link::link::LinkError::NotConnected(
                    "stub node".to_owned(),
                )),
            }
        }
    }

    type TerminateOutcome = Result<Option<u64>, HolderError>;

    #[derive(Default)]
    struct RetryHolders {
        recovery: HolderRecovery,
        issued: AtomicU64,
        next_incarnation: AtomicU64,
        records: Mutex<BTreeMap<String, u64>>,
        reserve_outcomes: Mutex<BTreeMap<String, VecDeque<Result<(), HolderError>>>>,
        start_outcomes: Mutex<BTreeMap<String, VecDeque<Result<(), HolderError>>>>,
        terminate_outcomes: Mutex<BTreeMap<String, VecDeque<TerminateOutcome>>>,
        reserve_calls: Mutex<BTreeMap<String, Vec<Option<u64>>>>,
        terminates: Mutex<Vec<String>>,
        typed: (Mutex<Vec<(String, String)>>, Condvar),
    }

    impl RetryHolders {
        fn new(recovery: HolderRecovery, base_incarnation: u64) -> Arc<Self> {
            let records: BTreeMap<String, u64> = recovery
                .recoverable
                .iter()
                .map(|record| (record.pane.clone(), record.incarnation))
                .collect();
            Arc::new(Self {
                recovery,
                issued: AtomicU64::new(0),
                next_incarnation: AtomicU64::new(base_incarnation),
                records: Mutex::new(records),
                ..Self::default()
            })
        }

        fn script_reserve(&self, pane: &str, outcomes: Vec<Result<(), HolderError>>) {
            self.reserve_outcomes
                .lock()
                .unwrap()
                .insert(pane.to_owned(), outcomes.into());
        }

        fn script_start(&self, pane: &str, outcomes: Vec<Result<(), HolderError>>) {
            self.start_outcomes
                .lock()
                .unwrap()
                .insert(pane.to_owned(), outcomes.into());
        }

        fn script_terminate(&self, pane: &str, outcomes: Vec<Result<Option<u64>, HolderError>>) {
            self.terminate_outcomes
                .lock()
                .unwrap()
                .insert(pane.to_owned(), outcomes.into());
        }

        fn reserve_count(&self, pane: &str) -> usize {
            self.reserve_calls
                .lock()
                .unwrap()
                .get(pane)
                .map_or(0, Vec::len)
        }

        fn reserve_previous(&self, pane: &str) -> Vec<Option<u64>> {
            self.reserve_calls
                .lock()
                .unwrap()
                .get(pane)
                .cloned()
                .unwrap_or_default()
        }

        fn wait_for_typed(&self, pane: &str, needle: &str, timeout: Duration) -> Option<String> {
            let deadline = Instant::now() + timeout;
            let mut guard = self.typed.0.lock().unwrap();
            loop {
                if let Some((_, line)) = guard
                    .iter()
                    .find(|(p, line)| p == pane && line.contains(needle))
                {
                    return Some(line.clone());
                }
                let left = deadline.checked_duration_since(Instant::now())?;
                let (next, _) = self.typed.1.wait_timeout(guard, left).unwrap();
                guard = next;
            }
        }
    }

    impl PaneHolders for RetryHolders {
        fn request(&self) -> Result<HolderRequest, HolderError> {
            Ok(HolderRequest {
                owner: 1,
                number: self.issued.fetch_add(1, Ordering::Relaxed) + 1,
            })
        }
        fn retire(&self, _: HolderRequest) -> Result<(), HolderError> {
            Ok(())
        }
        fn reserve(
            &self,
            start: &HolderStart,
            previous: Option<u64>,
            _: HolderRequest,
        ) -> Result<HolderReservation, HolderError> {
            self.reserve_calls
                .lock()
                .unwrap()
                .entry(start.pane.clone())
                .or_default()
                .push(previous);
            let scripted = self
                .reserve_outcomes
                .lock()
                .unwrap()
                .get_mut(&start.pane)
                .and_then(VecDeque::pop_front);
            if let Some(Err(err)) = scripted {
                return Err(err);
            }
            let mut records = self.records.lock().unwrap();
            let existing = records.get(&start.pane).copied();
            if existing != previous {
                return Err(HolderError::Refused {
                    code: "pane_conflict".to_owned(),
                    message: format!(
                        "pane {} already has incarnation {existing:?}, not {previous:?}",
                        start.pane
                    ),
                });
            }
            let incarnation = self.next_incarnation.fetch_add(1, Ordering::Relaxed) + 1;
            records.insert(start.pane.clone(), incarnation);
            Ok(HolderReservation { incarnation })
        }
        fn start_reserved(
            &self,
            start: &HolderStart,
            _: HolderReservation,
            _: HolderRequest,
        ) -> Result<(), HolderError> {
            let scripted = self
                .start_outcomes
                .lock()
                .unwrap()
                .get_mut(&start.pane)
                .and_then(VecDeque::pop_front);
            scripted.unwrap_or(Ok(()))
        }
        fn cancel(&self, _: &HolderIntent, _: HolderRequest) -> Result<(), HolderError> {
            Ok(())
        }
        fn terminate(&self, pane: &str) -> Result<Option<u64>, HolderError> {
            self.terminates.lock().unwrap().push(pane.to_owned());
            if let Some(scripted) = self
                .terminate_outcomes
                .lock()
                .unwrap()
                .get_mut(pane)
                .and_then(VecDeque::pop_front)
            {
                return scripted;
            }
            match self.records.lock().unwrap().get(pane).copied() {
                Some(incarnation) => Ok(Some(incarnation)),
                None => Err(HolderError::NoPane {
                    message: format!("pane {pane} has no holder on this machine"),
                }),
            }
        }
        fn read(&self, _: &str, _: u16) -> Result<(String, bool), HolderError> {
            Ok(("$ ".to_owned(), false))
        }
        fn read_with_screen(&self, _: &str, _: u16, _: Duration) -> Result<PaneRead, HolderError> {
            Ok(PaneRead {
                body: PaneText {
                    text: "$ ".to_owned(),
                    truncated: false,
                },
                screen: None,
            })
        }
        fn read_styled(&self, _: &str, _: StyledRead) -> Result<(String, bool), HolderError> {
            Ok(("$ ".to_owned(), false))
        }
        fn read_visible(&self, _: &str) -> Result<String, HolderError> {
            Ok("$ ".to_owned())
        }
        fn scroll(&self, _: &str, _: Option<u64>) -> Result<HolderScroll, HolderError> {
            Ok(HolderScroll {
                offset_from_bottom: 0,
                max_offset_from_bottom: 0,
            })
        }
        fn processes(&self, _: &str, _: Duration) -> Result<HolderProcesses, HolderError> {
            Ok(HolderProcesses {
                shell: 42,
                foreground: Some(HolderForeground {
                    group: 42,
                    members: vec![(42, "zsh".to_owned())],
                    folders: Some(Vec::new()),
                }),
            })
        }
        fn process(
            &self,
            _: &str,
            _: u32,
            _: Duration,
        ) -> Result<Option<HolderProcess>, HolderError> {
            Ok(None)
        }
        fn proof(&self, _: &str) -> Result<HolderProof, HolderError> {
            Ok(HolderProof {
                incarnation: 1,
                program: 42,
                started: 1,
            })
        }
        fn input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError> {
            let text = match input {
                PaneInput::Bytes(b) | PaneInput::Paste(b) => {
                    String::from_utf8_lossy(&b).into_owned()
                }
                PaneInput::Keys(_) => String::new(),
            };
            self.typed.0.lock().unwrap().push((pane.to_owned(), text));
            self.typed.1.notify_all();
            Ok(())
        }
        fn letter(
            &self,
            _: &str,
            _: Vec<PaneInput>,
            _: PaneInput,
            _: Duration,
        ) -> Result<(), HolderError> {
            Ok(())
        }
        fn recovered(&self, _: Duration) -> Result<HolderRecovery, HolderError> {
            Ok(self.recovery.clone())
        }
        fn watch_ends(&self, _: PaneEnded) {}
        fn watch_facts(&self, _: PaneFactsSink) {}
        fn set_rules(&self, _: &str, _: Option<ScreenRules>) -> Result<(), HolderError> {
            Ok(())
        }
    }

    pub(in crate::engine::own) fn write_saved_session(
        engine_dir: &Path,
        cwd: &str,
        panes: &[(&str, Option<(&str, &str)>)],
    ) {
        std::fs::create_dir_all(engine_dir).unwrap();
        let tabs: Vec<serde_json::Value> = panes
            .iter()
            .enumerate()
            .map(|(idx, (pane_id, agent))| {
                let tab_id = format!("h1:t{}", idx + 1);
                serde_json::json!({
                    "id": tab_id,
                    "label": format!("tab-{}", idx + 1),
                    "focused": pane_id,
                    "zoomed": false,
                    "root": { "type": "pane", "id": pane_id },
                    "panes": [{
                        "id": pane_id,
                        "cwd": cwd,
                        "label": null,
                        "tokens": {},
                        "agent": agent.map(|(kind, session)| serde_json::json!({
                            "kind": kind,
                            "name": null,
                            "session": session,
                        }))
                    }]
                })
            })
            .collect();
        let saved = serde_json::json!({
            "format": 1,
            "workspace_numbers": 1,
            "focused_workspace": "h1",
            "workspaces": [{
                "id": "h1",
                "label": "test",
                "tokens": {},
                "worktree": null,
                "active_tab": "h1:t1",
                "tab_numbers": panes.len(),
                "pane_numbers": panes.len(),
                "tabs": tabs,
            }]
        });
        std::fs::write(
            engine_dir.join("session.json"),
            serde_json::to_string_pretty(&saved).unwrap(),
        )
        .unwrap();
    }

    fn make_place(root: &Path) -> Place {
        let engine_dir = root.join("engine");
        let home_dir = root.join("home");
        std::fs::create_dir_all(&home_dir).unwrap();
        let home = hide_platform::path::to_wire(&home_dir).unwrap();
        Place {
            engine_dir,
            home,
            node: Arc::new(StubNode),
            windows: false,
            definitions: Arc::new(Catalog::read(Vec::new())),
            launches: Arc::new(BTreeMap::new()),
            carried: Default::default(),
            switched: false,
        }
    }

    fn lock_timeout() -> HolderError {
        HolderError::Refused {
            code: "holder_start_failed".to_owned(),
            message: "the records' lock was held for 5 s".to_owned(),
        }
    }

    #[test]
    fn transient_restore_failures_are_retried_bounded_times_and_permanent_or_unanswered_are_not() {
        let root = tempfile::tempdir().unwrap();
        let place = make_place(root.path());
        write_saved_session(
            &place.engine_dir,
            &place.home,
            &[
                ("h1:p1", None),
                ("h1:p2", None),
                ("h1:p3", None),
                ("h1:p4", None),
            ],
        );
        let holders = RetryHolders::new(HolderRecovery::default(), 100);
        // p1: fails twice transiently, succeeds on 3rd attempt -> recovered!
        holders.script_reserve(
            "h1:p1",
            vec![Err(lock_timeout()), Err(lock_timeout()), Ok(())],
        );
        // p2: fails persistently with transient error -> stops at RESTORE_START_ATTEMPTS (3).
        holders.script_reserve(
            "h1:p2",
            vec![
                Err(lock_timeout()),
                Err(lock_timeout()),
                Err(lock_timeout()),
                Ok(()),
            ],
        );
        // p3: unanswered start -> must NEVER retry automatically (1 attempt only).
        holders.script_start(
            "h1:p3",
            vec![Err(HolderError::Unreachable {
                message: "the holder said nothing within 10 s".to_owned(),
            })],
        );
        // p4: permanent refusal (Liveness::Unknown / holder_unconfirmed) -> 1 attempt only.
        holders.script_reserve(
            "h1:p4",
            vec![Err(HolderError::Refused {
                code: "holder_unconfirmed".to_owned(),
                message: "earlier holder liveness unknown".to_owned(),
            })],
        );

        let engine = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        let session = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
        let failed = |pane_id: &str| {
            session
                .panes
                .iter()
                .find(|p| p.pane_id == pane_id)
                .unwrap()
                .restore_error
                .is_some()
        };
        assert!(!failed("h1:p1"), "p1 must recover on attempt 3");
        assert!(failed("h1:p2"), "p2 must fail after bounded retries");
        assert!(failed("h1:p3"), "p3 unanswered must fail without retry");
        assert!(
            failed("h1:p4"),
            "p4 permanent refusal must fail without retry"
        );

        assert_eq!(holders.reserve_count("h1:p1"), 3);
        assert_eq!(holders.reserve_count("h1:p2"), RESTORE_START_ATTEMPTS);
        assert_eq!(holders.reserve_count("h1:p3"), 1);
        assert_eq!(holders.reserve_count("h1:p4"), 1);
    }

    #[test]
    fn retry_failed_pane_settles_stale_record_starts_fresh_holder_and_resumes_saved_agent() {
        let root = tempfile::tempdir().unwrap();
        let place = make_place(root.path());
        let session_id = "00000000-0000-4000-8000-000000000001";
        write_saved_session(
            &place.engine_dir,
            &place.home,
            &[("h1:p1", Some(("claude-code", session_id)))],
        );
        let recovery = HolderRecovery {
            recoverable: vec![RecoverablePane {
                pane: "h1:p1".to_owned(),
                cwd: Some(place.home.clone()),
                incarnation: 3600,
            }],
            ..HolderRecovery::default()
        };
        let holders = RetryHolders::new(recovery, 3600);
        // All 3 restore attempts succeed at reserve (writing 3601, 3602, 3603)
        // and fail at start_reserved, leaving h1:p1 failed with incarnation 3603.
        holders.script_start(
            "h1:p1",
            vec![
                Err(lock_timeout()),
                Err(lock_timeout()),
                Err(lock_timeout()),
            ],
        );

        let engine = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        let before = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
        assert!(
            before
                .panes
                .iter()
                .find(|p| p.pane_id == "h1:p1")
                .unwrap()
                .restore_error
                .is_some(),
            "pane must start failed after 3 restore failures"
        );
        assert_eq!(
            holders.reserve_previous("h1:p1"),
            vec![Some(3600), Some(3601), Some(3602)],
            "each retry must advance previous to the incarnation reserved by the failed attempt"
        );

        // Now operator clicks Retry: start_outcomes queue is drained so start succeeds.
        holders.terminates.lock().unwrap().clear();
        engine
            .retry_failed_pane(Wait::Each(Duration::from_secs(10)), "h1:p1")
            .expect("retry_failed_pane must succeed");

        assert!(
            holders
                .terminates
                .lock()
                .unwrap()
                .iter()
                .any(|p| p == "h1:p1"),
            "retry must settle any stale record before reserving"
        );
        assert_eq!(
            holders.reserve_previous("h1:p1").last().copied(),
            Some(Some(3603)),
            "retry must pass the last reserved incarnation as previous"
        );

        let after = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
        assert_eq!(
            after
                .panes
                .iter()
                .find(|p| p.pane_id == "h1:p1")
                .unwrap()
                .restore_error,
            None,
            "retry must clear restore_error"
        );

        // Saved Claude Code conversation must resume in the recovered pane.
        let resumed_line = holders
            .wait_for_typed("h1:p1", session_id, Duration::from_secs(5))
            .expect("saved Claude Code session resume line must be typed");
        assert!(
            resumed_line.contains("claude") && resumed_line.contains(session_id),
            "unexpected resume line: {resumed_line}"
        );
    }

    #[test]
    fn retry_failed_pane_recovers_non_restore_failed_pane_from_settled_incarnation() {
        let root = tempfile::tempdir().unwrap();
        let place = make_place(root.path());
        write_saved_session(&place.engine_dir, &place.home, &[("h1:p1", None)]);
        let holders = RetryHolders::new(HolderRecovery::default(), 400);
        // The new tab's pane (h1:p2) reserves incarnation 402, then fails start_reserved
        // asynchronously via OnFailure::Mark (no restore path ever saw it).
        holders.script_start("h1:p2", vec![Err(lock_timeout())]);

        let engine =
            OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place.clone()).unwrap();
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        let (changed_tx, changed_rx) = std::sync::mpsc::channel::<()>();
        *engine.shared.wake.lock().unwrap() = Some(Arc::new(move || {
            let _ = changed_tx.send(());
        }));

        let (_, pane_id) = engine
            .create_tab(
                Wait::Each(Duration::from_secs(5)),
                "h1",
                &place.home,
                "new",
                true,
                Env::new(),
            )
            .unwrap();
        assert_eq!(pane_id, "h1:p2");

        // Wait on the engine's change notification for start_after_answer to mark h1:p2 failed.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let session = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
            if session
                .panes
                .iter()
                .find(|p| p.pane_id == pane_id)
                .is_some_and(|p| p.restore_error.is_some())
            {
                break;
            }
            let left = deadline
                .checked_duration_since(Instant::now())
                .expect("new tab pane did not fail in time");
            let _ = changed_rx.recv_timeout(left);
        }

        // Retry settles the existing record via terminate() -> Ok(Some(402)) and
        // reserves with previous=Some(402) instead of hitting pane_conflict on None.
        engine
            .retry_failed_pane(Wait::Each(Duration::from_secs(10)), &pane_id)
            .expect("non-restore failed pane retry must succeed");

        assert_eq!(
            holders.reserve_previous(&pane_id),
            vec![None, Some(402)],
            "retry must replace the settled record's incarnation from terminate()"
        );
        let after = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
        assert_eq!(
            after
                .panes
                .iter()
                .find(|p| p.pane_id == pane_id)
                .unwrap()
                .restore_error,
            None
        );
    }

    #[test]
    fn retry_failed_pane_refuses_when_older_node_terminate_hides_incarnation() {
        let root = tempfile::tempdir().unwrap();
        let place = make_place(root.path());
        write_saved_session(&place.engine_dir, &place.home, &[("h1:p1", None)]);
        let holders = RetryHolders::new(HolderRecovery::default(), 500);
        holders.script_reserve(
            "h1:p1",
            vec![Err(HolderError::Refused {
                code: "holder_unconfirmed".to_owned(),
                message: "earlier holder liveness unknown".to_owned(),
            })],
        );

        let engine = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        // Older device node answers PaneCall::Terminate with null -> Ok(None).
        holders.script_terminate("h1:p1", vec![Ok(None)]);
        let before_reserves = holders.reserve_count("h1:p1");
        let err = engine
            .retry_failed_pane(Wait::Each(Duration::from_secs(5)), "h1:p1")
            .expect_err("older node hiding settled incarnation must refuse retry");
        assert!(
            matches!(err, EngineError::Refused { ref code, .. } if code == "device_update_required"),
            "expected device_update_required refusal, got {err:?}"
        );
        assert_eq!(
            holders.reserve_count("h1:p1"),
            before_reserves,
            "retry must not call reserve(None) when terminate() hid the incarnation"
        );
    }

    #[test]
    fn restored_claude_resumes_at_once_while_codex_and_based_on_copy_wait_for_kit_answer() {
        let root = tempfile::tempdir().unwrap();
        let catalog = Catalog::read(vec![hide_agent_adapter::definition::UserFile::Text {
            name: "mycodex.toml".to_owned(),
            text: concat!(
                "schema = 1\n",
                "id = \"mycodex\"\n",
                "name = \"My Codex\"\n",
                "based_on = \"codex\"\n",
                "executables = [\"mycodex\"]\n",
            )
            .to_owned(),
        }]);
        let s_claude = "00000000-0000-4000-8000-000000000010";
        let s1 = "00000000-0000-4000-8000-000000000011";
        let s2 = "00000000-0000-4000-8000-000000000012";
        let mut launches = BTreeMap::new();
        launches.insert(
            "h1:p3".to_owned(),
            PaneLaunch {
                pending: false,
                start: 0,
                kind: "mycodex".to_owned(),
                name: String::new(),
                choice: hide_agent_adapter::LaunchChoice {
                    model: Some("gpt-5.4".to_owned()),
                    effort: Some("high".to_owned()),
                },
                profile: None,
                session: Some(s2.to_owned()),
            },
        );
        let mut place = make_place(root.path());
        place.definitions = Arc::new(catalog);
        place.launches = Arc::new(launches);
        write_saved_session(
            &place.engine_dir,
            &place.home,
            &[
                ("h1:p1", Some(("claude-code", s_claude))),
                ("h1:p2", Some(("codex", s1))),
                ("h1:p3", Some(("mycodex", s2))),
            ],
        );
        let holders = RetryHolders::new(HolderRecovery::default(), 600);
        let engine = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        // Claude resumes immediately without waiting for Codex kit answer.
        let line_claude = holders
            .wait_for_typed("h1:p1", s_claude, Duration::from_secs(10))
            .expect("claude resume typed without waiting for kit");
        assert!(
            line_claude.contains(&format!("claude --resume {s_claude}")),
            "claude must resume immediately: {line_claude:?}"
        );
        // Codex panes wait safely (nothing typed, NOT marked not_resumed).
        assert!(
            engine
                .session(Wait::Each(Duration::from_secs(5)))
                .unwrap()
                .not_resumed()
                .is_empty(),
            "waiting Codex panes must not be marked not_resumed before kit answers"
        );
        assert!(
            holders
                .typed
                .0
                .lock()
                .unwrap()
                .iter()
                .all(|(pane, _)| pane == "h1:p1"),
            "Codex panes must wait until set_codex_daemon is called"
        );

        // Once the kit answers Present, both Codex and the based_on = "codex"
        // copy (with its saved model/effort choice) resume with --no-daemon.
        engine.set_codex_daemon(crate::codex_launch::CodexDaemon::Present);

        let line1 = holders
            .wait_for_typed("h1:p2", s1, Duration::from_secs(10))
            .expect("codex resume typed after set_codex_daemon");
        let line2 = holders
            .wait_for_typed("h1:p3", s2, Duration::from_secs(10))
            .expect("based_on = codex resume typed after set_codex_daemon");
        assert!(
            line1.contains(&format!("codex --no-daemon resume {s1}")),
            "restored codex must pass --no-daemon: {line1:?}"
        );
        assert!(
            line2.contains(&format!("mycodex --no-daemon resume {s2}"))
                && line2.contains("--model gpt-5.4")
                && line2.contains("model_reasoning_effort=high"),
            "restored based_on = codex copy must pass --no-daemon and saved launch choice: {line2:?}"
        );
    }

    #[test]
    fn restored_older_codex_omits_no_daemon_and_unread_kit_answer_ends_wait_clearly() {
        let s_old = "00000000-0000-4000-8000-000000000021";
        let root_old = tempfile::tempdir().unwrap();
        let place_old = make_place(root_old.path());
        write_saved_session(
            &place_old.engine_dir,
            &place_old.home,
            &[("h1:p1", Some(("codex", s_old)))],
        );
        let holders_old = RetryHolders::new(HolderRecovery::default(), 700);
        let engine_old =
            OwnEngine::open(Arc::clone(&holders_old) as Arc<dyn PaneHolders>, place_old).unwrap();
        engine_old.wait_restored(Duration::from_secs(10)).unwrap();
        engine_old.set_codex_daemon(crate::codex_launch::CodexDaemon::Unsupported);
        let line_old = holders_old
            .wait_for_typed("h1:p1", s_old, Duration::from_secs(10))
            .expect("older codex resume typed");
        assert!(
            line_old.contains(&format!("codex resume {s_old}"))
                && !line_old.contains("--no-daemon"),
            "confirmed older codex must resume without --no-daemon: {line_old:?}"
        );

        let s_unread = "00000000-0000-4000-8000-000000000022";
        let root_unread = tempfile::tempdir().unwrap();
        let place_unread = make_place(root_unread.path());
        write_saved_session(
            &place_unread.engine_dir,
            &place_unread.home,
            &[("h1:p1", Some(("codex", s_unread)))],
        );
        let holders_unread = RetryHolders::new(HolderRecovery::default(), 800);
        let engine_unread = OwnEngine::open(
            Arc::clone(&holders_unread) as Arc<dyn PaneHolders>,
            place_unread,
        )
        .unwrap();
        let changed = Arc::new((Mutex::new(0usize), Condvar::new()));
        let signal = Arc::clone(&changed);
        engine_unread.changes(Arc::new(move || {
            let mut count = signal.0.lock().unwrap();
            *count += 1;
            signal.1.notify_all();
        }));
        engine_unread
            .wait_restored(Duration::from_secs(10))
            .unwrap();

        // Wait until the restore pass has parked the Codex pane, then deliver
        // an explicit Unknown answer from the kit (codex_daemon: None).
        engine_unread.set_codex_daemon(crate::codex_launch::CodexDaemon::Unknown);

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = changed.0.lock().unwrap();
        loop {
            let session = engine_unread
                .session(Wait::Each(Duration::from_secs(5)))
                .unwrap();
            if let Some(left) = session.not_resumed().iter().find(|n| n.pane_id == "h1:p1") {
                assert_eq!(left.why, CODEX_UNREAD_WHY);
                assert!(
                    !left.why.contains("could not be typed")
                        && !left.why.contains(crate::codex_launch::CAPABILITY_UNKNOWN),
                    "reason must be operator-readable, got {left:?}"
                );
                break;
            }
            let left_time = deadline
                .checked_duration_since(Instant::now())
                .expect("unread codex must settle as not_resumed once kit answers None");
            let (next, _) = changed.1.wait_timeout(seen, left_time).unwrap();
            seen = next;
        }
        assert!(
            holders_unread.typed.0.lock().unwrap().is_empty(),
            "unread codex must never type a bare resume line"
        );
    }

    #[test]
    fn late_codex_resume_skips_conversation_opened_elsewhere_while_waiting() {
        let s1 = "00000000-0000-4000-8000-000000000031";
        let root = tempfile::tempdir().unwrap();
        let place = make_place(root.path());
        write_saved_session(
            &place.engine_dir,
            &place.home,
            &[("h1:p1", Some(("codex", s1))), ("h1:p2", None)],
        );
        let holders = RetryHolders::new(HolderRecovery::default(), 900);
        let engine = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
        let changed = Arc::new((Mutex::new(0usize), Condvar::new()));
        let signal = Arc::clone(&changed);
        engine.changes(Arc::new(move || {
            let mut count = signal.0.lock().unwrap();
            *count += 1;
            signal.1.notify_all();
        }));
        engine.wait_restored(Duration::from_secs(10)).unwrap();

        // Wait until restore_agents parked h1:p1 into codex_resumes.waiting.
        let park_deadline = Instant::now() + Duration::from_secs(10);
        while !engine
            .shared
            .codex_resumes
            .lock()
            .unwrap()
            .waiting
            .iter()
            .any(|r| r.pane == "h1:p1")
        {
            assert!(Instant::now() < park_deadline, "h1:p1 never parked");
            std::thread::yield_now();
        }

        // Meanwhile another pane opens the same conversation.
        engine
            .report_agent_session(Wait::Each(Duration::from_secs(5)), "h1:p2", "codex", s1, 1)
            .unwrap();
        engine.set_codex_daemon(crate::codex_launch::CodexDaemon::Present);

        let deadline = Instant::now() + Duration::from_secs(10);
        let mut seen = changed.0.lock().unwrap();
        loop {
            let session = engine.session(Wait::Each(Duration::from_secs(5))).unwrap();
            if let Some(left) = session.not_resumed().iter().find(|n| n.pane_id == "h1:p1") {
                assert_eq!(left.why, CONVERSATION_OPEN_ELSEWHERE_WHY);
                break;
            }
            let left_time = deadline
                .checked_duration_since(Instant::now())
                .expect("duplicate late resume must settle as not_resumed");
            let (next, _) = changed.1.wait_timeout(seen, left_time).unwrap();
            seen = next;
        }
        assert!(
            holders.typed.0.lock().unwrap().is_empty(),
            "conversation already open elsewhere must not be resumed twice"
        );
    }
}
