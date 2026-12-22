//! A state folder's panes as a node finds them through their records: starts
//! that converge and stop at the cap, a pane that ends with no node there,
//! and the reconcile that adopts what its records name and leaves what it
//! cannot judge (PRD engine-bundle-2-pane-holder D-13, D-14, D-17, B2, B7,
//! B12, B13, B14).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use hide_holder_protocol::record::{
    self, EndReason, Identity, Liveness, PaneRecord, Phase, RECORD_FORMAT,
};
use hide_holder_protocol::{PROTOCOL_VERSION, Size};
use hide_kit::layout;
use hide_kit::panes::{
    ENDED_KEPT, HOLDER_CAP, Judgment, Panes, RECONCILE_BUDGET, START_LIMIT, StartRefusal,
    StartRequest, Started,
};
use hide_node::terminal::holder::RECONCILE_ROUNDS;

use crate::role::GO;
use crate::support::{
    HANG_LIMIT, Holder, Home, PIDS_FILE, ROLE, Running, current_version, node_theme, pids_in, role_program,
    shell, source, start_with, wait_until,
};

static EVENTS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

fn sink(event: serde_json::Value) {
    EVENTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(event);
}

/// A private HOME with one state folder. Dropping it ends every holder its
/// records name, and on Unix what each pane's program left, by pid and start
/// time.
struct Folder {
    home: Home,
    state: PathBuf,
    panes: Panes,
    owner: Option<hide_kit::panes::Owner>,
}

impl Folder {
    fn new() -> Self {
        let home = Home::new();
        let state = home.path().join("s");
        let panes = Panes::open(home.path(), &state, sink).unwrap();
        let owner = Some(panes.acquire(Duration::from_secs(5)).unwrap());
        Self {
            home,
            state,
            panes,
            owner,
        }
    }

    fn owner(&self) -> &hide_kit::panes::Owner {
        self.owner.as_ref().expect("the fixture owns its records")
    }

    fn request(
        &self,
        pane: &str,
        program: Vec<OsString>,
        env: Vec<(OsString, OsString)>,
    ) -> StartRequest {
        StartRequest {
            pane: pane.to_owned(),
            program,
            cwd: self.home.path().to_owned(),
            env,
            size: Size { rows: 24, cols: 80 },
            theme: node_theme(),
        }
    }

    /// A pane whose program plays `role`, writing its pids to `pids` and
    /// waiting for `go` when the role does.
    fn role_request(&self, pane: &str, role: &str) -> StartRequest {
        self.request(
            pane,
            role_program(role),
            vec![
                (ROLE.into(), role.into()),
                (PIDS_FILE.into(), self.pids().into()),
                (GO.into(), self.go().into()),
            ],
        )
    }

    fn pids(&self) -> PathBuf {
        self.home.path().join("pids")
    }

    fn go(&self) -> PathBuf {
        self.home.path().join("go")
    }

    fn start(&self, request: &StartRequest) -> PaneRecord {
        match self.panes.start(self.owner(), request, &source()) {
            Ok(Started::Started(record)) => record,
            other => panic!("the pane did not start: {other:?}"),
        }
    }

    fn record(&self, pane: &str) -> PaneRecord {
        self.panes
            .record(pane)
            .unwrap()
            .expect("the pane has a record")
    }

    /// A holder started the way a node starts one, at this state folder's
    /// socket for `pane`, with no record of its own: a test writes the record
    /// that names it.
    fn bare_holder(
        &self,
        pane: &str,
        program: &[OsString],
        environment: &[(&str, &OsString)],
    ) -> Holder {
        let folder = self.home.prepare(current_version(), &source());
        let socket = layout::holder_socket(&self.state, pane);
        let holder = match start_with(
            &folder.program,
            &socket,
            program,
            environment,
            &folder.dir,
            self.home.path(),
        ) {
            crate::support::Start::Ready(holder) => holder,
            crate::support::Start::Failed(reason) => panic!("the holder did not start: {reason}"),
        };
        drop(folder);
        holder
    }

    fn write(&self, record: &PaneRecord) {
        record::write(&layout::pane_record(&self.state, &record.pane), record).unwrap();
    }

    /// A record as a start reserves one.
    fn reserved(&self, pane: &str, phase: Phase) -> PaneRecord {
        PaneRecord {
            format: RECORD_FORMAT,
            pane: pane.to_owned(),
            owner: self.panes.owner().to_owned(),
            incarnation: 1,
            phase,
            protocol: PROTOCOL_VERSION,
            version_folder: String::new(),
            spec: String::new(),
            reservation: None,
            reserved_at_unix_ms: record::now_unix_ms(),
            boot: hide_platform::process::boot_id().ok(),
            holder: None,
            program: None,
            end: None,
        }
    }

    fn events(&self, name: &str) -> Vec<serde_json::Value> {
        EVENTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|event| {
                event["state_dir"] == serde_json::json!(self.state) && event["event"] == name
            })
            .cloned()
            .collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let Ok(entries) = std::fs::read_dir(layout::pane_records(&self.state)) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(Some(record)) = record::read(&entry.path()) else {
                continue;
            };
            if let Some(holder) = record.holder
                && holder.judge() == Liveness::Runs
            {
                let _ = hide_platform::process::kill_tree(holder.pid);
            }
            #[cfg(unix)]
            if let Some(program) = record.program
                && let Ok(mut session) =
                    hide_platform::process::Session::left_by(program.pid, program.started)
            {
                let _ = session.end(Duration::from_secs(5));
            }
        }
    }
}

fn identity(process: &Running) -> Identity {
    Identity::of(process.pid).expect("the process runs")
}

fn running(pids: Vec<u32>) -> Vec<Running> {
    pids.into_iter()
        .map(|pid| Running::of(pid).unwrap_or_else(|| panic!("process {pid} ended early")))
        .collect()
}

fn end_reason(record: &PaneRecord) -> EndReason {
    record
        .end
        .as_ref()
        .expect("the record says why it ended")
        .reason
}

/// The processes running a version folder's holder under `home`, a test's
/// own.
/// The holders running under `home`: the processes running a holder's
/// program, less those a found holder started. A holder's child runs the
/// holder's program between its fork and its exec, so it is no second holder
/// (with-hide/hide-private#498).
fn holders_in(home: &Path) -> Vec<u32> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(layout::holders_root(home))
        .unwrap()
        .flatten()
    {
        let program = entry.path().join(hide_kit::holders::program_name());
        let Ok(file) = hide_platform::fs::identity::file_id(&program) else {
            continue;
        };
        found.extend(hide_platform::process::running(&file).unwrap());
    }
    let started_by_one = |pid: &u32| {
        hide_platform::process::parent_of(*pid).is_ok_and(|parent| found.contains(&parent))
    };
    found
        .iter()
        .copied()
        .filter(|pid| !started_by_one(pid))
        .collect()
}

#[test]
fn starts_of_one_pane_at_once_converge_on_one_holder_which_ends_when_closed() {
    let folder = Folder::new();
    let request = folder.request("p1", shell(), Vec::new());
    let source = source();
    let answers: Vec<Result<Started, StartRefusal>> = thread::scope(|scope| {
        let starts: Vec<_> = (0..4)
            .map(|_| scope.spawn(|| folder.panes.start(folder.owner(), &request, &source)))
            .collect();
        starts
            .into_iter()
            .map(|start| start.join().unwrap())
            .collect()
    });
    let started: Vec<&PaneRecord> = answers
        .iter()
        .filter_map(|answer| match answer {
            Ok(Started::Started(record)) => Some(record),
            _ => None,
        })
        .collect();
    assert_eq!(started.len(), 1, "{answers:?}");
    for answer in &answers {
        match answer {
            Ok(Started::Started(record) | Started::Existing(record)) => {
                assert_eq!(record.incarnation, started[0].incarnation, "{answers:?}");
            }
            Err(StartRefusal::Uncertain(_)) => {}
            other => panic!("a concurrent same-intent start was refused: {other:?}"),
        }
    }
    let socket = layout::holder_socket(&folder.state, "p1");
    let holder = folder
        .record("p1")
        .holder
        .expect("the holder wrote itself in");
    assert_eq!(holders_in(folder.home.path()), vec![holder.pid]);
    // The same pane id with another command is another intent, refused.
    let other = folder.request("p1", role_program("flood"), Vec::new());
    assert!(
        matches!(
            folder.panes.start(folder.owner(), &other, &source),
            Err(StartRefusal::Conflict(_))
        ),
        "a second command took pane p1"
    );

    let ended = folder.panes.close(folder.owner(), "p1").unwrap();
    assert_eq!(ended.phase, Phase::Ended, "{ended:?}");
    assert_eq!(end_reason(&ended), EndReason::Terminated, "{ended:?}");
    assert!(holder.judge() == Liveness::Gone);

    // The original request stays fenced. A deliberate replacement names
    // the exact ended incarnation instead of retrying the original start.
    assert!(matches!(
        folder.panes.start(folder.owner(), &request, &source),
        Err(StartRefusal::Conflict(_))
    ));
    let intent = ended.reservation.as_ref().unwrap();
    let replacement = folder.owner().issue("p1", &intent.request).unwrap();
    folder
        .panes
        .reserve(
            &replacement,
            "p1",
            &intent.request,
            &intent.cwd,
            Some(ended.incarnation),
        )
        .unwrap();
    let again = folder.start(&request);
    assert!(again.incarnation > ended.incarnation, "{again:?}");
    let second = again.holder.expect("the holder wrote itself in");
    assert_ne!(second, holder);
    assert_eq!(holders_in(folder.home.path()), vec![second.pid]);
    folder.panes.close(folder.owner(), "p1").unwrap();
    assert!(folder.panes.forget(folder.owner(), "p1").is_err());
    drop(replacement);
    folder.panes.forget(folder.owner(), "p1").unwrap();
    assert!(folder.panes.record("p1").unwrap().is_none());
    assert!(!socket.exists());
}

#[test]
fn a_program_that_cannot_start_leaves_why_in_its_record() {
    let folder = Folder::new();
    let missing = folder.home.path().join("no-such-program");
    let request = folder.request("p1", vec![missing.into()], Vec::new());
    let refused = folder.panes.start(folder.owner(), &request, &source());
    assert!(
        matches!(refused, Err(StartRefusal::Failed(_))),
        "{refused:?}"
    );
    let ended = folder.record("p1");
    assert_eq!(ended.phase, Phase::Ended, "{ended:?}");
    assert_eq!(end_reason(&ended), EndReason::StartFailed, "{ended:?}");
    // Because the failure was definite and retired, the same pane can
    // immediately replace its failed incarnation and start cleanly.
    let retry = folder.request("p1", shell(), Vec::new());
    let intent = ended.reservation.as_ref().unwrap();
    let replacement = folder.owner().issue("p1", &intent.request).unwrap();
    let reserved = folder
        .panes
        .reserve(
            &replacement,
            "p1",
            &intent.request,
            &intent.cwd,
            Some(ended.incarnation),
        )
        .unwrap();
    let started = folder
        .panes
        .start_reserved(
            &replacement,
            "p1",
            reserved.incarnation,
            &intent.request,
            &source(),
            || Ok(retry.clone()),
        )
        .unwrap();
    assert!(matches!(started, Started::Started(ref record) if record.phase == Phase::Running));
    folder.panes.close(folder.owner(), "p1").unwrap();
    drop(replacement);
}

/// with-hide/hide#4197: once `hide-holder` fails after `Claim::take`, it must
/// write `failed <reason>` to its lent report pipe *before* waiting on
/// `records/.lock` in `claim.end`, so a contended lock cannot stack two 5 s
/// waits past `START_LIMIT` and turn a known failure into silence.
#[test]
fn a_holder_that_fails_after_claim_reports_before_waiting_on_the_records_lock() {
    use std::io::{BufRead, BufReader};

    let folder = Folder::new();
    let version = folder.home.prepare(current_version(), &source());
    let prepared = folder.reserved("p1", Phase::Preparing);
    folder.write(&prepared);
    let record_path = layout::pane_record(&folder.state, "p1");
    let lock_path = layout::pane_records_lock(&folder.state);
    let socket_path = layout::holder_socket(&folder.state, "p1");
    let log_path = layout::holder_log(&folder.state, "p1");
    let release = folder.home.path().join("release-running");

    let mut command = hide_platform::process::ResidentCommand::new(&version.program);
    command
        .current_dir(&version.dir)
        .arg("--socket")
        .arg(&socket_path)
        .args(["--rows", "24", "--cols", "80", "--id", "p1"])
        .arg("--cwd")
        .arg(folder.home.path())
        .arg("--log")
        .arg(&log_path)
        .arg("--record")
        .arg(&record_path)
        .arg("--record-lock")
        .arg(&lock_path)
        .arg("--incarnation")
        .arg(prepared.incarnation.to_string())
        .env(crate::support::HOLD_RUNNING, &release)
        .arg("--")
        .args(shell());

    let (reader, writer) = std::io::pipe().unwrap();
    #[cfg(unix)]
    let lent = [std::os::fd::AsFd::as_fd(&writer)];
    #[cfg(windows)]
    let lent = [std::os::windows::io::AsHandle::as_handle(&writer)];
    let resident = hide_platform::process::start_resident(&command, &lent).unwrap();
    drop(writer);
    let holder = Running::of(resident.pid).expect("the holder started");

    // Wait until Claim::take has written the holder into the record, then
    // hold records/.lock exclusively and release HOLD_RUNNING so
    // record.running() times out after LOCK_WAIT (5 s).
    wait_until("the holder to claim its record", || {
        folder.record("p1").holder.is_some()
    });
    // The holder writes its claim under that lock and lets it go after, so
    // the lock is waited for (with-hide/hide#4293).
    let held = record::lock(&lock_path, HANG_LIMIT)
        .unwrap()
        .expect("the test holds the records lock");
    std::fs::write(&release, b"go\n").unwrap();

    // Read the report line on a worker thread bounded by START_LIMIT (10 s)
    // while `held` is STILL held.
    let (tx, rx) = std::sync::mpsc::channel();
    let reader_thread = thread::spawn(move || {
        let mut line = String::new();
        let read = BufReader::new(reader).read_line(&mut line);
        let _ = tx.send(read.map(|_| line));
    });
    let waited_from = Instant::now();
    let line = match rx.recv_timeout(START_LIMIT) {
        Ok(read) => read.unwrap(),
        Err(err) => {
            let log = std::fs::read_to_string(&log_path).unwrap_or_default();
            let rec = folder.panes.record("p1");
            panic!(
                "holder did not report 'failed ...' within {START_LIMIT:?} ({err:?}, elapsed {:?}, alive={}, rec={rec:?}, log={log})",
                waited_from.elapsed(),
                holder.is_running()
            );
        }
    };
    assert!(
        line.starts_with("failed ") && line.contains("records' lock"),
        "expected lock failure report, got {line:?}"
    );
    // Drop the lock ONLY AFTER receiving the failure report: because the
    // holder reported before calling claim.end(), claim.end() now acquires
    // the freed lock and writes EndReason::StartFailed instead of failing
    // before report().
    drop(held);
    reader_thread.join().unwrap();
    holder.wait_gone();

    let ended = folder.record("p1");
    assert_eq!(ended.phase, Phase::Ended, "{ended:?}");
    assert_eq!(end_reason(&ended), EndReason::StartFailed, "{ended:?}");
    let log = std::fs::read_to_string(&log_path).unwrap();
    assert!(
        !log.contains("holder.start_cleanup_unconfirmed"),
        "Started::drop reaped its child session instead of waiting out TREE_END_LIMIT: {log}"
    );
    assert!(
        !log.contains("holder.record_unwritten"),
        "claim.end ran after report() and succeeded once the lock cleared: {log}"
    );
    drop(version);
}

#[test]
fn starts_at_once_stop_at_the_cap_and_say_so() {
    let folder = Folder::new();
    for number in 0..HOLDER_CAP - 2 {
        folder.write(&folder.reserved(&format!("f{number}"), Phase::Running));
    }
    // An unreadable record may still name a live holder and spends a slot.
    std::fs::write(layout::pane_record(&folder.state, "f0"), b"{").unwrap();
    let source = source();
    let requests: Vec<StartRequest> = (0..4)
        .map(|number| folder.request(&format!("a{number}"), shell(), Vec::new()))
        .collect();
    let answers: Vec<Result<Started, StartRefusal>> = thread::scope(|scope| {
        let starts: Vec<_> = requests
            .iter()
            .map(|request| scope.spawn(|| folder.panes.start(folder.owner(), request, &source)))
            .collect();
        starts
            .into_iter()
            .map(|start| start.join().unwrap())
            .collect()
    });
    let started = answers
        .iter()
        .filter(|answer| matches!(answer, Ok(Started::Started(_))))
        .count();
    let refused = answers
        .iter()
        .filter(|answer| matches!(answer, Err(StartRefusal::Cap { count }) if *count == HOLDER_CAP))
        .count();
    assert_eq!((started, refused), (2, 2), "{answers:?}");
    let logged = folder.events("pane_holder.start_refused");
    assert_eq!(logged.len(), 2, "{logged:?}");
    assert!(
        logged.iter().all(|event| event["reason"] == "holder_cap"),
        "{logged:?}"
    );
}

/// A directory at the file-count boundary still has room when its records
/// are ended. Admission counts their states, retains only the newest ended
/// reasons, and treats an unreadable record as a possibly live holder.
#[test]
fn ended_records_at_the_capacity_boundary_leave_room_and_keep_their_retention_bound() {
    let folder = Folder::new();
    for number in 0..=ENDED_KEPT {
        let mut ended = folder.reserved(&format!("e{number}"), Phase::Ended);
        let mut end = record::End::new(EndReason::ProgramExited, "ended");
        end.at_unix_ms = number as u64 + 1;
        ended.end = Some(end);
        folder.write(&ended);
    }
    std::fs::write(layout::pane_record(&folder.state, "unreadable"), b"{").unwrap();
    let running = folder.start(&folder.request("fresh", shell(), Vec::new()));
    assert_eq!(running.phase, Phase::Running);
    assert_eq!(folder.panes.live().unwrap(), 2);
    assert!(folder.panes.record("e0").unwrap().is_none());
    for number in 1..=ENDED_KEPT {
        assert_eq!(folder.record(&format!("e{number}")).phase, Phase::Ended);
    }
    assert!(folder.panes.record("unreadable").is_err());
    folder.panes.close(folder.owner(), "fresh").unwrap();
}

#[test]
fn a_program_that_ends_with_no_node_there_leaves_why_in_its_record() {
    let folder = Folder::new();
    let started = folder.start(&folder.role_request("p1", "exit_when_told"));
    let holder = started.holder.expect("the holder wrote itself in");
    std::fs::write(folder.go(), b"").unwrap();
    wait_until("the pane's end in its record", || {
        folder.record("p1").phase == Phase::Ended
    });
    let ended = folder.record("p1");
    let end = ended.end.as_ref().unwrap();
    assert_eq!(end.reason, EndReason::ProgramExited, "{ended:?}");
    assert_eq!(end.exit_code, Some(3), "{ended:?}");
    Running::named(holder).wait_gone();
}

/// The holder waits a bounded time for the records' lock and exits without
/// the end it could not write; the next reconcile settles the pane as one
/// whose holder was lost.
#[test]
fn an_end_the_holder_could_not_record_is_settled_as_a_lost_holder() {
    let folder = Folder::new();
    let started = folder.start(&folder.role_request("p1", "exit_when_told"));
    let holder = started.holder.expect("the holder wrote itself in");
    let lock = record::lock(
        &layout::pane_records_lock(&folder.state),
        Duration::from_secs(5),
    )
    .unwrap()
    .expect("the records' lock");
    std::fs::write(folder.go(), b"").unwrap();
    Running::named(holder).wait_gone();
    drop(lock);
    assert_eq!(folder.record("p1").phase, Phase::Running);

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    let Some(Judgment::Ended(ended)) = found.panes.get("p1") else {
        panic!("{found:?}");
    };
    let end = ended.end.as_ref().unwrap();
    assert_eq!(end.reason, EndReason::HolderLost, "{ended:?}");
}

/// A node that cannot reach a holder while it runs asks whether the record's
/// holder is gone; the answer changes nothing, and a holder that still runs
/// is never called gone.
#[test]
fn a_holder_that_ended_without_saying_why_is_told_from_one_that_runs() {
    let folder = Folder::new();
    let started = folder.start(&folder.role_request("p1", "exit_when_told"));
    let holder = started.holder.expect("the holder wrote itself in");
    assert!(!folder.panes.holder_gone("p1"), "a running holder");
    let lock = record::lock(
        &layout::pane_records_lock(&folder.state),
        Duration::from_secs(5),
    )
    .unwrap()
    .expect("the records' lock");
    std::fs::write(folder.go(), b"").unwrap();
    Running::named(holder).wait_gone();
    drop(lock);
    assert!(folder.panes.holder_gone("p1"));
    assert_eq!(folder.record("p1").phase, Phase::Running, "nothing ended");
    assert!(!folder.panes.holder_gone("absent"));

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    assert!(matches!(found.panes.get("p1"), Some(Judgment::Ended(_))));
    assert!(!folder.panes.holder_gone("p1"), "an ended pane");
}

#[test]
fn holders_whose_records_cannot_be_judged_are_left_running() {
    let folder = Folder::new();
    let corrupt = folder.bare_holder("c1", &shell(), &[]);
    std::fs::write(layout::pane_record(&folder.state, "c1"), b"{ not a record").unwrap();
    let unknown = folder.bare_holder("u1", &shell(), &[]);
    let mut future = folder.reserved("u1", Phase::Running);
    future.format = RECORD_FORMAT + 1;
    future.holder = Some(identity(&unknown.process));
    std::fs::write(
        layout::pane_record(&folder.state, "u1"),
        serde_json::to_vec(&future).unwrap(),
    )
    .unwrap();
    let elsewhere = folder.bare_holder("x1", &shell(), &[]);
    let mut theirs = folder.reserved("x1", Phase::Running);
    theirs.owner = "another-state-folder".to_owned();
    theirs.holder = Some(identity(&elsewhere.process));
    folder.write(&theirs);

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    assert!(
        matches!(found.panes.get("c1"), Some(Judgment::Unreadable(_))),
        "{found:?}"
    );
    assert!(
        matches!(found.panes.get("u1"), Some(Judgment::Unreadable(_))),
        "{found:?}"
    );
    assert!(
        matches!(found.panes.get("x1"), Some(Judgment::OtherOwner(_))),
        "{found:?}"
    );
    for holder in [&corrupt, &unknown, &elsewhere] {
        assert!(holder.process.is_running(), "{found:?}");
        assert!(holder.program.is_running(), "{found:?}");
    }
}

#[test]
fn a_reservation_takes_the_holder_it_names_and_one_left_past_its_bound_ends() {
    let folder = Folder::new();
    let named = folder.bare_holder("r1", &shell(), &[]);
    let mut taken = folder.reserved("r1", Phase::Preparing);
    taken.holder = Some(identity(&named.process));
    folder.write(&taken);
    folder.write(&folder.reserved("r2", Phase::Preparing));
    let mut stale = folder.reserved("r3", Phase::Preparing);
    stale.reserved_at_unix_ms -= (START_LIMIT + Duration::from_secs(1)).as_millis() as u64;
    folder.write(&stale);

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    assert!(
        matches!(found.panes.get("r1"), Some(Judgment::Alive(_))),
        "{found:?}"
    );
    assert!(
        matches!(found.panes.get("r2"), Some(Judgment::Starting(_))),
        "{found:?}"
    );
    let Some(Judgment::Ended(ended)) = found.panes.get("r3") else {
        panic!("{found:?}");
    };
    assert_eq!(end_reason(ended), EndReason::StartInterrupted);
    assert!(named.process.is_running());
}

/// A holder killed outright: on Unix what ignores the hangup is ended by
/// the next reconcile from the program's recorded start, on Windows the
/// holder's job ended it; either way the record says the holder was lost
/// and nothing of the pane is left, its socket included.
#[test]
fn a_killed_holders_pane_is_settled_by_the_next_reconcile() {
    let folder = Folder::new();
    let started = folder.start(&folder.role_request("p1", "stubborn_tree"));
    let holder = started.holder.expect("the holder wrote itself in");
    let tree = running(pids_in(&folder.pids(), 2));
    #[cfg(unix)]
    // SAFETY: a plain call naming the holder this test started, still
    // running as it was recorded.
    unsafe {
        assert!(holder.judge() == Liveness::Runs);
        libc::kill(holder.pid as libc::pid_t, libc::SIGKILL);
    }
    #[cfg(windows)]
    hide_platform::process::terminate(holder.pid).unwrap();
    Running::named(holder).wait_gone();
    #[cfg(unix)]
    assert!(
        tree.iter().all(Running::is_running),
        "what ignores the hangup should outlive the holder"
    );

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    let Some(Judgment::Ended(ended)) = found.panes.get("p1") else {
        panic!("{found:?}");
    };
    assert_eq!(end_reason(ended), EndReason::HolderLost, "{ended:?}");
    for process in &tree {
        process.wait_gone();
    }
    for pid in pids_in(&folder.pids(), tree.len()) {
        assert!(
            Running::of(pid).is_none(),
            "process {pid} outlived its pane"
        );
    }
    let socket = layout::holder_socket(&folder.state, "p1");
    assert!(
        !socket.exists(),
        "{:?}",
        EVENTS.lock().unwrap_or_else(PoisonError::into_inner)
    );
    let mut lock = socket.into_os_string();
    lock.push(".lock");
    assert!(!Path::new(&lock).exists());
}

/// Pids and start times of another boot may name processes of this one, so
/// such a record is ended without touching anything it names.
#[cfg(unix)]
#[test]
fn a_record_of_an_earlier_boot_ends_nothing_it_names() {
    let folder = Folder::new();
    let named = folder.bare_holder("b1", &shell(), &[]);
    let mut earlier = folder.reserved("b1", Phase::Running);
    earlier.boot = Some("an-earlier-boot".to_owned());
    earlier.holder = Some(identity(&named.process));
    earlier.program = Some(identity(&named.program));
    folder.write(&earlier);

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    let Some(Judgment::Ended(ended)) = found.panes.get("b1") else {
        panic!("{found:?}");
    };
    assert_eq!(end_reason(ended), EndReason::MachineRestarted);
    assert!(named.process.is_running());
    assert!(named.program.is_running());
}

/// After a power loss the device may keep a pane record empty, cut off or
/// older than the last write, and the incarnation counter the same way,
/// since a record is flushed to the device but not past its cache (a pane
/// record need not outlive the machine: its holder dies with it). None of
/// that may stop the panes starting again: a node that opens the folder
/// removes the unparseable records written before this boot, ends the
/// older readable one as of an earlier boot, moves the counter past every
/// incarnation a record holds, and every pane then starts as new. A record
/// damaged in this boot is no crash's and is left as it is, refusing its
/// pane as before, since its holder may run.
#[test]
fn records_a_power_loss_left_empty_cut_off_or_old_do_not_stop_the_panes_starting() {
    let mut folder = Folder::new();
    let records = layout::pane_records(&folder.state);
    let before_boot = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let age = |path: &Path| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(before_boot)
            .unwrap();
    };

    let mut old = folder.reserved("old", Phase::Running);
    old.boot = Some("an-earlier-boot".to_owned());
    old.incarnation = 500;
    old.reserved_at_unix_ms = 1_000_000_000_000;
    folder.write(&old);
    let whole = serde_json::to_vec(&old).unwrap();
    std::fs::write(records.join("empty.json"), b"").unwrap();
    std::fs::write(records.join("cut.json"), &whole[..whole.len() / 2]).unwrap();
    std::fs::write(layout::pane_incarnations(&folder.state), b"").unwrap();
    for name in ["old.json", "empty.json", "cut.json", "next"] {
        age(&records.join(name));
    }
    // Damaged in this boot: not a crash's.
    std::fs::write(records.join("fresh.json"), b"").unwrap();

    drop(folder.owner.take());
    let reopened = Panes::open(folder.home.path(), &folder.state, sink).unwrap();
    let owner = reopened.acquire(Duration::from_secs(5)).unwrap();
    assert!(!records.join("empty.json").exists());
    assert!(!records.join("cut.json").exists());
    assert!(
        records.join("fresh.json").exists(),
        "a record of this boot is left"
    );
    let removed: Vec<_> = folder
        .events("pane_holder.record_removed")
        .into_iter()
        .map(|event| event["pane"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(removed.len(), 2, "{removed:?}");
    assert!(removed.contains(&"empty".to_owned()) && removed.contains(&"cut".to_owned()));
    let next: u64 = std::fs::read_to_string(layout::pane_incarnations(&folder.state))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert!(
        next > 500,
        "the counter is past every incarnation a record holds: {next}"
    );

    let found = reopened.reconcile(&owner, RECONCILE_BUDGET);
    let Some(Judgment::Ended(ended)) = found.panes.get("old") else {
        panic!("{found:?}");
    };
    // Windows names no boot; the old reservation has no holder and is
    // past START_LIMIT, so its interrupted start is ended.
    let expected = if cfg!(unix) {
        EndReason::MachineRestarted
    } else {
        EndReason::StartInterrupted
    };
    assert_eq!(end_reason(ended), expected);

    for pane in ["empty", "cut", "old"] {
        let started = match reopened.start(
            &owner,
            &folder.request(pane, shell(), Vec::new()),
            &source(),
        ) {
            Ok(Started::Started(record)) => record,
            other => panic!("{pane} did not start: {other:?}"),
        };
        assert!(started.incarnation > 500, "{pane}: {}", started.incarnation);
        assert_eq!(started.phase, Phase::Running);
    }
    match reopened.start(
        &owner,
        &folder.request("fresh", shell(), Vec::new()),
        &source(),
    ) {
        Err(StartRefusal::RecordUnreadable(_)) => {}
        other => panic!("a record damaged in this boot refuses its pane: {other:?}"),
    }
    std::fs::remove_file(records.join("fresh.json")).unwrap();
}

/// A reconcile takes up no pane past its budget and leaves the rest to the
/// next one; panes are judged several at once, so many lost holders do not
/// add up one after another.
#[test]
fn a_reconcile_past_its_budget_leaves_the_rest_to_the_next() {
    const PANES: usize = 8;
    let folder = Folder::new();
    let mut holders = Vec::new();
    for number in 0..PANES {
        let started = folder.start(&folder.role_request(&format!("p{number}"), "stubborn_tree"));
        holders.push(started.holder.expect("the holder wrote itself in"));
    }
    let tree = running(pids_in(&folder.pids(), 2 * PANES));
    for holder in &holders {
        #[cfg(unix)]
        // SAFETY: a plain call naming a holder this test started, still
        // running as it was recorded.
        unsafe {
            assert!(holder.judge() == Liveness::Runs);
            libc::kill(holder.pid as libc::pid_t, libc::SIGKILL);
        }
        #[cfg(windows)]
        hide_platform::process::terminate(holder.pid).unwrap();
    }
    for holder in &holders {
        Running::named(*holder).wait_gone();
    }

    let none = folder.panes.reconcile(folder.owner(), Duration::ZERO);
    assert_eq!(none.pending(), PANES, "{none:?}");
    assert!(!none.is_complete());
    #[cfg(unix)]
    assert!(
        tree.iter().all(Running::is_running),
        "nothing is ended past the budget"
    );

    let started = Instant::now();
    let mut found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    let took = started.elapsed();
    println!("reconcile of {PANES} lost panes with hangup-ignoring trees took {took:?}");
    // A round takes up what its budget allows and leaves the rest to the next
    // one, and a pane whose record could not be rewritten within the five
    // seconds' wait for the records' lock is left unsettled for the next round
    // too (`Panes::lock`; every reconcile takes that one lock, for the scan and
    // for each judgment's write). The node's own recovery runs those rounds,
    // and only `RECONCILE_ROUNDS` of them, before it reports what is left for
    // the next start, so this holds the contract the node relies on: within
    // that many rounds, each one lists no failure and ends a pane more than
    // the one before, and the last leaves every pane ended. More rounds than
    // the node runs would pass a sequence that leaves a pane behind in the
    // product.
    let settled = |found: &hide_kit::panes::Reconciled| {
        found
            .panes
            .values()
            .filter(|judgment| matches!(judgment, Judgment::Ended(_)))
            .count()
    };
    let mut ended = 0;
    for round in 1..=RECONCILE_ROUNDS {
        assert!(
            found.failed.is_none(),
            "round {round} failed after {ended} of {PANES} panes were ended: {found:?}"
        );
        let more = settled(&found);
        assert!(
            more > ended,
            "round {round} ended no pane more than the last ({ended} of {PANES}): {found:?}"
        );
        ended = more;
        if ended == PANES {
            break;
        }
        found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    }
    assert_eq!(
        ended, PANES,
        "{PANES} panes were not all ended in the node's {RECONCILE_ROUNDS} rounds: {found:?}"
    );
    for number in 0..PANES {
        let Some(Judgment::Ended(ended)) = found.panes.get(&format!("p{number}")) else {
            panic!("{found:?}");
        };
        assert_eq!(end_reason(ended), EndReason::HolderLost, "{ended:?}");
    }
    for process in &tree {
        process.wait_gone();
    }
}

/// A closing pane whose holder nothing answers for at its socket is ended
/// by its pids, as an orphan is, and settled as a lost holder.
#[cfg(unix)]
#[test]
fn a_closing_pane_whose_holder_cannot_be_asked_is_ended_by_its_pids() {
    let folder = Folder::new();
    let named = folder.bare_holder("c1", &shell(), &[]);
    let mut closing = folder.reserved("c1", Phase::Closing);
    closing.holder = Some(identity(&named.process));
    closing.program = Some(identity(&named.program));
    folder.write(&closing);
    std::fs::remove_file(&named.socket).unwrap();

    let found = folder.panes.reconcile(folder.owner(), RECONCILE_BUDGET);
    let Some(Judgment::Ended(ended)) = found.panes.get("c1") else {
        panic!("{found:?}");
    };
    assert_eq!(end_reason(ended), EndReason::HolderLost, "{ended:?}");
    named.process.wait_gone();
    named.program.wait_gone();
}

/// A closing pane cannot restart its retired creation request. An explicit
/// replacement must confirm cleanup before it can take a new incarnation.
#[test]
fn a_closing_pane_requires_cleanup_before_an_explicit_replacement() {
    let folder = Folder::new();
    let request = folder.request("p1", shell(), Vec::new());
    let first = folder.start(&request);
    let holder = first.holder.expect("the holder wrote itself in");
    let mut closing = folder.record("p1");
    closing.phase = Phase::Closing;
    folder.write(&closing);

    assert!(matches!(
        folder.panes.start(folder.owner(), &request, &source()),
        Err(StartRefusal::Uncertain(_))
    ));
    assert!(
        holder.judge() == Liveness::Runs,
        "a late original request performed cleanup"
    );
    let intent = first.reservation.as_ref().unwrap();
    let replacement = folder.owner().issue("p1", &intent.request).unwrap();
    let reserve = || {
        folder.panes.reserve(
            &replacement,
            "p1",
            &intent.request,
            &intent.cwd,
            Some(first.incarnation),
        )
    };
    assert!(matches!(
        reserve(),
        Err(StartRefusal::EarlierRuns(left)) if left.contains(&holder.pid)
    ));
    assert_eq!(folder.record("p1").incarnation, first.incarnation);
    let ended = folder.panes.close(folder.owner(), "p1").unwrap();
    assert_eq!(ended.phase, Phase::Ended);
    assert!(
        holder.judge() == Liveness::Gone,
        "cleanup must finish before replacement"
    );
    let reserved = reserve().unwrap();
    let again = match folder.panes.start_reserved(
        &replacement,
        "p1",
        reserved.incarnation,
        &intent.request,
        &source(),
        || Ok(request.clone()),
    ) {
        Ok(Started::Started(record)) => record,
        other => panic!("the explicit replacement did not start: {other:?}"),
    };
    assert!(again.incarnation > first.incarnation, "{again:?}");
    assert!(holder.judge() == Liveness::Gone);
    assert_ne!(again.holder, Some(holder));
    let number = replacement.number();
    drop(replacement);
    assert!(
        folder
            .owner()
            .retire(folder.owner().incarnation(), number)
            .unwrap()
    );
}

/// An earlier start that ended but left processes running holds the pane's
/// id, naming them, until they are gone.
#[test]
fn an_earlier_start_that_left_processes_holds_its_id_until_they_end() {
    let folder = Folder::new();
    let named = folder.bare_holder("e1", &shell(), &[]);
    let program = identity(&named.program);
    let mut ended = folder.reserved("e1", Phase::Ended);
    ended.program = Some(program);
    let mut end = record::End::new(EndReason::TreeEndUnconfirmed, "left running");
    end.left = vec![program.pid];
    ended.end = Some(end);
    folder.write(&ended);
    let request = folder.request("e1", shell(), Vec::new());

    match folder.panes.start(folder.owner(), &request, &source()) {
        Err(StartRefusal::EarlierRuns(left)) => assert!(left.contains(&program.pid), "{left:?}"),
        other => panic!("the pane's id was taken while its program ran: {other:?}"),
    }
    let left = named.program;
    drop(named);
    // The holder's end ends its program, on Windows by its job a moment
    // after: the id is free once the program it names has ended.
    left.wait_gone();
    let started = folder.start(&request);
    assert_eq!(started.phase, Phase::Running, "{started:?}");
    assert_ne!(started.program, Some(program), "{started:?}");
}

#[test]
fn closing_a_pane_still_starting_says_so() {
    let folder = Folder::new();
    folder.write(&folder.reserved("s1", Phase::Preparing));
    let answer = folder.panes.close(folder.owner(), "s1");
    assert!(
        matches!(answer, Err(hide_kit::panes::CloseError::Starting)),
        "{answer:?}"
    );
    // The start finds the record no longer reserves it.
    assert_eq!(folder.record("s1").phase, Phase::Closing);
}

/// A source that names an app (macOS): the core a login item started names
/// one, so its panes answer macOS's consent under the app's name. The tests
/// name an identifier of their own, never the app's, and ask for no consent.
#[cfg(target_os = "macos")]
mod named_for_an_app {
    use hide_kit::holders::Source;
    use hide_platform::privacy::{IDENTITY_FILE, Identity};

    use super::*;

    const IDENTIFIER: &str = "dev.withhide.test.identity";

    /// An app whose requirement a holder signed under [`IDENTIFIER`] meets.
    const APP: Identity<'static> = Identity {
        identifier: IDENTIFIER,
        name: "hide test",
        requirement: "identifier \"dev.withhide.test.identity\"",
        usage: &[],
    };

    /// This build's holder, copied and signed ad hoc under [`IDENTIFIER`].
    fn signed_holder(home: &Home) -> PathBuf {
        let program = home.path().join("signed").join("hide-holder");
        std::fs::create_dir(program.parent().unwrap()).unwrap();
        std::fs::copy(source().program, &program).unwrap();
        let signed = std::process::Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-", "--identifier", IDENTIFIER])
            .arg(&program)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(
            signed.status.success(),
            "{}",
            String::from_utf8_lossy(&signed.stderr)
        );
        program
    }

    /// What the diagnostics said of the folder's holder's name.
    fn said(folder: &Folder) -> Vec<(String, Option<String>)> {
        EVENTS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|event| {
                event["event"] == "pane_holder.identity"
                    && event["state_dir"] == serde_json::json!(folder.state)
            })
            .map(|event| {
                (
                    event["state"].as_str().unwrap().to_owned(),
                    event["reason"].as_str().map(str::to_owned),
                )
            })
            .collect()
    }

    fn holder_log(folder: &Folder, pane: &str) -> String {
        std::fs::read_to_string(layout::holder_log(&folder.state, pane)).unwrap()
    }

    #[test]
    fn a_holder_that_is_the_apps_answers_for_itself_and_holds_its_pane() {
        let folder = Folder::new();
        let app = Source {
            program: signed_holder(&folder.home),
            conpty: None,
            identity: Some(APP),
        };
        let mut records = Vec::new();
        for pane in ["p1", "p2"] {
            let request = folder.request(pane, shell(), Vec::new());
            let record = match folder.panes.start(folder.owner(), &request, &app) {
                Ok(Started::Started(record)) => record,
                other => panic!("the pane did not start: {other:?}"),
            };
            assert_eq!(record.phase, Phase::Running, "{record:?}");
            // The holder the record names is the process the node started,
            // though it started itself again in between.
            assert!(Running::named(record.holder.unwrap()).is_running());
            let log = holder_log(&folder, pane);
            assert!(
                log.contains("holder.responsible") && log.contains("reexecuted"),
                "{log}"
            );
            records.push(record);
        }
        let dir = layout::holder_dir(folder.home.path(), &records[0].version_folder);
        assert!(dir.join(IDENTITY_FILE).is_file());
        // Its folder is not the one a source that names no app runs from.
        let plain = Source {
            identity: None,
            ..app.clone()
        };
        assert_ne!(
            records[0].version_folder,
            folder.panes.folder_of(&plain).unwrap()
        );
        // Said once for the folder, not once for each pane.
        assert_eq!(said(&folder), [("shared".to_owned(), None)]);
        for pane in ["p1", "p2"] {
            folder.panes.close(folder.owner(), pane).unwrap();
        }
    }

    #[test]
    fn a_holder_that_is_not_the_apps_starts_as_it_always_did_and_says_why() {
        let folder = Folder::new();
        // This build's holder as the linker signed it: not under the app's
        // identifier, as a development build is not.
        let other = Source {
            identity: Some(APP),
            ..source()
        };
        let request = folder.request("p1", shell(), Vec::new());
        let record = match folder.panes.start(folder.owner(), &request, &other) {
            Ok(Started::Started(record)) => record,
            other => panic!("the pane did not start: {other:?}"),
        };
        assert_eq!(record.phase, Phase::Running, "{record:?}");
        let dir = layout::holder_dir(folder.home.path(), &record.version_folder);
        assert!(!dir.join(IDENTITY_FILE).exists());
        let log = holder_log(&folder, "p1");
        assert!(!log.contains("holder.responsible"), "{log}");
        assert_eq!(
            said(&folder),
            [("own".to_owned(), Some("requirement_not_met".to_owned()))]
        );
        folder.panes.close(folder.owner(), "p1").unwrap();
    }
}
