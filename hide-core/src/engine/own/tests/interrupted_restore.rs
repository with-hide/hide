//! A restore cut short: a shell that ends as it comes back, and a daemon that
//! dies between any two of the restore's steps. Whatever is cut, the next
//! start has every pane once and every conversation in one pane.
use super::*;
use crate::session_sync::NotResumed;
use hide_node_link::holders::{
    HolderForeground, HolderIntent, HolderRequest, HolderReservation, PaneEnded, PaneFactsSink,
    RecoverablePane, ScreenRules,
};
use std::sync::atomic::AtomicUsize;

/// The end of `pane`'s program as its node tells it.
fn end(holders: &Holders, pane: &str) {
    let told = holders.ends.lock().unwrap().clone();
    told.expect("the engine watches ends")(pane);
}

/// with-hide/hide#3901: the shell a restore opened ends before its agent is
/// resumed. The pane stays with the conversation, says it does not run, and
/// the next restore, which finds the record of a program that exited, resumes
/// it there; it used to close the pane both times.
#[test]
fn a_restored_shell_that_ends_at_once_keeps_its_conversation_for_the_next_restore() {
    let rebooted = Rebooted::claude_and_codex();
    let [claude, codex] = &rebooted.panes;
    let (holders, next) = rebooted.restart();
    // The first resume is on its way to its holder as the shell ends, with a
    // code of its own: a startup file that runs `exit` ends one so.
    let (admitted, outcome) = holders.hold_input();
    next.restored().unwrap();
    admitted.recv_timeout(Duration::from_secs(10)).unwrap();
    for pane in &rebooted.panes {
        end(&holders, pane);
    }
    outcome
        .send(Err(HolderError::Unreachable {
            message: "the pane's shell ended".to_owned(),
        }))
        .unwrap();

    let mut both = rebooted.panes.to_vec();
    both.sort();
    let mut there = listed(&next);
    there.sort();
    assert_eq!(there, both);
    let session = next.session(WAIT).unwrap();
    let left: Vec<NotResumed> = session.kept();
    assert_eq!(left.len(), 2, "both are said to be held: {left:?}");
    assert!(session.not_resumed().is_empty(), "neither is given up");
    for pane in &rebooted.panes {
        assert!(restore_error(&next, pane).is_some());
        assert!(saved_agent(&next, pane).is_some(), "{pane} keeps its agent");
    }
    drop(next);

    let holders = Arc::new(Holders::default());
    holders.idle_shell(53, "zsh");
    let place = rebooted.place.clone();
    let later = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
    later.set_codex_daemon(crate::codex_launch::CodexDaemon::Present);
    holders.hand(HolderRecovery {
        owner: 2,
        closed: rebooted.panes.to_vec(),
        exited: rebooted
            .panes
            .iter()
            .map(|pane| RecoverablePane {
                pane: pane.clone(),
                cwd: None,
                incarnation: 1,
            })
            .collect(),
        ..HolderRecovery::default()
    });
    later.restored().unwrap();
    for (pane, resume) in [
        (claude, "claude --resume s-claude"),
        (codex, "codex --no-daemon resume s-codex"),
    ] {
        assert!(
            holders.wait_typed(pane).starts_with(resume),
            "{pane}: {:?}",
            holders.typed(pane)
        );
        assert_eq!(restore_error(&later, pane), None);
    }
}

/// Whether each session made from the engine's says `pane` failed and keeps
/// its conversation: this machine's, and a device's under this core.
fn says_kept(engine: &OwnEngine, pane: &str) -> [(bool, bool); 2] {
    let state = engine.session(WAIT).unwrap();
    let local = state.project();
    let (remote, _) = state.project_remote("mini", local.clone()).unwrap();
    let here = local.panes.iter().find(|held| held.pane_id == pane);
    let there = remote
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.checkouts)
        .flat_map(|checkout| &checkout.tabs)
        .flat_map(|tab| &tab.panes)
        .find(|held| held.id == crate::address::scoped_pane_id("mini", pane));
    let (here, there) = (here.unwrap(), there.unwrap());
    [
        (here.failed_terminal_id.is_some(), here.conversation_kept),
        (there.failed_terminal_id.is_some(), there.conversation_kept),
    ]
}

/// A pane whose shell ended under its restore says its conversation is kept,
/// and Retry types that conversation's resume into a new shell.
#[test]
fn a_kept_pane_says_so_and_retry_resumes_its_conversation() {
    let rebooted = Rebooted::claude_and_codex();
    let (holders, next) = rebooted.restart();
    let (admitted, outcome) = holders.hold_input();
    next.restored().unwrap();
    admitted.recv_timeout(Duration::from_secs(10)).unwrap();
    for pane in &rebooted.panes {
        end(&holders, pane);
    }
    outcome
        .send(Err(HolderError::Unreachable {
            message: "the pane's shell ended".to_owned(),
        }))
        .unwrap();

    let [claude, codex] = &rebooted.panes;
    for (pane, resume) in [
        (claude, "claude --resume s-claude"),
        (codex, "codex --no-daemon resume s-codex"),
    ] {
        assert_eq!(says_kept(&next, pane), [(true, true); 2], "{pane}");
        let before = holders.typed(pane).len();
        next.retry_failed_pane(WAIT, pane).unwrap();
        settles("the retry types the resume", || {
            holders.typed(pane)[before..].starts_with(resume)
        });
        assert_eq!(says_kept(&next, pane), [(false, false); 2], "{pane}");
    }
}

/// The core of a daemon over the engine of `rebooted`: the Codex pane's agent
/// is registered as the parent of the Claude Code pane's, watches it and has a
/// letter waiting for it.
struct Family {
    // Stopped first, while what it works on is there.
    _worker: crate::delivery::worker::Worker,
    client: crate::delivery::worker::Client,
    runtime: Arc<Mutex<crate::runtime::Runtime>>,
    _root: tempfile::TempDir,
}

const PARENT: &str = "agent-1";
const CHILD: &str = "agent-2";

impl Family {
    fn of(rebooted: &Rebooted) -> Self {
        use crate::coordination::AgentRecord;
        let root = tempfile::tempdir().unwrap();
        let (runtime, _, _, path) = crate::runtime::delivery::tests::fixture(root.path());
        let (worker, client) = crate::delivery::worker::Worker::store(
            Arc::downgrade(&runtime),
            crate::handle::ChangeNotifier::noop(),
            path,
        )
        .unwrap();
        let [claude, codex] = &rebooted.panes;
        let record = |id: &str, pane: &str, kind: &str, session: &str, parent: Option<&str>| {
            let actor = crate::delivery::Actor {
                pane_id: pane.into(),
                name: id.into(),
                kind: kind.into(),
                device_id: crate::node::TEST_NODE.into(),
                session: crate::engine::tokens::session_digest(session),
            };
            AgentRecord {
                id: id.into(),
                name: Some(id.into()),
                machine: actor.device_id.clone(),
                host_scope: "scope".into(),
                native_machine: "fixture-machine".into(),
                session: session.into(),
                instance: pane.into(),
                pane: pane.into(),
                parent: parent.map(Into::into),
                origin: None,
                project: None,
                actor,
                ended: false,
                ended_explicitly: false,
                terminal_id: None,
                forked: false,
                successor: None,
                end: None,
                said_at: None,
                child_turn: None,
            }
        };
        let mut ledger = crate::delivery::ledger::Ledger {
            agents: vec![
                record(PARENT, codex, "codex", "s-codex", None),
                record(CHILD, claude, "claude", "s-claude", Some(PARENT)),
            ],
            next_id: 3,
            ..Default::default()
        };
        let [parent, child] = [0, 1].map(|at: usize| ledger.agents[at].actor.clone());
        crate::delivery::mailbox::send(
            &mut ledger,
            &parent,
            &child,
            "waits",
            "go on",
            "request",
            None,
            1,
        )
        .unwrap();
        crate::delivery::watch::start(&mut ledger, &parent, &child, 1).unwrap();
        ledger.validate().unwrap();
        runtime
            .lock()
            .unwrap()
            .publish_delivery(Arc::new(ledger), false);
        Self {
            _worker: worker,
            client,
            runtime,
            _root: root,
        }
    }

    /// The core reads `engine`'s session as its coordinator does, and the
    /// store passes on what the read ended.
    fn reads(&self, engine: &OwnEngine) {
        let session = engine.session(WAIT).unwrap();
        let node = crate::node::TEST_NODE;
        {
            let mut core = self.runtime.lock().unwrap();
            core.take_heal(node, engine, 1);
            core.note_healing(node, &session.healing, 1);
            core.observe_delivery_laid(node, &session.project(), Some("scope"), None);
        }
        self.client
            .submit(
                crate::delivery::worker::Effect::HumanClaim,
                Duration::from_secs(5),
            )
            .unwrap();
    }

    /// The live registrations of the child's conversation, each with its
    /// parent, and whether the letter to it still waits.
    fn child(&self) -> (Vec<(String, Option<String>)>, bool) {
        let ledger = self.runtime.lock().unwrap().delivery_state().unwrap();
        let live = ledger
            .agents
            .iter()
            .filter(|record| !record.ended && record.session == "s-claude")
            .map(|record| (record.id.clone(), record.parent.clone()))
            .collect();
        (
            live,
            ledger.letters[0].state == crate::delivery::ledger::State::Pending,
        )
    }

    /// Whether the parent still watches the child, and whether the watch
    /// reads it now.
    fn watched(&self) -> (bool, bool) {
        let mut core = self.runtime.lock().unwrap();
        let read = core
            .delivery_watch_work()
            .iter()
            .any(|work| work.observation.is_some());
        (core.delivery_state().unwrap().watches.len() == 1, read)
    }
}

/// The restart of `rebooted` in which the Claude Code pane's shell ends as its
/// resume is on its way, so the pane is kept.
fn kept_claude(rebooted: &Rebooted) -> (Arc<Holders>, OwnEngine<'static>) {
    let (holders, next) = rebooted.restart();
    let (admitted, outcome) = holders.hold_input();
    next.restored().unwrap();
    admitted.recv_timeout(Duration::from_secs(10)).unwrap();
    end(&holders, &rebooted.panes[0]);
    outcome
        .send(Err(HolderError::Unreachable {
            message: "the pane's shell ended".to_owned(),
        }))
        .unwrap();
    (holders, next)
}

/// with-hide/hide#4435: the shell of a child agent ends before the agent a
/// restart brings back has rested, and Retry goes on with the same
/// conversation in the same pane. It is the same agent, as after the restart
/// alone: under its parent, with the letter that waited for it and the watch
/// on it, both while its pane waits for Retry and after.
#[test]
fn retry_on_a_kept_pane_keeps_the_agents_parent_its_letters_and_its_watch() {
    let rebooted = Rebooted::claude_and_codex();
    let [claude, codex] = &rebooted.panes;
    let family = Family::of(&rebooted);
    let same = (vec![(CHILD.to_owned(), Some(PARENT.to_owned()))], true);
    let (holders, next) = kept_claude(&rebooted);
    settles("the parent's resume is typed", || {
        holders.typed(codex).starts_with("codex")
    });

    family.reads(&next);
    assert_eq!(family.child(), same, "while its pane waits for Retry");
    assert_eq!(family.watched(), (true, false));

    let before = holders.typed(claude).len();
    next.retry_failed_pane(WAIT, claude).unwrap();
    settles("the retry types the resume", || {
        holders.typed(claude)[before..].starts_with("claude --resume s-claude")
    });
    family.reads(&next);
    assert_eq!(family.child(), same, "after Retry");
    assert_eq!(family.watched(), (true, true));
}

/// The operator closes the kept pane instead of pressing Retry: nothing can
/// bring its agent back there, so its registration ends with the letter that
/// waited for it.
#[test]
fn closing_a_kept_pane_ends_the_registration_and_returns_its_letters() {
    let rebooted = Rebooted::claude_and_codex();
    let family = Family::of(&rebooted);
    let (_holders, next) = kept_claude(&rebooted);
    family.reads(&next);
    next.close_pane(WAIT, &rebooted.panes[0]).unwrap();
    family.reads(&next);
    assert_eq!(family.child(), (Vec::new(), false));
    assert_eq!(family.watched(), (false, false));
}

/// The same pane, but Retry cannot go on with the conversation, since its
/// folder is gone: its agent is not the pane's any more, and its registration
/// ends with the letter that waited for it.
#[test]
fn retry_that_does_not_resume_the_conversation_ends_the_registration() {
    let rebooted = Rebooted::claude_and_codex();
    let [claude, _] = &rebooted.panes;
    let family = Family::of(&rebooted);
    let (_holders, next) = kept_claude(&rebooted);
    family.reads(&next);

    std::fs::remove_dir_all(rebooted._root.path().join("repo")).unwrap();
    next.retry_failed_pane(WAIT, claude).unwrap();
    family.reads(&next);
    assert_eq!(family.child(), (Vec::new(), false));
}

/// A pane whose shell could not start, as with its folder or the holder
/// program gone, is not said to keep a conversation, though it holds an
/// agent: what is wrong has to be put right first. The agent is held all the
/// same, for Retry or the next restore, so its registration waits for it.
#[test]
fn a_pane_whose_shell_cannot_start_is_not_said_to_keep_its_conversation() {
    let rebooted = Rebooted::claude_and_codex();
    let holders = Arc::new(Holders::default());
    holders.refuse.store(true, Ordering::Release);
    let place = rebooted.place.clone();
    let next = OwnEngine::open(Arc::clone(&holders) as Arc<dyn PaneHolders>, place).unwrap();
    next.set_codex_daemon(crate::codex_launch::CodexDaemon::Present);
    holders.hand(HolderRecovery {
        owner: 1,
        ended: rebooted.panes.to_vec(),
        ..HolderRecovery::default()
    });
    next.restored().unwrap();
    for pane in &rebooted.panes {
        assert!(saved_agent(&next, pane).is_some(), "{pane} holds its agent");
        assert_eq!(says_kept(&next, pane), [(true, false); 2], "{pane}");
    }
    assert_eq!(next.session(WAIT).unwrap().kept().len(), 2);
}

/// What a person ends closes as it did: the shell under an agent that came
/// back and quit, and a shell alone.
#[test]
fn a_resumed_agent_that_quit_leaves_a_shell_whose_exit_closes_the_pane() {
    let (rebooted, holders, next) = resumed_after_reboot();
    let [claude, codex] = &rebooted.panes;
    holders.say(claude, &claude_at_prompt());
    settle_start(&next, claude);
    holders.say(claude, &claude_at_prompt());
    holders.say(claude, &PaneFacts::default());
    end(&holders, claude);
    assert_eq!(listed(&next), std::slice::from_ref(codex));
}

/// A saved session that could not be opened may be whole: the engine does not
/// open without it, since it would show no pane and save that over it. Once
/// the file opens again every pane is there. (A folder in its place stands in
/// for a file the system refuses to read, on every system alike.)
#[test]
fn a_saved_session_that_cannot_be_opened_is_left_for_the_next_start() {
    let rebooted = Rebooted::claude_and_codex();
    let path = hide_kit::layout::engine_session_in(&rebooted.place.engine_dir);
    let whole = path.with_extension("whole");
    std::fs::rename(&path, &whole).unwrap();
    std::fs::create_dir(&path).unwrap();
    let refused = OwnEngine::open(
        Arc::new(Holders::default()) as Arc<dyn PaneHolders>,
        rebooted.place.clone(),
    )
    .err()
    .expect("the engine does not open");
    assert!(refused.contains("session.json"), "{refused}");
    assert!(path.is_dir(), "what is there stays in its place");

    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(&whole, &path).unwrap();
    let (_holders, next) = rebooted.restart();
    next.restored().unwrap();
    let mut both = rebooted.panes.to_vec();
    both.sort();
    let mut there = listed(&next);
    there.sort();
    assert_eq!(there, both);
}

/// A machine's panes as their holders and records keep them across daemons.
#[derive(Default)]
struct Machine {
    panes: Mutex<BTreeMap<String, Record>>,
    /// What no order of steps may do: a second shell under a pane, a
    /// conversation resumed where one already runs.
    wrong: Mutex<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Reserved,
    Runs,
    /// Its holder ended under it.
    Lost,
    /// Its program exited.
    Exited,
    /// A node ended it.
    Closed,
}

#[derive(Clone, Debug)]
struct Record {
    phase: Phase,
    incarnation: u64,
    /// The conversation the agent in its foreground runs.
    runs: Option<String>,
}

impl Machine {
    fn with(panes: &[(&str, Phase, Option<&str>)]) -> Arc<Self> {
        let machine = Self::default();
        for (pane, phase, runs) in panes {
            machine.panes.lock().unwrap().insert(
                (*pane).to_owned(),
                Record {
                    phase: *phase,
                    incarnation: 1,
                    runs: runs.map(str::to_owned),
                },
            );
        }
        Arc::new(machine)
    }

    fn wrong(&self, what: String) {
        self.wrong.lock().unwrap().push(what);
    }

    /// What a node that starts now finds of the records.
    fn recovery(&self) -> HolderRecovery {
        let mut found = HolderRecovery {
            owner: 1,
            ..HolderRecovery::default()
        };
        for (pane, record) in &*self.panes.lock().unwrap() {
            let replaceable = RecoverablePane {
                pane: pane.clone(),
                cwd: Some("/".to_owned()),
                incarnation: record.incarnation,
            };
            match record.phase {
                Phase::Runs => found.present.push(pane.clone()),
                Phase::Reserved | Phase::Lost => {
                    found.ended.push(pane.clone());
                    found.recoverable.push(replaceable);
                }
                Phase::Exited => {
                    found.closed.push(pane.clone());
                    found.exited.push(replaceable);
                }
                Phase::Closed => found.closed.push(pane.clone()),
            }
        }
        found
    }

    /// The facts of a pane as its holder says them.
    fn facts(record: &Record) -> PaneFacts {
        if record.runs.is_some() {
            claude_at_prompt()
        } else {
            shell_alone(1)
        }
    }
}

/// One daemon's holders of a [`Machine`], which lose the daemon at the call
/// numbered `cut`: the call lands on the machine or not, its answer and every
/// later call are lost with the daemon.
struct Daemon {
    machine: Arc<Machine>,
    cut: Option<(usize, bool)>,
    calls: AtomicUsize,
    dead: AtomicBool,
    buried: AtomicBool,
    /// Keeps the saved session as the daemon left it.
    at_death: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    given: (Mutex<bool>, Condvar),
    facts: Mutex<Option<PaneFactsSink>>,
}

fn lost() -> HolderError {
    HolderError::Unreachable {
        message: "the daemon died".to_owned(),
    }
}

impl Daemon {
    fn new(machine: &Arc<Machine>, cut: Option<(usize, bool)>) -> Arc<Self> {
        Arc::new(Self {
            machine: Arc::clone(machine),
            cut,
            calls: AtomicUsize::default(),
            dead: AtomicBool::default(),
            buried: AtomicBool::default(),
            at_death: Mutex::default(),
            given: Default::default(),
            facts: Mutex::default(),
        })
    }

    /// One call of the engine: `work` is what it does to the machine.
    fn call<T>(
        &self,
        work: impl FnOnce(&mut BTreeMap<String, Record>) -> Result<T, HolderError>,
    ) -> Result<T, HolderError> {
        // One at a time, as the records' lock has them, so the numbered call
        // is the last that lands.
        let mut panes = self.machine.panes.lock().unwrap();
        if self.dead.load(Ordering::Acquire) {
            return Err(lost());
        }
        let number = self.calls.fetch_add(1, Ordering::AcqRel);
        match self.cut {
            Some((cut, lands)) if cut == number => {
                if lands {
                    let _ = work(&mut panes);
                }
                self.dead.store(true, Ordering::Release);
                drop(panes);
                if let Some(at_death) = self.at_death.lock().unwrap().take() {
                    at_death();
                }
                self.buried.store(true, Ordering::Release);
                Err(lost())
            }
            _ => work(&mut panes),
        }
    }

    /// Says every running pane's facts, then what the node found: a holder
    /// followed as it is found says them before the restore reads the answer.
    fn recover(&self) {
        let sink = self.facts.lock().unwrap().clone().expect("facts watched");
        let panes = self.machine.panes.lock().unwrap().clone();
        for (pane, record) in &panes {
            if record.phase == Phase::Runs {
                sink(pane, &Machine::facts(record));
            }
        }
        *self.given.0.lock().unwrap() = true;
        self.given.1.notify_all();
    }
}

impl PaneHolders for Daemon {
    fn request(&self) -> Result<HolderRequest, HolderError> {
        Ok(HolderRequest {
            owner: 1,
            number: 1,
        })
    }
    fn retire(&self, _: HolderRequest) -> Result<(), HolderError> {
        self.call(|_| Ok(()))
    }
    fn reserve(
        &self,
        start: &HolderStart,
        previous: Option<u64>,
        _: HolderRequest,
    ) -> Result<HolderReservation, HolderError> {
        self.call(|panes| {
            let earlier = panes.get(&start.pane);
            if earlier.map(|record| record.incarnation) != previous
                || earlier.is_some_and(|record| record.phase == Phase::Runs)
            {
                self.machine.wrong(format!(
                    "{} reserved over {earlier:?} as {previous:?}",
                    start.pane
                ));
            }
            let incarnation = earlier.map_or(1, |record| record.incarnation + 1);
            panes.insert(
                start.pane.clone(),
                Record {
                    phase: Phase::Reserved,
                    incarnation,
                    runs: None,
                },
            );
            Ok(HolderReservation { incarnation })
        })
    }
    fn start_reserved(
        &self,
        start: &HolderStart,
        reserved: HolderReservation,
        _: HolderRequest,
    ) -> Result<(), HolderError> {
        self.call(|panes| {
            let record = panes.get_mut(&start.pane).expect("reserved first");
            if record.phase != Phase::Reserved || record.incarnation != reserved.incarnation {
                self.machine
                    .wrong(format!("{} started over {record:?}", start.pane));
            }
            record.phase = Phase::Runs;
            Ok(())
        })
    }
    fn cancel(&self, intent: &HolderIntent, _: HolderRequest) -> Result<(), HolderError> {
        self.terminate(&intent.pane).map(drop)
    }
    fn terminate(&self, pane: &str) -> Result<Option<u64>, HolderError> {
        self.call(|panes| {
            let record = panes.get_mut(pane).ok_or_else(|| HolderError::NoPane {
                message: pane.to_owned(),
            })?;
            record.phase = Phase::Closed;
            record.runs = None;
            Ok(Some(record.incarnation))
        })
    }
    fn processes(&self, pane: &str, _: Duration) -> Result<HolderProcesses, HolderError> {
        self.call(|panes| {
            let runs = panes.get(pane).is_some_and(|record| record.runs.is_some());
            let (group, name) = if runs { (77, "claude") } else { (52, "zsh") };
            Ok(HolderProcesses {
                shell: 52,
                foreground: Some(HolderForeground {
                    group,
                    members: vec![(group, name.to_owned())],
                    folders: Some(Vec::new()),
                }),
            })
        })
    }
    fn input(&self, pane: &str, input: PaneInput) -> Result<(), HolderError> {
        let line = String::from_utf8(shown(input)).unwrap();
        self.call(|panes| {
            let session = line
                .strip_prefix("claude --resume ")
                .and_then(|rest| rest.split(' ').next())
                .unwrap_or_else(|| panic!("only a resume is typed: {line:?}"))
                .to_owned();
            if let Some((other, _)) = panes
                .iter()
                .find(|(_, record)| record.runs.as_ref() == Some(&session))
            {
                self.machine
                    .wrong(format!("{session} resumed in {pane}, open in {other}"));
            }
            let record = panes.get_mut(pane).expect("a pane is typed into");
            if record.phase != Phase::Runs || record.runs.is_some() {
                self.machine
                    .wrong(format!("typed into {pane} over {record:?}"));
            }
            record.runs = Some(session);
            Ok(())
        })
    }
    fn recovered(&self, timeout: Duration) -> Result<HolderRecovery, HolderError> {
        let given = self.given.0.lock().unwrap();
        let (given, _) = self
            .given
            .1
            .wait_timeout_while(given, timeout, |given| !*given)
            .unwrap();
        assert!(*given, "the test hands the recovery");
        Ok(self.machine.recovery())
    }
    fn watch_ends(&self, _: PaneEnded) {}
    fn watch_facts(&self, sink: PaneFactsSink) {
        *self.facts.lock().unwrap() = Some(sink);
    }
    fn set_rules(&self, _: &str, _: Option<ScreenRules>) -> Result<(), HolderError> {
        Ok(())
    }

    // What no restore asks for.
    fn read(&self, _: &str, _: u16) -> Result<(String, bool), HolderError> {
        Err(lost())
    }
    fn read_with_screen(
        &self,
        _: &str,
        _: u16,
        _: Duration,
    ) -> Result<hide_node_link::holders::PaneRead, HolderError> {
        Err(lost())
    }
    fn read_styled(&self, _: &str, _: StyledRead) -> Result<(String, bool), HolderError> {
        Err(lost())
    }
    fn read_visible(&self, _: &str) -> Result<String, HolderError> {
        Err(lost())
    }
    fn scroll(&self, _: &str, _: Option<u64>) -> Result<HolderScroll, HolderError> {
        Err(lost())
    }
    fn process(
        &self,
        _: &str,
        _: u32,
        _: Duration,
    ) -> Result<Option<hide_node_link::holders::HolderProcess>, HolderError> {
        Err(lost())
    }
    fn proof(&self, _: &str) -> Result<hide_node_link::holders::HolderProof, HolderError> {
        Err(lost())
    }
    fn letter(
        &self,
        _: &str,
        _: Vec<PaneInput>,
        _: PaneInput,
        _: Duration,
    ) -> Result<(), HolderError> {
        Err(lost())
    }
}

/// What the saved session holds of a pane.
#[derive(Clone, Copy)]
enum Saved {
    Nothing,
    Shell,
    Agent(&'static str),
}

/// A pane a daemon left: its id, its record, the conversation in its
/// foreground, what the save holds of it, and whether it comes back.
type LeftPane = (&'static str, Phase, Option<&'static str>, Saved, bool);

/// Every kind of pane a daemon can leave.
const LEFT: [LeftPane; 9] = [
    ("h1:p1", Phase::Lost, None, Saved::Agent("s-1"), true),
    ("h1:p2", Phase::Lost, None, Saved::Shell, true),
    // An earlier restore started its shell and died before the resume.
    ("h1:p3", Phase::Runs, None, Saved::Agent("s-3"), true),
    ("h1:p4", Phase::Runs, Some("s-4"), Saved::Agent("s-4"), true),
    // Its shell ended under its agent (with-hide/hide#3901).
    ("h1:p5", Phase::Exited, None, Saved::Agent("s-5"), true),
    ("h1:p6", Phase::Exited, None, Saved::Shell, false),
    ("h1:p7", Phase::Closed, None, Saved::Agent("s-7"), false),
    // Made after the save: a start under way, and one that runs.
    ("h1:p8", Phase::Reserved, None, Saved::Nothing, true),
    ("h1:p9", Phase::Runs, None, Saved::Nothing, true),
];

/// Where the saved session stands as the daemon dies: as it was read, or with
/// every change so far.
#[derive(Clone, Copy, Debug)]
enum Save {
    Before,
    Caught,
}

/// Restores [`LEFT`], the daemon dying at `cut` when one is given, then again
/// whole, and holds the outcome to every pane once. How many calls the first
/// restore made.
fn restored_after(cut: Option<(usize, bool, Save)>) -> usize {
    let root = tempfile::tempdir().unwrap();
    let place = place(root.path());
    let folder = root.path().join("repo");
    for dir in [&home(&place), &folder] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let session = hide_kit::layout::engine_session_in(&place.engine_dir);
    let saved: Vec<_> = LEFT
        .iter()
        .filter_map(|(pane, _, _, saved, _)| match saved {
            Saved::Nothing => None,
            Saved::Shell => Some((*pane, None)),
            Saved::Agent(session) => Some((*pane, Some(("claude-code", *session)))),
        })
        .collect();
    restore::tests::write_saved_session(&place.engine_dir, &wire(&folder), &saved);
    let machine = Machine::with(&LEFT.map(|(pane, phase, runs, _, _)| (pane, phase, runs)));

    let first = Daemon::new(&machine, cut.map(|(at, lands, _)| (at, lands)));
    let engine =
        OwnEngine::open(Arc::clone(&first) as Arc<dyn PaneHolders>, place.clone()).unwrap();
    let kept = root.path().join("at-death.json");
    *first.at_death.lock().unwrap() = Some(Box::new({
        let shared = Arc::downgrade(&engine.shared);
        let (session, kept) = (session.clone(), kept.clone());
        move || {
            if let (Some((_, _, Save::Caught)), Some(shared)) = (cut, shared.upgrade()) {
                shared.saving.get().unwrap().flush(Duration::from_secs(5));
            }
            std::fs::copy(session, kept).unwrap();
        }
    }));
    first.recover();
    let running = |machine: &Machine| {
        let panes = machine.panes.lock().unwrap();
        panes
            .values()
            .filter_map(|record| record.runs.clone())
            .collect::<BTreeSet<_>>()
    };
    let conversations = BTreeSet::from(["s-1", "s-3", "s-4", "s-5"].map(str::to_owned));
    settles("the restore ends or its daemon dies", || {
        first.buried.load(Ordering::Acquire) || running(&machine) == conversations
    });
    engine.restored().unwrap();
    let died = first.buried.load(Ordering::Acquire);
    drop(engine);
    if died {
        // What the dying daemon wrote past its death never happened.
        std::fs::copy(&kept, &session).unwrap();
    }

    let second = Daemon::new(&machine, None);
    let engine =
        OwnEngine::open(Arc::clone(&second) as Arc<dyn PaneHolders>, place.clone()).unwrap();
    second.recover();
    engine.restored().unwrap();
    settles("every conversation is open", || {
        running(&machine) == conversations
    });
    let mut back = listed(&engine);
    back.sort();
    let expected: Vec<String> = LEFT
        .iter()
        .filter(|(.., back)| *back)
        .map(|(pane, ..)| (*pane).to_owned())
        .collect();
    assert_eq!(back, expected, "each pane is laid out once: {cut:?}");
    for pane in &expected {
        assert_eq!(restore_error(&engine, pane), None, "{pane}: {cut:?}");
        let panes = machine.panes.lock().unwrap();
        assert_eq!(panes[pane].phase, Phase::Runs, "{pane}: {cut:?}");
    }
    let wrong = machine.wrong.lock().unwrap();
    assert!(wrong.is_empty(), "{cut:?}: {wrong:?}");
    first.calls.load(Ordering::Acquire)
}

/// The daemon dies at each call its restore makes, before the call lands and
/// after it, with the saved session as it was read and with every change
/// written: the next restore has every pane once, its shell once, and every
/// conversation open in one pane.
#[test]
fn a_daemon_that_dies_at_any_step_of_a_restore_leaves_every_pane_once() {
    let calls = restored_after(None);
    assert!(calls > 12, "a restore of every kind of pane: {calls} calls");
    let cuts: Vec<_> = (0..calls)
        .flat_map(|at| [(at, false), (at, true)])
        .flat_map(|(at, lands)| [(at, lands, Save::Before), (at, lands, Save::Caught)])
        .collect();
    let next = Mutex::new(cuts.into_iter());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                loop {
                    let cut = next.lock().unwrap().next();
                    let Some(cut) = cut else { break };
                    restored_after(Some(cut));
                }
            });
        }
    });
}
