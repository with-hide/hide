//! Durable existence before the core publishes a pane. The request digest
//! is stable before shell setup, and only the worker claiming this exact
//! incarnation expands the shell or starts a process.

use std::time::Instant;

use hide_holder_protocol::PROTOCOL_VERSION;
use hide_holder_protocol::record::{
    self, End, EndReason, Liveness, PaneRecord, Phase, RECORD_FORMAT, Reservation,
};

use super::{HOLDER_CAP, Panes, StartRefusal, StartRequest, StartStages, Started, spec_of};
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
        let _lock = self.lock().map_err(StartRefusal::Failed)?;
        if request_guard.cancelled() {
            return Err(StartRefusal::Cancelled);
        }
        let path = layout::pane_record(&self.state_dir, pane);
        let existing = record::read(&path).map_err(StartRefusal::RecordUnreadable)?;
        let replaces_live = existing.as_ref().is_some_and(|record| {
            record.phase != Phase::Ended
                || record.reservation.as_ref().is_some_and(|intent| {
                    intent.owner == owner.incarnation() && owner.request_pending(intent.number)
                })
        });
        if let Some(existing) = existing {
            if existing.owner != self.owner {
                return Err(StartRefusal::OtherOwner(Box::new(existing)));
            }
            if existing.phase != Phase::Ended
                && existing.reservation.as_ref().is_some_and(|intent| {
                    intent.owner == owner.incarnation()
                        && intent.request == request
                        && intent.number == request_guard.number()
                })
            {
                return Ok(existing);
            }
            if previous != Some(existing.incarnation) {
                return Err(StartRefusal::Conflict(Box::new(existing)));
            }
            if existing.reservation.as_ref().is_some_and(|intent| {
                intent.owner == owner.incarnation() && owner.request_pending(intent.number)
            }) {
                return Err(StartRefusal::Uncertain(
                    "the earlier reservation still has an unresolved request".to_owned(),
                ));
            }
            // Replacing an unclaimed attempt fences a late holder's Claim.
            // A named holder must be established dead, not merely unreadable;
            // nothing of another boot runs in this one.
            if let Some(holder) = existing.holder
                && !self.of_another_boot(&existing)
            {
                match self.holder_liveness(pane, holder) {
                    Liveness::Gone => {}
                    Liveness::Runs => return Err(StartRefusal::EarlierRuns(vec![holder.pid])),
                    Liveness::Unknown(why) => return Err(StartRefusal::HolderUnconfirmed(why)),
                }
            }
            let left = self.still_running(&existing);
            if !left.is_empty() {
                return Err(StartRefusal::EarlierRuns(left));
            }
        } else if let Some(previous) = previous {
            // The ended-record cap and `forget` remove a record only once
            // nothing it names runs (its holder, its program's session, the
            // pids its end left), so a replaced incarnation whose record is
            // gone holds nothing: the pane starts afresh under a new
            // incarnation. Refusing it left a rebooted pane closed for good
            // once the cap dropped its record. A record a person deleted by
            // hand is the one exception, as for any start (ARCHITECTURE.md).
            self.emit(
                "pane_holder.replaced_record_missing",
                serde_json::json!({ "pane": pane, "incarnation": previous }),
            );
        }
        let count = self.count_live_for(owner, &self.scan().map_err(StartRefusal::Failed)?);
        // A replacement already has its place in the record bound.
        if !replaces_live && count >= HOLDER_CAP {
            drop(_lock);
            self.emit(
                "pane_holder.start_refused",
                serde_json::json!({ "pane": pane, "reason": "holder_cap", "count": count, "cap": HOLDER_CAP }),
            );
            return Err(StartRefusal::Cap { count });
        }
        let reserved = self.new_reservation(request_guard, pane, request, cwd)?;
        self.write_record(&reserved)
            .map_err(StartRefusal::unwritten)?;
        Ok(reserved)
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
                Ok(Some(mut current))
                    if current.owner == self.owner
                        && current.reservation.as_ref().is_some_and(|intent| {
                            intent.owner == owner.incarnation()
                                && intent.request == digest
                                && intent.number == request_guard.number()
                        }) =>
                {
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
                    self.fail_reservation(&before_preparing, &refusal.to_string())?;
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
                self.fail_reservation(&current, &error.to_string())?;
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

    fn exact_reservation(
        &self,
        request_guard: &super::Request<'_>,
        pane: &str,
        incarnation: u64,
        digest: &str,
    ) -> Result<PaneRecord, StartRefusal> {
        let owner = request_guard.owner();
        let current = self
            .record(pane)
            .map_err(StartRefusal::RecordUnreadable)?
            .ok_or_else(|| StartRefusal::Failed("the reservation is missing".to_owned()))?;
        if current.owner != self.owner
            || current.incarnation != incarnation
            || !current.reservation.as_ref().is_some_and(|intent| {
                intent.owner == owner.incarnation()
                    && intent.request == digest
                    && intent.number == request_guard.number()
            })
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
        let owner = request_guard.owner();
        let settled = (|| -> Result<(), String> {
            let _lock = self.lock()?;
            let Some(mut current) = self.record(pane).map_err(|error| error.to_string())? else {
                return Ok(());
            };
            if current.owner != self.owner
                || current.incarnation != incarnation
                || !current.reservation.as_ref().is_some_and(|intent| {
                    intent.owner == owner.incarnation()
                        && intent.request == digest
                        && intent.number == request_guard.number()
                })
            {
                return Ok(());
            }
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

    fn fail_reservation(&self, current: &PaneRecord, reason: &str) -> Result<(), StartRefusal> {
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
            return Err(StartRefusal::Uncertain(why));
        }
        Ok(())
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
    /// the record stays as written, preparing and naming no holder, and the
    /// outcome stays for the caller to settle, logged with the write's own
    /// error.
    #[test]
    fn a_start_whose_record_stays_refused_is_left_as_written_and_unknown() {
        let Some(Refused {
            answer: refused,
            logged,
            reserved,
            on_disk,
        }) = refuse_the_last_write(false)
        else {
            return;
        };
        assert!(matches!(&refused, StartRefusal::Uncertain(_)), "{refused}");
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
            let mut panes =
                Panes::open(home.path(), &home.path().join("state"), remember).unwrap();
            panes.lock_wait = Duration::from_millis(20);
            let owner = panes.acquire(Duration::ZERO).unwrap();
            let cwd = hide_platform::path::to_wire(home.path()).unwrap();
            let request = owner.issue("p1", DIGEST).unwrap();
            let reserved = panes.reserve(&request, "p1", DIGEST, &cwd, None).unwrap();
            assert_eq!(reserved.phase, Phase::Reserved);

            let held = record::lock(
                &layout::pane_records_lock(&panes.state_dir),
                Duration::ZERO,
            )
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
}
