//! Durable existence before the core publishes a pane. The request digest
//! is stable before shell setup, and only the worker claiming this exact
//! incarnation expands the shell or starts a process.

use std::time::Instant;

use hide_holder_protocol::PROTOCOL_VERSION;
use hide_holder_protocol::record::{
    self, End, EndReason, PaneRecord, Phase, RECORD_FORMAT, Reservation,
};

use super::{
    ENDED_KEPT, EarlierStop, HOLDER_CAP, Panes, RECHECK_ROUNDS, StartRefusal, StartRequest,
    StartStages, Started, spec_of,
};
use crate::{holders, layout};

impl Panes {
    /// Persist a new intent or answer that exact intent's reservation. A
    /// replacement explicitly names the earlier incarnation it consumes.
    pub fn reserve(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        request: &str,
        cwd: &str,
        previous: Option<u64>,
    ) -> Result<PaneRecord, StartRefusal> {
        let owner = request_guard.owner();
        self.check_owner(owner).map_err(StartRefusal::Failed)?;
        validate(pane, request, cwd)?;
        let path = layout::pane_record(&self.state_dir, pane);

        // Pre-check any replaced record's liveness and pre-scan records above
        // `HOLDER_CAP` outside `records/.lock`. Nothing read without the lock
        // decides a write or refusal on its own: the locked pass verifies
        // cancellation, ownership, intent matching, exact record equality and
        // each pre-scanned record's `(FileId, Stamp)`.
        let mut checked_existing = if previous.is_some()
            && let Ok(Some(existing)) = record::read(&path)
            && existing.owner == self.owner
            && previous == Some(existing.incarnation)
            && self.needs_liveness_check(&existing)
        {
            let outcome = self.check_earlier_stopped(pane, &existing);
            Some((existing, outcome))
        } else {
            None
        };
        let mut prescan = match self.record_paths() {
            Ok(paths) if paths.len() >= HOLDER_CAP => Some(self.prescan_stamped(&paths)),
            _ => None,
        };

        enum Step {
            Reserved {
                record: PaneRecord,
                replaced_missing: bool,
                needs_prune: bool,
            },
            Existing(PaneRecord),
            Cap {
                count: usize,
                replaced_missing: bool,
                needs_prune: bool,
            },
            CheckEarlier(PaneRecord),
            Prescan(Vec<(String, std::path::PathBuf)>),
        }

        let mut rounds = 0usize;
        let outcome = loop {
            let step = {
                let _lock = self.lock().map_err(StartRefusal::Failed)?;
                if request_guard.cancelled() {
                    return Err(StartRefusal::Cancelled);
                }
                let existing = record::read(&path).map_err(StartRefusal::RecordUnreadable)?;
                let replaces_live = existing.as_ref().is_some_and(|record| {
                    record.phase != Phase::Ended || self.is_pending_for(owner, record)
                });
                let mut replaced_missing = false;
                let mut need_earlier_check = None;
                if let Some(existing) = existing {
                    if existing.owner != self.owner {
                        return Err(StartRefusal::OtherOwner(Box::new(existing)));
                    }
                    if existing.phase != Phase::Ended
                        && self.matches_intent(&existing, request_guard, request)
                    {
                        break Step::Existing(existing);
                    }
                    if previous != Some(existing.incarnation) {
                        return Err(StartRefusal::Conflict(Box::new(existing)));
                    }
                    if self.is_pending_for(owner, &existing) {
                        return Err(StartRefusal::Uncertain(
                            "the earlier reservation still has an unresolved request".to_owned(),
                        ));
                    }
                    // Replacing an unclaimed attempt fences a late holder's Claim.
                    // A named holder must be established dead, not merely unreadable;
                    // nothing of another boot runs in this one.
                    if self.needs_liveness_check(&existing) {
                        match &checked_existing {
                            Some((checked, EarlierStop::Stopped)) if *checked == existing => {}
                            Some((checked, EarlierStop::EarlierRuns(left)))
                                if *checked == existing =>
                            {
                                return Err(StartRefusal::EarlierRuns(left.clone()));
                            }
                            Some((checked, EarlierStop::HolderUnconfirmed(why)))
                                if *checked == existing =>
                            {
                                return Err(StartRefusal::HolderUnconfirmed(why.clone()));
                            }
                            _ => need_earlier_check = Some(existing),
                        }
                    }
                } else if previous.is_some() {
                    // The ended-record cap and `forget` remove a record only once
                    // nothing it names runs (its holder, its program's session, the
                    // pids its end left), so a replaced incarnation whose record is
                    // gone holds nothing: the pane starts afresh under a new
                    // incarnation. Refusing it left a rebooted pane closed for good
                    // once the cap dropped its record. A record a person deleted by
                    // hand is the one exception, as for any start (ARCHITECTURE.md).
                    replaced_missing = true;
                }
                if let Some(existing) = need_earlier_check {
                    Step::CheckEarlier(existing)
                } else {
                    let paths = self.record_paths().map_err(StartRefusal::Failed)?;
                    // Each record names at most one live or ended pane (#2021):
                    // below both bounds even treating every file as live proves
                    // admission and no ended record can need pruning, so no
                    // unrelated record is read or parsed.
                    let admission = if replaces_live {
                        Some((0, paths.len() > ENDED_KEPT))
                    } else if paths.len() < HOLDER_CAP && paths.len() <= ENDED_KEPT {
                        Some((paths.len(), false))
                    } else if paths.len() < HOLDER_CAP {
                        Some((paths.len(), true))
                    } else if let Some(scanned) = &prescan {
                        let count = self.count_live_under_lock(owner, &paths, scanned);
                        let prescan_ended = scanned
                            .values()
                            .filter(|entry| entry.is_ended_for(owner))
                            .count();
                        let needs_prune = prescan_ended > ENDED_KEPT
                            || paths.len() > scanned.len().max(ENDED_KEPT);
                        Some((count, needs_prune))
                    } else {
                        None
                    };
                    match admission {
                        None => Step::Prescan(paths),
                        // A replacement already has its place in the record bound.
                        Some((count, needs_prune)) if !replaces_live && count >= HOLDER_CAP => {
                            Step::Cap {
                                count,
                                replaced_missing,
                                needs_prune,
                            }
                        }
                        Some((_, needs_prune)) => {
                            let reserved =
                                self.new_reservation(request_guard, pane, request, cwd)?;
                            self.write_record(&reserved)
                                .map_err(StartRefusal::unwritten)?;
                            Step::Reserved {
                                record: reserved,
                                replaced_missing,
                                needs_prune,
                            }
                        }
                    }
                }
            };
            match step {
                Step::CheckEarlier(existing) => {
                    rounds += 1;
                    if rounds >= RECHECK_ROUNDS {
                        self.emit(
                            "pane_holder.reserve_unstable",
                            serde_json::json!({ "pane": pane, "rounds": rounds }),
                        );
                        return Err(StartRefusal::Uncertain(
                            "the pane's record kept changing while reserving it".to_owned(),
                        ));
                    }
                    let outcome = self.check_earlier_stopped(pane, &existing);
                    checked_existing = Some((existing, outcome));
                }
                Step::Prescan(paths) => {
                    rounds += 1;
                    if rounds >= RECHECK_ROUNDS {
                        self.emit(
                            "pane_holder.reserve_unstable",
                            serde_json::json!({ "pane": pane, "rounds": rounds }),
                        );
                        return Err(StartRefusal::Uncertain(
                            "the records kept changing while reserving the pane".to_owned(),
                        ));
                    }
                    prescan = Some(self.prescan_stamped(&paths));
                }
                done => break done,
            }
        };

        match outcome {
            Step::Existing(record) => Ok(record),
            Step::Cap {
                count,
                replaced_missing,
                needs_prune,
            } => {
                if replaced_missing && let Some(previous) = previous {
                    self.emit(
                        "pane_holder.replaced_record_missing",
                        serde_json::json!({ "pane": pane, "incarnation": previous }),
                    );
                }
                if needs_prune {
                    self.prune_ended(owner);
                }
                self.emit(
                    "pane_holder.start_refused",
                    serde_json::json!({ "pane": pane, "reason": "holder_cap", "count": count, "cap": HOLDER_CAP }),
                );
                Err(StartRefusal::Cap { count })
            }
            Step::Reserved {
                record,
                replaced_missing,
                needs_prune,
            } => {
                if replaced_missing && let Some(previous) = previous {
                    self.emit(
                        "pane_holder.replaced_record_missing",
                        serde_json::json!({ "pane": pane, "incarnation": previous }),
                    );
                }
                if needs_prune {
                    self.prune_ended(owner);
                }
                Ok(record)
            }
            Step::CheckEarlier(_) | Step::Prescan(_) => unreachable!(),
        }
    }

    // Caller holds the records lock; allocation and installation are one
    // decision.
    fn new_reservation(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        request: &str,
        cwd: &str,
    ) -> Result<PaneRecord, StartRefusal> {
        let owner = request_guard.owner();
        Ok(PaneRecord {
            format: RECORD_FORMAT,
            pane: pane.to_owned(),
            owner: self.owner.clone(),
            incarnation: self.next_incarnation().map_err(StartRefusal::Failed)?,
            phase: Phase::Reserved,
            protocol: PROTOCOL_VERSION,
            version_folder: String::new(),
            spec: String::new(),
            reservation: Some(Reservation {
                owner: owner.incarnation(),
                request: request.to_owned(),
                cwd: cwd.to_owned(),
                cancelled: false,
                number: request_guard.number(),
            }),
            reserved_at_unix_ms: record::now_unix_ms(),
            boot: self.boot.clone(),
            holder: None,
            program: None,
            end: None,
        })
    }

    /// Cancel the exact original intent, including a reserve that has not
    /// reached this node yet or never reached the pane's record. The request
    /// number is the fence: no reserve of it writes after this, so only a
    /// record of this exact intent is ended, and any other record is left as
    /// it is. An ended record stays pinned until this connection's workers
    /// can no longer submit a late call.
    pub fn cancel_reservation(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        digest: &str,
    ) -> Result<(), StartRefusal> {
        let owner = request_guard.owner();
        self.check_owner(owner).map_err(StartRefusal::Failed)?;
        record::check_pane(pane).map_err(StartRefusal::InvalidPane)?;
        let found = {
            let _lock = self.lock().map_err(StartRefusal::Failed)?;
            request_guard.cancel();
            match self.record(pane) {
                Ok(Some(mut current)) if self.matches_intent(&current, request_guard, digest) => {
                    self.prepare_close(&mut current);
                    // Not cancelled until it lands, whatever the write did:
                    // the caller resolves the cancel again.
                    self.write_record(&current)
                        .map_err(|error| StartRefusal::Uncertain(error.to_string()))?;
                    Ok(current)
                }
                // A read that failed may hide this intent's own record.
                Err(error @ record::Unreadable::Io(_)) => {
                    return Err(StartRefusal::RecordUnreadable(error));
                }
                // None, another start's, another folder's, or one this build
                // cannot read: none is this intent's, and the fence keeps it so.
                Ok(None) => Err(serde_json::json!({ "record": "none" })),
                Ok(Some(other)) => Err(serde_json::json!({
                    "record": if other.owner == self.owner { "another_start" } else { "another_folder" },
                    "incarnation": other.incarnation,
                })),
                Err(unreadable) => Err(serde_json::json!({
                    "record": unreadable.name(),
                    "error": unreadable.to_string(),
                })),
            }
        };
        match found {
            Ok(current) => self
                .finish_close(owner, current)
                .map(drop)
                .map_err(|error| StartRefusal::Uncertain(error.to_string())),
            Err(found) => {
                self.emit(
                    "pane_holder.cancel_unlanded",
                    serde_json::json!({
                        "pane": pane, "request": request_guard.number(), "found": found,
                    }),
                );
                Ok(())
            }
        }
    }

    /// Claim before expanding the command, and retain the connection's
    /// ownership through preparation, process start and failure cleanup.
    pub fn start_reserved(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        incarnation: u64,
        digest: &str,
        source: &holders::Source,
        request: impl FnOnce() -> Result<StartRequest, StartRefusal>,
    ) -> Result<Started, StartRefusal> {
        let owner = request_guard.owner();
        self.check_owner(owner).map_err(StartRefusal::Failed)?;
        let begun = Instant::now();
        let mut current = {
            let _lock = match self.lock() {
                Ok(lock) => lock,
                Err(why) => {
                    self.fail_reserved(request_guard, pane, incarnation, digest, &why)?;
                    return Err(StartRefusal::Failed(why));
                }
            };
            let mut current = self.exact_reservation(request_guard, pane, incarnation, digest)?;
            match current.phase {
                Phase::Running => return Ok(Started::Existing(current)),
                Phase::Preparing => {
                    return Err(StartRefusal::Uncertain(
                        "this holder is still starting".to_owned(),
                    ));
                }
                Phase::Reserved => {}
                _ => return Err(StartRefusal::Conflict(Box::new(current))),
            }
            let before_preparing = current.clone();
            current.phase = Phase::Preparing;
            if let Err(error) = self.write_record(&current) {
                let refusal = StartRefusal::unwritten(error);
                if matches!(refusal, StartRefusal::Failed(_)) {
                    drop(_lock);
                    self.fail_reservation(&before_preparing, &refusal.to_string());
                }
                return Err(refusal);
            }
            current
        };
        let prepared = (|| {
            let request = request()?;
            if request.pane != pane {
                return Err(StartRefusal::Failed(
                    "the expanded request names another pane".to_owned(),
                ));
            }
            let version = self.prepare_folder(source).map_err(StartRefusal::Failed)?;
            let _lock = self.lock().map_err(StartRefusal::Failed)?;
            let found = self.exact_reservation(request_guard, pane, incarnation, digest)?;
            if found != current {
                return Err(StartRefusal::Conflict(Box::new(found)));
            }
            // `current` stays the record as written until this one lands: a
            // refused write leaves the file as it was, and the failure is
            // settled against that, not against what was never written.
            let mut prepared = current.clone();
            prepared.spec = spec_of(&request);
            prepared.version_folder = version
                .dir
                .file_name()
                .ok_or_else(|| StartRefusal::Failed("the holder version has no name".to_owned()))?
                .to_string_lossy()
                .into_owned();
            self.write_record(&prepared)
                .map_err(StartRefusal::unwritten)?;
            current = prepared;
            Ok((request, version))
        })();
        let (request, version) = match prepared {
            Ok(prepared) => prepared,
            Err(error @ StartRefusal::Conflict(_)) => return Err(error),
            Err(error) => {
                self.fail_reservation(&current, &error.to_string());
                return Err(error);
            }
        };
        let stages = StartStages {
            begun,
            prepared: begun.elapsed(),
            reserved: begun.elapsed(),
        };
        self.start_holder(&request, &version, &current, &stages)
            .map(Started::Started)
    }

    fn matches_intent(
        &self,
        record: &PaneRecord,
        request_guard: &super::Request<'_>,
        digest: &str,
    ) -> bool {
        record.owner == self.owner
            && record.reservation.as_ref().is_some_and(|intent| {
                intent.owner == request_guard.owner().incarnation()
                    && intent.request == digest
                    && intent.number == request_guard.number()
            })
    }

    fn exact_reservation(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        incarnation: u64,
        digest: &str,
    ) -> Result<PaneRecord, StartRefusal> {
        let current = self
            .record(pane)
            .map_err(StartRefusal::RecordUnreadable)?
            .ok_or_else(|| StartRefusal::Failed("the reservation is missing".to_owned()))?;
        if current.incarnation != incarnation
            || !self.matches_intent(&current, request_guard, digest)
        {
            return Err(StartRefusal::Conflict(Box::new(current)));
        }
        Ok(current)
    }

    fn fail_reserved(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        incarnation: u64,
        digest: &str,
        reason: &str,
    ) -> Result<(), StartRefusal> {
        let settled = (|| -> Result<(), String> {
            let _lock = self.lock()?;
            let mut current = match self.exact_reservation(request_guard, pane, incarnation, digest)
            {
                Ok(current) => current,
                // Already gone or replaced by another start: no stuck Reserved
                // record of this attempt remains.
                Err(StartRefusal::Conflict(_) | StartRefusal::Failed(_)) => return Ok(()),
                Err(other) => return Err(other.to_string()),
            };
            match current.phase {
                Phase::Ended => Ok(()),
                Phase::Reserved => {
                    current.phase = Phase::Ended;
                    current.end = Some(End::new(EndReason::StartFailed, reason));
                    self.write_record(&current)
                        .map_err(|error| error.to_string())
                }
                _ => Err("the record changed while it was settled".to_owned()),
            }
        })();
        if let Err(why) = settled {
            self.emit(
                "pane_holder.reservation_failure_unwritten",
                serde_json::json!({
                    "pane": pane, "incarnation": incarnation, "error": why,
                }),
            );
            return Err(StartRefusal::Uncertain(why));
        }
        Ok(())
    }

    /// Ends `current`, this start's own reservation, whose holder was never
    /// started. The start failed whether or not the record can say so: one
    /// that cannot be written (another program holds its file) is logged and
    /// ended by the request's cancel (with-hide/hide#3847).
    fn fail_reservation(&self, current: &PaneRecord, reason: &str) {
        let mut ended = current.clone();
        ended.phase = Phase::Ended;
        ended.end = Some(End::new(EndReason::StartFailed, reason));
        if let Err(why) = self.write_if_unchanged(current, &ended) {
            self.emit(
                "pane_holder.reservation_failure_unwritten",
                serde_json::json!({
                    "pane": current.pane, "incarnation": current.incarnation, "error": why,
                }),
            );
        }
    }
}

fn validate(pane: &str, digest: &str, cwd: &str) -> Result<(), StartRefusal> {
    record::check_pane(pane).map_err(StartRefusal::InvalidPane)?;
    if digest.len() != 64 || !digest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(StartRefusal::Failed(
            "the request digest is invalid".to_owned(),
        ));
    }
    hide_platform::path::from_wire(cwd).map_err(|error| StartRefusal::Failed(error.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::Judgment;
    use super::*;
    use std::time::Duration;

    const DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn cancelling_before_reserve_fences_the_late_request_without_starting_a_program() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let request = owner.issue("p1", DIGEST).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        panes.cancel_reservation(&request, "p1", DIGEST).unwrap();
        assert!(matches!(
            panes.reserve(&request, "p1", DIGEST, &cwd, None),
            Err(StartRefusal::Cancelled)
        ));
        let source = holders::Source {
            program: home.path().join("must-not-run"),
            conpty: None,
            identity: None,
        };
        assert!(
            panes
                .start_reserved(&request, "p1", 1, DIGEST, &source, || panic!(
                    "a cancelled request must not expand the shell"
                ))
                .is_err()
        );
        assert!(
            panes.record("p1").unwrap().is_none(),
            "the request number is the fence; nothing is written for it"
        );
        let number = request.number();
        assert!(!owner.retire(owner.incarnation(), number).unwrap());
        drop(request);
        assert!(owner.retire(owner.incarnation(), number).unwrap());
        assert!(
            owner
                .admit(owner.incarnation(), number, "p1", DIGEST)
                .is_err()
        );
    }

    /// The pane's record as an earlier start of it, whose request is
    /// retired, ended it.
    fn ended_start(panes: &Panes, owner: &super::super::Owner, cwd: &str) -> PaneRecord {
        let first = owner.issue("p1", DIGEST).unwrap();
        let mut earlier = panes.reserve(&first, "p1", DIGEST, cwd, None).unwrap();
        earlier.finish(End::new(EndReason::ProgramExited, "its shell ended"));
        {
            let _lock = panes.lock().unwrap();
            record::write(&layout::pane_record(&panes.state_dir, "p1"), &earlier).unwrap();
        }
        let number = first.number();
        drop(first);
        assert!(owner.retire(owner.incarnation(), number).unwrap());
        earlier
    }

    thread_local! {
        static EVENTS: std::cell::RefCell<Vec<serde_json::Value>> =
            const { std::cell::RefCell::new(Vec::new()) };
        /// Run when the next record write fails, as it is logged: the moment
        /// between a refused write and whatever settles it.
        static ON_UNWRITTEN: std::cell::RefCell<Option<LetGo>> =
            const { std::cell::RefCell::new(None) };
    }

    fn remember(event: serde_json::Value) {
        let unwritten = event["event"] == "pane_holder.record_unwritten";
        EVENTS.with(|events| events.borrow_mut().push(event));
        if unwritten && let Some(hook) = ON_UNWRITTEN.with(|hook| hook.borrow_mut().take()) {
            hook();
        }
    }

    /// with-hide/hide#3729: a pane record the system refused to write left
    /// the record as it was, so the start failed, and it is logged where it
    /// failed. Read as "outcome unknown", it left the new tab waiting for a
    /// confirmation no terminal could give. Refused on macOS and Linux by a
    /// records folder that cannot be written, on Windows by another program
    /// holding the record open without delete sharing, past the write's
    /// wait for it.
    #[test]
    fn a_record_write_refused_before_replacing_fails_the_start_and_is_logged() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let earlier = ended_start(&panes, &owner, &cwd);
        let path = layout::pane_record(&panes.state_dir, "p1");
        #[cfg(unix)]
        let refuse = {
            use std::os::unix::fs::PermissionsExt;
            let records = layout::pane_records(&panes.state_dir);
            std::fs::set_permissions(&records, std::fs::Permissions::from_mode(0o500)).unwrap();
            struct Writable(std::path::PathBuf);
            impl Drop for Writable {
                fn drop(&mut self) {
                    let _ =
                        std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o700));
                }
            }
            // An account that writes past a folder's mode (root) refuses
            // nothing here.
            if std::fs::write(records.join("probe"), b"").is_ok() {
                return;
            }
            Writable(records)
        };
        #[cfg(windows)]
        let refuse = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::File::options()
                .read(true)
                .share_mode(0x1 | 0x2)
                .open(&path)
                .unwrap()
        };
        EVENTS.with(|events| events.borrow_mut().clear());

        let request = owner.issue("p1", DIGEST).unwrap();
        let refused = panes
            .reserve(&request, "p1", DIGEST, &cwd, Some(earlier.incarnation))
            .unwrap_err();
        drop(refuse);

        assert!(
            matches!(&refused, StartRefusal::Failed(why) if why.contains("record could not be written")),
            "{refused}"
        );
        assert_eq!(record::read(&path).unwrap(), Some(earlier.clone()));
        let logged = EVENTS.with(|events| events.borrow().clone());
        let unwritten = logged
            .iter()
            .find(|event| event["event"] == "pane_holder.record_unwritten")
            .unwrap_or_else(|| panic!("no record_unwritten in {logged:?}"));
        assert_eq!(unwritten["pane"], "p1");
        assert_eq!(unwritten["file"], "pane_record");
        assert_eq!(unwritten["phase"], "before_replace");
        assert!(
            unwritten["error"]
                .as_str()
                .is_some_and(|error| !error.is_empty())
        );
    }

    /// What ends a refusal the test made.
    type LetGo = Box<dyn FnOnce()>;

    /// What a refused start left: its answer, the log, its reservation and
    /// the record on disk afterwards.
    struct Refused {
        answer: StartRefusal,
        logged: Vec<serde_json::Value>,
        reserved: PaneRecord,
        on_disk: PaneRecord,
    }

    /// What a start whose last record write before its holder starts (the
    /// one that names its command) was refused left: its answer, the log,
    /// and the record. The write is refused from inside the start's request
    /// (a records folder that cannot be written on macOS and Linux, another
    /// handle holding the record without delete sharing on Windows); with
    /// `let_go`, the refusal ends as the failed write is logged, before the
    /// start's failure is settled.
    fn refuse_the_last_write(let_go: bool) -> Option<Refused> {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let program = home.path().join("holder-program");
        std::fs::write(&program, b"not run").unwrap();
        let source = holders::Source {
            program,
            conpty: None,
            identity: None,
        };
        let request = owner.issue("p1", DIGEST).unwrap();
        let reserved = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
        let path = layout::pane_record(&panes.state_dir, "p1");
        #[cfg(unix)]
        let records = layout::pane_records(&panes.state_dir);
        let release: std::rc::Rc<std::cell::RefCell<Option<LetGo>>> = Default::default();
        EVENTS.with(|events| events.borrow_mut().clear());

        let refused = panes
            .start_reserved(
                &request,
                "p1",
                reserved.incarnation,
                DIGEST,
                &source,
                || {
                    #[cfg(unix)]
                    let end: LetGo = {
                        use std::os::unix::fs::PermissionsExt;
                        let mode = |mode| std::fs::Permissions::from_mode(mode);
                        std::fs::set_permissions(&records, mode(0o500)).unwrap();
                        let records = records.clone();
                        Box::new(move || std::fs::set_permissions(&records, mode(0o700)).unwrap())
                    };
                    #[cfg(windows)]
                    let end: LetGo = {
                        use std::os::windows::fs::OpenOptionsExt;
                        let held = std::fs::File::options()
                            .read(true)
                            .share_mode(0x1 | 0x2)
                            .open(&path)
                            .unwrap();
                        Box::new(move || drop(held))
                    };
                    if let_go {
                        ON_UNWRITTEN.with(|hook| *hook.borrow_mut() = Some(end));
                    } else {
                        *release.borrow_mut() = Some(end);
                    }
                    Ok(StartRequest {
                        pane: "p1".to_owned(),
                        program: vec!["never-started".into()],
                        cwd: home.path().to_owned(),
                        env: Vec::new(),
                        size: hide_holder_protocol::Size::checked(24, 80).unwrap(),
                        theme: hide_holder_protocol::Theme {
                            foreground: None,
                            background: None,
                            cursor: None,
                            palette: Vec::new(),
                            appearance: hide_holder_protocol::Appearance::Unknown,
                        },
                    })
                },
            )
            .unwrap_err();
        // Whichever end the start did not reach is reached here.
        for end in [
            ON_UNWRITTEN.with(|hook| hook.borrow_mut().take()),
            release.borrow_mut().take(),
        ]
        .into_iter()
        .flatten()
        {
            end();
        }
        let logged = EVENTS.with(|events| events.borrow().clone());
        // An account that writes past a folder's mode (root) refused nothing.
        if !logged
            .iter()
            .any(|event| event["event"] == "pane_holder.record_unwritten")
        {
            return None;
        }
        let on_disk = record::read(&path).unwrap().unwrap();
        Some(Refused {
            answer: refused,
            logged,
            reserved,
            on_disk,
        })
    }

    fn named<'a>(logged: &'a [serde_json::Value], event: &str) -> Vec<&'a serde_json::Value> {
        logged
            .iter()
            .filter(|line| line["event"] == event)
            .collect()
    }

    /// A refusal that ends before the start's failure is settled: the start
    /// fails, and its record says so. Settled against the record it meant
    /// to write (its command and version folder, never written), it read
    /// "the record changed" and stayed unknown.
    #[test]
    fn a_start_whose_last_record_write_is_refused_fails_and_ends_its_record() {
        let Some(Refused {
            answer: refused,
            logged,
            reserved,
            on_disk,
        }) = refuse_the_last_write(true)
        else {
            return;
        };
        assert!(matches!(&refused, StartRefusal::Failed(_)), "{refused}");
        assert_eq!(named(&logged, "pane_holder.record_unwritten").len(), 1);
        assert!(named(&logged, "pane_holder.reservation_failure_unwritten").is_empty());
        assert_eq!(on_disk.phase, Phase::Ended);
        assert_eq!(on_disk.incarnation, reserved.incarnation);
        assert_eq!(on_disk.spec, reserved.spec);
        assert!(on_disk.holder.is_none());
    }

    /// A refusal that lasts: the start's end cannot be written either, so
    /// the record stays as written, preparing and naming no holder, logged
    /// with the write's own error. No holder was started, so the start
    /// failed all the same: an unknown outcome left its tab on the screen
    /// (with-hide/hide#3847).
    #[test]
    fn a_start_whose_record_stays_refused_fails_and_leaves_it_as_written() {
        let Some(Refused {
            answer: refused,
            logged,
            reserved,
            on_disk,
        }) = refuse_the_last_write(false)
        else {
            return;
        };
        assert!(matches!(&refused, StartRefusal::Failed(_)), "{refused}");
        let unwritten = named(&logged, "pane_holder.record_unwritten");
        assert_eq!(unwritten.len(), 2, "{logged:?}");
        assert!(
            unwritten
                .iter()
                .all(|event| event["phase"] == "before_replace")
        );
        let settled = named(&logged, "pane_holder.reservation_failure_unwritten");
        assert!(
            settled.len() == 1
                && settled[0]["error"]
                    .as_str()
                    .is_some_and(|error| error.contains("before replacement")),
            "{logged:?}"
        );
        assert_eq!(on_disk.phase, Phase::Preparing);
        assert_eq!(on_disk.spec, reserved.spec);
        assert!(on_disk.holder.is_none());
    }

    /// with-hide/hide#3615: a holder whose process the system will not
    /// describe is judged by its listener's lock, alike by the start that
    /// would replace it and by the reconcile that would end it: held, it
    /// runs; free, it is gone; a lock that cannot be read leaves it unknown,
    /// and an unknown holder is neither ended as lost nor given a second
    /// holder beside it, and its record stays as it was.
    #[test]
    fn a_holder_the_system_will_not_describe_is_judged_by_its_listener_alike_by_start_and_reconcile()
     {
        use hide_platform::ipc::LocalListener;

        #[derive(Clone, Copy, Debug)]
        enum Lock {
            Held,
            Free,
            Unreadable,
        }
        for (row, lock) in [Lock::Held, Lock::Free, Lock::Unreadable]
            .into_iter()
            .enumerate()
        {
            let pid = 4_000_000_000 + row as u32;
            super::super::tests::refuse_to_describe(pid);
            // One folder for the start and one for the reconcile, so each
            // judges the record as the other found it.
            let judged = [(), ()].map(|()| {
                let home = crate::short_tempdir();
                let panes = Panes::open(home.path(), &home.path().join("s"), |_| {}).unwrap();
                let owner = panes.acquire(Duration::ZERO).unwrap();
                let cwd = hide_platform::path::to_wire(home.path()).unwrap();
                let mut running = ended_start(&panes, &owner, &cwd);
                running.phase = Phase::Running;
                running.end = None;
                running.holder = Some(record::Identity { pid, started: 1 });
                {
                    let _lock = panes.lock().unwrap();
                    record::write(&layout::pane_record(&panes.state_dir, "p1"), &running).unwrap();
                }
                let socket = panes.socket("p1");
                let mut lock_path = socket.clone().into_os_string();
                lock_path.push(".lock");
                let listener = match lock {
                    Lock::Held => Some(LocalListener::bind(&socket).unwrap()),
                    Lock::Free => None,
                    Lock::Unreadable => {
                        std::fs::create_dir_all(&lock_path).unwrap();
                        None
                    }
                };
                (home, panes, owner, cwd, running, listener)
            });
            let [start, reconcile] = judged;

            let (_home, panes, owner, cwd, running, _listener) = &start;
            let replacement = owner.issue("p1", DIGEST).unwrap();
            let started = panes.reserve(&replacement, "p1", DIGEST, cwd, Some(running.incarnation));
            match (lock, &started) {
                (Lock::Held, Err(StartRefusal::EarlierRuns(left))) => assert_eq!(left, &[pid]),
                (Lock::Free, Ok(reserved)) => assert!(reserved.incarnation > running.incarnation),
                (Lock::Unreadable, Err(StartRefusal::HolderUnconfirmed(why))) => {
                    assert!(why.contains("cannot be read"), "{why}");
                }
                _ => panic!("{lock:?}: the start answered {started:?}"),
            }
            if !matches!(lock, Lock::Free) {
                assert_eq!(
                    panes.record("p1").unwrap().as_ref(),
                    Some(running),
                    "{lock:?}"
                );
            }

            let (_home, panes, owner, _cwd, running, _listener) = &reconcile;
            let found = panes.reconcile(owner, Duration::from_secs(30));
            let judgment = &found.panes["p1"];
            match (lock, judgment) {
                (Lock::Held, Judgment::Alive(_)) => {}
                (Lock::Free, Judgment::Ended(ended)) => assert_eq!(
                    ended.end.as_ref().map(|end| end.reason),
                    Some(EndReason::HolderLost)
                ),
                (Lock::Unreadable, Judgment::Unconfirmed(_, why)) => {
                    assert!(why.contains("cannot be read"), "{why}");
                }
                _ => panic!("{lock:?}: the reconcile judged {judgment:?}"),
            }
            if !matches!(lock, Lock::Free) {
                assert_eq!(
                    panes.record("p1").unwrap().as_ref(),
                    Some(running),
                    "{lock:?}"
                );
            }
        }
    }

    /// with-hide/hide#3615: a restart's replacement whose reserve answered
    /// unknown before it wrote anything left the pane's earlier record in
    /// place, and its cancel was refused `pane_conflict` for as long as the
    /// daemon ran. A cancel of a request that never landed fences that
    /// request and leaves the other intent's record as it was.
    #[test]
    fn cancelling_a_request_whose_reserve_never_landed_fences_it_and_keeps_the_record_there() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let earlier = ended_start(&panes, &owner, &cwd);

        let replacement = owner.issue("p1", DIGEST).unwrap();
        panes
            .cancel_reservation(&replacement, "p1", DIGEST)
            .expect("nothing of the replacement is on disk, so its cancel is confirmed");
        assert_eq!(panes.record("p1").unwrap().unwrap(), earlier);
        assert!(
            matches!(
                panes.reserve(&replacement, "p1", DIGEST, &cwd, Some(earlier.incarnation)),
                Err(StartRefusal::Cancelled)
            ),
            "a late reserve of the cancelled request is refused"
        );
        assert_eq!(panes.record("p1").unwrap().unwrap(), earlier);
        let number = replacement.number();
        drop(replacement);
        assert!(owner.retire(owner.incarnation(), number).unwrap());
        assert!(
            owner
                .admit(owner.incarnation(), number, "p1", DIGEST)
                .is_err()
        );
        let next = owner.issue("p1", DIGEST).unwrap();
        let restarted = panes
            .reserve(&next, "p1", DIGEST, &cwd, Some(earlier.incarnation))
            .unwrap();
        assert!(restarted.incarnation > earlier.incarnation);
    }

    /// The fence a cancel leaves is held in memory, not in a record: once
    /// the owner turns over, no worker of the old owner runs (`acquire`
    /// waits for them) and the new owner admits none of its numbers, so the
    /// late reserve of a cancelled request is refused and the record it
    /// would have replaced stays as it was.
    #[test]
    fn a_cancelled_request_stays_fenced_after_the_owner_turns_over() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let earlier = ended_start(&panes, &owner, &cwd);
        let replacement = owner.issue("p1", DIGEST).unwrap();
        panes
            .cancel_reservation(&replacement, "p1", DIGEST)
            .unwrap();
        let (previous, number) = (owner.incarnation(), replacement.number());
        drop(replacement);
        drop(owner);

        let owner = panes.acquire(Duration::ZERO).unwrap();
        panes.reconcile(&owner, Duration::from_secs(2));
        assert!(
            owner.admit(previous, number, "p1", DIGEST).is_err(),
            "the new owner admits no number of the old one"
        );
        assert_eq!(panes.record("p1").unwrap().unwrap(), earlier);
    }

    #[test]
    fn a_new_owner_recovers_the_id_but_fences_the_previous_start_incarnation() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let request = owner.issue("p1", DIGEST).unwrap();
        let first = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
        assert_eq!(
            panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap(),
            first
        );
        let previous_owner = owner.incarnation();
        drop(request);
        drop(owner);
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let recovered = panes.reconcile(&owner, Duration::from_secs(2));
        assert!(matches!(
            recovered.panes.get("p1"),
            Some(super::super::Judgment::Recoverable(_))
        ));
        assert!(owner.admit(previous_owner, 1, "p1", DIGEST).is_err());
        let request = owner.issue("p1", DIGEST).unwrap();
        let next = panes
            .reserve(&request, "p1", DIGEST, &cwd, Some(first.incarnation))
            .unwrap();
        assert_ne!(first.incarnation, next.incarnation);
        let source = holders::Source {
            program: home.path().join("must-not-run"),
            conpty: None,
            identity: None,
        };
        assert!(matches!(
            panes.start_reserved(
                &request,
                "p1",
                first.incarnation,
                DIGEST,
                &source,
                || panic!("an old incarnation must not expand the shell")
            ),
            Err(StartRefusal::Conflict(_))
        ));
        assert_eq!(panes.record("p1").unwrap().unwrap(), next);
    }

    /// 2026-11-06: the ended-record cap dropped the records of 44 rebooted
    /// panes before their restarts replaced them, and each restart was
    /// refused for good. A replaced record that is gone names nothing that
    /// runs, so the pane starts again under a new incarnation.
    #[test]
    fn a_replacement_whose_record_was_dropped_starts_the_pane_afresh() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let request = owner.issue("p1", DIGEST).unwrap();
        let first = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
        drop(request);
        std::fs::remove_file(layout::pane_record(&panes.state_dir, "p1")).unwrap();

        let request = owner.issue("p1", DIGEST).unwrap();
        let next = panes
            .reserve(&request, "p1", DIGEST, &cwd, Some(first.incarnation))
            .unwrap();
        assert!(next.incarnation > first.incarnation);
        assert_eq!(next.phase, Phase::Reserved);
        assert_eq!(panes.record("p1").unwrap().unwrap(), next);
    }

    /// A connection's numbers come from one place: a number handed out for
    /// a later admission and a library caller's whole request never share
    /// one, and an unsent number is retired like any other.
    #[test]
    fn a_handed_out_number_and_an_issued_request_never_share_a_number() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let handed = owner.number().unwrap();
        let issued = owner.issue("p1", DIGEST).unwrap();
        assert_ne!(handed, issued.number());
        let admitted = owner
            .admit(owner.incarnation(), handed, "p2", DIGEST)
            .unwrap();
        assert!(
            owner
                .admit(owner.incarnation(), handed, "p1", DIGEST)
                .is_err()
        );
        drop(admitted);
        drop(issued);
        let unsent = owner.number().unwrap();
        assert!(owner.retire(owner.incarnation(), unsent).unwrap());
        assert!(
            owner
                .admit(owner.incarnation(), unsent, "p3", DIGEST)
                .is_err()
        );
    }

    #[test]
    fn unresolved_requests_keep_the_cap_but_a_confirmed_completion_releases_it() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        for n in 0..HOLDER_CAP {
            let request = owner.issue(&format!("p{n}"), DIGEST).unwrap();
            panes
                .reserve(&request, &format!("p{n}"), DIGEST, &cwd, None)
                .unwrap();
            // Its answer was lost; no retirement is implied by worker exit.
        }
        assert!(owner.issue("new", DIGEST).is_err());
        let request = owner.admit(owner.incarnation(), 1, "p0", DIGEST).unwrap();
        panes.cancel_reservation(&request, "p0", DIGEST).unwrap();
        assert!(panes.forget(&owner, "p0").is_err());
        assert!(!owner.retire(owner.incarnation(), 1).unwrap());
        drop(request);
        let request = owner.issue("new", DIGEST).unwrap();
        panes.reserve(&request, "new", DIGEST, &cwd, None).unwrap();
        assert_eq!(panes.live().unwrap(), HOLDER_CAP);
    }

    #[test]
    fn normal_completion_does_not_turn_the_live_cap_into_a_lifetime_limit() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        for n in 1..=HOLDER_CAP * 3 {
            let pane = format!("p{n}");
            let request = owner.issue(&pane, DIGEST).unwrap();
            let mut current = panes.reserve(&request, &pane, DIGEST, &cwd, None).unwrap();
            // Exercise storage transitions without starting 384 processes.
            current.finish(End::new(EndReason::ProgramExited, "completed"));
            {
                let _lock = panes.lock().unwrap();
                record::write(&layout::pane_record(&panes.state_dir, &pane), &current).unwrap();
            }
            assert!(!owner.retire(owner.incarnation(), request.number()).unwrap());
            drop(request);
        }
        assert_eq!(panes.live().unwrap(), 0);
        let request = owner.issue("next", DIGEST).unwrap();
        panes.reserve(&request, "next", DIGEST, &cwd, None).unwrap();
        assert!(panes.record("p1").unwrap().is_none());
        assert!(owner.admit(owner.incarnation(), 1, "p1", DIGEST).is_err());
        assert_eq!(panes.scan().unwrap().len(), super::super::ENDED_KEPT + 1);
    }

    fn dummy_start_request(pane: &str, home: &std::path::Path) -> StartRequest {
        StartRequest {
            pane: pane.to_owned(),
            program: vec!["never-started".into()],
            cwd: home.to_owned(),
            env: Vec::new(),
            size: hide_holder_protocol::Size::checked(24, 80).unwrap(),
            theme: hide_holder_protocol::Theme {
                foreground: None,
                background: None,
                cursor: None,
                palette: Vec::new(),
                appearance: hide_holder_protocol::Appearance::Unknown,
            },
        }
    }

    /// with-hide/hide#4197: a Lock #2 timeout in `start_reserved` must end
    /// the `Phase::Reserved` record as `StartFailed` (when the lock clears) so
    /// the same pane can start again; if the lock stays held and the end
    /// cannot be written, it returns `Uncertain` instead of falsely retiring
    /// a stuck `Reserved` record.
    #[test]
    fn second_lock_timeout_in_start_reserved_ends_reserved_record_or_stays_uncertain() {
        for release_on_timeout in [true, false] {
            let home = tempfile::tempdir().unwrap();
            let mut panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
            panes.lock_wait = Duration::from_millis(20);
            let owner = panes.acquire(Duration::ZERO).unwrap();
            let cwd = hide_platform::path::to_wire(home.path()).unwrap();
            let request = owner.issue("p1", DIGEST).unwrap();
            let reserved = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
            assert_eq!(reserved.phase, Phase::Reserved);

            let held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
                .unwrap()
                .expect("the test holds the records lock");
            let held = std::rc::Rc::new(std::cell::RefCell::new(Some(held)));
            if release_on_timeout {
                let held = std::rc::Rc::clone(&held);
                super::super::tests::set_on_lock_timeout(Some(Box::new(move || {
                    held.borrow_mut().take();
                })));
            }
            let source = holders::Source {
                program: home.path().join("must-not-run"),
                conpty: None,
                identity: None,
            };
            let refused = panes
                .start_reserved(
                    &request,
                    "p1",
                    reserved.incarnation,
                    DIGEST,
                    &source,
                    || panic!("must not expand after Lock #2 failure"),
                )
                .unwrap_err();
            super::super::tests::set_on_lock_timeout(None);
            held.borrow_mut().take();

            let on_disk = panes.record("p1").unwrap().unwrap();
            if release_on_timeout {
                assert!(matches!(refused, StartRefusal::Failed(_)), "{refused:?}");
                assert_eq!(on_disk.phase, Phase::Ended);
                assert_eq!(
                    on_disk.end.as_ref().map(|end| end.reason),
                    Some(EndReason::StartFailed)
                );
                let number = request.number();
                drop(request);
                assert!(owner.retire(owner.incarnation(), number).unwrap());
                // Same pane can immediately reserve and start again.
                let retry = owner.issue("p1", DIGEST).unwrap();
                let next = panes
                    .reserve(&retry, "p1", DIGEST, &cwd, Some(reserved.incarnation))
                    .unwrap();
                assert!(next.incarnation > reserved.incarnation);
            } else {
                assert!(matches!(refused, StartRefusal::Uncertain(_)), "{refused:?}");
                assert_eq!(on_disk.phase, Phase::Reserved);
            }
        }
    }

    /// with-hide/hide#4197: a Lock #3 timeout in `start_reserved` ends the
    /// `Phase::Preparing` record as `StartFailed` once the lock clears so the
    /// same pane can start again.
    #[test]
    fn third_lock_timeout_in_start_reserved_ends_preparing_record() {
        let home = tempfile::tempdir().unwrap();
        let mut panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
        panes.lock_wait = Duration::from_millis(20);
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let program = home.path().join("holder-program");
        std::fs::write(&program, b"not run").unwrap();
        let source = holders::Source {
            program,
            conpty: None,
            identity: None,
        };
        let request = owner.issue("p1", DIGEST).unwrap();
        let reserved = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();

        let lock_path = layout::pane_records_lock(&panes.state_dir);
        let held: std::rc::Rc<std::cell::RefCell<Option<hide_platform::fs::lock::Lock>>> =
            Default::default();
        let refused = panes
            .start_reserved(
                &request,
                "p1",
                reserved.incarnation,
                DIGEST,
                &source,
                || {
                    let lock = record::lock(&lock_path, Duration::ZERO)
                        .unwrap()
                        .expect("the test holds the records lock for Lock #3");
                    *held.borrow_mut() = Some(lock);
                    let held = std::rc::Rc::clone(&held);
                    super::super::tests::set_on_lock_timeout(Some(Box::new(move || {
                        held.borrow_mut().take();
                    })));
                    Ok(dummy_start_request("p1", home.path()))
                },
            )
            .unwrap_err();
        super::super::tests::set_on_lock_timeout(None);
        held.borrow_mut().take();

        assert!(matches!(refused, StartRefusal::Failed(_)), "{refused:?}");
        let on_disk = panes.record("p1").unwrap().unwrap();
        assert_eq!(on_disk.phase, Phase::Ended);
        assert_eq!(
            on_disk.end.as_ref().map(|end| end.reason),
            Some(EndReason::StartFailed)
        );
        let number = request.number();
        drop(request);
        assert!(owner.retire(owner.incarnation(), number).unwrap());
        let retry = owner.issue("p1", DIGEST).unwrap();
        let next = panes
            .reserve(&retry, "p1", DIGEST, &cwd, Some(reserved.incarnation))
            .unwrap();
        assert!(next.incarnation > reserved.incarnation);
    }

    /// with-hide/hide#4197: when `start_holder` fails to spawn the holder
    /// process and `settle_failed_start` confirms the record ended,
    /// `start_reserved` returns definite `StartRefusal::Failed` (not
    /// `Uncertain`) and leaves no `Preparing` record behind.
    #[test]
    fn start_holder_spawn_failure_is_a_definite_failure_with_no_preparing_record() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        // A non-executable/unrunnable file passes version-folder preparation
        // and fails `start_resident` inside `start_holder`.
        let program = home.path().join("not-a-holder");
        std::fs::write(&program, b"not executable").unwrap();
        let source = holders::Source {
            program,
            conpty: None,
            identity: None,
        };
        let request = owner.issue("p1", DIGEST).unwrap();
        let reserved = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
        let refused = panes
            .start_reserved(
                &request,
                "p1",
                reserved.incarnation,
                DIGEST,
                &source,
                || Ok(dummy_start_request("p1", home.path())),
            )
            .unwrap_err();
        assert!(matches!(refused, StartRefusal::Failed(_)), "{refused:?}");
        let on_disk = panes.record("p1").unwrap().unwrap();
        assert_eq!(on_disk.phase, Phase::Ended);
        assert_eq!(
            on_disk.end.as_ref().map(|end| end.reason),
            Some(EndReason::StartFailed)
        );
        let number = request.number();
        drop(request);
        assert!(owner.retire(owner.incarnation(), number).unwrap());
        let retry = owner.issue("p1", DIGEST).unwrap();
        let next = panes
            .reserve(&retry, "p1", DIGEST, &cwd, Some(reserved.incarnation))
            .unwrap();
        assert!(next.incarnation > reserved.incarnation);
    }

    /// with-hide/hide#4197 (c1): with 135 ended records and the oldest 6
    /// holding `<pane>.sock.lock` exclusively, `reserve()` must not wait out
    /// `LOCK_RELEASE` (2 s per socket) or hold `records/.lock` across socket
    /// cleanup, process walks or a full record scan, finishing well under
    /// 200 ms while still pruning the excess ended records and leaving held
    /// socket locks untouched.
    #[test]
    fn reserve_with_135_ended_records_and_held_socket_lock_finishes_under_200ms() {
        use hide_platform::fs::lock::{Mode, Waited, lock_file};
        use hide_platform::fs::private::open_own_file;

        let home = crate::short_tempdir();
        let panes = Panes::open(home.path(), &home.path().join("s"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();
        let holders_dir = layout::holder_panes(&panes.state_dir);
        std::fs::create_dir_all(&holders_dir).unwrap();

        let mut held_sockets = Vec::new();
        for i in 0..135usize {
            let pane = format!("e{i:03}");
            let mut rec = PaneRecord {
                format: RECORD_FORMAT,
                pane: pane.clone(),
                owner: panes.owner().to_owned(),
                incarnation: (i + 1) as u64,
                phase: Phase::Ended,
                protocol: PROTOCOL_VERSION,
                version_folder: "v1-0000000000000000".to_owned(),
                spec: DIGEST.to_owned(),
                reservation: None,
                reserved_at_unix_ms: 1_000 + i as u64,
                boot: panes.boot.clone(),
                holder: None,
                program: None,
                end: Some(End {
                    reason: EndReason::ProgramExited,
                    exit_code: Some(0),
                    left: Vec::new(),
                    detail: "ended".to_owned(),
                    at_unix_ms: 2_000 + i as u64,
                }),
            };
            // Ensure timestamps increase strictly with `i` so `e000..e006` are
            // the 7 oldest ended records selected for pruning.
            rec.end.as_mut().unwrap().at_unix_ms = 2_000 + i as u64;
            record::write(&layout::pane_record(&panes.state_dir, &pane), &rec).unwrap();
            if i < 6 {
                let mut sock_lock = layout::holder_socket(&panes.state_dir, &pane).into_os_string();
                sock_lock.push(".lock");
                let sock_lock = std::path::PathBuf::from(sock_lock);
                let file = open_own_file(&sock_lock, true).unwrap();
                let Waited::Locked(guard) =
                    lock_file(file, Mode::Exclusive, Duration::ZERO, &|| false).unwrap()
                else {
                    panic!("test could not lock {}", sock_lock.display());
                };
                held_sockets.push((sock_lock, guard));
            }
        }

        let request = owner.issue("fresh", DIGEST).unwrap();
        let started = Instant::now();
        let reserved = panes
            .reserve(&request, "fresh", DIGEST, &cwd, None)
            .expect("reserve succeeds with 135 ended records");
        let elapsed = started.elapsed();

        assert_eq!(reserved.phase, Phase::Reserved);
        assert!(
            elapsed < Duration::from_millis(200),
            "reserve() with 135 ended records and 6 held socket locks took {elapsed:?} (>= 200 ms)"
        );
        for i in 0..7usize {
            assert!(
                panes.record(&format!("e{i:03}")).unwrap().is_none(),
                "oldest ended record e{i:03} should be pruned"
            );
        }
        for i in 7..135usize {
            assert!(
                panes.record(&format!("e{i:03}")).unwrap().is_some(),
                "newest 128 ended records stay retained (e{i:03})"
            );
        }
        assert_eq!(panes.scan().unwrap().len(), super::super::ENDED_KEPT + 1);
        for (sock_lock, _guard) in &held_sockets {
            assert!(
                sock_lock.exists(),
                "held socket lock {} must not be removed",
                sock_lock.display()
            );
        }
        drop(held_sockets);
    }

    /// with-hide/hide#4197 (c2): `Panes::live_ids` / `Panes::live` (used by
    /// `hided`'s `watch_idle` and `guest_node`'s `watch_life`) must read the
    /// atomically replaced records without taking `records/.lock`, counting
    /// non-ended, format-1 legacy and unreadable records alike while skipping
    /// ended ones.
    #[test]
    fn live_ids_reads_records_without_taking_the_records_lock() {
        let home = tempfile::tempdir().unwrap();
        let mut panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        panes.lock_wait = Duration::from_millis(50);

        let write_rec = |pane: &str, format: u64, phase: Phase| {
            let rec = PaneRecord {
                format,
                pane: pane.to_owned(),
                owner: panes.owner().to_owned(),
                incarnation: 1,
                phase,
                protocol: PROTOCOL_VERSION,
                version_folder: "v1-0000000000000000".to_owned(),
                spec: DIGEST.to_owned(),
                reservation: None,
                reserved_at_unix_ms: 1,
                boot: panes.boot.clone(),
                holder: None,
                program: None,
                end: (phase == Phase::Ended).then(|| End::new(EndReason::ProgramExited, "done")),
            };
            record::write(&layout::pane_record(&panes.state_dir, pane), &rec).unwrap();
        };
        write_rec("p1", RECORD_FORMAT, Phase::Running);
        std::fs::write(layout::pane_record(&panes.state_dir, "p2"), b"{corrupt").unwrap();
        write_rec("p3", RECORD_FORMAT, Phase::Ended);
        write_rec("p4", record::LEGACY_RECORD_FORMAT, Phase::Running);

        let _held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
            .unwrap()
            .expect("the test holds the global records lock");

        let live_ids = panes
            .live_ids()
            .expect("live_ids must not wait on records/.lock");
        assert_eq!(live_ids, vec!["p1", "p2", "p4"]);
        assert_eq!(panes.live().unwrap(), 3);
    }

    /// with-hide/hide#4197: `forget()` checks process liveness outside
    /// `records/.lock` so a leftover-process refusal never blocks behind or
    /// holds `records/.lock`.
    #[test]
    fn forget_checks_leftover_processes_outside_the_records_lock() {
        let home = tempfile::tempdir().unwrap();
        let mut panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        panes.lock_wait = Duration::from_millis(50);
        let owner = panes.acquire(Duration::ZERO).unwrap();

        #[cfg(unix)]
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("60")
            .spawn()
            .unwrap();
        #[cfg(windows)]
        let mut child = std::process::Command::new(
            std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()),
        )
        .args(["/d", "/c", "ping -n 60 127.0.0.1 >NUL"])
        .spawn()
        .unwrap();
        let pid = child.id();

        let mut end = End::new(EndReason::HolderFailed, "leftover");
        end.left.push(pid);
        let rec = PaneRecord {
            format: RECORD_FORMAT,
            pane: "p1".to_owned(),
            owner: panes.owner().to_owned(),
            incarnation: 1,
            phase: Phase::Ended,
            protocol: PROTOCOL_VERSION,
            version_folder: String::new(),
            spec: DIGEST.to_owned(),
            reservation: None,
            reserved_at_unix_ms: 1,
            boot: panes.boot.clone(),
            holder: None,
            program: None,
            end: Some(end),
        };
        record::write(&layout::pane_record(&panes.state_dir, "p1"), &rec).unwrap();

        let _held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
            .unwrap()
            .expect("test holds records/.lock");

        let refused = panes.forget(&owner, "p1").unwrap_err();
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            matches!(refused, super::super::ForgetRefusal::ProcessesRun(ref pids) if pids == &[pid]),
            "expected ProcessesRun outside records/.lock, got {refused:?}"
        );
    }

    /// with-hide/hide#4197 (c2): a holder from a previous version folder uses
    /// the global `records/.lock` and may write format-1 records; this guards
    /// against splitting `records/.lock` by verifying `reserve()` still
    /// synchronizes on that same global lock file (cross-process
    /// `flock`/`LockFileEx` exclusion is covered by `hide-platform/tests/it/fs.rs`,
    /// `a_lock_held_by_another_process_ends_with_that_process`).
    #[test]
    fn previous_version_holder_remains_mutually_excluded_by_the_global_records_lock() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();

        let mut legacy = PaneRecord {
            format: record::LEGACY_RECORD_FORMAT,
            pane: "p1".to_owned(),
            owner: panes.owner().to_owned(),
            incarnation: 10,
            phase: Phase::Ended,
            protocol: PROTOCOL_VERSION,
            version_folder: "v1-oldbuild00000000".to_owned(),
            spec: DIGEST.to_owned(),
            reservation: None,
            reserved_at_unix_ms: 1,
            boot: panes.boot.clone(),
            holder: None,
            program: None,
            end: Some(End::new(EndReason::ProgramExited, "done")),
        };
        let path = layout::pane_record(&panes.state_dir, "p1");
        record::write(&path, &legacy).unwrap();

        // Previous-version holder takes global records/.lock before updating.
        let lock_path = layout::pane_records_lock(&panes.state_dir);
        let old_holder_lock = record::lock(&lock_path, Duration::ZERO)
            .unwrap()
            .expect("previous-version holder takes global lock");

        let request = owner.issue("p1", DIGEST).unwrap();
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let outcome = std::thread::scope(|scope| {
            let reserver = scope.spawn(|| {
                started_tx.send(()).unwrap();
                panes.reserve(&request, "p1", DIGEST, &cwd, Some(10))
            });
            started_rx.recv().unwrap();
            // While holding global records/.lock, the old holder advances the
            // record to incarnation 11 (simulating an in-flight update); once
            // it releases the lock, `reserve()` must see incarnation 11 and
            // refuse `Conflict` instead of overwriting it.
            legacy.incarnation = 11;
            legacy.phase = Phase::Running;
            legacy.end = None;
            record::write(&path, &legacy).unwrap();
            drop(old_holder_lock);
            reserver.join().unwrap()
        });
        assert!(
            matches!(outcome, Err(StartRefusal::Conflict(ref found)) if found.incarnation == 11),
            "expected Conflict seeing the old holder's update, got {outcome:?}"
        );
        assert_eq!(panes.record("p1").unwrap(), Some(legacy));
    }

    /// with-hide/hide#4197: if a pre-scanned ended record changes to live
    /// before `records/.lock` is acquired, `(FileId, Stamp)` verification
    /// catches the replacement and still enforces `HOLDER_CAP`.
    #[test]
    fn prescan_stamp_verification_catches_a_record_changed_to_live_before_the_lock() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();

        let make_rec = |pane: &str, phase: Phase| PaneRecord {
            format: RECORD_FORMAT,
            pane: pane.to_owned(),
            owner: panes.owner().to_owned(),
            incarnation: 1,
            phase,
            protocol: PROTOCOL_VERSION,
            version_folder: "v1-0000000000000000".to_owned(),
            spec: DIGEST.to_owned(),
            reservation: None,
            reserved_at_unix_ms: 1,
            boot: panes.boot.clone(),
            holder: None,
            program: None,
            end: (phase == Phase::Ended).then(|| End::new(EndReason::ProgramExited, "done")),
        };
        for i in 0..(HOLDER_CAP - 1) {
            let pane = format!("live{i:03}");
            record::write(
                &layout::pane_record(&panes.state_dir, &pane),
                &make_rec(&pane, Phase::Running),
            )
            .unwrap();
        }
        record::write(
            &layout::pane_record(&panes.state_dir, "flip"),
            &make_rec("flip", Phase::Ended),
        )
        .unwrap();

        let paths = panes.record_paths().unwrap();
        let prescan = panes.prescan_stamped(&paths);
        // Before acquiring `records/.lock`, `flip` is replaced atomically
        // with a live record (128 live total).
        let mut flipped = make_rec("flip", Phase::Running);
        flipped.incarnation = 2;
        record::write(&layout::pane_record(&panes.state_dir, "flip"), &flipped).unwrap();

        let _lock = panes.lock().unwrap();
        let paths = panes.record_paths().unwrap();
        assert_eq!(
            panes.count_live_under_lock(&owner, &paths, &prescan),
            HOLDER_CAP
        );
    }

    /// with-hide/hide#4197 (c1): below `HOLDER_CAP` `reserve()` admits via the
    /// `record_paths()` fast path; at `HOLDER_CAP` (including unreadable
    /// records) a new pane is refused `Cap` while replacing an already-live
    /// record is still admitted.
    #[test]
    fn reserve_boundary_admits_below_cap_refuses_at_cap_and_allows_live_replacement() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();
        let cwd = hide_platform::path::to_wire(home.path()).unwrap();

        // Fill to HOLDER_CAP - 1: 126 valid Running + 1 corrupt unreadable.
        for i in 0..(HOLDER_CAP - 2) {
            let pane = format!("p{i:03}");
            let rec = PaneRecord {
                format: RECORD_FORMAT,
                pane: pane.clone(),
                owner: panes.owner().to_owned(),
                incarnation: (i + 1) as u64,
                phase: Phase::Running,
                protocol: PROTOCOL_VERSION,
                version_folder: "v1-0000000000000000".to_owned(),
                spec: DIGEST.to_owned(),
                reservation: None,
                reserved_at_unix_ms: 1,
                boot: panes.boot.clone(),
                holder: None,
                program: None,
                end: None,
            };
            record::write(&layout::pane_record(&panes.state_dir, &pane), &rec).unwrap();
        }
        std::fs::write(layout::pane_record(&panes.state_dir, "corrupt"), b"{").unwrap();

        // 127 < HOLDER_CAP -> admitted via fast path, bringing live count to 128.
        let r128 = owner.issue("p128", DIGEST).unwrap();
        let reserved128 = panes.reserve(&r128, "p128", DIGEST, &cwd, None).unwrap();
        assert_eq!(reserved128.phase, Phase::Reserved);

        // 128 == HOLDER_CAP -> a 129th new pane must be refused `Cap { count: 128 }`.
        let r129 = owner.issue("p129", DIGEST).unwrap();
        let refused = panes.reserve(&r129, "p129", DIGEST, &cwd, None);
        assert!(
            matches!(refused, Err(StartRefusal::Cap { count }) if count == HOLDER_CAP),
            "expected Cap at {HOLDER_CAP}, got {refused:?}"
        );

        // Replacing an already-live record (`p000` has no running holder/program)
        // keeps live count at 128 and must be admitted.
        let replace = owner.issue("p000", DIGEST).unwrap();
        let replaced = panes
            .reserve(&replace, "p000", DIGEST, &cwd, Some(1))
            .unwrap();
        assert!(replaced.incarnation > 1);
    }

    /// with-hide/hide#4197: if an ended record selected by `prune_ended`'s
    /// unlocked scan is rewritten before `prune_ended` acquires
    /// `records/.lock`, the locked compare-and-unlink leaves that record intact
    /// while still dropping unchanged excess ended records.
    #[test]
    fn prune_ended_keeps_a_record_that_changed_before_the_lock() {
        let home = tempfile::tempdir().unwrap();
        let panes = Panes::open(home.path(), &home.path().join("state"), |_| {}).unwrap();
        let owner = panes.acquire(Duration::ZERO).unwrap();

        for i in 0..131usize {
            let pane = format!("e{i:03}");
            let mut end = End::new(EndReason::ProgramExited, "done");
            end.at_unix_ms = 1_000 + i as u64;
            let rec = PaneRecord {
                format: RECORD_FORMAT,
                pane: pane.clone(),
                owner: panes.owner().to_owned(),
                incarnation: (i + 1) as u64,
                phase: Phase::Ended,
                protocol: PROTOCOL_VERSION,
                version_folder: "v1-0000000000000000".to_owned(),
                spec: DIGEST.to_owned(),
                reservation: None,
                reserved_at_unix_ms: 1,
                boot: panes.boot.clone(),
                holder: None,
                program: None,
                end: Some(end),
            };
            record::write(&layout::pane_record(&panes.state_dir, &pane), &rec).unwrap();
        }

        let target_path = layout::pane_record(&panes.state_dir, "e000");
        let replacement = PaneRecord {
            format: RECORD_FORMAT,
            pane: "e000".to_owned(),
            owner: panes.owner().to_owned(),
            incarnation: 999,
            phase: Phase::Running,
            protocol: PROTOCOL_VERSION,
            version_folder: "v1-0000000000000000".to_owned(),
            spec: DIGEST.to_owned(),
            reservation: None,
            reserved_at_unix_ms: 2,
            boot: panes.boot.clone(),
            holder: None,
            program: None,
            end: None,
        };
        let replacement_for_hook = replacement.clone();
        super::super::tests::set_before_prune_lock(Some(Box::new(move || {
            record::write(&target_path, &replacement_for_hook).unwrap();
        })));

        panes.prune_ended(&owner);
        super::super::tests::set_before_prune_lock(None);

        assert_eq!(
            panes.record("e000").unwrap(),
            Some(replacement),
            "record rewritten before the lock must not be unlinked"
        );
        assert!(
            panes.record("e001").unwrap().is_none(),
            "unchanged excess ended record e001 should still be pruned"
        );
        assert!(
            panes.record("e002").unwrap().is_none(),
            "unchanged excess ended record e002 should still be pruned"
        );
        assert!(panes.record("e003").unwrap().is_some());
    }

    /// with-hide/hide#4197: `prune_ended` must log `pane_holder.prune_failed`
    /// when `records/.lock` times out instead of returning silently, and must
    /// recover from a poisoned pruning mutex rather than disabling pruning for
    /// the rest of the process.
    #[test]
    fn prune_ended_logs_failure_on_lock_timeout_and_recovers_after_poison() {
        let home = tempfile::tempdir().unwrap();
        let mut panes = Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
        panes.lock_wait = Duration::ZERO;
        let owner = panes.acquire(Duration::ZERO).unwrap();

        for i in 0..130usize {
            let pane = format!("e{i:03}");
            let mut end = End::new(EndReason::ProgramExited, "done");
            end.at_unix_ms = 1_000 + i as u64;
            let rec = PaneRecord {
                format: RECORD_FORMAT,
                pane: pane.clone(),
                owner: panes.owner().to_owned(),
                incarnation: (i + 1) as u64,
                phase: Phase::Ended,
                protocol: PROTOCOL_VERSION,
                version_folder: "v1-0000000000000000".to_owned(),
                spec: DIGEST.to_owned(),
                reservation: None,
                reserved_at_unix_ms: 1,
                boot: panes.boot.clone(),
                holder: None,
                program: None,
                end: Some(end),
            };
            record::write(&layout::pane_record(&panes.state_dir, &pane), &rec).unwrap();
        }

        // 1) Lock timeout inside `prune_ended` emits `pane_holder.prune_failed`.
        EVENTS.with(|events| events.borrow_mut().clear());
        let held = record::lock(&layout::pane_records_lock(&panes.state_dir), Duration::ZERO)
            .unwrap()
            .expect("test holds records/.lock");
        panes.prune_ended(&owner);
        drop(held);
        let logged = EVENTS.with(|events| events.borrow().clone());
        let failed = named(&logged, "pane_holder.prune_failed");
        assert_eq!(failed.len(), 1, "expected prune_failed in {logged:?}");
        assert_eq!(failed[0]["stage"], "lock");
        assert!(panes.record("e000").unwrap().is_some());

        // 2) Poison `panes.pruning`; subsequent `prune_ended` must recover the
        //    poisoned guard and prune `e000` and `e001` instead of skipping forever.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = panes.pruning.lock().unwrap();
            panic!("simulated panic inside prune");
        }));
        panes.prune_ended(&owner);
        assert!(panes.record("e000").unwrap().is_none());
        assert!(panes.record("e001").unwrap().is_none());
        assert!(panes.record("e002").unwrap().is_some());
    }
}
